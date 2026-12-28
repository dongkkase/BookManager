//! EPUB 2/3 import is a conversion into a new manuscript. Only ZIP members
//! are read. Relative URLs remain archive keys and are never opened as files.
use super::*;
use crate::{
    import::identity,
    publication::{extension,packed::epub::Archive},
    work::Progress,
};
use std::collections::{BTreeMap,BTreeSet};
use xml::{El,Element,reference,limited,parse};

mod xml;
mod markup;
mod style;
mod manifest;
mod clipboard;
pub(super) use clipboard::pasted_html;
#[cfg(test)]
mod tests;

const MIME:&str="application/epub+zip";
const CONTENT:u64=16<<20;

#[derive(PartialEq,Eq,PartialOrd,Ord,Clone,Copy,Debug)]
pub(crate) enum Notice {Style,Structure,Media,Missing,Link}

impl Notice {
    pub fn label(self)->&'static str {
        match self {
            Self::Style => "원본 스타일 대신 에디터 서식을 사용합니다",
            Self::Structure => "일부 요소를 단순화하거나 제외했습니다",
            Self::Media => "지원하지 않는 자료가 있습니다. 본문의 해당 위치를 확인하세요",
            Self::Missing => "EPUB에 누락된 이미지·오디오·글꼴 자료를 제외하고 가져왔습니다",
            Self::Link => "이동할 수 없는 링크를 일반 텍스트로 가져왔습니다",
        }
    }
}

#[derive(Default)]
pub(crate) struct Report {
    pub issues:BTreeMap<Notice,BTreeSet<String>>,
    pub samples: Vec<(Notice, Vec<String>)>,
}

impl Report {
    fn warn(&mut self,kind:Notice,item:&str) {
        let name = limited(item, 512);
        let seen = self.issues.entry(kind).or_default();
        if seen.len() >= 20 {
            seen.insert(name);
            return;
        }
        if !seen.insert(name.clone()) { return; }
        if let Some((_, files)) = self.samples.iter_mut().find(|(code, _)| *code == kind) {
            files.push(name);
        } else {
            self.samples.push((kind, vec![name]));
        }
    }
}

struct Source {
    archive:Archive,
    names:HashMap<String,usize>,
    budget:usize,
}

impl Source {
    fn data(&mut self,name:&str,limit:u64)->Result<Vec<u8>> {
        let i=*self.names.get(name).context("필수 EPUB 자료가 없습니다.")?;
        let data=self.archive.read(i,limit)?;
        self.budget=self.budget.checked_sub(data.len()).context("가져올 자료와 문서가 너무 큽니다.")?;
        Ok(data)
    }
    fn xml(&mut self,name:&str)->Result<String> {
        let data=self.data(name,CONTENT)?;
        xml::decode(&data)
    }
    fn new(path:&Path)->Result<Self> {
        let archive=Archive::for_import(path)?;
        ensure!(archive.entries.len()<=10000 && archive.entries.iter().map(|v|v.size).sum::<u64>()<=256<<20,
            "압축 해제 후 256 MiB, 10,000개 항목까지 가져올 수 있습니다.");
        let names=archive.entries.iter().enumerate().filter(|(_,v)|!v.directory).map(|(i,v)|(v.name.clone(),i)).collect();
        let mut source=Self{archive,names,budget:288<<20};
        ensure!(std::str::from_utf8(&source.data("mimetype",4096)?)?.trim()==MIME,"EPUB 형식이 아닙니다.");
        if source.names.contains_key("META-INF/encryption.xml") {
            let raw=source.xml("META-INF/encryption.xml")?;
            ensure!(!parse(&raw)?.descendants().any(|v|v.is("encrypteddata")),"암호화된 EPUB은 편집할 수 없습니다.");
        }
        Ok(source)
    }
}

struct AssetInfo {
    id:String,
    label:String,
    kind:String,
    dims:Option<(u32,u32)>,
}

#[derive(Default)]
struct Targets {
    assets:HashMap<String,AssetInfo>,
    chapters:HashMap<String,String>,
    anchors:HashMap<String,HashMap<String,String>>,
    referenced:HashSet<String>,
}

struct Item {
    id:String,
    path:String,
    mime:String,
    properties:String,
}
impl Item {
    fn flag(&self,f:&str)->bool {self.properties.split_whitespace().any(|token|token==f)}
}

