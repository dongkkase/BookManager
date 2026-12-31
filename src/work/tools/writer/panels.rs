use super::*;
use std::{cell::{Cell, RefCell}, rc::Rc, sync::Weak};

pub(super) struct Panels {
    tabs: [FocusHandle; 6],
    scrolls: [ScrollHandle; 3],
    row_top: Rc<Cell<Pixels>>,
    pub(super) outline: RefCell<Option<outline::Index>>,
    #[cfg(feature = "visual-checks")]
    pub(super) selection_moving: Cell<bool>,
    selection: RefCell<HashMap<String, style::Visibility>>,
    counts: RefCell<HashMap<String, (Weak<Node>, usize)>>,
}

impl Panels {
    pub fn new(cx: &mut Context<Desk>) -> Self {
        Self {
            tabs: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            scrolls: std::array::from_fn(|_| ScrollHandle::new()),
            #[cfg(feature = "visual-checks")]
            selection_moving: Cell::default(),
            selection: RefCell::default(),
            counts: RefCell::default(),
            row_top: Rc::default(),
            outline: RefCell::default(),
        }
    }

    pub fn reset(&mut self) {
        self.selection.get_mut().clear();
        self.counts.get_mut().clear();
        self.outline.take();
        self.row_top.set(px(0.));
        for scroll in &self.scrolls { scroll.set_offset(Point::default()); }
    }

    // Keep transitions with the chapter across reordering, without animating newly mounted rows.
    pub fn selection(&self, chapter: &Chapter, active: bool, w: &mut Window, cx: &App) -> f32 {
        let mut cache = self.selection.borrow_mut();
        if cache.len() > 256 { cache.clear(); }
        let effect = if let Some(effect) = cache.get_mut(&chapter.id) {
            effect
        } else {
            cache.entry(chapter.id.clone()).or_insert_with(|| style::Visibility::new(active))
        };
        let amount = effect.ease_out(active, 300., cx.global::<settings::Motion>().reduced(cx), w);
        #[cfg(feature = "visual-checks")]
        if effect.running() { self.selection_moving.set(true); }
        amount
    }

    pub fn count(&self, chapter: &Chapter) -> usize {
        let mut cache = self.counts.borrow_mut();
        if let Some((node, count)) = cache.get(&chapter.id)
            && std::ptr::eq(node.as_ptr(), Arc::as_ptr(&chapter.content)) {
            return *count;
        }
        let count = chapter.character_count();
        if cache.len() > 512 { cache.clear(); }
        cache.insert(chapter.id.clone(), (Arc::downgrade(&chapter.content), count));
        count
    }
}

const LEFT: [(Panel, &str); 3] = [(Panel::Chapters, "책 구성"), (Panel::Elements, "요소"), (Panel::Assets, "자료")];
const RIGHT: [(Panel, &str); 3] = [(Panel::Properties, "장·요소"), (Panel::Styles, "책 기본 서식"), (Panel::Book, "책 정보")];

impl Desk {
    pub(crate) fn writer_panel_scroll(&self, index: usize) -> ScrollHandle {
        if index == 93 { return self.studio().press.check_scroll(); }
        if index == 92 { return self.studio().press.scroll.clone(); }
        if index == 86 { return self.studio().presets.details.clone(); }
        if index == 85 { return self.studio().press.issue_scroll(); }
        if index == 54 { return self.studio().scroll.0.borrow().base_handle.clone(); }
        self.studio().panels.scrolls[index - 53].clone()
    }

    // Keep the panel header and the virtual rows in the same scrollable area.
    pub(super) fn writer_rows(&self, count: usize, height: f32, cx: &Context<Self>) -> (Div, Range<usize>) {
        let scroll = self.writer_panel_scroll(53);
        let top = self.studio().panels.row_top.clone();
        let offset = f32::from(-scroll.offset().y - top.get());
        let first = ((offset / height) as usize).saturating_sub(1).min(count);
        let end = (((offset + f32::from(scroll.bounds().size.height)) / height).ceil() as usize + 1).min(count);
        let id = cx.entity_id();
        let measure = canvas(move |b, w, _| {
            let y = b.top() - scroll.bounds().top() - scroll.offset().y;
            if (top.replace(y) - y).abs() > px(0.5) { w.on_next_frame(move |_, cx| cx.notify(id)); }
        }, |_, _, _, _| {});
        let body = col().relative().w_full().flex_none().h(px(count as f32 * height))
            .child(measure.absolute().size_full().top_0().left_0())
            .child(div().flex_none().h(px(first as f32 * height)));
        (body, first..end)
    }

