//! The folder combobox keeps the typed path while an option is highlighted.
use super::*;
use crate::shell::BarButton;
use std::{cell::Cell, rc::Rc};

#[derive(Default)]
pub(crate) struct Entry {
    pub(super) draft: SharedString,
    location: Option<(usize, Route)>,
    pub(crate) showing: bool,
    read_only: bool,
    field: Rc<Cell<Option<Bounds<Pixels>>>>,
    popup: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(crate) scroll: ScrollHandle,
}

impl Entry {
    pub(super) fn new(path: &str, generation: usize, route: Route) -> Self {
        Self { draft: path.to_owned().into(), location: Some((generation, route)), showing: true, ..Default::default() }
    }
}

impl Desk {
    pub(crate) fn inline_address(&self) -> bool {
        self.work.folder() && !matches!(self.browser.route, Route::Dashboard | Route::Notes |
            Route::Favorites | Route::Collections | Route::Collection(_) | Route::Authors | Route::Author(_))
    }

    pub(crate) fn floating_address(&self) -> bool {
        self.browser.route == Route::Dashboard || self.browser.route == Route::Notes && self.notebook.feed
    }

    pub(crate) fn address_value(&self) -> String {
        let state = &self.navigation.address;
        if state.location == Some((self.generation, self.browser.route)) {
            state.draft.to_string()
        } else {
            self.initial_address()
        }
    }

    pub(crate) fn virtual_path(&self) -> Option<String> {
        let route = self.browser.route;
        match route {
            Route::Collection(_) => Some(format!("{} / {}", Route::Collections.title(&self.lib), route.title(&self.lib))),
            Route::Author(_) => Some(Route::Authors.title(&self.lib).to_owned()),
            Route::Dashboard | Route::Favorites | Route::Collections | Route::Authors | Route::Notes =>
                Some(route.title(&self.lib).to_owned()),
            _ => None,
        }
    }

