use super::*;

#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) enum Style {
    Mark(&'static str),
    Heading(u8),
    Align(&'static str),
    Clean,
}

pub(super) const TOOLS:&[(Style,&str)]=&[
    (Style::Heading(0),"본문"),(Style::Heading(1),"H1"),(Style::Heading(2),"H2"),(Style::Heading(3),"H3"),
    (Style::Mark("bold"),"굵게"),(Style::Mark("italic"),"기울임"),(Style::Mark("underline"),"밑줄"),
    (Style::Mark("strike"),"취소선"),(Style::Mark("code"),"코드"),
    (Style::Align("left"),"왼쪽"),(Style::Align("center"),"가운데"),(Style::Align("right"),"오른쪽"),
    (Style::Align("justify"),"양쪽"),(Style::Clean,"서식 지우기"),
];

impl Session {
    pub(super) fn marks(&self,at:usize)->Vec<Mark> {
        if self.select==(at..at) && let Some(m)=&self.styles {return m.clone();}
        self.flow.row(at).marks(at)
    }

    pub(super) fn on(&self,style:Style,at:usize)->bool {
        let n=&self.flow.row(at).node;
        match style {
            Style::Mark(kind)=>self.marks(at).iter().any(|m|m.kind==kind),
            Style::Heading(0)=>n.kind=="paragraph",
            Style::Heading(v)=>n.kind=="heading" && n.attrs["level"]==v,
            Style::Align(v)=>n.attr("textAlign")==v || (n.attr("textAlign").is_empty() && v=="left"),
            Style::Clean=>false,
        }
    }

    pub(super) fn mark_range(&mut self,range:Range<usize>,change:impl Fn(&mut Vec<Mark>))->Result<()> {
        if range.is_empty() {
            let mut marks=self.marks(range.start);
            change(&mut marks);
            self.styles=Some(marks);
            self.select=range;
        } else {
            let mut root=self.current().content.clone();
            self.flow.change_marks(&mut root,range.clone(),change)?;
            self.edited(root,range)?;
        }
        self.last_type=None;
        Ok(())
    }

    pub(super) fn edited(&mut self,root:Arc<Node>,range:Range<usize>)->Result<()> {
        self.replace_body(root,self.select.clone(),range,false)?;
        self.reload=true;
        self.styles=None;
        self.last_type=None;
        Ok(())
    }

    pub(super) fn block_range(&mut self,range:Range<usize>,edit:impl Fn(&mut Node))->Result<()> {
        let mut root=self.current().content.clone();
        let start=self.flow.index(range.start);
        let end=self.flow.index(range.end);
        for row in &self.flow.rows[start..=end] {
            if matches!(row.node.kind.as_str(),"paragraph"|"heading") {
                edit(Node::edit(&mut root,&row.path)?);
            }
        }
        self.edited(root,range)
    }

    fn format(&mut self,range:Range<usize>,style:Style)->Result<()> {
        match style {
            Style::Mark(kind)=>{
                let on=self.on(style,range.start);
                self.mark_range(range,|marks|{
                    marks.retain(|m|m.kind!=kind);
                    if !on {
                        if kind=="superscript" {marks.retain(|m|m.kind!="subscript");}
                        if kind=="subscript" {marks.retain(|m|m.kind!="superscript");}
                        marks.push(Mark::new(kind,json!(null)));
                    }
                })
            }
            Style::Clean=>self.mark_range(range,|m|m.retain(|item|matches!(item.kind.as_str(),"tts"|"audioRange"|"link"))),
            Style::Align(v)=>self.block_range(range,|n|n.attrs["textAlign"]=json!(v)),
            Style::Heading(level)=>self.block_range(range,|n|{
                if level==0 {
                    n.kind="paragraph".into();
                    if let Some(a)=n.attrs.as_object_mut() {a.remove("level");}
                } else {n.kind="heading".into();n.attrs["level"]=json!(level);}
            }),
        }
    }
}

impl Desk {
    pub(super) fn writer_edit(&mut self,w:&mut Window,cx:&mut Context<Self>,
        command:impl FnOnce(&mut Session,Range<usize>)->Result<()>) {
        let t=self.studio_mut();
        let Some(s)=&mut t.session else {return;};
        let range=t.body.read(cx).range();
        if s.composing {self.message("글자 입력을 마친 뒤 적용하세요.",cx);return;}
        let version=s.project().revision;
        s.select=range.clone();
        if let Err(e)=command(s,range) {self.message(e.to_string(),cx);return;}
        if s.project().revision!=version {t.changed();}
        if self.menu==Menu::Writer {self.dismiss_tool_menu(w,cx);}
        self.writer_sync(w,cx);
        self.studio().body.focus_handle(cx).focus(w,cx);
        cx.notify();
    }

    pub(super) fn writer_format(&mut self,style:Style,w:&mut Window,cx:&mut Context<Self>) {
        self.writer_edit(w,cx,|s,range|s.format(range,style));
    }
}
