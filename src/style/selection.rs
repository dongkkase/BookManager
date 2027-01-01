//! Selectable read-only paragraphs. Use the actual shaped lines for hit testing
//! so wrapping, font scaling, and mixed scripts share the same byte offsets.
use crate::{Desk,Menu,input::SelectionDrag};
use gpui::*;
use std::{cell::{Cell,RefCell},ops::Range,rc::Rc};

mod paragraph;
pub(crate) use paragraph::Paragraph;

#[derive(Clone)]
enum Layout {
    Styled(TextLayout),
    Spaced(Rc<Paragraph>),
}

impl Layout {
    fn bounds(&self) -> Bounds<Pixels> {
        match self {
            Self::Styled(text) => text.bounds(),
            Self::Spaced(paragraph) => paragraph.bounds.get(),
        }
    }
}

#[derive(Clone,Copy,PartialEq,Eq)]
pub(crate) enum Passage {
    Help,
    CoverHelp,
    Contact,
    SearchResult(usize),
    SearchNotice,
    TextChange(usize),
    TextExcerpt,
    Annotation(usize),
    ResultLog(u64),
    TagPreview,
    TagResult,
    TagRecovery,
    TagIssue,
    ServiceLog,
    ReadiveInstructions,
    TransferPaths,
    TransferFiles,
    TransferDestinations,
    DataPath,
    Detail(crate::Entry),
    Notice(usize),
    Release(usize),
}

struct Line {
    id:usize,
    text:SharedString,
    layout:Layout,
}

type Offset=(usize,usize);

struct Span {
    area:Passage,
    menu:Menu,
    anchor:Offset,
    head:Offset,
    drag: Option<SelectionDrag<Offset>>,
    lines:Rc<RefCell<Vec<Line>>>,
}

fn selected(anchor:Offset,head:Offset,id:usize,text:&str)->Option<Range<usize>> {
    let ((first,start),(last,end))=(anchor.min(head),anchor.max(head));
    if !(first..=last).contains(&id) {return None;}
    let a=if id==first {start}else{0};
    let b=if id==last {end}else{text.len()};
    (a<b && text.is_char_boundary(a) && text.is_char_boundary(b)).then_some(a..b)
}

fn span_at(text:&str,offset:usize,clicks:usize)->Range<usize> {
    if clicks>=3 {return 0..text.len();}
    if clicks==2 {return crate::input::word_range(text, offset);}
    offset..offset
}

fn hit(text:&str,layout:&Layout,at:Point<Pixels>,glyph:bool)->usize {
    let mut index = match layout {
        Layout::Styled(layout) => layout.index_for_position(at).unwrap_or_else(|i| i),
        Layout::Spaced(paragraph) => paragraph.index(at, glyph),
    }.min(text.len());
    while !text.is_char_boundary(index) {index-=1;}
    index
}

impl Span {
    fn selected_text(&self)->String {
        let lines=self.lines.borrow();
        let mut parts=lines.iter().filter_map(|line|{
            let r=selected(self.anchor,self.head,line.id,&line.text)?;
            Some((line.id,&line.text[r]))
        }).collect::<Vec<_>>();
        parts.sort_unstable_by_key(|v|v.0);
        parts.into_iter().map(|v|v.1).collect::<Vec<_>>().join("\n\n")
    }

    fn extend(&mut self,at:Point<Pixels>)->bool {
        let lines=self.lines.borrow();
        let Some(line)=lines.iter().min_by_key(|p|{
            let b=p.layout.bounds();
            (b.top()-at.y).max(at.y-b.bottom()).max(px(0.))
        }) else{return false;};
        let Some(drag) = self.drag else { return false; };
        let at = hit(&line.text, &line.layout, at, drag.clicks >= 2);
        let range = span_at(&line.text, at, drag.clicks);
        let (anchor, head) = drag.extend((line.id, range.start)..(line.id, range.end));
        if (anchor, head) == (self.anchor, self.head) { return false; }
        self.anchor = anchor;
        self.head = head;
        true
    }
}

