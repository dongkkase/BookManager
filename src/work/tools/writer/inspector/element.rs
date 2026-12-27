use super::*;
use std::sync::Weak;

mod panel;

const AUDIO: usize = 0;
const COLOR: usize = 1;
const ALIGNMENT: [&str; 3] = ["top", "middle", "bottom"];
const KINDS: [&str; 2] = ["effect", "background"];

enum Element {
    Audio,
    Image,
    Video,
    Footnote(String),
    Range(String),
}

#[derive(Default)]
pub(super) struct Selection {
    root: Weak<Node>,
    chapter: String,
    range: Range<usize>,
    cell: Option<Vec<usize>>,
    item: Option<Element>,
}

impl Selection {
    fn matches(&self, s: &Session, range: &Range<usize>) -> bool {
        self.range == *range && self.chapter == s.current().id && self.root.ptr_eq(&Arc::downgrade(&s.current().content))
    }

    fn read(s: &Session, range: Range<usize>) -> Self {
        let row = s.flow.row(range.start);
        let root = &s.current().content;
        let cell = (1..row.path.len()).rev().find(|&depth| {
            root.at(&row.path[..depth]).is_some_and(|n| matches!(n.kind.as_str(), "tableHeader" | "tableCell"))
        }).map(|depth| row.path[..depth].to_vec());
        let item = match row.node.kind.as_str() {
            "audio" => Some(Element::Audio),
            "image" => Some(Element::Image),
            "media" => Some(Element::Video),
            _ => {
                if let Some((mark, _)) = s.flow.marked(range.start, "audioRange")
                    && (range.is_empty() || s.flow.audio_attachment(root, range.clone()).is_ok()) {
                    Some(Element::Range(mark.attrs["title"].as_str().unwrap_or_default().to_owned()))
                } else {
                    s.flow.note(range.start).filter(|(_, note)| range == *note || (range.is_empty() && range.start == note.start))
                        .map(|(n, _)| Element::Footnote(n.attr("text").to_owned()))
                }
            }
        };
        Self { root: Arc::downgrade(root), chapter: s.current().id.clone(), range, cell, item }
    }

    fn cell<'a>(&self, s: &'a Session) -> Option<&'a Node> {
        s.current().content.at(self.cell.as_ref()?).map(AsRef::as_ref)
    }
}

pub(in crate::work::tools::writer) struct Details {
    pub(in crate::work::tools::writer) fields: [Entity<TextInput>; 2],
    selected: Selection,
    join: Option<(&'static str, Instant)>,
    stamp: usize,
    invalid: bool,
    editing: bool,
    error: String,
}

impl Details {
    pub(super) fn new(cx: &mut Context<Desk>) -> Self {
        let fields = ["", "#ffffff"].map(|hint| cx.new(|cx| TextInput::new(hint, cx)));
        for (i, field) in fields.iter().enumerate() {
            cx.observe(field, move |d, f, cx| {
                if !d.in_studio() || d.studio().right != Some(Panel::Properties) || f.read(cx).marked_range.is_some() { return; }
                let value = f.read(cx).content.clone();
                let details = &mut d.studio_mut().inspector.details;
                if i == AUDIO && matches!(details.selected.item, Some(Element::Audio)) {
                    d.patch_detail("title", json!(value.as_ref()), cx);
                } else if i == COLOR && details.selected.cell.is_some() {
                    let color = inspector_hex(&value);
                    details.invalid = color.is_none();
                    if let Some(color) = color {
                        let Some(s) = &d.studio().session else { return; };
                        let old = d.studio().inspector.details.selected.cell(s).map_or("", |n| n.attr("backgroundColor"));
                        if !color.eq_ignore_ascii_case(if old.is_empty() { "#ffffff" } else { old }) {
                            d.patch_detail("backgroundColor", json!(color), cx);
                        }
                    }
                    cx.notify();
                }
            }).detach();
        }
        Self { fields, selected: Selection::default(), join: None, stamp: 0, invalid: false, editing: false, error: String::new() }
    }

