use super::*;

impl Editor {
    pub(in crate::work) fn tree_focused(&self, w: &Window) -> bool { self.tree_focus.is_focused(w) }
}

#[derive(Clone, Copy)]
pub(super) struct Metrics {
    pub header: f32,
    pub root: f32,
    pub child: f32,
    pub narrow: bool,
}

impl Metrics {
    pub(super) const TAIL_PADDING: f32 = 10.;

    pub fn new(width: f32, height: f32) -> Self {
        let compact = width <= 1200. || height <= 810.;
        let font = interface::size(13.);
        Self {
            header: (interface::size(28.) + 5.).max(34.),
            root: if compact { (font * 3.2).max(43.) } else { (font * 3.8).max(57.) },
            child: if compact { interface::size(24.).max(25.) } else { (interface::size(28.) + 2.).max(32.) },
            narrow: width <= 1100.,
        }
    }

    // Each root before the row replaces one child height. Use the existing
    // group offsets to avoid measuring the whole archive on every scroll.
    pub fn top(self, layout: &Layout, i: usize) -> f32 {
        let (roots, gaps) = layout.rows.get(i).map_or((layout.groups.len(), layout.gaps), |r| {
            (r.group + usize::from(r.at.is_some()), layout.groups[r.group].gaps_before)
        });
        i as f32 * self.child + roots as f32 * (self.root - self.child) + gaps as f32 * Self::TAIL_PADDING
    }

    pub fn at(self, layout: &Layout, y: f32) -> usize {
        let group = layout.groups.partition_point(|g| self.top(layout,g.start) <= y).saturating_sub(1);
        let Some(g) = layout.groups.get(group) else { return 0; };
        let inner = y - self.top(layout,g.start) - self.root;
        if inner < 0. { return g.start; }
        let end = layout.groups.get(group + 1).map_or(layout.rows.len(), |next| next.start);
        (g.start + 1 + (inner / self.child) as usize).min(end - 1)
    }
}

pub(super) struct Area {
    start:[f32;2],
    end:[f32;2],
    offset: f32,
    pub(super) preview: Option<std::ops::Range<usize>>,
}

impl Area {
    fn update(&mut self, tree: &Layout, metrics: Metrics, offset: f32, end: [f32; 2]) {
        self.end = end;
        self.offset = offset;
        // Commit the selected rows only on release.
        let low = self.start[1].min(self.end[1]);
        let high = self.start[1].max(self.end[1]);
        self.preview = Some(if tree.rows.is_empty() || low >= metrics.top(tree, tree.rows.len()) {
            0..0
        } else {
            metrics.at(tree, low)..metrics.at(tree, high) + 1
        });
    }
}

impl Desk {
    pub(super) fn organizer_highlight(&mut self,index:usize,shift:bool,add:bool,w:&mut Window,cx:&mut Context<Self>) {
        let tree=&mut self.work.organizer.layout;
        tree.select(index, shift, add);
        self.work.organizer.tree_focus.focus(w,cx);
        cx.notify();
    }

    pub(super) fn organizer_start(&mut self, index: Option<usize>, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let scroll = self.archive_scroll(19);
        let origin = scroll.bounds().origin;
        let start = [f32::from(e.position.x - origin.x), f32::from(e.position.y - origin.y - scroll.offset().y)];
        if let Some(index) = index {
            self.organizer_highlight(index, e.modifiers.shift, e.modifiers.control || e.modifiers.platform, w, cx);
        } else {
            // The final child's padding is part of the row. Only clear a
            // bubbled selection when the pointer is below the entire list.
            let state = &mut self.work.organizer;
            let metrics = Metrics::new(self.width, self.height);
            if start[0] >= f32::from(scroll.bounds().size.width) - 10. { return; }
            if start[1] < metrics.top(&state.layout, state.layout.rows.len()) { return; }
            state.layout.clear_selection();
            state.tree_focus.focus(w, cx);
            cx.notify();
        }
        self.work.organizer.area = Some(Area { start, end: start, offset: -f32::from(scroll.offset().y), preview: None });
    }

    pub(crate) fn organizer_motion(&mut self,e:&MouseMoveEvent,cx:&mut Context<Self>)->bool {
        let state=&mut self.work.organizer;
        let Some(area)=&mut state.area else {return false;};
        if e.pressed_button!=Some(MouseButton::Left) || self.menu!=Menu::None || state.layout.rows.is_empty() {
            state.area=None;
            cx.notify();
            return false;
        }
        let handle=self.work.queues[0].scroll.0.borrow().base_handle.clone();
        let bounds=handle.bounds();
        let x=f32::from(e.position.x-bounds.origin.x).clamp(0.,f32::from(bounds.size.width));
        let y=f32::from(e.position.y-bounds.origin.y);
        let end=f32::from(bounds.size.height);
        let speed=if y<0. {y.max(-30.)} else if y>end {(y-end).min(30.)} else {0.};
        let offset=(-f32::from(handle.offset().y)+speed).clamp(0.,f32::from(handle.max_offset().y).max(0.));
        let y=y.clamp(0.,end)+offset;
        if area.preview.is_none() && (x-area.start[0]).abs().max((y-area.start[1]).abs()) <= 3. {return true;}
        if speed!=0. {handle.set_offset(point(px(0.),px(-offset)));}
        area.update(&state.layout, Metrics::new(self.width, self.height), offset, [x, y]);
        cx.notify();
        true
    }

