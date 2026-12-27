use super::*;
use super::super::format::Style;
use crate::{manuscript::Quick,writer::table::{self,Action as Cell}};

#[derive(Clone)]
pub(super) enum Edit {
    Text(Style),Preset(&'static str,&'static str),Insert,Change(Cell),History(bool),Tab(bool),Custom(usize),
}

impl Session {
    pub(super) fn apply_definition(&mut self,style:Format,r:Range<usize>)->Result<()> {
        let mut root=self.current().content.clone();
        style.apply(&self.flow,&mut root,r.clone())?;
        self.edited(root,r)
    }

    fn draft_command(&mut self,action:Edit,range:Range<usize>,formats:Option<&Library<Format>>)->Result<()> {
        self.select=range.clone();
        match action {
            Edit::Text(style)=>self.format(range,style),
            Edit::History(redo)=>self.history(redo,false).map(|_|()),
            Edit::Insert=>self.place(range.start,vec![table::create(3,3,true)?]),
            Edit::Change(edit)=>{
                let mut root=self.current().content.clone();
                let selection=self.flow.table(&root,&range)?;
                let p=selection.change(&mut root,&self.flow,edit)?;
                self.edited(root,p..p)
            }
            Edit::Preset(name,preset)=>self.mark_range(range,|marks|{
                let on=marks.iter().any(|m|m.kind==name && m.attrs["preset"]==preset);
                marks.retain(|m|m.kind!=name);
                if !on {marks.push(Mark::new(name,json!({"preset":preset})));}
            }),
            Edit::Tab(back)=>{
                let mut root=self.current().content.clone();
                if let Ok(selection)=self.flow.table(&root,&range) {
                    if let Some(p)=selection.tab(&mut root,&self.flow,back)? {
                        self.edited(root,p..p)?;
                        self.select=p..p;
                        self.reload=true;
                    }
                    Ok(())
                } else {self.format(range,Style::Paragraph(Block::Tab(back)))}
            }
            Edit::Custom(i)=>{
                let f=formats.and_then(|l|l.records.get(i)).context("문단 형식을 찾을 수 없습니다.")?;
                self.apply_definition(f.clone(),range)
            }
        }
    }
}

impl Desk {
    pub(super) fn draft_edit(&mut self,action:Edit,w:&mut Window,cx:&mut Context<Self>) {
        let m=&mut self.studio_mut().presets;
        if m.locked() || m.composing(cx) || m.confirm.is_some() {return;}
        if let Some(s)=&mut m.session {
            let range=m.body.read(cx).range();
            m.error=s.draft_command(action,range,m.formats.as_ref()).err().map(|e|e.to_string()).unwrap_or_default();
            m.sync(w,cx);
            m.body.focus_handle(cx).focus(w,cx);
        }
        cx.notify();
    }

    pub(super) fn draft_signal(&mut self,event:&Signal,cx:&mut Context<Self>) {
        if self.menu!=Menu::Writer || self.studio().dialog!=Dialog::Presets(Page::Templates) {return;}
        let m=&mut self.studio_mut().presets;
        if m.locked() {return;}
        let Some(s)=m.session.as_mut() else {return;};
        if m.confirm.is_some() {s.reload=true;return;}
        let result=match event {
            Signal::Quick(q)=>{
                let action=match q {
                    Quick::Video{..} | Quick::Footnote => return,
                    Quick::Mark(name)=>Edit::Text(Style::Mark(name)),
                    Quick::Clear=>Edit::Text(Style::Clean),
                    Quick::Paragraph=>Edit::Text(Style::Heading(0)),
                    Quick::Marker|Quick::Color(true)=>Edit::Preset("highlight","yellowMarker"),
                    Quick::Color(false)=>Edit::Preset("inlineStyle","emphasis"),
                };
                s.draft_command(action,m.body.read(cx).range(),m.formats.as_ref())
            }
            Signal::Paste(range,copy)=>s.paste(range.clone(),copy),
            Signal::Scale(at,value,limit)=>s.scale_picture(*at,*value,*limit),
            Signal::Resize(at,col,width)=>s.resize_column(*at,*col,*width),
            Signal::Element(at,op)=>{s.select=m.body.read(cx).range();s.move_element(*at,*op)}
            Signal::Revision(v)=>s.input(v),
            Signal::History(redo)=>s.history(*redo,false).map(|_|()),
            Signal::Limit=>Err(anyhow::anyhow!("편집 가능한 본문 크기를 넘습니다.")),
            Signal::Committed=>{s.composing=false;Ok(())}
            Signal::Scroll(_)|Signal::Edited(_)=>return,
        };
        match result {
            Ok(())=>m.error.clear(),
            Err(e)=>{s.reload=true;s.composing=false;m.error=e.to_string();}
        }
        cx.notify();
    }

    pub(in crate::work::tools::writer) fn preset_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let k=&event.keystroke;
        let cmd=k.modifiers.control || k.modifiers.platform;
        let key=k.key.as_str();
        let m=&self.studio().presets;
        if self.menu==Menu::None && self.studio().session.is_some() && cmd && k.modifiers.alt && k.modifiers.shift
            && matches!(key,"g"|"l") && !event.is_held {
            self.open_presets(if key=="g" {Page::Formats} else {Page::Templates},false,w,cx);
        } else if self.menu==Menu::Writer && matches!(self.studio().dialog,Dialog::Presets(_)) {
            if m.composing(cx) {return true;}
            match key {
                "escape"=>self.preset_request(Action::Close,w,cx),
                "enter" if m.confirm.is_some() && !event.is_held=>self.choose_preset(m.confirm.unwrap_or(Action::Close),w,cx),
                _ if m.confirm.is_some()=>{cx.stop_propagation();return true;}
                "s" if cmd && !event.is_held=>self.write_preset(false,w,cx),
                "enter" if cmd && !event.is_held=>self.apply_preset(w,cx),
                _ if !m.body_mode() || m.locked() || !m.body.focus_handle(cx).is_focused(w)=>return true,
                "tab" if !cmd=>self.draft_edit(Edit::Tab(k.modifiers.shift),w,cx),
                "b"|"i"|"u" if cmd=>self.draft_edit(Edit::Text(Style::Mark(match key {"b"=>"bold","i"=>"italic",_=>"underline"})),w,cx),
                "y"|"z" if cmd=>self.draft_edit(Edit::History(k.modifiers.shift || key=="y"),w,cx),
                _=>return true,
            }
        } else {return false;}
        cx.stop_propagation();
        true
    }
}
