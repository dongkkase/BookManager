//! Context actions follow the current chapter selection without taking space
//! from the page. Only registered, enabled controls participate in navigation.
use super::*;
use shortcuts::Command;
use std::cell::Cell;
use actions::{Action, Item};

mod actions;
mod panel;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind { Block, Text, Link, Note, Image, Divider, Media, Audio, Range, Table }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Panel { Block, Rows, Cols }

pub(in crate::work::tools::writer) struct Tools {
    kind: Option<Kind>,
    selection: Range<usize>,
    panel: Option<Panel>,
    dismissed: bool,
    visible: bool,
    preview: String,
    width: f32,
    controls: [FocusHandle; 28],
    count: Cell<usize>,
    submenu: Cell<usize>,
    #[cfg(feature = "visual-checks")]
    focus: Option<usize>,
}

impl Tools {
    pub(super) fn new(cx: &Context<Desk>) -> Self {
        Self {
            kind: None, selection: 0..0, panel: None, dismissed: false, visible: false, preview: String::new(), width: 0.,
            controls: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            count: Cell::new(0), submenu: Cell::new(0),
            #[cfg(feature = "visual-checks")]
            focus: None,
        }
    }

    fn add(&self) -> &FocusHandle {
        let i = self.count.get();
        self.count.set(i + 1);
        &self.controls[i]
    }

    pub(in crate::work::tools::writer) fn active(&self, w: &Window) -> Option<usize> {
        self.controls[..self.count.get()].iter().position(|v| v.is_focused(w))
    }

    pub(in crate::work::tools::writer) fn focus_first(&self, w: &mut Window, cx: &mut Context<Desk>) -> bool {
        if !self.visible || self.count.get() == 0 { return false; }
        let i = if self.panel == Some(Panel::Block) { 1 } else { 0 };
        self.controls[i.min(self.count.get() - 1)].focus(w, cx);
        cx.notify();
        true
    }

    fn classification(s: &Session, range: &Range<usize>) -> Option<Kind> {
        let at = range.start;
        let row = s.flow.row(at);
        match row.node.kind.as_str() {
            "image" => return Some(Kind::Image),
            "horizontalRule" => return Some(Kind::Divider),
            "media" => return Some(Kind::Media),
            "audio" => return Some(Kind::Audio),
            _ => {}
        }
        if let Some((_, note)) = s.flow.note(at) && (range.is_empty() || *range == note) {
            return Some(Kind::Note);
        }
        let root = &s.current().content;
        let cell = crate::writer::table::parent(root, &row.path);
        let across_cells = s.flow.crosses_cells(root, range);
        if !range.is_empty() && !across_cells && s.flow.text.get_byte_slice(range.clone())
            .is_some_and(|text| text.chars().any(|ch| !ch.is_whitespace())) {
            return Some(Kind::Text);
        }
        if range.is_empty() {
            if s.flow.marked(at, "audioRange").is_some() { return Some(Kind::Range); }
            if s.flow.marked(at, "link").is_some() { return Some(Kind::Link); }
        }
        if cell.is_some() { return Some(Kind::Table); }
        (range.is_empty() && row.node.textblock()).then_some(Kind::Block)
    }

    #[cfg(feature = "visual-checks")]
    pub(in crate::work::tools::writer) fn report(&self) -> serde_json::Value {
        json!([self.kind.map(|k| format!("{k:?}")), self.visible, self.count.get(), self.focus,
            self.panel.map(|p| format!("{p:?}"))])
    }
}

impl Desk {
    pub(in crate::work::tools::writer) fn sync_chapter_tools(&mut self, w: &mut Window, cx: &App) {
        let indent = self.menu.writer_select() && self.keys.chapter_indent_open();
        let ready = self.menu == Menu::None || indent;
        let t = self.studio_mut();
        let enabled = ready && t.mode() == header::View::Edit;
        let tools = &mut t.inline.tools;
        let editor = t.body.read(cx);
        let active = tools.active(w);
        #[cfg(feature = "visual-checks")]
        { tools.focus = active; }
        let show = enabled && (indent || active.is_some() || t.body.focus_handle(cx).is_focused(w) || editor.focused_video(w).is_some())
            && editor.tools_available();
        let selection = editor.range();
        let kind = t.session.as_ref().filter(|_| show).and_then(|s| Tools::classification(s, &selection));
        if matches!(kind, Some(Kind::Note | Kind::Link)) && let Some(s) = &t.session {
            let text = if kind == Some(Kind::Note) {
                s.flow.note(selection.start).map(|(note, _)| note.attr("text").to_owned())
            } else {
                s.flow.marked(selection.start, "link").and_then(|(m, _)| m.attrs["href"].as_str().map(|address|
                    if address.starts_with("epub:") { interface::tr("책 안의 장").to_owned() } else { address.to_owned() }))
            }.unwrap_or_default();
            if tools.preview != text {
                tools.width = plain_width(w, &text, 11., 450.).min(200.).ceil();
                tools.preview = text;
            }
        }
        if tools.kind != kind || tools.selection != selection {
            tools.kind = kind;
            tools.selection = selection;
            tools.panel = None;
            tools.dismissed = false;
        }
        tools.visible = kind.is_some() && !tools.dismissed;
        if !tools.visible { tools.count.set(0); }
    }

