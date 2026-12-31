use super::*;

impl Editor {
    pub(super) fn refresh_choices(&mut self,file:Option<&Source>,cx:&App) {
        let Some((key,bulk))=self.picking else {return;};
        let input=self.filter.read(cx);
        if input.marked_range.is_none() && let Some(file)=file {
            self.picks.update(key,&input.content,get(file.values(bulk),key));
        }
    }
}

impl Desk {
    pub(super) fn metadata_option(&self, title: impl interface::Caption, selected: bool, active: bool) -> Div {
        let c = self.c;
        let ink = if selected || active { c.accent } else { c.ink };
        row().min_h(px(interface::size(28.).max(35.))).flex_none().w_full().px(px(10.)).py(px(6.)).gap(px(10.))
            .rounded(px(6.)).when(active, |n| n.bg(rgb(c.hover))).when(selected, |n| n.bg(rgb(c.tint)))
            .child(center().size(px(14.)).flex_none().when(selected, |n| n.child(icon("Check",14.,c.accent))))
            .child(label(title,13.,450.,ink).line_height(px(interface::size(18.))).whitespace_normal().min_w_0().flex_1())
    }

    // Free-form selectors edit the in-memory draft as the query changes.
    // A translated label must not replace its stored value when merely focused.
    pub(super) fn update_custom_choice(&mut self, cx: &App) {
        let state = &self.work.metadata;
        let Some((key,bulk)) = state.picking.filter(|(key,_)|lookup::custom(key)) else { return; };
        let input = state.filter.read(cx);
        if input.marked_range.is_some() { return; }
        let queue = &mut self.work.queues[2];
        let Some(file) = queue.active.and_then(|i|queue.files.get_mut(i)) else { return; };
        let current = get(file.values(bulk), key);
        if input.content.as_ref() != lookup::option_label(key,current) && input.content.trim() != current {
            file.values_mut(bulk).insert(key,input.content.trim().to_owned());
        }
    }

