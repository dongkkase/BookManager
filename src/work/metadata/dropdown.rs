//! Fixed metadata fields and EPUB images use SelectMenuLayer. A searchable
//! field instead keeps its editable input and candidates inside the form.
use super::*;

// The standard select has a heavier arrow than the editable search input.
pub(super) fn arrow(ink: u32) -> Div {
    center().size(px(14.)).flex_none().child(canvas(|_, _, _| (), move |bounds, _, w, _| {
        let mut path = PathBuilder::stroke(px(2.));
        let mid = bounds.center();
        path.move_to(mid + point(px(-4.), px(-2.)));
        path.line_to(mid + point(px(0.), px(2.)));
        path.line_to(mid + point(px(4.), px(-2.)));
        if let Ok(path) = path.build() { w.paint_path(path, rgb(ink)); }
    }).size_full())
}

pub(super) fn heading(text: &str, size: f32, weight: f32, c: Colors, w: &Window) -> Div {
    let line = Lettering::listing(size, weight, c.ink).shape(text, w);
    let height = style::shaped_height(&line, w);
    style::shaped_caption(line, height)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Trigger {
    Pictures,
    FilterType,
    Source,
    ResultSource,
    Field { id: usize, key: Key, bulk: bool },
}

impl Trigger {
    fn id(self) -> ElementId {
        match self {
            Self::Pictures => "meta-art-images".into(),
            Self::FilterType => "meta-filter-type".into(),
            Self::Source => "meta-sources".into(),
            Self::ResultSource => "api-source".into(),
            Self::Field { id, .. } => ("meta-pick", id).into(),
        }
    }

    fn target(self, keys: &keyboard::Keys) -> Option<(FocusHandle, Bounds<Pixels>)> {
        match self {
            Self::FilterType => keys.option_target("meta-filter-type"),
            Self::ResultSource => keys.option_target("api-source"),
            _ => keys.toolbar_field(self.id()),
        }
    }

    pub(super) fn parent(self) -> Menu {
        match self {
            Self::FilterType => Menu::MetaFilters,
            Self::ResultSource => Menu::MetaSearch,
            _ => Menu::None,
        }
    }

    pub(super) fn menu(self) -> Menu {
        match self {
            Self::Pictures => Menu::MetaPictures,
            Self::Source | Self::ResultSource => Menu::MetaSources,
            Self::FilterType => Menu::MetaFilters,
            Self::Field { .. } => Menu::MetaPick,
        }
    }

    // A click on an HTML select's label gives it focus without pressing the
    // select itself. Keep its menu closed and its place in the tab order.
    pub(super) fn label(self, node: Div, id: &'static str, cx: &Context<Desk>) -> Stateful<Div> {
        node.id(id).on_click(cx.listener(move |s, _, w, cx| {
            if s.menu != self.parent() || s.work_busy() || s.saving_catalog { return; }
            if let Some((handle, _)) = self.target(&s.keys) {
                s.finish_metadata_input(w, cx);
                handle.focus(w, cx);
                cx.notify();
            }
        }))
    }

    pub(super) fn control(self, node: Div, cx: &Context<Desk>) -> Stateful<Div> {
        keyboard::focusable(node, self.id(), cx).cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
                if s.metadata_dropdown_open(self) { s.close_metadata_dropdown(cx); }
                else { s.open_metadata_dropdown(self, w, cx); }
            }))
            .on_key_down(cx.listener(move |s, event, w, cx| s.metadata_dropdown_key(self, event, w, cx)))
    }
}

pub(super) struct Dropdown {
    pub popup: style::SelectPopup<Trigger>,
    pub selected: usize,
    pub values: Vec<String>,
}

impl Desk {
    pub(super) fn metadata_dropdown_open(&self, field: Trigger) -> bool {
        self.menu == field.menu() && self.work.metadata.dropdown.as_ref()
            .is_some_and(|v| v.popup.field == field && !v.popup.motion.closing)
    }

    fn metadata_choices(&self, field: Trigger) -> Option<(Vec<String>, Vec<String>, usize)> {
        Some(match field {
            Trigger::Source | Trigger::ResultSource => {
                let (labels, selected) = self.metadata_source_choices()?;
                (labels, Vec::new(), selected)
            }
            Trigger::FilterType => {
                let (labels, selected) = self.metadata_type_choices()?;
                (labels, Vec::new(), selected)
            }
            Trigger::Pictures => {
                let (labels, selected) = self.epub_image_choices(self.metadata_active()?)?;
                (labels, Vec::new(), selected)
            }
            Trigger::Field { key, bulk, .. } => {
                let file = self.metadata_active()?;
                let current = get(file.values(bulk), key);
                let (values, selected) = lookup::fixed_choices(key, current);
                let labels = values.iter().map(|value| lookup::option_label(key, value).to_owned()).collect();
                (labels, values, selected)
            }
        })
    }

