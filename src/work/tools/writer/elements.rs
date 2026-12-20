use super::*;
use crate::writer::elements::{self,Change};
mod dialog;

pub(super) struct Inlines {
    pub note:Entity<TextInput>,
    pub display:Entity<TextInput>,
    pub address:Entity<TextInput>,
    pub lookup:Entity<TextInput>,
    pub chapter:Option<usize>,
    pub path:Vec<usize>,
    choices:Vec<(String,Vec<usize>)>,
}

impl Inlines {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let mut field=|hint:&str|{
            let v=cx.new(|cx|TextInput::new(hint,cx));
            cx.observe(&v,|_,_,cx|cx.notify()).detach();
            v
        };
        let note=field("각주 내용");
        let display=field("표시할 문구");
        let address=field("https:// 또는 mailto:");
        let lookup=field("장 제목 검색");
        note.update(cx,|v,cx|v.lines(6,cx));
        Self{note,display,address,lookup,chapter:None,path:vec![],choices:vec![]}
    }
}

impl Session {
    pub(super) fn move_element(&mut self,at:usize,op:Change)->Result<()> {
        let mut root=self.current().content.clone();
        let r=self.flow.change_element(&mut root,at,op)?;
        self.edited(root,r)
    }

    fn set_link(&mut self,r:Range<usize>,destination:Option<(usize,Vec<usize>)>,external:String,display:String)->Result<()> {
        let mut project=self.project().clone();
        let mut target=None;
        let href=if let Some((index,path))=destination {
            let href=project.heading_target(index,&path)?;
            if index!=self.i && !Arc::ptr_eq(&project.chapters[index].content,&self.project().chapters[index].content) {
                project.chapters[index].validate()?;
                target=Some((index,project.chapters[index].content.clone()));
            }
            href
        } else {external};
        let mut root=project.chapters[self.i].content.clone();
        let result=self.flow.link(&mut root,r.clone(),&href,&display)?;
        if let Some(other)=target {
            let mut ch=self.current().clone();
            ch.content=root.clone();
            ch.validate()?;
            self.apply_rows(project.revision,vec![(self.i,root),other],true,r,result)
        } else {self.edited(root,result)}
    }
}

impl Desk {
    pub(super) fn element_action(&mut self,op:Change,w:&mut Window,cx:&mut Context<Self>) {
        self.writer_edit(w,cx,|s,r|s.move_element(r.start,op));
    }

    pub(super) fn editor_columns(&mut self,n:usize,w:&mut Window,cx:&mut Context<Self>) {
        self.writer_edit(w,cx,|s,r|{
            let mut root=s.current().content.clone();
            let after=s.flow.columns(&mut root,r,n)?;
            s.edited(root,after)
        });
    }

    pub(super) fn author_note(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio();
        let Some(s)=&t.session else {return;};
        let at=t.body.read(cx).range().start;
        let text=s.flow.note(at).map_or("",|(n,_)|n.attr("text"));
        t.inline.note.update(cx,|v,cx|v.set(text,w,cx));
        self.writer_prompt(Dialog::Footnote,w,cx);
        self.studio().inline.note.focus_handle(cx).focus(w,cx);
    }

    pub(super) fn save_note(&mut self,remove:bool,w:&mut Window,cx:&mut Context<Self>) {
        let value=self.studio().inline.note.read(cx).content.to_string();
        self.writer_edit(w,cx,move|s,r|{
            let mut root=s.current().content.clone();
            let after=s.flow.footnote(&mut root,r,(!remove).then_some(value.as_str()))?;
            s.edited(root,after)
        });
    }

    pub(super) fn author_link(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&t.session else {return;};
        let r=t.body.read(cx).range();
        let href=s.flow.marked(r.start,"link").and_then(|(m,_)|m.attrs["href"].as_str().map(str::to_owned)).unwrap_or_default();
        let inside=href.strip_prefix("epub:").map(|v|v.split_once('#').unwrap_or((v,"")));
        let selected=inside.and_then(|(id,_)|s.project().chapter(id));
        t.inline.address.update(cx,|v,cx|v.set(if inside.is_none(){&href}else{""},w,cx));
        t.inline.lookup.update(cx,|v,cx|v.set("",w,cx));
        t.inline.display.update(cx,|v,cx|v.set("",w,cx));
        self.select_link_chapter(selected,cx);
        if let Some((_,anchor))=inside && !anchor.is_empty() {
            let t=self.studio_mut();
            if let (Some(s),Some(i))=(&t.session,selected) && let Some((_,path))=t.inline.choices.iter().find(|(_,path)|
                s.project().chapters[i].content.at(path).is_some_and(|v|v.attr("id")==anchor)) {
                t.inline.path=path.clone();
            }
        }
        self.writer_prompt(Dialog::Link,w,cx);
        self.studio().inline.address.focus_handle(cx).focus(w,cx);
    }

    pub(super) fn select_link_chapter(&mut self,i:Option<usize>,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let (Some(s),f)=(&t.session,&mut t.inline) else {return;};
        f.path.clear();
        f.choices.clear();
        f.chapter=i;
        if let Some(i)=i && let Some(ch)=s.project().chapters.get(i) {
            fn walk(n:&Node,path:&mut Vec<usize>,choices:&mut Vec<(String,Vec<usize>)>) {
                if n.kind=="heading" {choices.push((n.flatten().chars().take(120).collect(),path.clone()));}
                for (j,child) in n.content.iter().enumerate() {
                    path.push(j);walk(child,path,choices);path.pop();
                }
            }
            walk(&ch.content,&mut vec![],&mut f.choices);
        }
        cx.notify();
    }

    pub(super) fn save_link(&mut self,remove:bool,w:&mut Window,cx:&mut Context<Self>) {
        let f=&self.studio().inline;
        let dest=if remove {None} else {f.chapter.map(|i|(i,f.path.clone()))};
        let href=if remove {String::new()} else {f.address.read(cx).content.trim().to_owned()};
        if !remove && dest.is_none() && href.is_empty() {self.message("주소 또는 책 안의 위치를 지정하세요.",cx);return;}
        let mut display=f.display.read(cx).content.to_string();
        if display.is_empty() && let Some(i)=f.chapter && let Some(s)=&self.studio().session {
            display=f.choices.iter().find(|(_,path)|path==&f.path).map_or_else(||s.project().chapters[i].name().to_owned(),|(name,_)|name.clone());
        }
        self.writer_edit(w,cx,|s,r|s.set_link(r,dest,href,display));
    }

    pub(super) fn follow_link(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio();
        let Some(s)=&t.session else {return;};
        let Some((m,_))=s.flow.marked(t.body.read(cx).range().start,"link") else {return;};
        let Some(key)=m.attrs["href"].as_str().and_then(|a|a.strip_prefix("epub:")) else {return;};
        let (chapter,anchor)=key.split_once('#').unwrap_or((key,""));
        let Some(i)=s.project().chapter(chapter) else {self.message("연결된 장을 찾을 수 없습니다.",cx);return;};
        let position=if anchor.is_empty() {0..0} else {
            let ch=&s.project().chapters[i];
            let content=Flow::new(&ch.content);
            let Some(row)=content.rows.iter().find(|r|(1..=r.path.len()).any(|d|
                ch.content.at(&r.path[..d]).is_some_and(|n|n.attr("id")==anchor))) else {
                self.message("연결된 위치를 찾을 수 없습니다.",cx);return;
            };
            row.start..row.end
        };
        self.writer_choose(i,w,cx);
        self.studio().body.update(cx,|m,cx|m.show(position,false,w,cx));
    }
}