#[derive(Default)]
pub(crate) struct Passages {
    span:Option<Span>,
    mounted:Cell<bool>,
    #[cfg(feature = "visual-checks")]
    title: RefCell<Option<Rc<Paragraph>>>,
    #[cfg(feature = "visual-checks")]
    contact: RefCell<[Option<Rc<Paragraph>>; 2]>,
}

impl Passages {
    pub(crate) fn begin_frame(&mut self,menu:Menu) {
        self.mounted.set(false);
        #[cfg(feature = "visual-checks")]
        {
            self.title.take();
            self.contact.take();
        }
        if let Some(span)=&self.span {
            if span.menu!=menu || span.lines.borrow().is_empty() {self.span=None;}
            else {span.lines.borrow_mut().clear();}
        }
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn title_bounds(&self) -> Bounds<Pixels> {
        self.title.borrow().as_ref().expect("detail title").bounds.get()
    }

    pub(crate) fn clear(&mut self) { self.span = None; }

    pub(crate) fn mount_list(&self) { self.mounted.set(true); }

    pub(crate) fn has_text(&self)->bool {
        self.span.as_ref().is_some_and(|s|s.anchor!=s.head && !s.lines.borrow().is_empty())
    }

    #[cfg(feature="visual-checks")]
    pub(crate) fn matches_selection(&self, area: Passage, expected: &str) -> bool {
        self.span.as_ref().is_some_and(|span| span.area == area && span.selected_text() == expected)
    }

    #[cfg(feature="visual-checks")]
    pub(crate) fn count(&self)->usize {
        self.span.as_ref().map_or(0,|s|s.selected_text().chars().count())
    }
}

impl Desk {
    pub(crate) fn passage_key(&mut self,e:&KeyDownEvent,w:&Window,cx:&mut Context<Self>)->bool {
        let mods=e.keystroke.modifiers;
        if !(mods.platform || mods.control) || mods.alt || mods.shift {return false;}
        let Some(span)=&mut self.passages.span else{return false;};
        // The file label leaves focus on its checkbox after a drag.
        if !self.focus.is_focused(w) && !(span.area == Passage::TransferFiles && e.keystroke.key == "c") { return false; }
        if span.menu!=self.menu || span.lines.borrow().is_empty() {return false;}
        match e.keystroke.key.as_str() {
            "a" if matches!(span.area, Passage::ResultLog(_)) => return false,
            "a"=>{
                let lines=span.lines.borrow();
                let first=lines.iter().min_by_key(|v|v.id).unwrap();
                let last=lines.iter().max_by_key(|v|v.id).unwrap();
                span.anchor=(first.id,0);
                span.head=(last.id,last.text.len());
                span.drag = None;
                cx.notify();
            }
            "c" if span.anchor!=span.head=>{
                let text=span.selected_text();
                if !text.is_empty() && !self.automated {cx.write_to_clipboard(ClipboardItem::new_string(text));}
            }
            _=>return false,
        }
        cx.stop_propagation();
        true
    }

    pub(crate) fn selectable(&self,node:Div,area:Passage,id:usize,text:impl Into<SharedString>,cx:&Context<Self>)->Div {
        let (node,text)=self.selectable_rich(node,area,id,text.into(),Vec::new(),cx);
        node.child(text)
    }

    pub(crate) fn selectable_rich(&self,node:Div,area:Passage,id:usize,text:SharedString,
        marks:Vec<(Range<usize>,HighlightStyle)>,cx:&Context<Self>)->(Div,StyledText) {
        let range = self.passage_range(area, id, &text);
        let highlight = HighlightStyle {
            color: Some(rgb(self.c.button).into()), background_color: Some(rgb(self.c.accent).into()), ..Default::default()
        };
        let mut styled=StyledText::new(text.clone());
        if let Some(range)=range {styled=styled.with_highlights(combine_highlights(marks,[(range,highlight)]));}
        else if !marks.is_empty() {styled=styled.with_highlights(marks);}
        let layout = Layout::Styled(styled.layout().clone());
        (self.bind_passage(node, area, id, text, layout, cx), styled)
    }

