use super::*;
use crate::writer::elements::{self,Change};
mod context;
mod dialog;
mod link;
mod surface;

pub(super) struct Inlines {
    pub note:Entity<TextInput>,
    note_height: f32,
    pub divider: usize,
    pub divider_focus: [FocusHandle; 12],
    pub redesign: bool,
    pub address: Entity<TextInput>,
    links: link::Options,
    pub(super) tools: context::Tools,
}

impl Inlines {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let mut field=|hint:&str|{
            let v=cx.new(|cx|TextInput::new(hint,cx));
            cx.observe(&v,|_,_,cx|cx.notify()).detach();
            v
        };
        let note=field("");
        let address=field("외부 주소");
        note.update(cx, |v, _| v.max_length = Some(20_000));
        Self{note,note_height:0.,divider:0,divider_focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),redesign:false,address,links:link::Options::new(cx),tools:context::Tools::new(cx)}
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

    pub(crate) fn resize_writer_note(&mut self, height: f32, cx: &mut Context<Self>) {
        if self.menu == Menu::Writer && self.studio().dialog == Dialog::ImageAlt {
            let height = height.clamp(self.writer_insets().2, self.height);
            self.studio_mut().illustration.attributes.resize(height, cx);
            return;
        }
        if self.menu != Menu::Writer || self.studio().dialog != Dialog::Footnote { return; }
        let height = height.clamp(self.writer_insets().2, self.height);
        let inline = &mut self.studio_mut().inline;
        inline.note_height = height;
        inline.note.update(cx, |v, cx| v.textarea(height - 2., interface::size(13.) * 1.55, cx));
    }

    pub(super) fn author_note(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio();
        let Some(s)=&t.session else {return;};
        let at=t.body.read(cx).range().start;
        let text=s.flow.note(at).map_or("",|(n,_)|n.attr("text"));
        t.inline.note.update(cx,|v,cx|v.set(text,w,cx));
        self.writer_prompt(Dialog::Footnote,w,cx);
        self.resize_writer_note(interface::size(13.) * 1.55 * 6. + 2., cx);
        self.studio().inline.note.focus_handle(cx).focus(w,cx);
    }

    pub(super) fn save_note(&mut self,remove:bool,w:&mut Window,cx:&mut Context<Self>) {
        let value=self.studio().inline.note.read(cx).content.to_string();
        self.writer_edit(w,cx,move|s,r|{
            let mut root=s.current().content.clone();
            let inserting = !remove && s.flow.note(r.start).is_none();
            let after=s.flow.footnote(&mut root,r,(!remove).then_some(value.as_str()))?;
            s.edited(root, if inserting { after.end..after.end } else { after })
        });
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
