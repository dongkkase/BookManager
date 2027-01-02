//! Recent search commands use the menu buttons without rewriting the input.
use super::*;

impl Desk {
    pub(crate) fn query_field(&self)->&Entity<TextInput> {
        if self.browser.route==Route::Notes && self.notebook.feed {&self.notebook.search}
        else {&self.search}
    }

    pub(crate) fn query_history_open(&self) -> bool {
        self.menu == Menu::Search || self.keys.context_queries.is_some()
    }

    fn close_query_history(&mut self) {
        if self.menu == Menu::Search { self.menu = Menu::None; }
        self.keys.context_queries = None;
    }

    // The history can be behind a still-open shelf menu. Its rows and
    // scroll position must not replace the menu's keyboard targets.
    fn query_options(&self) -> &Group {
        if self.keys.context_queries.is_some() {
            &self.keys.groups[Area::ContextQueries as usize]
        } else { self.keys.options() }
    }

    pub(crate) fn query_scroll(&self) -> &ScrollHandle {
        self.keys.context_queries.as_ref().unwrap_or(&self.keys.scroll)
    }

    fn reveal_query(&self, w: &Window, cx: &mut App) {
        let Some(active) = self.query_options().active(w) else { return; };
        if active.name() == "clear-searches" { return; }
        if let Some(rect) = active.bounds.get() {
            let scroll = self.query_scroll();
            let before = scroll.offset();
            dialog::reveal_navigation(scroll, rect);
            crate::style::scroll::reveal(scroll, before, w, cx);
        }
    }

    fn focus_query(&mut self,index:Option<usize>,w:&mut Window,cx:&mut Context<Self>) {
        let button=index.and_then(|i|self.query_options().entries.iter()
            .find(|b|b.id==ElementId::named_usize("option",i)));
        if let Some(button)=button {
            button.focus.focus(w,cx);
            self.reveal_query(w, cx);
        } else {
            self.query_field().focus_handle(cx).focus(w,cx);
        }
        cx.notify();
    }

    pub(crate) fn query_arrow(&mut self, down: bool, shift: bool, w: &mut Window, cx: &mut Context<Self>) {
        if down && !self.lib.searches.is_empty() {
            self.begin_query_history(w, cx);
        } else {
            self.query_field().update(cx, |field, cx| field.vertical(down, shift, w, cx));
        }
        w.prevent_default();
        cx.stop_propagation();
    }

    pub(crate) fn begin_query_history(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.lib.searches.is_empty() {return;}
        if self.query_history_open() {
            self.focus_query(Some(0),w,cx);
        } else {
            self.start_search(w,cx);
            cx.on_next_frame(w,|s,w,cx| {
                if s.query_history_open() && s.query_field().focus_handle(cx).is_focused(w) {
                    s.focus_query(Some(0),w,cx);
                }
            });
        }
    }

    fn query_tab(&mut self, back: bool, w: &mut Window, cx: &mut Context<Self>) {
        let field = self.query_field().focus_handle(cx);
        let mut order = Vec::new();
        let controls = &self.keys.groups[Area::Toolbar as usize].entries;
        for b in controls {
            match b.name() {
                "search-go" | "notes-search" => {
                    order.push(b.focus.clone());
                    order.push(field.clone());
                }
                "search-clear" | "clear-note-query" | "search-history" => order.push(b.focus.clone()),
                _ => {}
            }
        }
        let before_list = order.len();
        order.extend(self.query_options().entries.iter().map(|b| b.focus.clone()));
        if let Some(i) = order.iter().position(|b| b.is_focused(w))
            && let Some(to) = i.checked_add_signed(if back { -1 } else { 1 }).filter(|&n| n < order.len()) {
            order[to].focus(w, cx);
            if field.is_focused(w) {
                self.query_field().update(cx, |field, cx| field.highlight_all(w, cx));
            }
            if to >= before_list { self.reveal_query(w, cx); }
        } else {
            self.close_query_history();
            if !back && before_list > 0 { order[before_list - 1].focus(w, cx); }
            self.workspace_tab(back, w, cx);
        }
    }

    pub(super) fn query_history_key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let key=e.keystroke.key.as_str();
        let m=e.keystroke.modifiers;
        if self.query_field().read(cx).marked_range.is_some() { return false; }
        let active=self.query_options().active(w);
        // History buttons navigate by event.key, even with a modifier held.
        // The input keeps its native editing shortcuts.
        let row_arrow = matches!(key, "up" | "down") && (active.is_some()
            || key == "down" && self.keys.active(w).is_some_and(|b| b.name() == "search-history"));
        if (m.platform || m.control || m.alt) && !row_arrow {
            if key=="f" && !m.alt {
                self.focus_query(None,w,cx);
                cx.stop_propagation();
                return true;
            }
            return active.is_some();
        }
        let at=active.and_then(|b| {
            if let ElementId::NamedInteger(name,i)=&b.id && matches!(name.as_ref(),"option"|"remove-search") {
                Some(*i as usize)
            } else {None}
        });
        match key {
            "escape"=>{
                self.close_query_history();
                self.focus_query(None,w,cx);
            }
            "down"|"up" if active.is_some()=>{
                let target=if let Some(i)=at {
                    i.checked_add_signed(if key=="down" {1} else {-1})
                } else {
                    (key=="down").then_some(0)
                };
                self.focus_query(target,w,cx);
            }
            "home" | "end" | "pageup" | "pagedown" if at.is_some() && !m.shift => {
                Self::scroll_area_key(self.query_scroll(), key, w, cx);
            }
            "tab" => self.query_tab(m.shift, w, cx),
            "down" if self.keys.active(w).is_some_and(|b| b.name()=="search-history") => {
                self.focus_query(Some(0), w, cx);
            }
            _ if active.is_some()=>{}
            _=>return false,
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}

impl Desk {
    pub(crate) fn submit_query(&mut self, query: String, w: &mut Window, cx: &mut Context<Self>) {
        self.apply_search(query, w, cx);
        self.query_field().focus_handle(cx).focus(w, cx);
    }