    fn passage_range(&self, area: Passage, id: usize, text: &str) -> Option<Range<usize>> {
        self.passages.span.as_ref().filter(|s| s.area == area && s.menu == self.menu)
            .and_then(|s| selected(s.anchor, s.head, id, text))
    }

    fn bind_passage(&self, mut node: Div, area: Passage, id: usize, text: SharedString, layout: Layout, cx: &Context<Self>) -> Div {
        self.passages.mounted.set(true);
        if let Some(span) = self.passages.span.as_ref().filter(|s| s.area == area && s.menu == self.menu) {
            let lines=span.lines.clone();
            let text=text.clone();
            let layout=layout.clone();
            node=node.on_children_prepainted(move|_,_,_|{
                lines.borrow_mut().push(Line{id,text:text.clone(),layout:layout.clone()});
            });
        }
        node.cursor_text().on_mouse_down(MouseButton::Left,cx.listener(move|s,e:&MouseDownEvent,w,cx|{
            let clicks = if e.modifiers.shift { 1 } else { e.click_count };
            let offset = hit(&text, &layout, e.position, clicks >= 2);
            let range = span_at(&text, offset, clicks);
            let anchor=if e.modifiers.shift {
                s.passages.span.as_ref().filter(|p|p.area==area && p.menu==s.menu).map(|p|p.anchor)
            }else{None};
            let anchor = anchor.unwrap_or((id, range.start));
            let head = (id, range.end);
            s.passages.span = Some(Span {
                area, menu: s.menu, anchor, head, drag: Some(SelectionDrag::new(clicks, anchor, head)),
                lines: Rc::new(RefCell::new(vec![Line { id, text: text.clone(), layout: layout.clone() }])),
            });
            if matches!(area, Passage::ResultLog(_)) { s.select_result_text(w, cx); }
            else { s.focus.focus(w,cx); }
            cx.notify();
            // A path is also the label of its checkbox or folder button.
            if !matches!(area, Passage::TransferFiles | Passage::TransferDestinations) {
                cx.stop_propagation();
            }
        }))
    }

    pub(crate) fn passage_events(&self,root:Stateful<Div>,cx:&Context<Self>)->Stateful<Div> {
        if !self.passages.mounted.get() {return root;}
        let root=root.capture_any_mouse_down(cx.listener(|s,e:&MouseDownEvent,_,cx|{
            if !e.modifiers.shift && s.passages.span.take().is_some() {cx.notify();}
        }));
        // Modal panels may stop mouse events during bubbling. Track an active
        // drag in capture phase until the pointer is released anywhere.
        let listener=cx.listener(|s,e:&MouseMoveEvent,_,cx|{
            if let Some(span)=&mut s.passages.span && span.drag.is_some() {
                if e.pressed_button!=Some(MouseButton::Left) {span.drag = None;}
                else if span.extend(e.position) {cx.notify();}
            }
        });
        root.capture_any_mouse_up(cx.listener(|s,_,_,_|{
            if let Some(span)=&mut s.passages.span {span.drag = None;}
        })).child(canvas(|_,_,_|(),move|_,_,w,_|{
            w.on_mouse_event(move|e,phase,w,cx|if phase==DispatchPhase::Capture {listener(e,w,cx);});
        }).absolute().size_0())
    }
}

#[cfg(test)]
mod tests {
    use super::{selected,span_at};
    #[test]
    fn selection_respects_unicode_words_and_reverse_drags() {
        let words="서재 기능";
        assert_eq!(&words[span_at(words,1,2)],"서재");
        assert_eq!(&words[span_at(words,words.len(),2)],"기능");
        assert_eq!(span_at(words,0,3),0..words.len());
        assert_eq!(selected((3,3),(1,6),1,words),Some(6..13));
        assert_eq!(selected((3,3),(1,6),2,words),Some(0..13));
        assert_eq!(selected((3,3),(1,6),3,words),Some(0..3));
        assert_eq!(selected((1,2),(1,6),1,words),None);
        assert_eq!(selected((1,0),(1,0),1,words),None);
    }
}
