use super::*;
use format::Style;
use crate::manuscript::Quick;
pub(super) mod color;
mod panel;

#[derive(Clone,Copy,PartialEq,Debug)]
pub(super) enum Page { Text, Background }

impl Page {
    pub(super) fn title(self) -> &'static str {
        match self { Self::Text => "글자색", Self::Background => "텍스트 배경색" }
    }

    fn property(self) -> &'static str {
        match self { Self::Text => "color", Self::Background => "backgroundColor" }
    }
}

pub(super) struct Form {
    pub field:Entity<TextInput>,
    palette:Option<color::Palette>,
    slot:Option<usize>,
    notice: Option<&'static str>,
    initial: String,
}

impl Form {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let field=cx.new(|cx|TextInput::new("기본값",cx));
        cx.observe(&field,|_,_,cx|cx.notify()).detach();
        Self { field, palette: None, slot: None, notice: None, initial: String::new() }
    }
}

pub(super) fn attr(marks:&[Mark],key:&str)->String {
    marks.iter().find(|m|m.kind=="textStyle").and_then(|m|m.attrs[key].as_str()).unwrap_or_default().to_owned()
}

pub(super) fn style_text(marks:&mut Vec<Mark>,values:&[(&str,&str)]) {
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
            Quick::Footnote => self.author_note(w, cx),
            Quick::Caption(at, pos) => {
                let t = self.studio();
                if !t.illustration.active() || t.body.read(cx).range().start != at { return; }
                let field = t.illustration.fields[0].clone();
                field.focus_handle(cx).focus(w, cx);
                let down = MouseDownEvent { position: pos, button: MouseButton::Left, click_count: 1, ..Default::default() };
                self.press_inline_input(field, down, w, cx);
            }
            Quick::Video{at,open}=>{
                let t=self.studio();
                let Some(s)=&t.session else {return;};
                let row=s.flow.row(at);
                if s.reload || s.composing || row.start!=at || row.node.kind!="media" {return;}
                if open {
                    if !self.automated && let Some(url)=crate::writer::video(row.node.attr("url")) {cx.open_url(&url);}
                } else if !t.body.update(cx, |body, cx| body.toggle_video(at, self.automated, w, cx)) {
                    self.video_unavailable(cx);
                }
            }
            Quick::Mark(name)=>self.writer_format(Style::Mark(name),w,cx),
            Quick::Clear=>self.writer_format(Style::Clean,w,cx),
            Quick::Paragraph=>self.author_command(shortcuts::Command::ParagraphFormat,w,cx),
            Quick::Marker=>self.author_command(shortcuts::Command::Highlight,w,cx),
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
                let mut style=None;
                match key {
                    "p"=>self.author_command(shortcuts::Command::ParagraphFormat, w, cx),
                    "t"=>self.author_command(shortcuts::Command::TextStyles, w, cx),
                    "f"=>self.author_command(shortcuts::Command::Highlight, w, cx),
                    "b"=>self.typeface(Page::Background, w, cx),
                    "c"=>self.typeface(Page::Text, w, cx),
                    "5"|"6"=>style=Some(Style::Mark(if key=="5" {"subscript"} else {"superscript"})),
                    "0"|"i"|"o"|"d"=>style=Some(Style::Paragraph(Block::First(match key {
                        "0"=>Some(0),"i"=>Some(1),"o"=>Some(-1),_=>None,
                    }))),
                    "7"|"8"=>self.show_symbols(key=="8",w,cx),
                    _=>return false,
                }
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
        if self.studio().typography.palette.is_none() {
            let import = self.lib.local && !self.automated;
            self.run_atomic("사용자 색상 불러오기", w, cx, move || color::Palette::load(import), move |s, p, w, cx| {
                s.studio_mut().typography.palette = Some(p);
                s.typeface(page, w, cx);
            });
            return;
        }
        let t=self.studio_mut();
        let Some(s)=t.session.as_ref() else {return;};
        let range=t.body.read(cx).range();
        let marks=s.marks(range.start);
        let form = &mut t.typography;
        form.slot = None;
        form.notice = None;
        let fallback = if page == Page::Text { s.project().style["color"].as_str().unwrap_or("#282923") } else { "#fff176" };
        form.initial = color::hex(&attr(&marks, page.property())).unwrap_or_else(|| fallback.to_owned());
        form.field.update(cx, |v, cx| v.set(&form.initial, w, cx));
        self.writer_prompt(Dialog::Typography(page), w, cx);
        self.studio().typography.field.focus_handle(cx).focus(w, cx);
    }

    pub(super) fn writer_preset(&mut self,kind:&'static str,preset:&'static str,w:&mut Window,cx:&mut Context<Self>) {
        self.writer_edit(w,cx,|s,r|s.mark_range(r,|marks|{
            marks.retain(|m|m.kind!=kind);
            if !preset.is_empty() {marks.push(Mark::new(kind,json!({"preset":preset})));}
        }));
    }

    pub(super) fn apply_typeface(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        let field = &self.studio().typography.field;
        let Some(value) = color::hex(&field.read(cx).content) else {
            field.focus_handle(cx).focus(w, cx);
            return;
        };
        self.set_text_color(page, &value, w, cx);
    }

    fn set_text_color(&mut self, page: Page, value: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.writer_edit(w, cx, |s, r| s.mark_range(r, |marks| style_text(marks, &[(page.property(), value)])));
    }
}
