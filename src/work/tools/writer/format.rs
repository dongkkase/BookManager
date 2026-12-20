use super::*;

#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) enum Style {
    Mark(&'static str),
    Heading(u8),
    Align(&'static str),
    Paragraph(Block),
    Clean,
}

pub(super) const TOOLS:&[(Style,&str)]=&[
    (Style::Heading(0),"본문"),(Style::Heading(1),"H1"),(Style::Heading(2),"H2"),(Style::Heading(3),"H3"),
    (Style::Mark("bold"),"굵게"),(Style::Mark("italic"),"기울임"),(Style::Mark("underline"),"밑줄"),
    (Style::Mark("strike"),"취소선"),(Style::Mark("code"),"코드"),
    (Style::Align("left"),"왼쪽"),(Style::Align("center"),"가운데"),(Style::Align("right"),"오른쪽"),
    (Style::Align("justify"),"양쪽"),
    (Style::Paragraph(Block::List(false)),"• 목록"),(Style::Paragraph(Block::List(true)),"1. 목록"),
    (Style::Paragraph(Block::Quote),"인용"),(Style::Paragraph(Block::Code),"코드 블록"),
    (Style::Clean,"서식 지우기"),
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
            Style::Paragraph(action)=>match action {
                Block::List(_)|Block::Quote=>{
                    let path=&self.flow.row(at).path;
                    let kind=match action {Block::List(true)=>"orderedList",Block::List(false)=>"bulletList",_=>"blockquote"};
                    (1..path.len()).any(|i|self.current().content.at(&path[..i]).is_some_and(|v|v.kind==kind))
                }
                Block::Code=>n.kind=="codeBlock",
                Block::First(amount)=>n.attrs["firstLineIndent"].as_i64()==amount.map(i64::from),
                Block::Style(style)=>n.attr("blockStyle")==style,
                _=>false,
            },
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
        if root==self.current().content {return Ok(());}
        self.replace_body(root,self.select.clone(),range,false)?;
        self.reload=true;
        self.styles=None;
        self.last_type=None;
        Ok(())
    }

    fn blocks(&mut self,mut r:Range<usize>,action:Block)->Result<()> {
        let mut root=self.current().content.clone();
        self.flow.block(&mut root,&mut r,action)?;
        self.edited(root,r)
    }

    pub(super) fn format(&mut self,range:Range<usize>,style:Style)->Result<()> {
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
            Style::Clean=>{
                let mut root=self.current().content.clone();
                let keep=|marks:&mut Vec<Mark>|marks.retain(|m|matches!(m.kind.as_str(),"tts"|"audioRange"|"link"));
                let mut after=range.clone();
                self.flow.block(&mut root,&mut after,Block::Clear)?;
                if !range.is_empty() {self.flow.change_marks(&mut root,range.clone(),keep)?;}
                self.edited(root,after)?;
                if range.is_empty() {self.mark_range(range,keep)?;}
                Ok(())
            }
            Style::Align(v)=>self.blocks(range,Block::Align(v)),
            Style::Heading(level)=>self.blocks(range,Block::Heading(level)),
            Style::Paragraph(block)=>self.blocks(range,block),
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