    fn sync_color(&mut self, s: &Session, w: &mut Window, cx: &mut Context<Desk>) {
        self.invalid = false;
        if let Some(cell) = self.selected.cell(s) {
            let text = cell.attrs["backgroundColor"].as_str().unwrap_or("#ffffff");
            if self.fields[COLOR].read(cx).content.as_ref() != text {
                self.fields[COLOR].update(cx, |f, cx| f.set(text, w, cx));
            }
        }
    }

    pub(super) fn sync(&mut self, s: &Session, range: Range<usize>, active: bool, w: &mut Window, cx: &mut Context<Desk>) {
        if !active {
            if self.selected.root.strong_count() > 0 || self.selected.item.is_some() || self.selected.cell.is_some() {
                self.selected = Selection::default();
                self.stamp = self.stamp.wrapping_add(1);
            }
            return;
        }
        let changed = !self.selected.matches(s, &range);
        if changed {
            self.selected = Selection::read(s, range);
            self.stamp = self.stamp.wrapping_add(1);
            self.error.clear();
            self.join = None;
            if matches!(self.selected.item, Some(Element::Audio)) {
                let title = s.flow.row(self.selected.range.start).node.attr("title");
                if self.fields[AUDIO].read(cx).content.as_ref() != title {
                    self.fields[AUDIO].update(cx, |f, cx| f.set(title, w, cx));
                }
            }
        }
        let editing = self.fields[COLOR].focus_handle(cx).is_focused(w);
        if changed || self.editing && !editing { self.sync_color(s, w, cx); }
        self.editing = editing;
    }

    fn edit(&mut self, s: &mut Session, key: &'static str, value: Value) -> Result<bool> {
        let mut root = s.current().content.clone();
        let range = self.selected.range.clone();
        if matches!(key, "title" | "controls" | "loop" | "kind" | "volume") {
            let row = s.flow.row(range.start);
            if row.node.kind != "audio" || row.node.attrs[key] == value { return Ok(false); }
            Node::edit(&mut root, &row.path)?.attrs[key] = value;
        } else if !s.flow.style_cells(&mut root, &range, key, value)? {
            return Ok(false);
        }
        let join = matches!(key, "title" | "volume" | "cellPadding" | "backgroundColor")
            && self.join.is_some_and(|(prev, time)| prev == key && time.elapsed() < Duration::from_millis(750));
        s.replace_body(root, range.clone(), range, join)?;
        self.selected.root = Arc::downgrade(&s.current().content);
        self.join = Some((key, Instant::now()));
        s.last_type = None;
        Ok(true)
    }
}

impl Desk {
    fn patch_detail(&mut self, key: &'static str, value: Value, cx: &mut Context<Self>) {
        let t = self.studio_mut();
        let Some(s) = &mut t.session else { return; };
        let details = &mut t.inspector.details;
        if s.composing || !details.selected.matches(s, &t.body.read(cx).range()) { return; }
        details.error.clear();
        match details.edit(s, key, value) {
            Ok(true) => t.changed(),
            Ok(false) => {}
            Err(e) => details.error = e.to_string(),
        }
        cx.notify();
    }

    fn unlink_selection(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.writer_edit(w, cx, |s, range| {
            let mut root = s.current().content.clone();
            let track = s.flow.audio_attachment(&root, range)?;
            ensure!(track.current.is_some(), "연결된 오디오가 없습니다.");
            let next = track.apply(&s.flow, &mut root, None, None)?;
            s.edited(root, next)
        });
    }
}

impl Desk {
    pub(super) fn detail_selected(&self, pick: Choice) -> Option<usize> {
        let t = self.studio();
        let s = t.session.as_ref()?;
        let selected = &t.inspector.details.selected;
        let node = &s.flow.row(selected.range.start).node;
        match pick {
            Choice::AudioKind => Some(usize::from(node.attr("kind") == "background")),
            Choice::ImageUnit => Some(usize::from(node.attr("widthUnit") == "px")),
            Choice::CellAlign => {
                let value = selected.cell(s)?.attr("verticalAlign");
                Some(ALIGNMENT.iter().position(|&v| v == value).unwrap_or_default())
            }
            _ => None,
        }
    }

