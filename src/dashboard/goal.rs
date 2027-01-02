use super::*;
use crate::interface::translated;

const BOOK_LIMIT: f64 = 1000.;
const HOUR_LIMIT: f64 = 744.;

fn number(value: &str) -> Option<f64> {
    value.trim().parse::<f64>().ok().filter(|n| n.is_finite())
}

pub(super) fn goal_values(books: &str, hours: &str) -> Result<[usize; 2], usize> {
    let books = number(books).filter(|n| (0.0..=BOOK_LIMIT).contains(n) && n.fract() == 0.).ok_or(0usize)?;
    let hours = number(hours).filter(|n| (0.0..=HOUR_LIMIT).contains(n)).ok_or(1usize)?;
    Ok([books as usize, (hours * 60.).round() as usize])
}

// A spin button only moves in the requested direction. An out-of-range
// entry stays editable until the user steps back toward the allowed range.
fn stepped_value(input: &str, books: bool, up: bool) -> Option<String> {
    let current = number(input);
    let limit = if books { BOOK_LIMIT } else { HOUR_LIMIT };
    if current.is_some_and(|v| if up { v >= limit } else { v <= 0. }) { return None; }
    let value = current.unwrap_or_default();
    let next = if books {
        if up { value.floor() + 1. } else { value.ceil() - 1. }
    } else if up { value + 1. } else { value - 1. };
    let next = next.clamp(0., limit);
    // Preserve fractional hours without exposing binary rounding after -1.
    let raw = value.to_string();
    let precision = raw.split_once('.').map_or(0, |(_, fraction)| fraction.len());
    if !books && precision > 0 {
        return Some(format!("{next:.precision$}").trim_end_matches('0').trim_end_matches('.').to_string());
    }
    Some(next.to_string())
}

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
            let before = self.home_scroll.offset();
            keyboard::reveal_navigation(&self.home_scroll, bounds.dilate(px(14.)));
            crate::style::scroll::reveal(&self.home_scroll, before, w, cx);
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
        if self.saving_catalog && key != "tab" {
            cx.stop_propagation();
            return true;
        }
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
        let Some(next) = stepped_value(&field.read(cx).content, index == 0, up) else { return; };
        field.update(cx, |field, cx| field.set_step(&next, w, cx));
        if self.goal_error.as_deref() == Some(INVALID_GOAL) {
            self.goal_error = None;
        }
        cx.notify();
    }

    pub(super) fn finish_goal(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.stop_number_repeat(cx);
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

    fn goal_input(&self, index: usize, title: &'static str, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let field = &self.goal_inputs[index];
        let focus = field.focus_handle(cx);
        let focused = focus.is_focused(w);
        let line = leading(interface::size(14.), 1.3);
        let face = Lettering::workspace(12., 450., c.muted);
        let lines = face.normal_lines(interface::tr(title), px(width.max(1.)), None, w);
        col().flex_1().min_w_0().justify_end().gap(px(6.)).cursor_text()
            .on_mouse_down(MouseButton::Left, cx.listener(move |_, _, w, cx| {
                focus.focus(w, cx);
                cx.notify();
            }))
            .child(col().flex_none().children(lines.into_iter().map(|line| shaped_caption(line, leading(face.size, 1.5)))))
            .child(row().w_full().h(px(line + 16.)).px(px(10.)).relative().group("number-input")
                .rounded(px(7.)).bg(rgb(c.soft)).border_1().border_color(rgb(c.line))
                .child(TextInput::padded(field, row().flex_1().min_w_0().h_full().overflow_hidden()
                    .text_size(px(interface::size(14.))).font(interface::ui_font(400.)).line_height(px(line))))
                .child(self.number_stepper(field, line, focused, cx, move |s, up, w, cx| {
                    if s.menu != Menu::None || !s.editing_goal || s.saving_catalog { return false; }
                    s.step_goal(index, up, w, cx);
                    true
                }))
                .when(focused, |n| n.child(div().absolute().inset(px(-5.)).rounded(px(11.))
                    .border_2().border_color(rgb(c.accent)))))
    }

    fn goal_form(&self, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut form = col().w_full().flex_none()
            .child(row().w_full().items_stretch().gap(px(12.)).child(self.goal_input(0, "완독 목표 (권)", (width - 12.) / 2., w, cx))
                .child(self.goal_input(1, "독서 시간 목표 (시간)", (width - 12.) / 2., w, cx)))
            .child(label("0을 입력하면 해당 목표를 사용하지 않습니다.", 12., 450., c.muted)
                .whitespace_normal().line_height(px(leading(interface::size(12.), 1.5))).my(px(10.)));
        if let Some(error) = &self.goal_error {
            form = form.child(label(interface::tr(error).to_owned(), 12., 450., c.danger)
                .line_height(px(leading(interface::size(12.), 1.5))).whitespace_normal().mb(px(10.)));
        }
        let line = leading(interface::size(12.), 1.5);
        let cancel_key = shell::BarButton::Dashboard("goal-cancel", 0);
        let save_key = shell::BarButton::Dashboard("goal-save", 0);
        let t = self.bar_hover.amount(cancel_key);
        let cancel = center().h(px(line + 8.)).px(px(7.)).rounded(c.round(7.))
            .bg(rgba((c.soft << 8) | (t * 255.) as u32))
            .child(shaped_caption(Lettering::workspace(12., 560., mix(c.muted, c.accent, t))
                .shape(interface::tr("취소"), w), line));
        let t = self.bar_hover.amount(save_key);
        let save = center().h(px((line + 14.).max(header_hit()))).px(px(14.)).rounded(c.round(9.))
            .bg(rgb(c.primary_fill(t))).shadow(c.card_shadow())
            .child(shaped_caption(Lettering::workspace(12., 560., c.button)
                .shape(interface::tr(if self.saving_catalog { "저장 중…" } else { "저장" }), w), line));
        let actions = row().w_full().justify_end().gap(px(8.));
        form.child(if self.saving_catalog {
            actions.opacity(0.5).child(cancel).child(save)
        } else {
            actions.child(self.bar_button(click(cancel, "goal-cancel", cx, Self::finish_goal), cancel_key, cx))
                .child(self.bar_button(click(save, "goal-save", cx, Self::save_goal), save_key, cx))
        })
    }

    pub(super) fn goal_card(&self, completed: usize, total: usize, width: f32, pad: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let title = Lettering { spacing: -0.035, ..lettering::control(16., 630., c.ink) };
        let mut heading = row().w_full().mb(px(15.))
            .child(shaped_caption(title.shape(interface::tr("월간 목표"), w), leading(title.size, 1.3)));
        let mut panel = insight_card(c, pad, w).w_full();
        if self.editing_goal {
            return panel.child(heading).child(self.goal_form(width - 2. * (pad + 1.), w, cx));
        }
        let action = if self.goals == [0, 0] { "목표 설정" } else { "목표 수정" };
        let key = shell::BarButton::Dashboard("goal", 0);
        let t = self.bar_hover.amount(key);
        let edit = row().min_h(px(26.)).gap(px(5.)).px(px(7.)).py(px(4.)).my(px(-3.)).mr(px(-6.))
            .rounded(c.round(7.)).bg(rgba((c.soft << 8) | (t * 255.) as u32))
            .child(icon("Pencil", 14., c.accent)).child(shaped_caption(Lettering::workspace(12., 560., c.accent)
                .shape(interface::tr(action), w), leading(interface::size(12.), 1.5)));
        let edit = keyboard::click_with_focus(edit, "goal".into(), Some(&self.goal_focus), cx, Self::edit_goal);
        heading = heading.child(grow()).child(self.bar_button(edit, key, cx));
        panel = panel.child(heading);
        let [books, minutes] = self.goals;
        let caption_face = lettering::control(13., 460., c.ink);
        let current_face = lettering::control(14., 620., c.ink);
        let limit_face = lettering::control(13., 460., c.muted);
        let time = if minutes.is_multiple_of(60) { translated!("{}시간", minutes / 60) } else { duration(minutes) };
        for (i, (symbol, caption, value, target, current, limit)) in [
            ("BookCheck", "완독", completed, books, super::book_count(completed), super::book_count(books)),
            ("Clock3", "독서 시간", total, minutes.saturating_mul(60), elapsed(total), time),
        ].into_iter().enumerate() {
            let ratio = if target == 0 { 0. } else { (value as f32 / target as f32).min(1.) };
            let limit = if target == 0 { interface::tr("목표 없음").to_string() } else { limit };
            let mut label_row = row().w_full().flex_wrap().gap(px(6.)).when(i == 1, |n| n.mt(px(18.)))
                .child(row().gap(px(6.)).child(icon(symbol, 14., c.ink)).child(shaped_caption(
                    caption_face.shape(interface::tr(caption), w), leading(caption_face.size, 1.35))));
            if ratio == 1. {
                label_row = label_row.child(title_hint(center().id(("goal-reached", i)).child(icon("Check", 14., c.good)), "목표 달성", c));
            }
            panel = panel.child(label_row.child(grow())
                .child(shaped_caption(current_face.shape(&current, w), leading(current_face.size, 1.35)))
                .child(shaped_caption(limit_face.shape(&format!("/ {limit}"), w), leading(limit_face.size, 1.35))))
                .child(div().w_full().h(px(6.)).mt(px(10.)).rounded(px(6.)).bg(rgb(mix(c.card, c.ink, 0.15)))
                    .child(div().h_full().rounded(px(6.)).w(relative(ratio)).bg(rgb(if i == 0 { c.accent } else { c.good }))));
        }
        panel
    }
}