    pub(super) fn open_metadata_dropdown(&mut self, field: Trigger, w: &mut Window, cx: &mut Context<Self>) {
        if self.work_busy() || self.saving_catalog || self.menu != field.parent() { return; }
        let Some((handle, anchor)) = field.target(&self.keys) else { return; };
        self.finish_metadata_input(w, cx);
        let Some((labels, values, selected)) = self.metadata_choices(field) else { return; };
        if field == Trigger::Source { self.work.metadata.lookup.cancel(); }
        self.keys.select_search = Default::default();
        let width = px(if field == Trigger::Pictures { 520. } else { self.width });
        let popup = style::SelectPopup::document(field, anchor, labels, selected, width, w, cx);
        self.work.metadata.dropdown = Some(Dropdown { popup, selected, values });
        self.menu = field.menu();
        handle.focus(w, cx);
        cx.notify();
    }

    pub(super) fn close_metadata_dropdown(&mut self, cx: &mut Context<Self>) {
        let Some(menu) = &mut self.work.metadata.dropdown else { return; };
        if self.menu != menu.popup.field.menu() { return; }
        self.menu = menu.popup.field.parent();
        menu.popup.motion.advance(false, std::time::Instant::now());
        cx.notify();
    }

    fn choose_metadata_dropdown(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = &self.work.metadata.dropdown else { return; };
        if self.menu != menu.popup.field.menu() || menu.popup.motion.closing { return; }
        let field = menu.popup.field;
        let changed = index != menu.selected;
        let value = menu.values.get(index).cloned();
        self.close_metadata_dropdown(cx);
        if changed { self.apply_metadata_choice(field, index, value, w, cx); }
    }

    fn apply_metadata_choice(&mut self, field: Trigger, index: usize, value: Option<String>, w: &mut Window, cx: &mut Context<Self>) {
        match field {
            Trigger::Pictures if index != 0 => self.choose_picture(index - 1, w, cx),
            Trigger::Pictures => {}
            Trigger::Source | Trigger::ResultSource => self.set_metadata_source(index, w, cx),
            Trigger::FilterType => self.select_filter_type(api::TYPES[index], w, cx),
            Trigger::Field { key, bulk, .. } => {
                let queue = &mut self.work.queues[2];
                if let Some(file) = queue.active.and_then(|i| queue.files.get_mut(i))
                    && self.work.metadata.bound.as_ref() == Some(&file.path) && let Some(value) = value {
                    file.values_mut(bulk).insert(key, value);
                }
            }
        }
    }

    pub(crate) fn metadata_dropdown_view(&mut self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let mut menu = self.work.metadata.dropdown.take()?;
        let popup = &mut menu.popup;
        let closing = popup.motion.closing;
        let anchor = popup.anchor;
        let field = popup.field.target(&self.keys);
        if !popup.anchored(field.as_ref().map(|(_, bounds)| *bounds), w)
            || !closing && (self.menu != popup.field.menu() || !self.automated && !w.is_window_active()
                || !field.is_some_and(|(handle, _)| handle.is_focused(w))) {
            if self.menu == popup.field.menu() { self.menu = popup.field.parent(); }
            return None;
        }
        let list = popup.workspace_view(menu.selected, self, w, cx, Self::choose_metadata_dropdown)?;
        self.work.metadata.dropdown = Some(menu);
        if closing { return Some(list); }
        Some(list.on_mouse_down_out(cx.listener(move |s, e: &MouseDownEvent, _, cx| {
            if !anchor.inset(px(-1.)).contains(&e.position) { s.close_metadata_dropdown(cx); }
        })))
    }

    fn metadata_dropdown_key(&mut self, field: Trigger, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        let open = self.metadata_dropdown_open(field);
        if open && key == "tab" {
            // Leave the trigger focused for normal forward and reverse Tab.
            self.close_metadata_dropdown(cx);
            return;
        }
        if event.prefer_character_input || mods.control || mods.platform { return; }
        if open {
            let Some(menu) = &mut self.work.metadata.dropdown else { return; };
            let index = menu.popup.cursor;
            match key {
                "escape" | "f4" => self.close_metadata_dropdown(cx),
                "up" if mods.alt => self.close_metadata_dropdown(cx),
                "enter" | "space" if !event.is_held => self.choose_metadata_dropdown(index, w, cx),
                _ => menu.popup.navigate(key, w, cx),
            }
        } else if self.menu == field.parent() && matches!(key, "up" | "down" | "enter" | "space" | "f4") {
            if !event.is_held { self.open_metadata_dropdown(field, w, cx); }
        } else if self.menu == field.parent() && !self.work_busy() && !self.saving_catalog
            && let Some(prefix) = self.keys.select_search.typed(event, w, cx)
            && let Some((labels, values, selected)) = self.metadata_choices(field) {
            if let Some(i) = prefix.find(labels.len(), Some(selected), |i| &labels[i]) && i != selected {
                if field == Trigger::Source { self.work.metadata.lookup.cancel(); }
                self.apply_metadata_choice(field, i, values.get(i).cloned(), w, cx);
            }
        } else {
            return;
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}