    // A searchable select remains an editable input after Escape or a choice.
    // Only changing the text or pressing Down shows its candidates again.
    pub(super) fn close_metadata_options(&mut self, accept: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some((key, bulk)) = self.work.metadata.picking.filter(|(key, _)| lookup::searchable(key)) else {
            self.dismiss_metadata_picker(accept, w, cx);
            return;
        };
        if accept { self.update_custom_choice(cx); }
        let Some(file) = self.metadata_active() else { return; };
        let value = get(file.values(bulk), key);
        let caption = lookup::option_label(key, value).to_owned();
        let state = &mut self.work.metadata;
        if state.filter.read(cx).content.as_ref() != caption {
            state.filter.update(cx, |input, cx| input.set(&caption, w, cx));
        }
        state.picks.collapsed = Some(state.filter.read(cx).content.clone());
        self.menu = Menu::None;
        state.filter.focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    pub(super) fn sync_metadata_options(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.work.metadata;
        let Some(caption) = &state.picks.collapsed else { return; };
        let queue = &self.work.queues[2];
        let file = queue.active.and_then(|i| queue.files.get(i));
        if self.work.tab != Tab::Metadata || self.menu != Menu::None || !state.filter.focus_handle(cx).is_focused(w)
            || state.bound.as_ref() != file.map(|f| &f.path) {
            if let Some((key, bulk)) = state.picking.take() && let Some(file) = file
                && state.bound.as_ref() == Some(&file.path) {
                state.history.remember(key, get(file.values(bulk), key));
            }
            state.picks.collapsed = None;
            state.lookup.cancel();
        } else if &state.filter.read(cx).content != caption && state.filter.read(cx).marked_range.is_none() {
            state.picks.collapsed = None;
            self.update_custom_choice(cx);
            self.menu = Menu::MetaPick;
            cx.notify();
        }
    }

    fn finish_metadata_picker(&mut self, accept: bool, advance: Option<bool>, w: &mut Window, cx: &mut Context<Self>) {
        if accept { self.update_custom_choice(cx); }
        let state = &mut self.work.metadata;
        let Some((key, bulk)) = state.picking.take() else { return; };
        state.picks.collapsed = None;
        state.lookup.cancel();
        self.menu = Menu::None;
        let queue = &mut self.work.queues[2];
        let Some(file) = queue.active.and_then(|i| queue.files.get_mut(i)) else { return; };
        state.history.remember(key,get(file.values(bulk),key));
        let path = file.path.clone();
        let target = file.media().sections().iter().enumerate().find_map(|(j,(_,fields))|
            fields.iter().position(|&k| k == key).map(|i| j*200 + i*2 + usize::from(bulk)));
        // In SearchableSelect a forward Tab targets the first option. Blur
        // unmounts that button, leaving the next Tab relative to the input.
        if advance == Some(false) && lookup::searchable(key) && !state.picks.visible.is_empty()
            && let Some(index) = target {
            let position = cx.focus_handle();
            position.focus(w, cx);
            state.picks.after_options = Some((index, position));
            cx.notify();
            return;
        }
        self.focus.focus(w,cx);
        if let Some(index) = target {
            cx.on_next_frame(w,move |s,w,cx| {
                if s.menu == Menu::None && s.work.tab == Tab::Metadata && s.focus.is_focused(w)
                    && s.work.metadata.editing.is_none() && s.metadata_active().is_some_and(|file| file.path == path) {
                    s.focus_metadata_select(index,advance,w,cx);
                }
            });
        }
        cx.notify();
    }

    pub(super) fn dismiss_metadata_picker(&mut self, accept: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.finish_metadata_picker(accept,None,w,cx);
    }

    pub(super) fn metadata_option_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let state = &self.work.metadata;
        let Some((key,_)) = state.picking else { return true; };
        if state.filter.read(cx).marked_range.is_some() { return true; }
        // Enter can arrive before the next frame following an IME commit.
        self.update_custom_choice(cx);
        let q=&self.work.queues[2];
        self.work.metadata.refresh_choices(q.active.and_then(|i|q.files.get(i)),cx);
        let state=&self.work.metadata;
        let mods = event.keystroke.modifiers;
        let current = state.picks.cursor;
        let editing = lookup::searchable(key);
        match event.keystroke.key.as_str() {
            "up" => self.work.metadata.picks.focus(current.saturating_sub(1)),
            "down" => self.work.metadata.picks.focus(current + 1),
            "home" if !editing => self.work.metadata.picks.focus(0),
            "end" if !editing => self.work.metadata.picks.focus(usize::MAX),
            "pageup" if !editing => self.work.metadata.picks.focus(current.saturating_sub(10)),
            "pagedown" if !editing => self.work.metadata.picks.focus(current + 10),
            "escape" => self.close_metadata_options(true,w,cx),
            "tab" => self.finish_metadata_picker(true,Some(mods.shift),w,cx),
            "space" if editing => return true,
            "enter" | "space" if !event.is_held => {
                if let Some(&index) = state.picks.visible.get(current) {
                    let value = state.picks.choices[index].clone();
                    self.metadata_pick(&value,w,cx);
                }
            }
            _ => return true,
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
        true
    }

    fn metadata_candidates(&self, key: Key, bulk: bool, max_height: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let state = &self.work.metadata;
        let count = state.picks.visible.len();
        if count == 0 {
            let title = if state.lookup.pending { "불러오는 중…" } else if !state.picks.error.is_empty() {
                state.picks.error.as_str()
            } else { "No Data" };
            return label(title.to_owned(),12.,800.,c.muted).w_full().px(px(8.)).py(px(7.));
        }
        let height = interface::size(28.).max(35.);
        let rows = uniform_list("meta-options", count, cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
            let options = &s.work.metadata.picks;
            let selected = s.metadata_active().map(|file| get(file.values(bulk),key)).unwrap_or_default();
            range.filter_map(|i| {
                let index = *options.visible.get(i)?;
                let value = options.choices.get(index)?.clone();
                let caption = lookup::option_label(key, &value);
                let text = if caption.is_empty() && lookup::searchable(key) { "-" } else { caption };
                let node = s.metadata_option(text.to_owned(), selected == value, options.cursor == i)
                    .h(px(height)).overflow_hidden();
                Some(node.id(("meta-option",i)).cursor_pointer()
                    .when(selected != value, |n|n.hover(move |n|n.bg(rgb(c.hover)).text_color(rgb(c.accent))))
                    .on_mouse_down(MouseButton::Left,cx.listener(move |s,_,w,cx| {
                        w.prevent_default();
                        cx.stop_propagation();
                        s.metadata_pick(&value,w,cx);
                    })))
            }).collect::<Vec<_>>()
        })).track_scroll(&state.picks.scroll).w_full().h(px((count as f32 * height).min(max_height)));
        col().w_full().child(rows)
    }

    pub(crate) fn metadata_select_window(&mut self, _w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let menu = self.menu;
        let nested = menu == Menu::MetaSources && self.discovery_present();
        let mut layer = div().absolute().inset_0().size_full().when(nested, |n| n.occlude());
        let max_height = 420f32.min(self.height-32.);
        let (anchor, width, content, estimated) = if menu == Menu::MetaPick {
            let state = &self.work.metadata;
            let Some((key, bulk)) = state.picking else { return layer; };
            let Some(anchor) = state.picks.anchor.get() else { return layer; };
            let max = if lookup::searchable(key) { (self.height * 0.36).min(320.) } else { max_height };
            let count = state.picks.visible.len().max(1);
            let estimated = (count as f32 * interface::size(28.).max(35.) + 12.).min(max);
            (anchor, anchor.size.width, self.metadata_candidates(key,bulk,max-12.,cx), estimated)
        } else if menu == Menu::MetaPictures {
            let anchor = self.keys.anchor().unwrap_or_else(|| Bounds::new(self.popup_origin, size(px(330.),px(0.))));
            let (content, count) = self.epub_picture_options(max_height-12.,cx);
            let estimated = (count as f32 * interface::size(28.).max(35.) + 12.).min(max_height);
            let width = anchor.size.width.max(px(236.)).min(px(520f32.min(self.width-20.)));
            (anchor, width, content, estimated)
        } else {
            let anchor = self.keys.anchor().unwrap_or_else(|| Bounds::new(self.popup_origin, size(px(145.), px(0.))));
            let width = anchor.size.width.max(px(interface::size(151.))).min(px(self.width - 20.));
            let content = self.controls(keyboard::Area::Options, |s| s.metadata_source_options(cx));
            let options = col().id("metadata-selector").max_h(px(max_height-12.)).w_full().overflow_y_scroll()
                .track_scroll(&self.keys.scroll).child(content);
            (anchor, width, col().w_full().child(options), max_height)
        };
        let pane = card(c).w(width).p(px(5.)).rounded(c.round(10.).min(px(16.)))
            .border_color(rgb(c.edge)).shadow(dropdown_shadow()).bg(rgb(c.card)).occlude().child(content)
            .on_mouse_down_out(cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                if s.menu != menu || !nested && anchor.contains(&e.position) { return; }
                if menu == Menu::MetaPick { s.dismiss_metadata_picker(true,w,cx); }
                else if menu == Menu::MetaPictures { s.close_epub_images(w,cx); }
                else { s.close_discovery(w,cx); }
            }));
        if menu == Menu::MetaPick && self.work.metadata.picking.is_some_and(|(key, _)| lookup::searchable(key)) {
            // Search suggestions belong to the scrolling form. Keep the search
            // toolbar and save buttons visible when the input is near an edge.
            let view = self.work.metadata.scroll.bounds();
            let viewport = div().relative().w(view.size.width).h(view.size.height).overflow_hidden()
                .child(pane.absolute().left(anchor.left() - view.left()).top(anchor.bottom() - view.top() + px(4.)));
            return layer.child(anchored().position(view.origin).child(viewport));
        }
        let (room, below) = self.room_around(anchor);
        let above = menu != Menu::MetaSources && px(estimated + 8.) > below && room > below;
        let attach = if above {
            anchored().anchor(Anchor::BottomLeft).attach(anchor, Anchor::TopLeft).offset(point(px(0.),px(-4.)))
        } else {
            anchored().attach(anchor,Anchor::BottomLeft).offset(point(px(0.),px(4.)))
        };
        layer = layer.child(attach.snap_to_window_with_margin(self.popup_margin(8.)).child(pane));
        layer
    }
}
