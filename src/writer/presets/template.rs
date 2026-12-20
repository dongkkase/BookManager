use super::*;

const CHAPTER:&str="c_template";

#[derive(Serialize,Deserialize,Clone,Debug,PartialEq)]
pub(crate) struct Template {
    pub id:String,
    pub name:String,
    pub description:String,
    pub content:Arc<Node>,
    pub assets:Vec<Asset>,
}

fn references(node:&Node,mut visit:impl FnMut(&str,&'static str)) {
    node.visit(&mut |n|{
        match n.kind.as_str() {
            "audio"=>visit(n.attr("assetId"),"audio"),
            "image"=>visit(n.attr("assetId"),"image"),
            _=>{}
        }
        for mark in &n.marks {
            match mark.kind.as_str() {
                "audioRange"=>visit(mark.attrs["assetId"].as_str().unwrap_or_default(),"audio"),
                "textStyle"=>if let Some(id)=mark.attrs["fontFamily"].as_str().and_then(|v|v.strip_prefix("font-")) {
                    visit(id,"font");
                },
                _=>{}
            }
        }
    });
}

fn anchors(root:&Node)->HashSet<String> {
    let mut ids=HashSet::new();
    root.visit(&mut |n|{
        let id=n.attr("id");
        if !id.is_empty() {
            ids.insert(id.to_string());
            if n.kind=="footnote" {ids.insert(format!("note-{id}"));}
        }
    });
    ids
}

fn local(mark:&Mark,chapter:&str,ids:&HashSet<String>)->bool {
    if mark.kind!="link" {return true;}
    let Some(href)=mark.attrs["href"].as_str().and_then(|s|s.strip_prefix("epub:")) else {return true;};
    href.split_once('#').is_some_and(|(c,id)|c==chapter && ids.contains(id))
}

fn remap(node:&mut Arc<Node>,map:&HashMap<String,String>,dest:&str,ids:&HashSet<String>)->usize {
    let n=Arc::make_mut(node);
    if matches!(n.kind.as_str(),"image"|"audio") && let Some(next)=map.get(n.attr("assetId")) {
        n.attrs["assetId"]=json!(next);
    }
    let old=n.marks.len();
    n.marks.retain(|m|local(m,dest,ids));
    for m in &mut n.marks {
        if m.kind=="audioRange" && let Some(next)=m.attrs["assetId"].as_str().and_then(|s|map.get(s)) {
            m.attrs["assetId"]=json!(next);
        }
        if m.kind=="textStyle" && let Some(next)=m.attrs["fontFamily"].as_str().and_then(|s|map.get(s.strip_prefix("font-")?)) {
            m.attrs["fontFamily"]=json!(format!("font-{next}"));
        }
    }
    old-n.marks.len()+n.content.iter_mut().map(|c|remap(c,map,dest,ids)).sum::<usize>()
}

impl Entry for Template {
    const FILE:&'static str="content-templates.json";
    const KEY:&'static str="templates";
    const LIMIT:usize=16<<20;
    const ID:&'static str="tpl_";
    fn id(&self)->&str {&self.id}
    fn name(&self)->&str {&self.name}
    fn description(&self)->&str {&self.description}
    fn assets(&self)->&[Asset] {&self.assets}
    fn validate(&self)->Result<()> {
        ensure!(self.assets.len()<=100 && serde_json::to_vec(&self.content)?.len()<=1<<20,
            "템플릿 본문은 1 MiB, 자료는 100개까지 보관할 수 있습니다.");
        let p=self.book(Resources::new()).project;
        p.validate()?;
        ensure!(self.assets.iter().map(|a|a.size).sum::<usize>()<=32<<20,"템플릿 하나의 자료는 32 MiB까지 보관할 수 있습니다.");
        let mut valid=true;
        let ids=anchors(&self.content);
        references(&self.content,|id,kind|valid&=p.asset(id).is_some_and(|a|a.kind==kind));
        self.content.visit(&mut |n|valid&=n.marks.iter().all(|m|local(m,CHAPTER,&ids)));
        ensure!(valid,"템플릿에 없는 자료나 위치를 참조합니다.");
        Ok(())
    }
}

impl Template {
    pub fn new()->Self {
        Self{id:uid("tpl"),name:String::new(),description:String::new(),content:Node::doc(vec![]),assets:vec![]}
    }

    pub fn defaults(language:&str)->Result<Vec<Self>> {
        let items:Vec<Self>=serde_json::from_str(match language {
            "en"=>include_str!("templates-en.json"),
            "ja"=>include_str!("templates-ja.json"),
            _=>include_str!("templates-ko.json"),
        })?;
        for item in &items {item.validate()?;}
        Ok(items)
    }

    pub fn book(&self,resources:Resources)->Book {
        let mut book=Book::new("blank","ko");
        let ch=Arc::make_mut(&mut book.project.chapters[0]);
        ch.content=self.content.clone();
        ch.id=CHAPTER.into();
        book.project.assets=self.assets.clone();
        book.resources=resources;
        book
    }

    fn prepare(&self,source:&Resources,from:&str,to:&str,keep:&[Asset])->Result<(Self,Resources,usize)> {
        let mut used=HashSet::new();
        references(&self.content,|id,_|{used.insert(id.to_owned());});
        let mut next=self.clone();
        next.assets.clear();
        let mut map=HashMap::new();
        let mut data=Resources::new();
        for asset in &self.assets {
            if !used.remove(&asset.id) {continue;}
            let buf=source.get(&asset.id).context("참조한 자료를 찾을 수 없습니다.")?;
            let mut copy=asset.clone();
            if !keep.contains(asset) {
                copy.id=uid("a");
                map.insert(asset.id.clone(),copy.id.clone());
            }
            data.insert(copy.id.clone(),buf.clone());
            next.assets.push(copy);
        }
        ensure!(used.is_empty(),"참조한 자료가 없습니다.");
        structure::paste_ids(&mut next.content,from,to)?;
        let ids=anchors(&next.content);
        let dropped=remap(&mut next.content,&map,to,&ids);
        Ok((next,data,dropped))
    }

    pub fn capture(book:&Book,i:usize,content:Arc<Node>,original:Option<&Self>)->Result<(Self,Resources,usize)> {
        let ch=book.project.chapters.get(i).context("현재 장을 확인하세요.")?;
        let mut item=original.cloned().unwrap_or_else(Self::new);
        item.assets=book.project.assets.clone();
        item.content=content;
        let parts=item.prepare(&book.resources,&ch.id,CHAPTER,original.map_or(&[] as &[_],|t|&t.assets))?;
        parts.0.validate()?;
        Ok(parts)
    }

    pub fn for_chapter(&self,data:&Resources,project:&Project,index:usize)->Result<(Self,Resources)> {
        self.validate()?;
        let ch=project.chapters.get(index).context("삽입할 장을 확인하세요.")?;
        let (next,files,dropped)=self.prepare(data,CHAPTER,&ch.id,&[])?;
        ensure!(dropped==0,"템플릿 내부 링크를 확인하세요.");
        let mut test=project.clone();
        test.assets.extend_from_slice(&next.assets);
        test.validate_by(|_|Ok(0))?;
        Ok((next,files))
    }
}