    pub(super) fn detail_option(&mut self, pick: Choice, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.studio();
        if !t.session.as_ref().is_some_and(|s| t.inspector.details.selected.matches(s, &t.body.read(cx).range())) { return; }
        match pick {
            Choice::AudioKind => self.patch_detail("kind", json!(KINDS[i]), cx),
            Choice::CellAlign => self.patch_detail("verticalAlign", json!(ALIGNMENT[i]), cx),
            Choice::ImageUnit => self.image_setting(crate::writer::illustration::Change::Unit(i == 1), w, cx),
            _ => {}
        }
    }

    pub(super) fn cell_color_field(&self) -> &Entity<TextInput> {
        &self.studio().inspector.details.fields[COLOR]
    }

    pub(super) fn apply_cell_color(&mut self, text: String, w: &mut Window, cx: &mut Context<Self>) {
        self.patch_detail("backgroundColor", json!(text), cx);
        self.cell_color_field().update(cx, |f, cx| f.set(&text, w, cx));
    }

    fn detail_range(&self, j: usize) -> Option<(f32, f32, f32)> {
        let t = self.studio();
        if t.right != Some(Panel::Properties) || t.mode() != header::View::Edit { return None; }
        let s = t.session.as_ref()?;
        let selection = &t.inspector.details.selected;
        let n = &s.flow.row(selection.range.start).node;
        match j {
            5 if n.kind == "image" => {
                let px = n.attr("widthUnit") == "px";
                Some((1., if px { 8192. } else { 100. }, n.attrs["width"].as_f64().unwrap_or(100.) as f32))
            }
            6 if n.kind == "audio" => Some((0., 100., (n.attrs["volume"].as_f64().unwrap_or(1.) * 100.).round() as f32)),
            7 => Some((0., 32., selection.cell(s)?.attrs["cellPadding"].as_u64().unwrap_or(9) as f32)),
            _ => None,
        }
    }

    fn detail_slider(&self, j: usize, cx: &Context<Self>) -> Div {
        let Some((lo, hi, current)) = self.detail_range(j) else { return div(); };
        let (title, output) = match j {
            5 => ("이미지 표시 너비", None),
            6 => ("소리 크기", Some(format!("{current}%"))),
            _ => ("셀 안쪽 여백", Some(current.to_string())),
        };
        self.inspector_range(j, title, ((current - lo) / (hi - lo)).clamp(0., 1.), output, cx)
    }

    pub(super) fn slide_detail(&mut self, j: usize, fraction: f32, w: &mut Window, cx: &mut Context<Self>) {
        let Some((lo, hi, _)) = self.detail_range(j) else { return; };
        let n = (lo + (hi - lo) * fraction.clamp(0., 1.)).round() as u32;
        match j {
            5 => self.studio().illustration.fields[2].update(cx, |f, cx| f.set(&n.to_string(), w, cx)),
            6 => self.patch_detail("volume", json!(f64::from(n) / 100.), cx),
            7 => self.patch_detail("cellPadding", json!(n), cx),
            _ => {}
        }
    }

