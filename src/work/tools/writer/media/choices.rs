use super::*;
use gpui::Bounds;
use std::{cell::Cell, rc::Rc};

struct Track {
    row: Option<usize>,
    asset: String,
    title: String,
}

pub(super) struct Options {
    tracks: Vec<Track>,
    controls: [FocusHandle; 2],
    bounds: [Rc<Cell<Option<Bounds<Pixels>>>>; 2],
    pub(super) cursor: Option<(bool, usize)>,
    scroll: UniformListScrollHandle,
}

impl Options {
    pub(super) fn new(cx: &Context<Desk>) -> Self {
        Self {
            tracks: vec![],
            controls: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            bounds: Default::default(),
            cursor: None,
            scroll: UniformListScrollHandle::new(),
        }
    }

    pub(super) fn focused(&self, w: &Window) -> bool {
        self.controls.iter().any(|h| h.is_focused(w))
    }

    pub(super) fn clear(&mut self) {
        self.cursor = None;
        self.tracks.clear();
    }

    pub(super) fn collect(&mut self, s: &Session) {
        self.clear();
        let assets = &s.project().assets;
        for (index, row) in s.flow.rows.iter().enumerate().filter(|(_, r)| r.node.kind == "audio") {
            let node = &row.node;
            let id = node.attr("assetId");
            let name = if node.attr("title").is_empty() {
                s.project().asset(id).map_or(interface::tr("오디오"), |a| a.name.as_str())
            } else { node.attr("title") };
            self.tracks.push(Track { row: Some(index), asset: id.to_owned(),
                title: format!("{} · {}", name, interface::tr("범위로 이동")) });
        }
        self.tracks.extend(assets.iter().filter(|a| a.kind == "audio").map(|a|
            Track { row: None, asset: a.id.clone(), title: a.name.clone() }));
    }

    fn highlight(&mut self, kind: bool, i: usize) {
        self.cursor = Some((kind, i));
        self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
    }
}

impl Form {
    fn count(&self, kind: bool) -> usize {
        if kind { 2 } else { self.options.tracks.len().max(1) }
    }

    fn value(&self, kind: bool) -> usize {
        if kind { return usize::from(self.background); }
        self.options.tracks.iter().position(|e| e.row == self.source && e.asset == self.asset).unwrap_or(0)
    }

    fn label(&self, kind: bool, i: usize) -> &str {
        if kind { interface::tr(if i == 0 { "효과음" } else { "배경음" }) }
        else { self.options.tracks.get(i).map_or_else(|| interface::tr("오디오를 선택하거나 가져오세요"), |t| &t.title) }
    }

    pub(super) fn focus_select(&self, w: &mut Window, cx: &mut Context<Desk>) {
        if matches!(&self.mode, Mode::Attach(a) if a.warning.is_none()) {
            self.options.controls[0].focus(w, cx);
        }
    }
}

impl Desk {
    fn choose_track(&mut self, kind: bool, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let form = &mut self.studio_mut().media;
        form.options.cursor = None;
        form.options.controls[usize::from(kind)].focus(w, cx);
        if kind { form.background = i == 1; }
        else if let Some(track) = form.options.tracks.get(i) {
            let (row, id) = (track.row, track.asset.clone());
            self.pick_track(row, &id, w, cx);
        }
        cx.notify();
    }

