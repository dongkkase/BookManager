use super::*;
use crate::interface::translated;

impl Desk {
    fn goal_field(&self, w: &Window, cx: &App) -> Option<usize> {
        self.goal_inputs.iter().position(|field| field.focus_handle(cx).is_focused(w))
    }

    pub(crate) fn show_goal_input(&self, select: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(index) = self.goal_field(w, cx) else { return false; };
        if select {
            self.goal_inputs[index].update(cx, |input, cx| input.highlight_all(w, cx));
        }
        if let Some(bounds) = self.goal_inputs[index].read(cx).rendered_bounds() {
            keyboard::reveal_navigation(&self.home_scroll, bounds.dilate(px(14.)));
        }
        true
    }

    pub(crate) fn goal_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.editing_goal || self.menu != Menu::None || !self.work.folder() || self.browser.route != Route::Dashboard {
            return false;
        }
        let key = e.keystroke.key.as_str();
        let field = self.goal_field(w, cx);
        if field.is_none() && !self.keys.goal_button(w) { return false; }
        if e.prefer_character_input || field.is_some_and(|i| self.goal_inputs[i].read(cx).marked_range.is_some()) {
            return field.is_some();
        }
        let mods = e.keystroke.modifiers;
        match key {
            "escape" if !e.is_held => self.finish_goal(w, cx),
            "enter" if field.is_some() && !e.is_held => self.save_goal(w, cx),
            "up" | "down" if !mods.platform && !mods.control && !mods.alt => {
                let Some(index) = field else { return false; };
                self.step_goal(index, key == "up", w, cx);
            }
            _ => return field.is_some() && key != "tab",
        }
        cx.stop_propagation();
        cx.notify();
        true
    }

    fn step_goal(&mut self, index: usize, up: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.saving_catalog || !self.editing_goal { return; }
        let field = &self.goal_inputs[index];
        field.focus_handle(cx).focus(w, cx);
        field.update(cx, |field, cx| {
            let value = field.content.parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or_default();
            let next = if index == 0 {
                if up { value.floor() + 1. } else { value.ceil() - 1. }
            } else if up { value + 1. } else { value - 1. };
            field.set(&next.clamp(0., [1000., 744.][index]).to_string(), w, cx);
        });
        self.goal_error = None;
        cx.notify();
    }

    pub(super) fn finish_goal(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.editing_goal = false;
        self.goal_error = None;
        self.goal_focus.focus(w, cx);
        cx.on_next_frame(w, |s, w, cx| {
            if s.goal_focus.is_focused(w) && !s.editing_goal && s.menu == Menu::None && s.work.folder() && s.browser.route == Route::Dashboard {
                s.focus_tool_control("goal".into(), w, cx);
            }
        });
        cx.notify();
    }

    fn goal_input(&self, index: usize, title: &'static str, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let field = &self.goal_inputs[index];
        let focus = field.focus_handle(cx);
        let focused = focus.is_focused(w);
        let step = |up: bool| center().id(("goal-step", 2 * index + usize::from(!up)))
            .w_full().h(px(9.)).cursor_default().rounded(px(2.))
            .hover(move |s| s.bg(rgb(c.hover))).active(move |s| s.bg(rgb(c.tint)))
            .child(icon(if up { "ChevronUp" } else { "ChevronDown" }, 10., c.ink))
            .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                s.step_goal(index, up, w, cx);
                cx.stop_propagation();
            }));
        col().flex_1().min_w_0().justify_end().gap(px(6.)).cursor_text()
            .on_mouse_down(MouseButton::Left, cx.listener(move |_, _, w, cx| {
                focus.focus(w, cx);
                cx.notify();
            }))
            .child(label(title, 12., 450., c.muted).whitespace_normal().line_height(px(leading(interface::size(12.), 1.5))))
            .child(row().w_full().h(px(leading(interface::size(14.), 1.3) + 16.)).px(px(10.)).relative().group("goal-input")
                .rounded(px(7.)).bg(rgb(c.soft)).border_1().border_color(rgb(c.line))
                .child(div().flex_1().min_w_0().overflow_hidden().text_size(px(interface::size(14.)))
                    .font(interface::ui_font(400.)).line_height(px(leading(interface::size(14.), 1.3))).child(field.clone()))
                .child(col().flex_none().w(px(15.)).rounded(px(3.)).bg(rgb(mix(c.soft, c.muted, 0.12)))
                    .when(!focused, |n| n.opacity(0.).group_hover("goal-input", |n| n.opacity(1.)))
                    .child(step(true)).child(step(false)))
                .when(focused, |n| n.child(div().absolute().inset(px(-4.)).rounded(px(11.))
                    .border_2().border_color(rgb(c.accent)))))
    }

    fn goal_form(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut form = col().w_full().flex_none()
            .child(row().w_full().items_stretch().gap(px(12.)).child(self.goal_input(0, "완독 목표 (권)", w, cx))
                .child(self.goal_input(1, "독서 시간 목표 (시간)", w, cx)))
            .child(label("0을 입력하면 해당 목표를 사용하지 않습니다.", 12., 450., c.muted)
                .whitespace_normal().line_height(px(leading(interface::size(12.), 1.5))).my(px(10.)));
        if let Some(error) = &self.goal_error {
            form = form.child(label(error.clone(), 12., 460., c.danger).whitespace_normal().mb(px(10.)));
        }
        let line = interface::size(12.) * 1.5;
        let cancel_key = shell::BarButton::Dashboard("goal-cancel", 0);
        let save_key = shell::BarButton::Dashboard("goal-save", 0);
        let t = self.bar_hover.amount(cancel_key);
        let cancel = center().h(px(line + 8.)).px(px(7.)).rounded(c.round(7.))
            .bg(rgba((c.soft << 8) | (t * 255.) as u32))
            .child(label("취소", 12., 560., mix(c.muted, c.accent, t)));
        let t = self.bar_hover.amount(save_key);
        let save = center().h(px((line + 14.).max(header_hit()))).px(px(14.)).rounded(c.round(9.))
            .bg(rgb(mix(c.accent, c.soft, t))).shadow(c.card_shadow())
            .child(label(if self.saving_catalog { "저장 중…" } else { "저장" }, 12., 560., mix(c.button, c.accent, t)));
        let actions = row().w_full().justify_end().gap(px(8.));
        form.child(if self.saving_catalog {
            actions.opacity(0.5).child(cancel).child(save)
        } else {
            actions.child(self.bar_button(click(cancel, "goal-cancel", cx, Self::finish_goal), cancel_key, cx))
                .child(self.bar_button(click(save, "goal-save", cx, Self::save_goal), save_key, cx))
        })
    }

    pub(super) fn goal_card(&self, completed: usize, total: usize, pad: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let title = Lettering { spacing: -0.035, ..Lettering::workspace(16., 630., c.ink) };
        let mut heading = row().w_full().mb(px(15.))
            .child(shaped_caption(title.shape(interface::tr("월간 목표"), w), leading(title.size, 1.3)));
        let mut panel = card(c).p(px(pad)).w_full();
        if self.editing_goal {
            return panel.child(heading).child(self.goal_form(w, cx));
        }
        let action = if self.goals == [0, 0] { "목표 설정" } else { "목표 수정" };
        let key = shell::BarButton::Dashboard("goal", 0);
        let t = self.bar_hover.amount(key);
        let edit = row().min_h(px(26.)).gap(px(5.)).px(px(7.)).py(px(4.)).mr(px(-6.))
            .rounded(c.round(7.)).bg(rgba((c.soft << 8) | (t * 255.) as u32))
            .child(icon("Pencil", 14., c.accent)).child(label(action, 12., 560., c.accent));
        let edit = keyboard::click_with_focus(edit, "goal".into(), Some(&self.goal_focus), cx, Self::edit_goal);
        heading = heading.child(grow()).child(self.bar_button(edit, key, cx));
        panel = panel.child(heading);
        let [books, minutes] = self.goals;
        let time = if minutes.is_multiple_of(60) { translated!("{}시간", minutes / 60) } else { duration(minutes) };
        for (i, (symbol, caption, value, target, current, limit)) in [
            ("BookCheck", "완독", completed, books, super::book_count(completed), super::book_count(books)),
            ("Clock3", "독서 시간", total, minutes.saturating_mul(60), elapsed(total), time),
        ].into_iter().enumerate() {
            let ratio = if target == 0 { 0. } else { (value as f32 / target as f32).min(1.) };
            let limit = if target == 0 { interface::tr("목표 없음").to_string() } else { limit };
            let mut label_row = row().w_full().flex_wrap().gap(px(6.)).when(i == 1, |n| n.mt(px(18.)))
                .child(row().gap(px(6.)).child(icon(symbol, 14., c.ink)).child(label(caption, 13., 460., c.ink)));
            if ratio == 1. {
                label_row = label_row.child(title_hint(center().id(("goal-reached", i)).child(icon("Check", 14., c.good)), "목표 달성", c));
            }
            panel = panel.child(label_row.child(grow())
                .child(label(current, 14., 620., c.ink).line_height(px(interface::size(18.9))))
                .child(label(format!("/ {limit}"), 13., 460., c.muted)))
                .child(div().w_full().h(px(6.)).mt(px(10.)).rounded(px(6.)).bg(rgb(mix(c.card, c.ink, 0.15)))
                    .child(div().h_full().rounded(px(6.)).w(relative(ratio)).bg(rgb(if i == 0 { c.accent } else { c.good }))));
        }
        panel
    }
}
