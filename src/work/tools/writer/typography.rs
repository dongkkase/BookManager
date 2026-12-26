use super::*;
use format::Style;
use crate::manuscript::Quick;
pub(super) mod color;
mod panel;

#[derive(Clone,Copy,PartialEq,Debug)]
pub(super) enum Page {Paragraph,Font,Text,Background,Style,Marker}
const TABS:[(Page,&str);6]=[(Page::Paragraph,"문단 형식"),(Page::Font,"글꼴·크기"),
    (Page::Style,"스타일"),(Page::Text,"글자색"),(Page::Background,"배경색"),(Page::Marker,"하이라이트")];

pub(super) struct Form {
    pub field:Entity<TextInput>,
    palette:Option<color::Palette>,
    slot:Option<usize>,
    family:String,
    mixed:bool,
}

impl Form {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let field=cx.new(|cx|TextInput::new("기본값",cx));
        cx.observe(&field,|_,_,cx|cx.notify()).detach();
        Self{field,palette:None,slot:None,family:String::new(),mixed:false}
    }
}

fn attr(marks:&[Mark],key:&str)->String {
    marks.iter().find(|m|m.kind=="textStyle").and_then(|m|m.attrs[key].as_str()).unwrap_or_default().to_owned()
}

fn style_text(marks:&mut Vec<Mark>,values:&[(&str,&str)]) {
    let mut map=marks.iter().find(|m|m.kind=="textStyle").and_then(|m|m.attrs.as_object()).cloned().unwrap_or_default();
    for &(key,value) in values {
        if value.is_empty() {map.remove(key);}
        else {map.insert(key.to_owned(),json!(value));}
    }
    marks.retain(|m|m.kind!="textStyle");
    if map.values().any(|v|!v.is_null()) {marks.push(Mark::new("textStyle",map.into()));}
}

impl Desk {
    pub(super) fn quick_format(&mut self,cmd:Quick,w:&mut Window,cx:&mut Context<Self>) {
        match cmd {
            Quick::Video{at,open}=>{
                let t=self.studio();
                let Some(s)=&t.session else {return;};
                let row=s.flow.row(at);
                if s.reload || s.composing || row.start!=at || row.node.kind!="media" {return;}
                if open {
                    if !self.automated && let Some(url)=crate::writer::video(row.node.attr("url")) {cx.open_url(&url);}
                } else {
                    t.body.update(cx,|body,cx|body.show(at..at,false,w,cx));
                    self.author_media(true,false,w,cx);
                }
            }
            Quick::Mark(name)=>self.writer_format(Style::Mark(name),w,cx),
            Quick::Clear=>self.writer_format(Style::Clean,w,cx),
            Quick::Paragraph=>self.typeface(Page::Paragraph,w,cx),
            Quick::Marker=>self.typeface(Page::Marker,w,cx),
            Quick::Color(bg)=>self.typeface(if bg {Page::Background} else {Page::Text},w,cx),
        }
    }

