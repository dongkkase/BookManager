//! The bottom row belongs to the visible shelf. A jump scrolls the list
//! without changing its selection, the open details, or keyboard focus.
use super::*;

fn scale_limit(view: View) -> f32 {
    if view == View::Table { 100. } else { 150. }
}

impl Desk {
    fn set_item_scale(&mut self, value: f32, cx: &mut Context<Self>) {
        let view = self.browser.view;
        let scale = value.round().clamp(10., scale_limit(view));
        if self.scales[view as usize] == scale { return; }
        self.scales[view as usize] = scale;
        if view == View::Grid {
            self.thumb_size = (72. + scale * 0.52 + (scale - 75.).max(0.)).round();
        }
        // Keep the previous row geometry until library_view has measured the new scale.
        cx.notify();
    }

    pub(crate) fn scale_from_pointer(&mut self, x: f32, start: f32, span: f32, cx: &mut Context<Self>) {
        let t = ((x - start) / span.max(1.)).clamp(0., 1.);
        self.set_item_scale(10. + t * (scale_limit(self.browser.view) - 10.), cx);
    }

    pub(crate) fn scale_key(&mut self, key: &str, w: &Window, cx: &mut Context<Self>) -> bool {
        if !self.item_scale_focused(w) { return false; }
        let at = self.scales[self.browser.view as usize];
        let max = scale_limit(self.browser.view);
        let value = match key {
            "left" | "down" => at - 1.,
            "right" | "up" => at + 1.,
            "pageup" => at + (max - 10.) / 10.,
            "pagedown" => at - (max - 10.) / 10.,
            "home" => 10.,
            "end" => max,
            _ => return false,
        };
        self.set_item_scale(value, cx);
        true
    }

    fn item_size_slider(&self, width: f32, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let view = self.browser.view;
        let t = (self.scales[view as usize] - 10.) / (scale_limit(view) - 10.);
        let key = BarButton::Browse("item-scale", 0);
        let active = self.item_scale_focused(w) || matches!(self.drag, Some(Drag::Zoom(..)));
        let ink = if active { mix(c.accent, c.ink, 0.24) } else { mix(c.accent, c.ink, self.bar_hover.amount(key) * 0.15) };
        let track = row().relative().h(px(4.)).w_full()
            .child(div().absolute().size_full().rounded_full().bg(rgb(mix(c.card, c.line, 0.52)))
                .border_1().border_color(rgb(mix(c.line, c.muted, 0.34))))
            .child(div().absolute().left_0().h(px(4.)).w(relative(t)).rounded_full().bg(rgb(ink)))
            .child(dot(15., ink).absolute().top(px(-5.5)).left(relative(t)).ml(px(-15. * t)));
        let node = center().w(px(width)).min_w(px(20.)).h(px(24.)).cursor_pointer().child(track);
        let slider = keyboard::focusable(node, "item-scale", cx)
            .on_mouse_down(MouseButton::Left, cx.listener(|s, e: &MouseDownEvent, w, cx| {
                let Some(bounds) = s.focus_item_scale(w, cx) else { return; };
                let start = f32::from(bounds.left()) + 7.5;
                let span = f32::from(bounds.size.width) - 15.;
                s.drag = Some(Drag::Zoom(start, span));
                s.scale_from_pointer(f32::from(e.position.x), start, span, cx);
                cx.stop_propagation();
                cx.notify();
            }));
        self.bar_button(slider, key, cx)
    }

    fn jump_button(&self, last: bool, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let (name, symbol) = if last { ("last-item", "ChevronDown") } else { ("first-item", "ChevronUp") };
        let key = BarButton::Browse(name, 0);
        let t = self.bar_hover.amount(key);
        let node = center().w(px(25.)).h(px(23.)).flex_none().rounded(px(4.))
            .bg(rgba((c.hover << 8) | (255. * t).round() as u32)).child(icon(symbol, 15., c.muted));
        let button = click(node, name, cx, move |s, w, cx| {
            s.jump_to(if last { s.browser.entries.len().saturating_sub(1) } else { 0 }, w, cx);
        });
        let index = if last { self.browser.entries.len() } else { 1 };
        title_hint(self.bar_button(button, key, cx), format!("{} {}", interface::tr("항목 이동"), number(index)), c)
    }

    fn jump_controls(&self, width: f32, caption: Option<ShapedLine>, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let font = interface::size(11.);
        let focused = self.jump.focus_handle(cx).is_focused(w);
        let field = row().relative().flex_none().w(px(font * if width <= 700. { 5. } else { 6. }))
            .h(px(interface::size(28.).max(28.))).px(px(4.)).border_1().border_color(rgb(c.line)).bg(rgb(c.card))
            .rounded(px(6.)).text_size(px(font)).font(interface::ui_font(550.)).text_color(rgb(c.ink))
            .when(focused, |n| n.child(div().absolute().inset(px(-5.)).rounded(px(10.))
                .border_2().border_color(rgb(c.accent))));
        let field = TextInput::padded(&self.jump, field);
        row().gap(px(4.)).flex_none().child(self.jump_button(false, cx))
            .when_some(caption, |n, line| n.child(shaped_caption(line, leading(font, 1.35))))
            .child(field).child(self.jump_button(true, cx))
    }

