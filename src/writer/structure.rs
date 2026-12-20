use super::*;
use crate::writer::flow::inline_range;
use regex::Regex;

type Nodes=Vec<Arc<Node>>;
type Halves=(Option<Arc<Node>>,Option<Arc<Node>>);

fn limited(text:&str,max:usize)->String {
    let mut n=0;
    text.chars().take_while(|c|{n+=c.len_utf16();n<=max}).collect()
}

pub(super) fn rebuild(node:&Arc<Node>,mut children:Nodes,start:usize)->Option<Arc<Node>> {
    if children.is_empty() {return None;}
    if node.kind=="listItem" && children[0].kind!="paragraph" {children.insert(0,Node::paragraph(""));}
    let mut next=node.as_ref().clone();
    if node.kind=="orderedList" && start>0 {
        next.attrs["start"]=json!(node.attrs["start"].as_u64().unwrap_or(1)+start as u64);
    }
    next.content=children;
    Some(Arc::new(next))
}

fn cut(node:&Arc<Node>,path:&[usize],offset:usize)->Result<Halves> {
    ensure!(!matches!(node.kind.as_str(),"table"|"columns"),"표와 다단 밖으로 커서를 옮긴 뒤 나누세요.");
    let Some((&i,rest))=path.split_first() else {
        if offset==0 {return Ok((None,Some(node.clone())));}
        if !node.textblock() || offset>=node.content.iter().map(|v|v.inline_str().len()).sum::<usize>() {
            return Ok((Some(node.clone()),None));
        }
        return Ok((rebuild(node,inline_range(node,0..offset),0),rebuild(node,inline_range(node,offset..usize::MAX),0)));
    };
    let child=node.content.get(i).context("커서 위치를 확인하세요.")?;
    let (a,b)=cut(child,rest,offset)?;
    let right_index=i+usize::from(b.is_none());
    let mut left=node.content[..i].to_vec();
    left.extend(a);
    let mut right=b.into_iter().collect::<Vec<_>>();
    right.extend_from_slice(&node.content[i+1..]);
    Ok((rebuild(node,left,0),rebuild(node,right,right_index)))
}

fn css_ids(css:&str,map:&HashMap<String,String>)->String {
    if map.is_empty() {return css.into();}
    static ID:LazyLock<Regex>=LazyLock::new(||Regex::new(r"#([a-zA-Z][a-zA-Z0-9_-]*)").unwrap());
    let mut out=String::new();
    for section in css.split_inclusive('}') {
        if let Some((selector,body))=section.split_once('{') {
            out.push_str(&ID.replace_all(selector,|caps:&regex::Captures<'_>|map.get(&caps[1])
                .map_or_else(||caps[0].to_string(),|v|format!("#{v}"))));
            out.push('{');
            out.push_str(body);
        } else {out.push_str(section);}
    }
    out
}

fn with_marks(root:&mut Arc<Node>,change:&impl Fn(&Mark)->Option<Mark>) {
    for i in 0..root.marks.len() {
        if let Some(mark)=change(&root.marks[i]) {Arc::make_mut(root).marks[i]=mark;}
    }
    for i in 0..root.content.len() {
        let mut part=root.content[i].clone();
        with_marks(&mut part,change);
        if !Arc::ptr_eq(&root.content[i],&part) {Arc::make_mut(root).content[i]=part;}
    }
}

fn links(chapter:&mut Arc<Chapter>,f:&impl Fn(&str,Option<&str>)->Option<String>) {
    let mut content=chapter.content.clone();
    with_marks(&mut content,&|mark|{
        if mark.kind!="link" {return None;}
        let link=mark.attrs["href"].as_str()?.strip_prefix("epub:")?;
        let (id,anchor)=link.split_once('#').map_or((link,None),|(id,a)|(id,Some(a)));
        let href=f(id,anchor)?;
        let mut next=mark.clone();
        next.attrs["href"]=json!(href);
        Some(next)
    });
    if !Arc::ptr_eq(&content,&chapter.content) {Arc::make_mut(chapter).content=content;}
}

pub(super) fn paste_ids(root:&mut Arc<Node>,from:&str,to:&str)->Result<()> {
    let mut ids=Ids::default();
    ids.assign(root,true)?;
    with_marks(root,&|mark|{
        if mark.kind!="link" {return None;}
        let link=mark.attrs["href"].as_str()?.strip_prefix("epub:")?;
        let (id,anchor)=link.split_once('#')?;
        if id!=from {return None;}
        let next=ids.renamed.get(anchor)?;
        let mut copy=mark.clone();
        copy.attrs["href"]=json!(format!("epub:{to}#{next}"));
        Some(copy)
    });
    Ok(())
}