    pub(super) fn detail_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let t = self.studio();
        let k = &event.keystroke;
        if let Some(j) = t.inspector.sliders.iter().position(|f| f.is_focused(w)) {
            let Some((lo, hi, current)) = self.detail_range(j) else { return false; };
            let delta = ((hi - lo) / 10.).round().max(1.);
            let target = match k.key.as_str() {
                "up" | "right" => current + 1.,
                "down" | "left" => current - 1.,
                "pageup" => current + delta,
                "pagedown" => current - delta,
                "home" => lo,
                "end" => hi,
                _ => return false,
            };
            self.slide_detail(j, (target - lo) / (hi - lo), w, cx);
        } else {
            let Some(input) = t.inspector.details.fields.iter().find(|f| f.focus_handle(cx).is_focused(w)) else { return false; };
            if input.read(cx).marked_range.is_some() { return true; }
            match k.key.as_str() {
                "s" if k.modifiers.platform || k.modifiers.control => return false,
                "z" | "y" if k.modifiers.platform || k.modifiers.control =>
                    self.writer_history(k.modifiers.shift || k.key == "y", false, w, cx),
                "enter" | "escape" => t.body.focus_handle(cx).focus(w, cx),
                _ => return true,
            }
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}

#[cfg(feature = "visual-checks")]
impl Desk {
    pub(in crate::work::tools::writer) fn detail_report(&self, cx: &App) -> Value {
        let t = self.studio();
        let Some(s) = &t.session else { return Value::Null; };
        let sel = &t.inspector.details.selected;
        let live = sel.matches(s, &t.body.read(cx).range());
        let attrs = s.flow.rows.iter().find(|r| r.node.kind == "audio").map(|r| &r.node.attrs);
        json!({
            "type": if !live { None } else { match sel.item {
                Some(Element::Image) => Some("image"), Some(Element::Audio) => Some("audio"),
                Some(Element::Video) => Some("video"), Some(Element::Footnote(_)) => Some("note"),
                Some(Element::Range(_)) => Some("range"), None if sel.cell.is_some() => Some("cell"), _ => None,
            } },
            "cell": sel.cell(s).map(|n| &n.attrs), "audio": attrs,
            "mirrored": t.illustration.fields[0].read(cx).content == t.illustration.fields[3].read(cx).content,
        })
    }

    pub(in crate::work::tools::writer) fn detail_probe(&mut self, op: &str, folder: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        match op {
            "detail-audio" | "detail-note" | "detail-video" => {
                let t = self.studio();
                let s = t.session.as_ref().unwrap();
                let range = if op == "detail-note" {
                    let end = s.flow.rows[0].end;
                    s.flow.note(end - '\u{fffc}'.len_utf8()).unwrap().1
                } else {
                    let kind = if op == "detail-video" { "media" } else { "audio" };
                    let row = s.flow.rows.iter().find(|r| r.node.kind == kind).unwrap();
                    row.start..row.end
                };
                t.body.update(cx, |m, cx| m.show(range, false, w, cx));
                self.show_writer_panel(Panel::Properties, w, cx);
            }
            "detail-tune" => {
                self.studio().inspector.details.fields[AUDIO].update(cx, |f, cx| f.set("저녁 바다", w, cx));
                self.detail_option(Choice::AudioKind, 1, w, cx);
                self.slide_detail(6, 0.67, w, cx);
                self.studio().inspector.sliders[6].focus(w, cx);
            }
            "detail-loop" => self.focus_tool_control("element-loop".into(), w, cx),
            "detail-clear" => self.focus_tool_control("element-clear".into(), w, cx),
            "detail-cell" => {
                self.detail_option(Choice::CellAlign, 2, w, cx);
                self.cell_color_field().update(cx, |f, cx| f.set("#226699", w, cx));
                self.slide_detail(7, 0.5, w, cx);
                self.studio().inspector.sliders[7].focus(w, cx);
            }
            "detail-image" => {
                self.studio().illustration.fields[3].update(cx, |f, cx| f.set("그림 1. 바람의 방향", w, cx));
                self.slide_detail(5, 0.76, w, cx);
                self.studio().inspector.sliders[5].focus(w, cx);
            }
            "detail-save" => self.writer_target(folder.join("Details.bmepub"), true, w, cx),
            _ => panic!("unknown property command"),
        }
    }
}