    pub(crate) fn toggle_query_history(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.menu = if self.menu == Menu::Search { Menu::None } else { Menu::Search };
        if let Some(trigger) = self.keys.groups[Area::Toolbar as usize].entries.iter().find(|b| b.name() == "search-history") {
            trigger.focus.focus(w, cx);
        }
        cx.notify();
    }

    pub(crate) fn query_focused(&self, w: &Window, cx: &Context<Self>) -> bool {
        self.query_history_open() || matches!(self.menu, Menu::Scope | Menu::Target)
            || self.query_field().focus_handle(cx).is_focused(w)
            || (0..2).any(|i: usize| buttons::was_focused(("search-scope", i), w))
            || ["search-clear", "search-go", "search-history", "search-db", "notes-search", "clear-note-query"]
                .into_iter().any(|id| buttons::was_focused(id, w))
    }

    pub(crate) fn query_button(&self, name: &'static str, icon_name: &'static str, width: f32,
        cx: &Context<Self>, action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static) -> Stateful<Div> {
        let key = shell::BarButton::Browse(name, 0);
        let (ink, background) = self.bar_colors(key, false);
        let button = center().flex_none().w(px(width)).h(px(footer_hit().max(28.))).rounded(px(6.))
            .bg(background).child(icon(icon_name, if icon_name == "X" { 15. } else { 16. }, ink));
        let button = self.bar_button(click(button, name.into(), cx, action), key, cx);
        match name {
            "search-history" => title_hint(button, "최근 검색어", self.c),
            "search-clear" | "clear-note-query" => title_hint(button, "검색 지우기", self.c),
            _ => title_hint(button, format!("{} (Enter)", interface::tr("검색")), self.c),
        }
    }

    pub(crate) fn query_form(&self, form: Div, cx: &Context<Self>) -> Div {
        let bounds = self.find.query_bounds.clone();
        let opened = self.query_history_open();
        let entity = cx.entity_id();
        form.relative().child(canvas(move |rect,w,_| {
            if bounds.replace(Some(rect)) != Some(rect) && opened {
                w.on_next_frame(move |_,cx| cx.notify(entity));
            }
        }, |_,_,_,_| {}).absolute().inset_0().size_full())
    }

    fn remove_query(&mut self, index: Option<usize>, w: &mut Window, cx: &mut Context<Self>) {
        let values = if let Some(i) = index {
            let Some(value) = self.lib.searches.get(i) else { return; };
            vec![value.clone()]
        } else { self.lib.searches.clone() };
        self.focus_query(None, w, cx);
        self.edit_history(shared::recents::Edit::forget(values), cx);
        cx.on_next_frame(w, move |s,w,cx| {
            if s.query_history_open() && s.query_field().focus_handle(cx).is_focused(w) {
                let next = s.lib.searches.len().checked_sub(1).map(|last| index.unwrap_or(0).min(last));
                s.focus_query(next, w, cx);
            }
        });
    }

    pub(crate) fn query_history(&mut self, w: &Window, cx: &Context<Self>) -> Div {
        let Some(field) = self.find.query_bounds.get() else { return div(); };
        let c = self.c;
        let area = if self.keys.context_queries.is_some() { Area::ContextQueries } else { Area::Options };
        let content = self.controls(area, |s| s.recent_queries(w, cx));
        let width = if self.browser.route == Route::Notes && self.notebook.feed {
            px((self.width - self.left() - 40.).clamp(1., 320.))
        } else { field.size.width.min(px(320.)) };
        let pane = col().id("query-history").w(width).occlude()
            .rounded(px(10.)).p(px(6.)).bg(rgb(c.card)).border_1().border_color(rgb(c.line))
            .shadow(c.floating_shadow()).child(content)
            .on_mouse_down_out(cx.listener(move |s,e: &MouseDownEvent,w,cx| {
                if s.query_history_open() && !field.contains(&e.position) {
                    let active = s.query_options().active(w).is_some();
                    s.close_query_history();
                    if active || s.query_field().focus_handle(cx).is_focused(w) {
                        s.focus.focus(w,cx);
                    }
                    cx.notify();
                }
            }));
        div().absolute().inset_0().size_full().child(anchored().anchor(Anchor::TopRight)
            .attach(field, Anchor::BottomRight).offset(point(px(0.), px(6.)))
            .snap_to_window_with_margin(self.popup_margin(8.)).child(pane))
    }

