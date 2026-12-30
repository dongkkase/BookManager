use super::*;
use serde_json::Map;

type Extra=Map<String,Value>;

#[derive(Serialize,Deserialize,Clone,Debug,PartialEq)]
pub(crate) struct Mark {
    #[serde(rename="type")]
    pub kind:String,
    #[serde(default,skip_serializing_if="Value::is_null")]
    pub attrs:Value,
}

impl Mark {
    pub fn new(kind:&str,attrs:Value)->Self {Self{kind:kind.into(),attrs}}
}

/// TipTap trees are copied on write. Changing a paragraph retains other
/// chapters and other blocks in that chapter, including their stable IDs.
#[derive(Serialize,Deserialize,Clone,Debug,Default,PartialEq)]
pub(crate) struct Node {
    #[serde(rename="type")]
    pub kind:String,
    #[serde(default,skip_serializing_if="Value::is_null")]
    pub attrs:Value,
    #[serde(default,skip_serializing_if="String::is_empty")]
    pub text:String,
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub marks:Vec<Mark>,
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub content:Vec<Arc<Node>>,
}

impl Node {
    pub fn leaf(kind:&str,attrs:Value)->Arc<Self> {
        Arc::new(Self{kind:kind.into(),attrs,..Default::default()})
    }

    pub fn run(text:impl Into<String>,marks:Vec<Mark>)->Arc<Self> {
        Arc::new(Self{kind:"text".into(),text:text.into(),marks,..Default::default()})
    }

    pub fn group(kind:&str,attrs:Value,content:Vec<Arc<Node>>)->Arc<Self> {
        Arc::new(Self{kind:kind.into(),attrs,content,..Default::default()})
    }

    pub fn paragraph(text:&str)->Arc<Self> {
        let content=if text.is_empty() {vec![]} else {vec![Self::run(text,vec![])]};
        Self::group("paragraph",Value::Null,content)
    }

    pub fn doc(mut content:Vec<Arc<Node>>)->Arc<Self> {
        if content.is_empty() {content.push(Self::paragraph(""));}
        Self::group("doc",Value::Null,content)
    }

    pub fn attr(&self,name:&str)->&str {self.attrs[name].as_str().unwrap_or_default()}
    pub fn inline(&self)->bool {matches!(self.kind.as_str(),"text"|"footnote"|"hardBreak")}
    pub fn textblock(&self)->bool {matches!(self.kind.as_str(),"paragraph"|"heading"|"codeBlock")}
    pub fn block(&self)->bool {
        matches!(self.kind.as_str(),"paragraph"|"heading"|"blockquote"|"bulletList"|"orderedList"|
            "codeBlock"|"horizontalRule"|"image"|"audio"|"media"|"table"|"columns")
    }

    pub fn visit(&self,f:&mut impl FnMut(&Node)) {
        f(self);
        for child in &self.content {child.visit(f);}
    }
}

#[derive(Serialize,Deserialize,Clone,Debug,PartialEq)]
#[serde(rename_all="camelCase")]
pub(crate) struct Chapter {
    pub id:String,
    pub title:String,
    pub in_toc:bool,
    pub toc_title:String,
    #[serde(default)]
    pub css:String,
    pub content:Arc<Node>,
    #[serde(flatten)]
    pub extra:Extra,
}

impl Chapter {
    pub fn new(title:&str)->Self {
        Self{id:uid("c"),title:title.into(),in_toc:true,toc_title:String::new(),css:String::new(),
            content:Node::doc(vec![Node::leaf("paragraph",json!({"id":uid("n")}))]),extra:Extra::new()}
    }
    pub fn character_count(&self) -> usize {
        // The project editor joins top-level blocks with a newline before measuring UTF-16 length.
        let mut count = self.content.content.len().saturating_sub(1);
        self.content.visit(&mut |node| {
            if node.kind == "text" { count += node.text.encode_utf16().count(); }
        });
        count
    }

    pub fn name(&self)->&str {
        if self.title.trim().is_empty() {"제목 없는 장"} else {self.title.trim()}
    }
}