    fn status_totals(&self, w: &Window, available: f32, slider: f32) -> (Div, f32, bool) {
        let c = self.c;
        let b = &self.browser;
        if matches!(b.route, Route::Authors | Route::Author(_)) {
            let counts = interface::translated!("저자 {}명 · 도서 {}권", number(self.lib.authors.len()), number(self.lib.authored_books));
            return (line(counts, 11., 500., c.muted).max_w(px(available.max(1.))), 0., false);
        }
        let mut totals = if b.folders == 0 { String::new() } else {
            format!("{} · ", interface::directory_totals(b.folders))
        };
        use crate::columns::disk::TotalState;
        match b.total_state {
            TotalState::Ready => totals.push_str(&interface::translated!("파일 {}개 · {}", number(b.files), bytes(b.total))),
            TotalState::Pending => totals.push_str(interface::tr("파일 수와 용량 집계 중…")),
            TotalState::Unavailable => totals.push_str(interface::tr("파일 수와 용량 확인 불가")),
        }
        let face = Lettering::workspace(11., 500., c.muted);
        let height = leading(face.size, 1.35);
        let chosen = (!b.selection.indices.is_empty()).then(|| {
            let size = if b.selection.unknown_sizes > 0 { "—".to_owned() } else { bytes(b.selection.bytes) };
            interface::translated!("선택 용량 {}", size)
        });
        let joined = chosen.as_ref().map_or_else(|| totals.clone(), |chosen| format!("{totals} · {chosen}"));
        // Like the two shrinkable flex children, split the deficit in proportion
        // to their unwrapped widths before wrapping the selected byte count.
        // The separator occupies the one-em column gap, and vanishes on wrap.
        let totals = face.localized(&totals, w);
        let chosen = chosen.map(|s| face.localized(&s, w));
        let natural = f32::from(totals.width) + chosen.as_ref().map_or(0., |line| face.size + f32::from(line.width));
        let scale = (available / (natural + slider).max(1.)).clamp(0., 1.);
        let slider = if slider > 0. { (slider * scale).max(20.) } else { 0. };
        let room = (available - slider).max(1.);
        let part = |line: ShapedLine| {
            let text = if line.width < px(room + 1.) { line } else { face.truncate(&line.text, px(room), w) };
            shaped_caption(text, height)
        };
        let wrapped = chosen.is_some() && natural > room;
        let node = match chosen {
            Some(s) if wrapped => col().w(px(room)).child(part(totals)).child(part(s)),
            Some(s) => row().child(part(totals))
                .child(center().w(px(face.size)).child(shaped_caption(face.localized("·", w), height)))
                .child(part(s)),
            None => part(totals),
        };
        let info = title_hint(node.relative().id("shelf-totals"), joined, c);
        (div().min_w_0().max_w(px(room)).child(info), slider, wrapped)
    }

    fn show_jump(&self, width: f32) -> bool {
        self.browser.entries.len() >= 2 && width > 450.
            && !matches!(self.browser.route, Route::Authors | Route::Author(_))
    }

    pub(crate) fn status_bar_height(&self) -> f32 {
        let control = if self.show_jump(self.browse_width()) { header_hit() } else { footer_hit() };
        if !self.browser.entries.is_empty() && self.scanning_folder().is_some() {
            let font = interface::size(11.);
            let progress = font + 3. + (leading(font, 1.25) + 6.).max(24.);
            return if self.browse_width() <= 640. { progress + control + 11. } else { (progress + 7.).max(46.) };
        }
        let totals = if self.status_wrapped && !self.browser.selection.indices.is_empty() {
            (2. * leading(interface::size(11.), 1.35)).round()
        } else { 0. };
        (control.max(totals) + 7.).max(46.)
    }