#[cfg(test)]
mod tests {
    use super::{goal_values, stepped_value};

    #[test]
    fn book_goals_require_integers_and_hours_round_to_the_nearest_minute() {
        assert_eq!(goal_values("2.000", "1.5"), Ok([2, 90]));
        assert_eq!(goal_values("1e2", ".025"), Ok([100, 2]));
        assert_eq!(goal_values("1e3", "744"), Ok([1000, 44640]));
        assert_eq!(goal_values("0", "0"), Ok([0, 0]));
        for bad in ["1.2", "-1", "1001", "1e-", "NaN", "", "inf"] {
            assert_eq!(goal_values(bad, "10"), Err(0));
        }
        for bad in ["-0.1", "744.01", "1e-", "", "NaN"] {
            assert_eq!(goal_values("1", bad), Err(1));
        }
    }

    #[test]
    fn stepping_preserves_invalid_entries_until_moving_towards_the_range() {
        assert_eq!(stepped_value("745", false, true), None);
        assert_eq!(stepped_value("745", false, false).as_deref(), Some("744"));
        assert_eq!(stepped_value("-2", true, false), None);
        assert_eq!(stepped_value("-2", true, true).as_deref(), Some("0"));
        assert_eq!(stepped_value("1.5", true, false).as_deref(), Some("1"));
        assert_eq!(stepped_value("1.5", true, true).as_deref(), Some("2"));
        assert_eq!(stepped_value("1.1", false, false).as_deref(), Some("0.1"));
        assert_eq!(stepped_value("", false, true).as_deref(), Some("1"));
    }
}