    pub(super) fn track_choice_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let form = &mut self.studio_mut().media;
        let Some(k) = form.options.controls.iter().position(|h| h.is_focused(w)) else { return false; };
        let kind = k == 1;
        let current = form.options.cursor.map_or_else(|| form.value(kind), |(_, i)| i);
        let last = form.count(kind) - 1;
        match key {
            "escape" if form.options.cursor.is_some() => form.options.cursor = None,
            "space" | "enter" if form.options.cursor.is_some() => self.choose_track(kind, current, w, cx),
            _ => {
                let next = match key {
                    "enter" | "space" => current,
                    "up" | "left" => current.saturating_sub(1),
                    "down" | "right" => (current + 1).min(last),
                    "pageup" => current.saturating_sub(6),
                    "pagedown" => (current + 6).min(last),
                    "home" => 0,
                    "end" => last,
                    _ => return false,
                };
                form.options.highlight(kind, next);
            }
        }
        true
    }

    pub(super) fn track_select(&self, kind: bool, enabled: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let f = &self.studio().media;
        let k = usize::from(kind);
        let bounds = f.options.bounds[k].clone();
        let name = if kind { "오디오 용도" } else { "연결할 오디오" };
        let label_text = f.label(kind, f.value(kind)).to_owned();
        let field = row().w_full().relative().h(px(interface::row_height(34.))).bg(rgb(c.card))
            .border_1().border_color(rgb(c.edge)).rounded(px(7.)).px(px(11.)).gap(px(6.))
            .child(line(label_text, 13., 460., c.ink).flex_1().min_w_0()).child(icon("ChevronDown", 13., c.muted))
            .child(canvas(move |b, _, _| bounds.set(Some(b)), |_, _, _, _| {}).absolute().size_full());
        let block = col().w_full().gap(px(6.)).child(label(name, 12., 450., c.muted).line_height(px(interface::size(18.))));
        if !enabled { return block.child(field); }
        block.child(keyboard::click_with_focus(field, ("range-audio", k).into(), Some(&f.options.controls[k]), cx, move |d, w, cx| {
            let form = &mut d.studio_mut().media;
            form.options.controls[k].focus(w, cx);
            form.options.highlight(kind, form.value(kind));
        }).hover(move |n| n.border_color(rgb(c.accent))).active(move |n| n.bg(rgb(c.tint))))
    }
}

impl Desk {
    pub(in crate::work::tools::writer) fn media_options(&self, cx: &Context<Self>) -> Option<Div> {
        let f = &self.studio().media;
        let (kind, _) = f.options.cursor?;
        let rect = f.options.bounds[usize::from(kind)].get()?;
        let count = f.count(kind);
        let selected = f.value(kind);
        let c = self.c;
        let line_h = px(interface::row_height(32.));
        let above = rect.top() - px(10.);
        let below = px(self.height - 10.) - rect.bottom();
        let height = (line_h * count as f32 + px(10.)).min(px(265.)).min(above.max(below));
        let y = if below >= height { rect.bottom() + px(3.) } else { rect.top() - height - px(3.) };
        let rows = uniform_list("audio-options", count, cx.processor(move |d, range: Range<usize>, _, cx| {
            let form = &d.studio().media;
            range.map(|i| {
                row().id(("track-option", i)).w_full().h(line_h).rounded(px(6.)).gap(px(6.)).px(px(8.))
                    .cursor_pointer().when(form.options.cursor == Some((kind, i)), |n| n.bg(rgb(c.tint)))
                    .hover(move |n| n.bg(rgb(c.hover))).active(move |n| n.bg(rgb(c.tint)))
                    .child(line(form.label(kind, i).to_owned(), 12., 480., if selected == i { c.accent } else { c.ink }).flex_1().min_w_0())
                    .when(selected == i, |n| n.child(icon("Check", 13., c.accent)))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                        s.choose_track(kind, i, w, cx);
                        cx.stop_propagation();
                    }))
            }).collect::<Vec<_>>()
        })).size_full().track_scroll(&f.options.scroll);
        let surface = col().absolute().left(rect.left()).top(y).w(rect.size.width).h(height).p(px(4.)).occlude()
            .border_1().border_color(rgb(c.line)).rounded(px(8.)).shadow(c.floating_shadow()).bg(rgb(c.card))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(rows);
        Some(div().absolute().left_0().top_0().size_full().occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, _, cx| {
                s.studio_mut().media.options.cursor = None;
                cx.stop_propagation();
                cx.notify();
            })).child(surface))
    }
}