#[derive(Default)]
struct Ids {
    used:HashSet<String>,
    local:HashSet<String>,
    renamed:HashMap<String,String>,
    marks:HashMap<String,String>,
}

impl Ids {
    fn reset(&mut self) {
        self.local.clear();
        self.renamed.clear();
        self.marks.clear();
    }
    fn assign(&mut self,node:&mut Arc<Node>,all:bool)->Result<()> {
        let id=node.attr("id").to_owned();
        if !id.is_empty() {
            let note=node.kind=="footnote";
            let old_note=format!("note-{id}");
            ensure!(self.local.insert(id.clone()) && (!note || self.local.insert(old_note.clone())),"장에 중복된 참조 ID가 있습니다.");
            let key=if all || self.used.contains(&id) || note && self.used.contains(&old_note) {
                let next=uid("n");
                Arc::make_mut(node).attrs["id"]=json!(next);
                self.renamed.insert(id,next.clone());
                if note {self.renamed.insert(old_note,format!("note-{next}"));}
                next
            } else {id};
            if note {self.used.insert(format!("note-{key}"));}
            self.used.insert(key);
        }
        for i in 0..node.marks.len() {
            let mark=&node.marks[i];
            let prefix=match mark.kind.as_str() {"audioRange"=>"ar","tts"=>"tts",_=>continue};
            let Some(id)=mark.attrs["id"].as_str() else {continue;};
            let renamed=self.marks.entry(id.to_owned()).or_insert_with(||uid(prefix));
            Arc::make_mut(node).marks[i].attrs["id"]=json!(renamed);
        }
        for i in 0..node.content.len() {
            let mut child=node.content[i].clone();
            self.assign(&mut child,all)?;
            if !Arc::ptr_eq(&node.content[i],&child) {Arc::make_mut(node).content[i]=child;}
        }
        Ok(())
    }
}

fn boundary(content:&mut Nodes)->String {
    let Some(top)=content.first_mut() else {return String::new();};
    let item=if matches!(top.kind.as_str(),"orderedList"|"bulletList") {
        &mut Arc::make_mut(&mut Arc::make_mut(top).content[0]).content[0]
    } else {top};
    if item.attr("id").is_empty() {Arc::make_mut(item).attrs["id"]=json!(uid("n"));}
    item.attr("id").to_owned()
}

impl Project {
    pub fn add_chapter(&mut self,at:usize,title:&str)->Result<usize> {
        ensure!(self.chapters.len()<CHAPTERS,"장의 수가 2,000개를 넘습니다.");
        let i=at.min(self.chapters.len());
        self.chapters.insert(i,Arc::new(Chapter::new(title)));
        Ok(i)
    }

    pub fn remove_chapter(&mut self,i:usize)->Result<usize> {
        ensure!(self.chapters.len()>1 && i<self.chapters.len(),"마지막 장은 삭제할 수 없습니다.");
        self.chapters.remove(i);
        Ok(i.min(self.chapters.len()-1))
    }

    pub fn relocate(&mut self,i:usize,to:usize)->Result<usize> {
        ensure!(i<self.chapters.len() && to<self.chapters.len(),"이동할 장을 확인하세요.");
        if i!=to {let item=self.chapters.remove(i);self.chapters.insert(to,item);}
        Ok(to)
    }

    fn next_title(&self,title:&str,copy:bool)->String {
        let base=limited(title.trim(),1970);
        let mut n=if copy {1} else {2};
        loop {
            let name=match (copy,n) {
                (true,1)=>format!("{base} (복사본)"),(true,n)=>format!("{base} (복사본 {n})"),(false,n)=>format!("{base} ({n})"),
            };
            if !self.chapters.iter().any(|v|v.title==name) {return name;}
            n+=1;
        }
    }
    pub fn duplicate_chapter(&mut self,i:usize)->Result<usize> {
        ensure!(self.chapters.len()<CHAPTERS,"장의 수가 2,000개를 넘습니다.");
        let mut next=self.chapters.get(i).context("장을 선택하세요.")?.as_ref().clone();
        let previous=std::mem::replace(&mut next.id,uid("c"));
        let mut ids=Ids::default();
        ids.assign(&mut next.content,true)?;
        next.css=css_ids(&next.css,&ids.renamed);
        next.title=self.next_title(&next.title,true);
        let id=next.id.clone();
        let mut copy=Arc::new(next);
        links(&mut copy,&|dest,anchor|{
            if dest!=previous {return None;}
            Some(anchor.map_or_else(||format!("epub:{id}"),|a|format!("epub:{id}#{}",ids.renamed.get(a).map_or(a,String::as_str))))
        });
        copy.validate()?;
        self.chapters.insert(i+1,copy);
        Ok(i+1)
    }