    pub(super) fn sync_organizer_area(&mut self) {
        let state = &mut self.work.organizer;
        let Some(area) = &mut state.area else { return; };
        let offset = -f32::from(self.work.queues[0].scroll.0.borrow().base_handle.offset().y);
        if area.preview.is_some() && area.offset != offset {
            let [x, y] = area.end;
            area.update(&state.layout, Metrics::new(self.width, self.height), offset, [x, y + (offset - area.offset)]);
        }
    }

    pub(crate) fn organizer_release(&mut self, cx: &mut Context<Self>) -> bool {
        self.sync_organizer_area();
        let state = &mut self.work.organizer;
        let Some(area) = state.area.take() else { return false; };
        let Some(range) = area.preview else { return false; };
        state.layout.select_area(range, area.end[1] < area.start[1]);
        cx.notify();
        true
    }

    pub(super) fn organizer_area(&self)->Option<Div> {
        let a = self.work.organizer.area.as_ref().filter(|a| a.preview.is_some())?;
        let handle=self.work.queues[0].scroll.0.borrow().base_handle.clone();
        let offset=f32::from(handle.offset().y);
        let top=(a.start[1].min(a.end[1])+offset).max(0.);
        let bottom=(a.start[1].max(a.end[1])+offset).min(f32::from(handle.bounds().size.height));
        Some(div().absolute().left(px(a.start[0].min(a.end[0]))).top(px(top))
            .w(px((a.start[0]-a.end[0]).abs().max(1.))).h(px((bottom-top).max(1.)))
            .bg(rgba(0x4fb3ff2e)).border_1().border_color(rgb(self.c.accent))
            .child(div().size_full().border_1().border_color(rgba(0xffffff1f))))
    }

    pub(super) fn organizer_remove(&mut self,group:Option<usize>,cx:&mut Context<Self>) {
        let tree=&mut self.work.organizer.layout;
        if group.is_none() && tree.volumes_selected() { return; }
        let targets = if let Some(g) = group {
            tree.groups[g].files.iter().copied().collect()
        } else { tree.selected_files() };
        self.organizer_exclude(&targets, cx);
    }

    pub(in crate::work) fn organizer_remove_checked(&mut self, cx: &mut Context<Self>) {
        let targets = self.work.queues[0].files.iter().enumerate()
            .filter_map(|(i, file)| file.checked.then_some(i)).collect();
        self.organizer_exclude(&targets, cx);
    }

    fn organizer_exclude(&mut self, targets: &HashSet<usize>, cx: &mut Context<Self>) {
        let state = &mut self.work.organizer;
        if targets.is_empty() || !state.layout.remove(&mut self.work.queues[0], targets) { return; }
        state.suggest_titles(&mut self.work.queues[0]);
        state.area = None;
        state.path_edit = None;
        state.folded_scroll = None;
        state.invalidate();
        cx.notify();
    }

    pub(super) fn organizer_select_group(&mut self,g:usize) {
        let tree=&self.work.organizer.layout;
        let files=&tree.groups[g].files;
        let q=&mut self.work.queues[0];
        let check=files.iter().any(|&i|!q.files[i].checked);
        for &i in files {
            if q.files[i].checked!=check {q.toggle(i);}
        }
    }

    pub(super) fn organizer_expand(&mut self, group: Option<usize>, selected: bool, show: bool) {
        let scroll = self.archive_scroll(19);
        let metrics = Metrics::new(self.width, self.height);
        let state = &mut self.work.organizer;
        let tree = &mut state.layout;
        if selected { tree.expand_selected(show); } else { tree.expand(group, show); }

        // A shorter tree may clamp the viewport. Restore the requested position
        // as rows return, unless the user has since scrolled elsewhere.
        let at = -f32::from(scroll.offset().y);
        let wanted = state.folded_scroll.filter(|&(clamped, _)| (clamped - at).abs() < 0.5)
            .map_or(at, |(_, previous)| previous);
        let limit = (metrics.top(tree, tree.rows.len()) - f32::from(scroll.bounds().size.height)).max(0.);
        let top = wanted.clamp(0., limit);
        state.folded_scroll = (top < wanted).then_some((top, wanted));
        scroll.set_offset(point(scroll.offset().x, px(-top)));
    }