    // The path on a virtual shelf can be selected and copied. Explicit folder
    // navigation (including drops) still uses the editable path dialog.
    pub(crate) fn focus_location(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.virtual_path() else { return self.edit_path(w, cx); };
        self.navigation.cursor = None;
        self.navigation.outside = None;
        self.navigation.checking += 1;
        self.navigation.address = Entry { draft: path.clone().into(), read_only: true, ..Entry::default() };
        self.menu = Menu::Address;
        self.address.update(cx, |t, cx| {
            t.set_read_only(true);
            t.replace_selection(&path, w, cx);
        });
        self.address.focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    pub(crate) fn focus_folder_address(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.navigation.address;
        if state.location == Some((self.generation, self.browser.route)) && state.draft == self.address.read(cx).content {
            self.navigation.cursor = None;
            state.scroll = ScrollHandle::new();
            state.showing = true;
            self.menu = Menu::Address;
            self.address.focus_handle(cx).focus(w, cx);
            cx.notify();
        } else {
            self.focus_location(w, cx);
            self.address.update(cx, |input, cx| input.move_to(0, w, cx));
        }
    }

    pub(crate) fn address_changed(&mut self, text: SharedString, cx: &mut Context<Self>) {
        let state = &mut self.navigation.address;
        if !state.read_only && text != state.draft {
            state.draft = text;
            state.showing = true;
            self.navigation.cursor = None;
            self.navigation.checking += 1;
            self.form_error = None;
            cx.notify();
        }
    }

    pub(super) fn invalid_address(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let message = interface::tr("존재하지 않거나 유효하지 않은 폴더 경로입니다.");
        self.form_error = None;
        if self.automated {
            self.notice(notice::Tone::Warning, message, cx);
        } else {
            drop(w.prompt(PromptLevel::Warning, interface::tr("경로 오류"), Some(message), &[interface::tr("확인")], cx));
        }
        cx.notify();
    }

    pub(crate) fn folder_address_key(&mut self, key: &str, cmd: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.address.read(cx).marked_range.is_some() { return; }
        match key {
            "l" if cmd => self.focus_location(w, cx),
            "escape" if self.floating_address() => {
                self.menu = Menu::None;
                self.focus.focus(w, cx);
            }
            _ if self.navigation.address.read_only => return,
            "up" | "down" => {
                let len = self.path_history().len();
                let active = self.navigation.cursor;
                let state = &mut self.navigation.address;
                state.showing = true;
                if len > 0 {
                    let index = match (key, active) {
                        ("down", Some(i)) => (i + 1).min(len - 1),
                        ("down", None) => 0,
                        (_, Some(i)) if i > 0 => (i - 1).min(len - 1),
                        _ => len - 1,
                    };
                    self.navigation.cursor = Some(index);
                    crate::style::scroll::reveal_item(&state.scroll, index + 1, w, cx);
                }
            }
            "escape" => {
                self.navigation.address.showing = false;
                self.navigation.address.scroll = ScrollHandle::new();
                self.navigation.cursor = None;
                self.navigation.checking += 1;
            }
            "enter" => {
                if let Some(i) = self.navigation.cursor.take() && let Some(path) = self.path_history().get(i) {
                    self.goto(path.clone(), w, cx);
                } else {
                    self.submit_path(w, cx);
                }
            }
            _ => return,
        }
        cx.notify();
    }

    pub(crate) fn address_field(&self, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let field = self.navigation.address.field.clone();
        let entity = cx.entity_id();
        let input = row().id("folder-address").size_full().cursor_text().text_size(px(interface::size(12.)))
            .child(center().w(px(29.)).flex_none().child(icon("FolderOpen", 16., c.muted)))
            .child(TextInput::padded(&self.address, row().flex_1().min_w_0().h(px(interface::size(26.)))
                .pl(px(10.)).pr(px(if self.navigation.address.read_only { 30. } else { 10. }))))
            .when(!self.navigation.address.read_only, |n| {
                let key = Lettering::workspace(10., 500., c.muted);
                n.child(center().flex_none().h(px(key.size + 6.)).px(px(5.)).mr(px(8.)).rounded(px(3.))
                    .border_1().border_color(rgb(c.line)).bg(rgb(c.bg))
                    .child(shaped_caption(key.shape("Enter", w), key.size)))
            })
            .child(canvas(move |bounds, w, _| {
                if field.replace(Some(bounds)) != Some(bounds) {
                    w.on_next_frame(move |_,cx| cx.notify(entity));
                }
            }, |_,_,_,_| {}).absolute().size_full().top_0().left_0())
            .on_mouse_down(MouseButton::Left, cx.listener(|s,_,w,cx| {
                s.navigation.address.showing = !s.navigation.address.read_only;
                s.address.focus_handle(cx).focus(w, cx);
                cx.notify();
            }))
            .on_mouse_down_out(cx.listener(|s,e: &MouseDownEvent,w,cx| {
                if s.menu != Menu::Address || s.floating_address() { return; }
                let state = &s.navigation.address;
                if state.showing && state.popup.get().is_some_and(|b| b.contains(&e.position)) { return; }
                s.menu = Menu::None;
                if s.address.focus_handle(cx).is_focused(w) { s.focus.focus(w, cx); }
                cx.notify();
            }));
        title_hint(input, self.address.read(cx).content.to_string(), c)
    }

    pub(crate) fn address_history(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let state = &self.navigation.address;
        let Some(field) = state.field.get().filter(|_| state.showing) else { return div(); };
        let field = self.content_bounds(field);
        let history = self.path_history();
        let popup = state.popup.clone();
        // The history is a single scroll container including its padding. A
        // fixed inset would leave the last keyboard-selected row too high.
        let heading = popup::menu_face(12., 650., c.muted);
        let title_height = leading(heading.size, 1.4);
        let name_height = leading(interface::size(13.), 1.4);
        let path_height = leading(interface::size(11.), 1.4);
        let row_height = name_height + path_height + 14.;
        let limit = (self.height - 182.).clamp(42., 388.);
        let overflow = 32. + title_height + row_height * history.len() as f32 > limit;
        let mut items = col().id("address-items").w_full().max_h(px(limit))
            .overflow_y_scroll().p(px(8.)).when(overflow, |v| v.pr(px(18.)))
            .child(row().flex_none().h(px(16. + title_height)).px(px(8.))
                .child(heading.ellipsis(interface::tr("최근 이동 경로").to_owned(), title_height).flex_1()));
        if history.is_empty() {
            let text = popup::menu_face(12., 450., c.muted);
            items = items.child(center().w_full().py(px(13.)).px(px(8.)).flex_none()
                .child(text.centered_lines(interface::tr("최근 이동 경로가 없습니다."), f32::from(field.size.width) - 32., w)));
        }
        let mut edge = title_height + 24.;
        for (i, path) in history.into_iter().enumerate() {
            let hover = BarButton::Context(Menu::Address, "path-hover", i);
            let over = self.bar_hover.amount(hover);
            let active = self.bar_hover.amount(BarButton::Context(Menu::Address, "path-active", i));
            let background = mix(mix(c.card, c.tint, active), c.hover, over);
            let short = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
            let full = path.to_string_lossy().into_owned();
            let name = popup::menu_face(13., 600., mix(c.ink, c.accent, active.max(over)));
            let path_text = popup::menu_face(11., 450., mix(c.muted, c.accent, active.max(over)));
            let height = snapped_height(&mut edge, row_height, w.scale_factor());
            let item = col().id(("address-path", i)).w_full().flex_none().h(px(height)).justify_center().px(px(9.)).gap(px(2.))
                .rounded(px(7.)).cursor_pointer().bg(rgb(background))
                .child(name.ellipsis(short, name_height).w_full().flex_none())
                .child(path_text.ellipsis(full.clone(), path_height).w_full().flex_none())
                .on_mouse_down(MouseButton::Left, |_,w,cx| { w.prevent_default(); cx.stop_propagation(); })
                // A key can select a different path while the pointer stays on this row.
                .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
                .on_hover(cx.listener(move |s, over: &bool, w, cx| {
                    if s.menu != Menu::Address || !s.navigation.address.showing { return; }
                    s.track_bar_hover(hover, *over);
                    if *over && s.navigation.cursor != Some(i) {
                        s.navigation.cursor = Some(i);
                        // Rows moving under a stationary pointer must not interrupt a key or wheel scroll.
                        let scroll = &s.navigation.address.scroll;
                        if !crate::style::scroll::panel_moving(scroll, w, cx) {
                            crate::style::scroll::reveal_item(scroll, i + 1, w, cx);
                        }
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |s,_,w,cx| {
                    s.navigation.cursor = None;
                    s.goto(path.clone(), w, cx);
                }));
            items = items.child(title_hint(item, full, c));
        }
        div().absolute().inset_0().size_full().child(col().id("address-menu").absolute().occlude().left(field.left() - px(1.)).top(field.bottom() + px(7.))
            .w(field.size.width + px(2.)).rounded(c.round(10.).min(px(16.))).bg(rgb(c.card))
            .border_1().border_color(rgb(c.line)).shadow(crate::style::dropdown_shadow()).overflow_hidden()
            .child(self.scroll_region(items, &state.scroll, 77, cx).flex_initial().flex().flex_col())
            .child(canvas(move |bounds,_,_| popup.set(Some(bounds)), |_,_,_,_| {})
                .absolute().size_full().top_0().left_0())
            .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
            .on_hover(cx.listener(|s,over: &bool,_,cx| {
                if !over && s.menu == Menu::Address && s.navigation.cursor.take().is_some() { cx.notify(); }
            })))
    }
}