    pub fn split_chapter(&mut self,i:usize,at:&Position)->Result<usize> {
        ensure!(self.chapters.len()<CHAPTERS,"장의 수가 2,000개를 넘습니다.");
        let old=self.chapters.get(i).context("장을 선택하세요.")?;
        let (before,after)=cut(&old.content,&at.path,at.offset)?;
        let (Some(before),Some(mut after))=(before,after) else {bail!("나누기 전후에 모두 본문이 필요합니다.");};
        ensure!(before.has_content() && after.has_content(),"나누기 전후에 모두 본문이 필요합니다.");
        let mut ids=Ids::default();
        before.visit(&mut|n|{
            if !n.attr("id").is_empty() {
                ids.used.insert(n.attr("id").to_owned());
                if n.kind=="footnote" {ids.used.insert(format!("note-{}",n.attr("id")));}
            }
        });
        ids.assign(&mut after,false)?;
        let first=after.content.first().filter(|n|n.kind=="heading").map(|n|limited(n.flatten().trim(),1970)).unwrap_or_default();
        let title=if first.is_empty() {self.next_title(&old.title,false)}
            else if self.chapters.iter().any(|v|v.title==first) {self.next_title(&first,false)} else {first};
        let mut next=Chapter::new(&title);
        next.content=after;
        next.css=css_ids(&old.css,&ids.renamed);
        next.in_toc=old.in_toc;
        next.validate()?;
        let id=next.id.clone();
        let original=old.id.clone();
        let mut left=old.as_ref().clone();
        left.content=before;
        left.validate()?;
        self.chapters[i]=Arc::new(left);
        self.chapters.insert(i+1,Arc::new(next));
        for chapter in &mut self.chapters {
            links(chapter,&|dest,anchor|{
                let a=anchor?;
                (dest==original && ids.local.contains(a) && !ids.renamed.contains_key(a)).then(||format!("epub:{id}#{a}"))
            });
        }
        Ok(i+1)
    }

    pub fn merge_chapters(&mut self,first:usize,last:usize,title:&str,headings:bool)->Result<usize> {
        ensure!(first<last && last<self.chapters.len(),"합칠 장 범위를 확인하세요.");
        let title=title.trim();
        ensure!(!title.is_empty() && title.encode_utf16().count()<=2000,"합칠 장의 제목을 확인하세요.");
        let mut ids=Ids::default();
        let mut targets=HashMap::new();
        let mut chapters=vec![];
        let mut styles=vec![];
        for (n,chapter) in self.chapters[first..=last].iter().enumerate() {
            ids.reset();
            let mut content=chapter.content.clone();
            ids.assign(&mut content,false)?;
            let mut blocks=content.content.clone();
            if n>0 && headings && !blocks.first().is_some_and(|v|v.kind=="heading" && v.flatten().trim()==chapter.title.trim()) {
                blocks.insert(0,Node::group("heading",json!({"level":1,"id":uid("n")}),
                    vec![Node::run(if chapter.title.is_empty() {title} else {&chapter.title},vec![])]));
            }
            let start=boundary(&mut blocks);
            ids.used.insert(start.clone());
            let css=css_ids(&chapter.css,&ids.renamed);
            if !css.trim().is_empty() {styles.retain(|v|v!=&css);styles.push(css);}
            targets.insert(chapter.id.clone(),(start,std::mem::take(&mut ids.renamed)));
            chapters.extend(blocks);
        }
        let mut main=self.chapters[first].as_ref().clone();
        main.title=title.into();
        main.css=styles.join("\n\n");
        main.content=Node::doc(chapters);
        main.validate()?;
        let id=main.id.clone();
        self.chapters.splice(first..=last,[Arc::new(main)]);
        for chapter in &mut self.chapters {
            links(chapter,&|dest,anchor|{
                let (start,map)=targets.get(dest)?;
                let key=if let Some(a)=anchor {map.get(a).map_or(a,String::as_str)}
                    else if dest!=id {start.as_str()} else {return None;};
                Some(format!("epub:{id}#{key}"))
            });
        }
        Ok(first)
    }
}