    pub(crate) fn reveal_organizer_control(&self, bounds: Bounds<Pixels>, w: &Window, cx: &mut App) {
        let scroll = self.archive_scroll(19);
        let before = scroll.offset();
        let mut viewport = scroll.bounds();
        let header = px(Metrics::new(self.width, self.height).header);
        viewport.origin.y -= header;
        viewport.size.height += header;
        keyboard::reveal_navigation_in(&scroll, bounds, viewport, px(0.));
        crate::style::scroll::reveal(&scroll, before, w, cx);
    }

    pub(super) fn organizer_scroll(&self, w: &Window, cx: &mut App) {
        let scroll = self.archive_scroll(19);
        let outer = &self.work.queues[0].viewport;
        let outside = outer.offset();
        keyboard::reveal(outer, scroll.bounds());
        crate::style::scroll::reveal(outer, outside, w, cx);
        let tree = &self.work.organizer.layout;
        let before = scroll.offset();
        let m = Metrics::new(self.width,self.height);
        let offset = -f32::from(before.y);
        let height = f32::from(scroll.bounds().size.height);
        let i = tree.active();
        let top = m.top(tree,i);
        let bottom = m.top(tree, i + 1);
        let inset = if tree.rows.get(i).is_some_and(|r|r.at.is_some()) { m.root } else { 0. };
        let new = if top < offset + inset { top - inset } else { (bottom - height).max(offset) };
        let end = (m.top(tree,tree.rows.len()) - height).max(0.);
        scroll.set_offset(point(px(0.),px(-new.clamp(0.,end))));
        crate::style::scroll::reveal(&scroll, before, w, cx);
    }

    pub(crate) fn restore_organizer_tree(&self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let state = &self.work.organizer;
        if self.work.tab != Tab::Organizer || state.layout.rows.is_empty() { return false; }
        state.tree_focus.focus(w, cx);
        true
    }

    pub(crate) fn organizer_key(&mut self, key: &str, mods: gpui::Modifiers, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.work.tab!=Tab::Organizer {return false;}
        let state = &self.work.organizer;
        if state.path_edit.is_some() && state.input.focus_handle(cx).is_focused(w) {
            if state.input.read(cx).marked_range.is_none() && matches!(key, "enter" | "escape") {
                state.tree_focus.focus(w,cx);
                w.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }
            return true;
        }
        if self.menu!=Menu::None {return false;}
        if self.keys.focused(w) && !self.keys.organizer_heading_focused(w) { return true; }
        let cmd = mods.platform || mods.control;
        let shift = mods.shift;
        if (cmd || mods.alt) && matches!(key, "left" | "right" | "up" | "down" | "home" | "end") { return true; }
        if cmd && key=="enter" {return true;}
        if matches!(key, "pageup" | "pagedown" | "space") && self.work.organizer.tree_focused(w) && !cmd {
            let viewport = self.archive_scroll(19).bounds().size.height + px(Metrics::new(self.width, self.height).header);
            self.page_archive_scroll(19, viewport, key == "pageup" || key == "space" && shift, w, cx);
            return true;
        }
        let tree=&mut self.work.organizer.layout;
        let index = tree.active();
        let Some(&row)=tree.rows.get(index) else {return false;};
        let g=row.group;
        let last=tree.groups.len()-1;
        let inside = tree.volumes_selected();
        let next=match key {
            "a" if cmd => {
                tree.select_groups();
                self.work.organizer.tree_focus.focus(w, cx);
                None
            }
            "left" if row.at.is_some() => {
                let heading = tree.groups[g].start;
                self.organizer_expand(Some(g), false, false);
                Some(heading)
            }
            "left" | "right" if tree.selected_count() == 0 || inside => return true,
            "right" if tree.selected_count() == 1 && tree.rows.get(index + 1).is_some_and(|r| r.group == g) => {
                Some(index + 1)
            }
            "left" | "right" => {
                self.organizer_expand(None, true, key == "right");
                None
            }
            "home"=>Some(0),
            "end"=>Some(tree.groups[last].start),
            "up" | "down" => Some(tree.adjacent(key == "down", shift)),
            "r" if shift && inside && tree.selected_count() > 0=>{self.organizer_names(w,cx);return true;}
            "delete"|"backspace"=>{self.organizer_remove(None,cx);return true;}
            _=>return false,
        };
        if let Some(next) = next {
            let extend = shift && row.at.is_some() && matches!(key, "up" | "down");
            self.organizer_highlight(next, extend, false, w, cx);
            self.organizer_scroll(w, cx);
        }
        cx.notify();
        true
    }
}