fn rewrite(root:&mut Arc<Node>,source:&str,targets:&mut Targets,report:&mut Report) {
    let n=Arc::make_mut(root);
    n.marks.retain_mut(|m|{
        if m.kind!="link" {return true;}
        let href=m.attrs["href"].as_str().unwrap_or_default();
        if validation::link(href) && !href.to_lowercase().starts_with("epub:") {return true;}
        if let Some((file,id))=reference(source,href)
            && let Some(dest)=targets.chapters.get(&file) {
            let fragment=targets.anchors.get(&file).and_then(|anchors|anchors.get(&id));
            if id.is_empty() || fragment.is_some() {
                m.attrs["href"]=json!(format!("epub:{dest}{}",fragment.map(|v|format!("#{v}")).unwrap_or_default()));
                targets.referenced.insert(dest.clone());
                return true;
            }
        }
        report.warn(Notice::Link,source);
        false
    });
    for child in &mut n.content {rewrite(child,source,targets,report);}
}

pub(crate) fn read(path:&Path,language:&str,progress:&Progress)->Result<(Book,Report)> {
    let stamp=identity(path)?.context("EPUB 원본을 찾을 수 없습니다.")?;
    ensure!(extension(path)=="epub" && !path.is_symlink(),"일반 EPUB 파일 한 개를 선택하세요.");
    ensure!(stamp.size<=128<<20,"128 MiB 이하의 EPUB을 가져올 수 있습니다.");
    let mut source=Source::new(path)?;
    let mut report=Report::default();
    let mut book=Book::new("blank",language);
    let mut targets=Targets::default();
    book.project.cover["mode"]=json!("none");
    book.project.chapters.clear();
    let (spine,titles)=manifest::read(&mut source,&mut book,&mut targets,&mut report,path,progress)?;
    let mut total=0;
    for (i,file) in spine.iter().enumerate() {
        check(&||progress.stopped())?;
        progress.mark("본문과 내부 링크 가져오기",file,i,spine.len());
        let raw=source.xml(file)?;
        let xml=parse(&raw)?;
        let body=xml.descendants().find(|n|n.is("body")).context("본문이 없는 EPUB 문서입니다.")?;
        let title=titles.get(file).cloned().or_else(||xml.descendants().find(|n|n.is("title")).map(|v|v.words()))
            .filter(|v|!v.is_empty()).or_else(||body.descendants().find(|n|n.is("h1")).map(|v|v.words()))
            .unwrap_or_else(||file.rsplit('/').next().unwrap_or_default().into());
        let mut chapter=Chapter::new(&limited(&title,2000));
        if xml.descendants().any(|n|n.is_element() && (n.is("style") || n.is("link") && n.get("rel").contains("stylesheet")
            || !n.get("style").is_empty() || !n.get("class").is_empty())) {report.warn(Notice::Style,file);}
        let (content,anchors)=markup::convert(body,file,&targets.assets,&mut report)?;
        content.visit(&mut |_|total+=1);
        ensure!(total<=MAX_NODES,"가져온 본문 요소가 너무 많습니다.");
        chapter.content=content;
        targets.anchors.insert(file.clone(),anchors);
        targets.chapters.insert(file.clone(),chapter.id.clone());
        book.project.chapters.push(Arc::new(chapter));
    }
    for (file,chapter) in spine.iter().zip(&mut book.project.chapters) {
        check(&||progress.stopped())?;
        rewrite(&mut Arc::make_mut(chapter).content,file,&mut targets,&mut report);
    }
    let project=&mut book.project;
    let first=&project.chapters[0];
    if project.cover["mode"]=="image" && project.chapters.len()>1 && !targets.referenced.contains(&first.id)
        && let [image]=first.content.content.as_slice() && image.kind=="image"
        && image.attrs["assetId"]==project.cover["assetId"] && image.attr("caption").is_empty() {
        project.chapters.remove(0);
    }
    project.validate()?;
    ensure!(identity(path)?.as_ref()==Some(&stamp),"가져오는 동안 EPUB 파일이 변경됐습니다.");
    progress.mark("문서 검사","",spine.len(),spine.len());
    Ok((book,report))
}