    pub(crate) fn status_bar(&mut self, w: &Window, cx: &Context<Self>) -> Div {
        let width = self.browse_width();
        let c = self.c;
        let b = &self.browser;
        let authors = matches!(b.route, Route::Authors | Route::Author(_));
        let selected = b.selection.indices.len();
        let compact = width <= 700.;
        let gap = if compact { 4. } else { 10. };
        let pad = if compact { 10. } else { f32::from(self.browse_padding()) };
        let inner = width - 2. * pad;
        let bottom = !self.right_detail && self.has_detail_panel();
        let select = !authors && !b.entries.is_empty() && (width > 320. || selected > 0);
        let select_all = ["전체 선택", "Select all", "すべて選択"][interface::current()];
        let text = if selected == 0 { select_all.to_owned() } else { interface::translated!("{}개 선택", number(selected)) };
        let weight = if selected > 0 { 660. } else { 540. };
        let choice = Lettering::workspace(11., weight, if selected > 0 { c.accent } else { c.muted });
        let caption = select.then(|| choice.localized(&text, w));
        let selection_width = caption.as_ref().map_or(0., |line| f32::from(line.width) + if selected > 0 { 27. } else { 10. });
        let hint = if self.right_detail { "상세 패널을 하단에 표시" } else { "상세 패널을 우측에 표시" };
        let position = self.detail_button("toggle-side", if self.right_detail { "PanelBottom" } else { "PanelRight" },
            false, cx, |s, _, _| s.toggle_right());
        let mut bar = row().w_full().flex_none().gap(px(gap)).px(px(pad))
            .bg(c.surface(c.bg)).border_t_1().border_color(rgb(c.line))
            .child(explain(position, hint, c));
        // The center of the bottom layout must remain free for the edge button.
        let left = if bottom { inner * 0.5 - 24. } else { inner };
        let available = left - 30. - selection_width - gap * if select { 3. } else { 2. };
        let jump = self.show_jump(width);
        let slider = if compact { 72. } else { (self.width * 0.09).clamp(72., 120.) };
        let jump_caption = (jump && width > 850.).then(|| {
            Lettering::workspace(11., 500., c.muted).localized(interface::tr("항목 이동"), w)
        });
        let jump_width = if !jump { 0. } else {
            58. + interface::size(11.) * if compact { 5. } else { 6. } + gap
                + if compact { 0. } else { 8. }
                + jump_caption.as_ref().map_or(0., |line| f32::from(line.width) + 4.)
        };
        let right = if bottom { inner * 0.5 - 24. } else { available };
        let slider = slider.min((right - jump_width).max(20.));
        let room = if bottom || authors { available } else { available - jump_width };
        let scanning = self.scanning_folder().is_some();
        let split = scanning && !b.entries.is_empty() && width <= 640.;
        let notice = if scanning && b.entries.is_empty() {
            Some(div())
        } else if scanning {
            Some(self.folder_scan_feedback(true, w, cx))
        } else if !b.entries.is_empty() && let Some(issue) = self.folder_issue() {
            let retry = click(chip("RefreshCw", "새로고침", c), "directory-retry", cx,
                move |s, w, cx| s.refresh_directory(issue.id, w, cx));
            let label = line(issue.title, 12., 600., c.muted).min_w_0().id("scan-issue");
            Some(row().gap(px(6.)).child(title_hint(label, issue.detail, c)).child(retry))
        } else { None };
        let (info, slider_width, wrapped) = if let Some(notice) = notice {
            let size = if bottom || split { slider } else { slider.min((room - 150.).max(20.)) };
            let limit = if bottom { room } else { room - size };
            let info = if split { notice.w(px((inner - 30. - gap).max(1.))).flex_none() } else { notice.max_w(px(limit.max(1.))) };
            (info, size, false)
        } else {
            let (info, size, wrapped) = self.status_totals(w, room, if bottom { 0. } else { slider });
            (info, if bottom { slider } else { size }, wrapped)
        };
        self.status_wrapped = wrapped;
        bar = bar.h(px(self.status_bar_height())).when(split, |bar| bar.flex_wrap()).child(info);
        if let Some(caption) = caption {
            let key = BarButton::Browse("select-all", 0);
            let t = self.bar_hover.amount(key);
            let height = leading(choice.size, 1.2);
            let button = center().flex_none().gap(px(4.)).h(px((height + 4.).max(23.))).px(px(5.)).rounded(px(4.))
                .bg(if selected > 0 { rgb(c.tint) } else { rgba((c.hover << 8) | (255. * t).round() as u32) })
                .child(shaped_caption(caption, height))
                .when(selected > 0, |n| n.child(icon("X", 13., c.accent)));
            let button = click(button, "select-all", cx, move |s, w, cx| {
                if selected > 0 { s.browser.selection = Selection::default(); }
                else { s.select_shelf(false, w, cx); }
            });
            let hint = if selected > 0 { "선택 해제" } else { select_all };
            bar = bar.child(title_hint(self.bar_button(button, key, cx), hint, c));
        }
        if authors { return bar; }
        let tools = row().flex_none().gap(px(gap)).child(self.item_size_slider(slider_width, w, cx))
            .when(jump, |n| n.child(self.jump_controls(width, jump_caption, w, cx).when(!compact, |n| n.ml(px(8.)))));
        bar.child(tools.ml_auto())
    }
}
