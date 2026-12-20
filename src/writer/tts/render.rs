use super::*;
use crate::narration::Words;

pub(crate) struct Preview {
    pub original:String,
    pub spoken:String,
}

struct Renderer<'a> {
    dictionary:Dictionary,
    tags:Tags,
    assets:&'a [Asset],
    original:String,
    rendered:Words,
    previous:Option<Value>,
    notes:Vec<String>,
}

impl Renderer<'_> {
    fn separator(&mut self) {
        self.original.push_str("\n\n");
        self.rendered.auto("\n\n");
        self.previous=None;
    }

    fn field(&mut self,text:&str,lookup:bool)->Result<()> {
        if lookup {
            let root=self.dictionary.field(text,&mut self.tags)?;
            for child in &root.content {self.visit(child,true)?;}
        } else {
            self.original.push_str(text);
            self.rendered.auto(text);
            self.previous=None;
        }
        Ok(())
    }

    fn visit(&mut self,n:&Node,inside:bool)->Result<()> {
        let kind=n.kind.as_str();
        match kind {
            "text"|"hardBreak"=>{
                let text=n.inline_str();
                self.original.push_str(text);
                let explicit=n.marks.iter().find(|m|m.kind=="tts").map(|m|&m.attrs);
                if let Some(m)=explicit {
                    let said=match m["mode"].as_str() {
                        Some("read")=>text,
                        Some("replace") if self.previous.as_ref()!=Some(m)=>m["text"].as_str().unwrap_or_default(),
                        _=>"",
                    };
                    self.rendered.literal(said);
                } else {self.rendered.auto(text);}
                self.previous=explicit.cloned();
            }
            "footnote"=>{
                self.notes.push(n.attr("text").to_string());
                self.field(&self.notes.len().to_string(),false)?;
            }
            "media"|"image"|"audio"=>{
                let value=match kind {
                    "image"=>n.attr("caption"),
                    "audio" if n.attr("title").is_empty()=>self.assets.iter().find(|a|a.id==n.attr("assetId")).map_or("",|a|&a.name),
                    "media" if n.attr("title").is_empty()=>if n.attr("url").contains("vimeo.com") {"Vimeo"} else {"YouTube"},
                    _=>n.attr("title"),
                };
                self.field(value,kind!="media")?;
                if !inside && !value.is_empty() {self.separator();}
            }
            _=>{
                let block=matches!(kind,"blockquote"|"bulletList"|"orderedList"|"table");
                for c in &n.content {self.visit(c,inside || block)?;}
                if !inside && (block || n.textblock() || kind=="horizontalRule") {self.separator();}
            }
        }
        Ok(())
    }
}

pub(crate) fn preview(doc:&Arc<Node>,entries:Vec<Word>,assets:&[Asset])->Result<Preview> {
    let mut v=Renderer{dictionary:Dictionary::new(entries)?,tags:Tags::default(),assets,
        original:String::new(),rendered:Words::default(),previous:None,notes:vec![]};
    v.tags.reserve(doc);
    let annotated=v.dictionary.annotate(doc,&mut v.tags)?;
    v.visit(&annotated,false)?;
    for (i,note) in std::mem::take(&mut v.notes).into_iter().enumerate() {
        v.field(&format!("{} ↩ ",i+1),false)?;
        v.field(&note,true)?;
        v.separator();
    }
    Ok(Preview{original:v.original.trim().to_owned(),spoken:v.rendered.finish(false)})
}