    pub(crate) fn query_button_at(&self, position: Point<Pixels>) -> Option<shell::BarButton> {
        if !self.query_history_open() { return None; }
        let scroll = self.query_scroll();
        let in_list = scroll.bounds().contains(&position);
        let button = self.query_options().entries.iter().find(|button| {
            (in_list || button.name() == "clear-searches")
                && button.bounds.get().is_some_and(|r| r.contains(&position))
        })?;
        Self::query_button_key(button)
    }

    pub(crate) fn query_button_focus(&self, w: &Window) -> Option<shell::BarButton> {
        let button = self.query_options().active(w)?;
        if !self.keys.focus_visible(&button.focus, w) { return None; }
        Self::query_button_key(button)
    }

    fn query_button_key(button: &Button) -> Option<shell::BarButton> {
        let (name, index) = match &button.id {
            ElementId::NamedInteger(name, i) if name == "option" => ("option", *i as usize),
            ElementId::NamedInteger(name, i) if name == "remove-search" => ("remove-search", *i as usize),
            _ if button.name() == "clear-searches" => ("clear-searches", 0),
            _ => return None,
        };
        Some(shell::BarButton::Context(Menu::Search, name, index))
    }

    fn recent_queries(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let count = self.lib.searches.len();
        let hit = footer_hit().max(28.);
        let key = |name, index| shell::BarButton::Context(Menu::Search, name, index);
        let bg = |button, color| rgb(mix(c.card, color, self.bar_hover.amount(button)));
        let danger = mix(c.card, c.danger, 0.11);
        let title = Lettering::listing(12., 600., c.muted);
        let heading = title.shape(interface::tr("최근 검색어"), w);
        let count_text = Lettering::workspace(11., 450., c.muted).shape(&format!("{count}/20"), w);
        let height = leading(title.size, 1.44);
        let mut head = row().w_full().flex_none().pl(px(10.)).pr(px(5.)).pt(px(2.)).pb(px(5.)).gap(px(7.))
            .child(title.ellipsis(interface::tr("최근 검색어").to_owned(), height).w(heading.width.ceil()))
            .child(shaped_caption(count_text, height)).child(grow());
        if count > 0 {
            let clear = key("clear-searches", 0);
            let text = Lettering::workspace(12., 400., c.danger).shape(interface::clear_searches(), w);
            let node = center().flex_none().min_h(px(hit)).px(px(7.)).rounded(px(6.)).bg(bg(clear, danger))
                .child(shaped_caption(text, leading(title.size, 1.25)));
            let clear_all = click(node, "clear-searches".into(), cx, |s,w,cx| s.remove_query(None, w, cx))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default());
            head = head.child(self.bar_button(clear_all, clear, cx));
        }
        let body = col().w_full().flex_none().child(head);
        if count == 0 {
            return body.child(line("최근 검색어가 없습니다.", 13., 500., c.muted).py(px(16.)).px(px(10.)));
        }
        let limit = (self.height * 0.45).min(320.);
        let text = Lettering::workspace(13., 400., c.ink);
        let row_h = (leading(text.size, 1.25) + 18.).max(hit);
        let overflow = row_h * count as f32 > limit;
        let mut edge = 0.;
        let scroll = self.query_scroll();
        let mut list = col().id("recent-queries").w_full().max_h(px(limit)).overflow_y_scroll()
            .when(overflow, |n| n.pr(px(10.))).smooth_scroll(scroll)
            .on_scroll(cx.listener(|_,_,_,cx| cx.notify()));
        for (i, query) in self.lib.searches.iter().enumerate() {
            let choose = key("option", i);
            let remove = key("remove-search", i);
            let value = query.clone();
            let height = snapped_height(&mut edge, row_h, w.scale_factor());
            let option = row().flex_1().min_w_0().h(px(height)).px(px(10.)).gap(px(10.)).rounded(px(6.))
                .bg(bg(choose, c.hover)).child(icon("History", 16., c.muted))
                .child(text.ellipsis(query.clone(), height).flex_1());
            let delete = center().w(px(28.)).h(px(hit)).mr(px(5.)).flex_none().rounded(px(6.))
                .bg(bg(remove, danger)).child(icon("X", 15., c.danger));
            let choice = click(option, ("option", i).into(), cx, move |s,w,cx| s.submit_query(value.clone(), w, cx));
            let delete = click(delete, ("remove-search", i).into(), cx, move |s,w,cx| s.remove_query(Some(i), w, cx))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default());
            list = list.child(row().w_full().flex_none().gap(px(2.))
                .child(title_hint(self.bar_button(choice, choose, cx), query.clone(), c))
                .child(title_hint(self.bar_button(delete, remove, cx), "검색 기록 삭제", c)));
        }
        body.child(div().relative().w_full().child(list)
            .when(overflow, |n| n.child(self.scroll_thumb(scroll, limit, 76, cx))))
    }
}