    pub(super) fn show_writer_panel(&mut self, panel: Panel, w: &mut Window, cx: &mut Context<Self>) {
        let right = RIGHT.iter().any(|&(p, _)| p == panel);
        let t = self.studio_mut();
        t.focus = false;
        if right {
            if t.right.is_none() { t.panels.scrolls[2].set_offset(Point::default()); }
            t.right = Some(panel);
            t.last_right = panel;
            if t.compact { t.left = None; }
        } else {
            if t.left != Some(panel) { t.panels.scrolls[0].set_offset(Point::default()); }
            t.left = Some(panel);
            t.last_left = panel;
            if t.compact { t.right = None; }
        }
        t.panels.tabs[panel as usize].focus(w, cx);
        cx.notify();
    }

    pub(super) fn toggle_writer_panel(&mut self, right: bool, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.studio_mut();
        if t.focus || if right { t.right.is_none() } else { t.left.is_none() } {
            let target = if right { t.last_right } else { t.last_left };
            return self.show_writer_panel(target, w, cx);
        }
        if right { t.right = None; } else { t.left = None; }
        self.focus_tool_without_scrolling(("writer-toggle", usize::from(right)).into(), w, cx);
        cx.notify();
    }

    fn writer_panel_tabs(&self, active: Panel, right: bool, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = self.studio();
        let mut tabs = row().w_full().flex_none().items_stretch().min_h(px(43.)).border_b_1().border_color(rgb(c.line));
        let entries = if right { RIGHT } else { LEFT };
        let space = (width - if t.compact { 30. } else { 0. }) / entries.len() as f32;
        for (panel, title) in entries {
            let selected = panel == active;
            let face = Lettering::listing(11., if selected { 650. } else { 400. }, if selected { c.ink } else { c.muted });
            let lines = face.normal_lines(editor_label(title), px(space), None, w);
            let node = center().flex_1().min_w_0().min_h(px(42.)).border_b(px(2.))
                .border_color(if selected { rgb(c.accent) } else { rgba(0) })
                .when(selected, |n| n.bg(rgb(c.tint)))
                .child(col().items_center().children(lines.into_iter()
                    .map(|line| {
                        let height = style::shaped_height(&line, w);
                        shaped_caption(line, height)
                    })));
            let tab = keyboard::click_with_focus(node, ("writer-panel", panel as usize).into(),
                Some(&t.panels.tabs[panel as usize]), cx, move |d, w, cx| d.show_writer_panel(panel, w, cx))
                .on_key_down(cx.listener(move |s, e: &KeyDownEvent, w, cx| {
                    if right && e.keystroke.key == "escape" && s.studio().mode() == header::View::Edit {
                        s.restore_writer_focus(w, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }
                }));
            tabs = tabs.child(tab);
        }
        if t.compact {
            let close = center().size(px(30.)).flex_none().rounded(px(5.)).child(icon("X", 17., c.muted));
            tabs = tabs.child(explain(button(close, ("writer-close-pane", usize::from(right)), c, cx,
                move |s, w, cx| s.toggle_writer_panel(right, w, cx)), "닫기", c));
        }
        tabs
    }

    pub(super) fn writer_side(&self, s: &Session, right: bool, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let t = self.studio();
        if t.focus || t.compact && right && t.left.is_some() { return None; }
        let active = if right { t.right } else { t.left }?;
        let c = self.c;
        let width = if t.compact { 310. } else if right { (self.width * 0.19).clamp(228., 348.) - 12. }
            else { (self.width * 0.16).clamp(196., 310.) - 12. };
        let panel = col().w(px(width.round())).h_full().flex_none().rounded(px(11.)).overflow_hidden()
            .border_1().border_color(rgb(c.line)).bg(rgb(c.card))
            .child(self.writer_panel_tabs(active, right, width - 2., w, cx));
        let panel = match active {
            Panel::Chapters => panel.child(self.chapter_panel(s, width.round() - 2., w, cx)),
            Panel::Elements => panel.child(self.element_list(s, width - 2., w, cx)),
            Panel::Assets => panel.child(self.writer_assets(s, width - 2., w, cx)),
            _ => panel.child(self.writer_inspector(s, width - 2., w, cx)),
        };
        let panel = panel.when(!right, |panel| {
            let book = row().w_full().min_h(px(45.)).gap(px(8.)).p(px(12.)).rounded(px(6.)).border_1().border_color(rgb(c.line))
                .child(icon("ToolBook", 14. * interface::scale(), c.ink))
                .child(label(editor_label("책 정보"), 13., 400., c.ink).flex_1().min_w_0().whitespace_normal().text_center())
                .child(icon("ToolChevronRight", 10. * interface::scale(), c.ink));
            panel.child(div().w_full().flex_none().p(px(10.)).child(button(book, "write-book-info", c, cx,
                |s, w, cx| s.show_writer_panel(Panel::Book, w, cx))))
        });
        Some(if t.compact {
            panel.absolute().top_0().when(right, |p| p.right(px(8.))).when(!right, |p| p.left(px(8.)))
                .shadow(shadow(0x08152c32, 6., 23.)).occlude()
        } else { panel })
    }
}
