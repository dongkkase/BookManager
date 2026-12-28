use super::*;
use crate::writer::css::{Code,Color,Problem};

pub(crate) struct CodeState(Document);

impl Document {
    pub(super) fn indent_code(&mut self, outdent: bool) -> Result<Option<Edit>, ()> {
        let selection = self.selection();
        let range = selection.range();
        let text = self.text();
        let first = text.byte_to_line(range.start);
        let mut last = text.byte_to_line(range.end);
        if last > first && range.end == text.line_to_byte(last) { last -= 1; }
        let start = text.line_to_byte(first);
        let end = text.line_to_byte(last + 1);
        let mut output = String::new();
        let mut anchor = selection.anchor;
        let mut head = selection.head;
        let mut changed = false;
        for row in first..=last {
            let offset = start + output.len();
            let line = text.line(row).to_string();
            let removed = if !outdent { 0 } else if line.starts_with('\t') { 1 }
                else { line.bytes().take(4).take_while(|&b| b == b' ').count() };
            let added = if outdent { "" } else { "    " };
            let map = |pos: usize| if pos < offset { pos } else { pos.max(offset + removed) - removed + added.len() };
            anchor = map(anchor);
            head = map(head);
            changed |= removed != 0 || !added.is_empty();
            output.push_str(added);
            output.push_str(&line[removed..]);
        }
        if !changed { return Ok(None); }
        let edit = self.replace(start..end, &output).ok_or(())?;
        self.select(anchor, head);
        Ok(Some(edit))
    }
}

impl Manuscript {
    pub(crate) fn switch_css(&mut self, source: &str, restore: Option<CodeState>, w: &mut Window, cx: &mut Context<Self>) -> CodeState {
        let previous = CodeState(std::mem::take(&mut self.doc));
        if let Some(CodeState(doc)) = restore.filter(|entry| entry.0.text() == source) {
            self.doc = doc;
            self.drag = None;
            self.column = None;
            self.layout = Rc::default();
            self.issues = Rc::default();
            self.parse_code();
            self.moved(false, w, cx);
            w.notify_text_input_changed(&self.focus);
        } else {
            self.load(Rope::from_str(source), 0..0, w, cx);
        }
        previous
    }

    pub fn markup(&mut self,source:Rope,code:Code,w:&mut Window,cx:&mut Context<Self>) {
        self.code=None;
        self.load(source,0..0,w,cx);
        self.code=Some(code);
        self.locked=true;
    }

    pub fn source_view(cx: &mut Context<Self>) -> Self {
        let mut editor = Self::new(Rope::new(), true, false, cx);
        editor.focus = cx.focus_handle().tab_stop(true);
        editor
    }

    pub fn stylesheet(cx:&mut Context<Self>)->Self {
        let mut editor = Self::new(Rope::new(), false, false, cx);
        editor.code = Some(Code::default());
        editor.doc.max_utf16 = Some(100_000);
        editor.focus = cx.focus_handle().tab_stop(true);
        editor
    }

    pub fn css_error(&self)->Option<Problem> {self.code.as_ref()?.error}

    pub(super) fn parse_code(&mut self) {
        if self.code.is_none() {return;}
        let text=self.text();
        let code=if text.len_utf16_cu()<=100000 {Code::inspect(&text.to_string())}
            else {Code{error:Some(Problem{resource:false,offset:0}),..Code::default()}};
        if let Some(problem)=code.error {
            let start=problem.offset;
            let end=self.doc.step(start,true,false);
            self.issues=Rc::new(std::iter::once(start..end).collect());
        }
        self.code=Some(code);
    }

    pub(super) fn code_runs(&self,span:Range<usize>,mut run:TextRun)->Vec<TextRun> {
        let Some(code)=&self.code else {return vec![run];};
        run.font.family=if cfg!(windows) {"Consolas"} else {"Menlo"}.into();
        if span.is_empty() {return vec![run];}
        let at=self.head();
        let pair=code.pairs.iter().find(|&&(a,b)|a==at || b==at)
            .or_else(||code.pairs.iter().find(|&&(a,b)|a+1==at || b+1==at));
        let start=code.styles.partition_point(|(r,_)|r.end<=span.start);
        let mut cursor=span.start;
        let mut runs=vec![];
        let mut add=|left:usize,right:usize,style:Option<Color>|{
            if right<=left {return;}
            let mut part=run.clone();
            part.len=right-left;
            if let Some(kind)=style {
                let c = crate::style::chrome();
                let (day, night) = match kind {
                    Color::Name => (0x067458, 0x94d5ae),
                    Color::Property => (0x1b5db8, 0xadc9ff),
                    Color::String | Color::Value => (0x985216, 0xf1ce91),
                    Color::Rule => (0x7942a5, 0xd4afff),
                    Color::Comment => {
                        part.font.style = gpui::FontStyle::Italic;
                        (c.muted, c.muted)
                    }
                    Color::Punctuation => (c.ink, c.ink),
                };
                part.color=rgb(if self.dark {night} else {day}).into();
            }
            if pair.is_some_and(|&(a,b)|(left..right).contains(&a) || (left..right).contains(&b)) {
                part.background_color=Some(rgb(if self.dark {0x254744} else {0xc7e3e1}).into());
            }
            runs.push(part);
        };
        for (r,color) in &code.styles[start..] {
            if r.start>=span.end {break;}
            add(cursor,r.start,None);
            add(cursor.max(r.start),r.end.min(span.end),Some(*color));
            cursor=r.end;
        }
        add(cursor,span.end,None);
        runs
    }
}