    pub(super) fn typeface_key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let k=&e.keystroke;
        let key=k.key.as_str();
        let m=k.modifiers;
        let cmd=m.platform || m.control;
        let t=self.studio();
        if !t.body.focus_handle(cx).is_focused(w) || t.body.read(cx).composing() {return false;}
        if key=="tab" && !cmd && !m.alt && self.cell_tab(m.shift,w,cx) {return true;}
        let block=match key {
            "tab" if !cmd && !m.alt=>Block::Tab(m.shift),
            "["|"]" if cmd && !m.alt=>Block::Indent(if key=="]" {1} else {-1}),
            _ if cmd && m.alt && m.shift=>{
                let mut mode=None;
                let mut style=None;
                match key {
                    "p"=>mode=Some(Page::Paragraph),
                    "t"=>mode=Some(Page::Style),
                    "f"=>mode=Some(Page::Marker),
                    "b"=>mode=Some(Page::Background),
                    "c"=>mode=Some(Page::Text),
                    "5"|"6"=>style=Some(Style::Mark(if key=="5" {"subscript"} else {"superscript"})),
                    "0"|"i"|"o"|"d"=>style=Some(Style::Paragraph(Block::First(match key {
                        "0"=>Some(0),"i"=>Some(1),"o"=>Some(-1),_=>None,
                    }))),
                    "7"|"8"=>self.show_symbols(key=="8",w,cx),
                    _=>return false,
                }
                if let Some(tab)=mode {self.typeface(tab,w,cx);}
                if let Some(action)=style {self.writer_format(action,w,cx);}
                return true;
            }
            _ if cmd && m.alt && key.len()==1 && ("0"..="6").contains(&key)=>{
                self.writer_format(Style::Heading(key.as_bytes()[0]-b'0'),w,cx);
                return true;
            }
            _=>return false,
        };
        self.writer_format(Style::Paragraph(block),w,cx);
        true
    }

    pub(super) fn typeface(&mut self,page:Page,w:&mut Window,cx:&mut Context<Self>) {
        if page==Page::Paragraph && self.studio().presets.formats.is_none() {
            let store=self.writer_store();
            self.run_atomic("문단 형식 불러오기",w,cx,move||crate::writer::presets::Library::load(&store),move|s,lib,w,cx|{
                s.studio_mut().presets.formats=Some(lib);
                s.typeface(page,w,cx);
            });
            return;
        }
        if matches!(page,Page::Text|Page::Background) && self.studio().typography.palette.is_none() {
            let import=self.lib.local && !self.automated;
            self.run_atomic("사용자 색상 불러오기",w,cx,move||color::Palette::load(import),move|s,p,w,cx|{
                s.studio_mut().typography.palette=Some(p);
                s.typeface(page,w,cx);
            });
            return;
        }
        let t=self.studio_mut();
        let Some(s)=t.session.as_ref() else {return;};
        let range=t.body.read(cx).range();
        let marks=s.marks(range.start);
        let mut data=String::new();
        let form=&mut t.typography;
        form.slot=None;
        match page {
            Page::Font=>{
                form.family=attr(&marks,"fontFamily");
                data=attr(&marks,"fontSize").trim_end_matches("px").to_owned();
            }
            Page::Text|Page::Background=>{
                data=attr(&marks,if page==Page::Text {"color"} else {"backgroundColor"});
                if data.is_empty() {
                    data=if page==Page::Text {s.project().style["color"].as_str().unwrap_or("#282923")} else {"#ffffff"}.to_owned();
                }
                if let Some(p)=&form.palette {form.slot=p.values.iter().position(|v|v.as_ref()==Some(&data));}
            }
            Page::Paragraph=>{
                let mut attrs=s.flow.rows[s.flow.selected_rows(&range)].iter().map(|r|&r.node.attrs["firstLineIndent"]);
                form.mixed=attrs.next().is_some_and(|first|attrs.any(|n|n!=first));
            }
            _=>{}
        }
        form.field.update(cx,|v,cx|v.set(&data,w,cx));
        self.writer_prompt(Dialog::Typography(page),w,cx);
        if matches!(page,Page::Text|Page::Background|Page::Font) {
            self.studio().typography.field.focus_handle(cx).focus(w,cx);
        }
    }

    fn writer_preset(&mut self,kind:&'static str,preset:&'static str,w:&mut Window,cx:&mut Context<Self>) {
        self.writer_edit(w,cx,|s,r|s.mark_range(r,|marks|{
            marks.retain(|m|m.kind!=kind);
            if !preset.is_empty() {marks.push(Mark::new(kind,json!({"preset":preset})));}
        }));
    }

    pub(super) fn apply_typeface(&mut self,page:Page,w:&mut Window,cx:&mut Context<Self>) {
        let t=&self.studio().typography;
        let field=t.field.read(cx).content.trim();
        match page {
            Page::Font=>{
                let value=if field.is_empty() {String::new()} else if let Ok(size @ 10..=72)=field.parse::<u8>() {
                    format!("{size}px")
                } else {self.message("글자 크기를 10~72 사이로 입력하세요.",cx);return;};
                let family=t.family.clone();
                self.writer_edit(w,cx,|s,r|s.mark_range(r,|marks|
                    style_text(marks,&[("fontFamily",&family),("fontSize",&value)])));
            }
            Page::Text|Page::Background=>{
                let key=if page==Page::Text {"color"} else {"backgroundColor"};
                let value=if field.is_empty() {String::new()} else if let Some(value)=color::hex(field) {value}
                    else {self.message("3자리 또는 6자리 HEX 값을 입력하세요.",cx);return;};
                self.writer_edit(w,cx,|s,r|s.mark_range(r,|marks|style_text(marks,&[(key,&value)])));
            }
            _=>self.close_writer_prompt(w,cx),
        }
    }
}