    pub(in crate::work::tools::writer) fn chapter_tools_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if e.keystroke.modifiers.modified() { return false; }
        let tools = &self.studio().inline.tools;
        if !tools.visible { return false; }
        let key = e.keystroke.key.as_str();
        if key == "escape" {
            if matches!(tools.panel, Some(Panel::Rows | Panel::Cols)) && tools.active(w).is_some() {
                tools.controls[0].focus(w, cx);
                self.studio_mut().inline.tools.panel = None;
            } else {
                let in_body = self.studio().body.focus_handle(cx).is_focused(w);
                if !in_body && self.studio().body.read(cx).focused_video(w).is_none() {
                    self.restore_writer_focus(w, cx);
                }
                let tools = &mut self.studio_mut().inline.tools;
                tools.panel = None;
                tools.dismissed = true;
                // The manuscript also uses Escape to let the next Tab leave the text.
                if in_body {
                    cx.notify();
                    return false;
                }
            }
        } else if let Some(i) = tools.active(w) {
            if self.keys.chapter_indent_focused(w) || tools.kind == Some(Kind::Block) && i == 0 {
                return false;
            }
            let start = tools.submenu.get();
            let (first, end) = if tools.panel == Some(Panel::Block) && i > 0 { (1, tools.count.get()) }
                else if start > 0 && i >= start { (start, tools.count.get()) }
                else if start > 0 { (0, start) } else { (0, tools.count.get()) };
            let next = match key {
                "home" => first,
                "end" => end - 1,
                "right" => if i + 1 == end { first } else { i + 1 },
                "left" => if i == first { end - 1 } else { i - 1 },
                _ => return false,
            };
            tools.controls[next].focus(w, cx);
        } else { return false; }
        cx.stop_propagation();
        cx.notify();
        true
    }

    fn open_chapter_panel(&mut self, panel: Panel, w: &mut Window, cx: &mut Context<Self>) {
        let tools = &mut self.studio_mut().inline.tools;
        let opening = tools.panel != Some(panel);
        tools.panel = opening.then_some(panel);
        tools.controls[0].focus(w, cx);
        cx.notify();
        if panel == Panel::Block { return; }
        cx.on_next_frame(w, move |s, w, cx| {
            if s.menu != Menu::None { return; }
            let tools = &s.studio().inline.tools;
            let i = if opening { tools.submenu.get() } else { usize::from(panel == Panel::Cols) };
            if tools.visible && i < tools.count.get() { tools.controls[i].focus(w, cx); cx.notify(); }
        });
    }

    fn context_action(&mut self, kind: Kind, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        use crate::writer::illustration::Change as Image;
        if let Action::Expand(panel) = action { self.open_chapter_panel(panel, w, cx); return; }
        if action != Action::Indent {
            self.restore_writer_focus(w, cx);
            self.studio_mut().inline.tools.panel = None;
        }
        match action {
            Action::Run(cmd) => {
                if let Some(pick) = cmd.dropdown() { self.pop(Menu::ToolChoice(ToolChoice::Writer(pick)), w, cx); }
                else { self.author_command(cmd, w, cx); }
            }
            Action::Place(i) => {
                let side = ["left", "center", "right", "left", "right"][i];
                self.image_setting(if i < 3 { Image::Align(side) } else { Image::Wrap(side) }, w, cx);
            }
            Action::Unlink => self.save_link(true, w, cx),
            Action::Remove if kind == Kind::Note => self.save_note(true, w, cx),
            Action::Unwrap => self.element_action(Change::Expand, w, cx),
            Action::Remove => self.element_action(Change::Remove, w, cx),
            Action::Adjacent(after) => self.element_action(Change::AddLine(after), w, cx),
            Action::Indent => self.pop(Menu::ToolChoice(ToolChoice::Writer(Choice::First)), w, cx),
            Action::Expand(_) | Action::Rule => {}
        }
    }
}