#[derive(Serialize,Deserialize,Clone,Debug,PartialEq)]
pub(crate) struct Asset {
    pub id:String,
    pub name:String,
    pub kind:String,
    pub mime:String,
    pub extension:String,
    pub size:usize,
    #[serde(flatten)]
    pub extra:Extra,
}
impl Asset {
    pub fn filename(&self)->String {format!("{}.{}",self.id,self.extension)}
}

#[derive(Serialize,Deserialize,Clone,Debug,PartialEq)]
#[serde(rename_all="camelCase")]
pub(crate) struct Project {
    format:String,
    version:u32,
    pub id:String,
    pub revision:u64,
    pub metadata:Value,
    pub style:Value,
    pub cover:Value,
    #[serde(default)]
    pub common_css:String,
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub chapters:Vec<Arc<Chapter>>,
    pub assets:Vec<Asset>,
    #[serde(default,skip_serializing_if="Value::is_null")]
    pub tts:Value,
    #[serde(flatten)]
    pub extra:Extra,
}

pub(crate) fn preset(name:&str)->Value {
    match name {
        "modern"=>json!({"font":"sans-serif","fontSize":17,"lineHeight":1.75,"paragraphGap":1.1,
            "indent":0,"color":"#263449","accent":"#4369a8","background":"#ffffff","headingScale":1.9}),
        "quiet"=>json!({"font":"serif","fontSize":18,"lineHeight":2,"paragraphGap":1.2,
            "indent":0,"color":"#453a39","accent":"#966754","background":"#fffaf4","headingScale":1.6}),
        _=>json!({"font":"serif","fontSize":18,"lineHeight":1.9,"paragraphGap":0.8,
            "indent":0,"color":"#282923","accent":"#58705b","background":"#fffdf8","headingScale":1.7}),
    }
}

impl Project {
    pub fn new(template:&str,locale:&str)->Self {
        let language=match locale {"en"|"ja"=>locale,_=>"ko"};
        let labels=match language {
            "en"=>["Untitled book","First chapter","Prologue","The beginning","Epilogue","Introduction","Key concepts","Practical guide"],
            "ja"=>["無題の本","最初の章","プロローグ","物語の始まり","エピローグ","はじめに","基本の考え方","実践ガイド"],
            _=>["제목 없는 책","첫 번째 장","프롤로그","이야기의 시작","에필로그","들어가며","핵심 개념","실전 가이드"],
        };
        let titles=match template {"essay"=>&labels[2..5],"guide"=>&labels[5..8],_=>&labels[1..2]};
        let chapters=titles.iter().map(|title|Arc::new(Chapter::new(title))).collect();
        Self{format:"bookmanager-epub-project".into(),version:1,id:uid("p"),revision:0,
            metadata:json!({"title":labels[0],"author":"","language":language,"publisher":"","date":"","description":"",
                "rights":"","isbn":"","identifier":format!("urn:uuid:{}",Uuid::new_v4())}),
            style:preset(if template=="guide" {"modern"} else {"literary"}),
            cover:json!({"mode":"design","assetId":"","background":"#253c34","color":"#f5f0df","subtitle":""}),
            common_css:String::new(),chapters,assets:vec![],tts:Value::Null,extra:Extra::new()}
    }

    pub fn is_supported(&self)->bool {self.version==1 && self.format=="bookmanager-epub-project"}
    pub fn meta(&self,k:&str)->&str {self.metadata[k].as_str().unwrap_or_default()}
    pub fn asset(&self,id:&str)->Option<&Asset> {self.assets.iter().find(|item|item.id==id)}
    pub fn chapter(&self,id:&str)->Option<usize> {self.chapters.iter().position(|c|c.id==id)}
}

#[derive(Clone,Debug)]
pub(crate) struct Book {
    pub project:Project,
    pub resources:HashMap<String,Arc<[u8]>>,
}

impl Book {
    pub fn new(template:&str,locale:&str)->Self {
        Self{project:Project::new(template,locale),resources:HashMap::new()}
    }
}
