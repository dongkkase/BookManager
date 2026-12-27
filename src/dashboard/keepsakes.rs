use super::*;

fn weekly_change(seconds: usize, previous: usize) -> Option<i64> {
    (previous > 0).then(|| ((seconds as f64 - previous as f64) * 100. / previous as f64 + 0.5).floor() as i64)
}

fn duration_parts(seconds: usize, c: Colors) -> Div {
    let text = elapsed(seconds);
    let mut total = row().flex_none().items_baseline();
    let mut start = 0;
    let mut numeric = text.starts_with(|s: char| s.is_ascii_digit());
    for (i, ch) in text.char_indices().chain([(text.len(), ' ')]) {
        if i == text.len() || ch.is_ascii_digit() != numeric {
            let part = text[start..i].to_owned();
            total = total.child(if numeric {
                label(part, 28., 665., c.ink).mr(px(3.)).line_height(px(interface::size(28.) * 1.2))
            } else {
                label(part, 15., 500., c.ink).line_height(px(interface::size(15.) * 1.2))
            });
            start = i;
            numeric = !numeric;
        }
    }
    total
}

impl Desk {
    fn keepsake_heading(&self, journal: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let (name, title, link) = if journal { ("weekly-link", "주간 독서 시간", "독서 기록") }
            else { ("quote-link", "내가 남긴 문장", "주석 보기") };
        let action = row().gap(px(4.)).rounded(px(7.)).group("keepsake-link").mr(px(-6.))
            .h(px(interface::row_height(30.))).px(px(7.))
            .child(label(link, 13., 480., c.muted).group_hover("keepsake-link", move |n| n.text_color(rgb(c.accent))))
            .child(icon("ChevronRight", 13., c.muted).group_hover("keepsake-link", move |n| n.text_color(rgb(c.accent))));
        row().w_full().flex_wrap().gap(px(10.)).mb(px(12.)).justify_between().flex_none()
            .child(c.heading(title, 19., 630.))
            .child(click(action, name, cx, move |s, w, cx| {
                if journal {
                    s.today();
                    s.calendar_focus.focus(w, cx);
                    s.home_scroll.scroll_to_item(1);
                } else {
                    s.go(Route::Notes, w, cx);
                }
            }).hover(move |v| v.bg(rgb(c.soft))))
    }

    pub(super) fn keepsakes(&mut self, width: f32, gap: f32, focus: Option<&ElementId>, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = self.c;
        let available = self.width - self.left();
        let wide = available - 10. > 960.;
        let card_w = if wide { (width - gap) * 0.5 } else { width };
        let pad = (available * 0.02).clamp(18., 28.);
        let inner = card_w - 2. * (pad + 1.);
        let base = |journal| card(c).w(px(card_w)).p(px(pad)).child(self.keepsake_heading(journal, cx));
        let snapshot = self.lib.local.then_some(&self.lib.activity);
        let today = if snapshot.is_some() { Local::now().date_naive() } else { NaiveDate::from_ymd_opt(2026, 12, 17).unwrap() };
        let date = |i: usize| today - chrono::Duration::days(13 - i as i64);
        let seconds = |i: usize| snapshot.map_or_else(|| MINUTES[i + 3] * 60, |s| s.seconds(&date(i).to_string()));
        let sum = (7..14).map(seconds).sum::<usize>();
        let previous = (0..7).map(seconds).sum::<usize>();
        let peak = (7..14).map(seconds).max().unwrap_or(0).max(1).div_ceil(1200) * 1200;
        let mut summary = row().w_full().flex_wrap().flex_none().gap_x(px(10.)).gap_y(px(4.)).child(duration_parts(sum, c));
        if let Some(trend) = weekly_change(sum, previous) {
            let ink = if trend > 0 { c.good } else { c.muted };
            summary = summary.child(row().gap(px(2.)).rounded(px(6.)).px(px(6.)).py(px(3.))
                .bg(rgb(if trend > 0 { mix(c.card, c.good, 0.1) } else { c.soft }))
                .when(trend != 0, |n| n.child(icon(if trend > 0 { "ArrowUp" } else { "ArrowDown" }, 12., ink)))
                .child(label(format!("{}%", trend.abs()), 12., 520., ink)));
        }
        summary = summary.child(label(format!("{} – {}", date(7).format("%m.%d"), today.format("%m.%d")), 12.5, 450., c.muted).ml_auto());
        let mut chart = row().w_full().flex_none().relative().h(px(100.)).mt(px(12.)).gap(px(if available <= 430. { 2. } else { 8. }));
        for y in [0., 38., 77.] {
            chart = chart.child(hairline(c.line).absolute().left_0().top(px(y)));
        }
        for i in 0..7 {
            let date = date(i + 7);
            let day = interface::weekday(date.weekday().num_days_from_sunday() as usize);
            let val = seconds(i + 7);
            let height = if val == 0 { 0. } else { (val as f32 * 78. / peak as f32).max(3.) };
            let target = ("weekday", i);
            let active = w.last_input_was_keyboard() && focus == Some(&target.into());
            let color = if active || i == 6 { c.accent } else { mix(c.card, c.accent, 0.35) };
            let tip = center().absolute().bottom(px(26. + height)).rounded(px(5.)).px(px(6.)).py(px(4.)).bg(rgb(c.ink))
                .child(label(elapsed(val), 11., 550., c.card)).when(!active, |n| n.opacity(0.).group_hover("weekly", |v| v.opacity(1.)));
            let bar = col().items_center().justify_end().flex_1().relative().h_full().rounded(px(5.)).group("weekly")
                .child(div().w(relative(0.63)).max_w(px(30.)).rounded_t(px(5.)).h(px(height))
                    .bg(rgb(color)).group_hover("weekly", move |n| n.bg(rgb(c.accent))))
                .child(label(day.to_owned(), 11., if i == 6 { 750. } else { 450. }, if i == 6 { c.accent } else { c.muted })
                    .h(px(22.)).pt(px(6.))).child(tip);
            chart = chart.child(click(bar, target, cx, move |s, w, cx| {
                s.calendar_date(date.year(), date.month() as usize, date.day() as usize);
                s.calendar_focus.focus(w, cx);
                s.home_scroll.scroll_to_item(1);
            }));
        }
        let weekly = base(true).child(summary).child(grow()).child(chart);
        let quote = base(false).bg(linear_gradient(140., linear_color_stop(rgb(c.card), 0.),
            linear_color_stop(rgb(mix(c.card, c.accent, 0.06)), 1.)))
            .child(self.passage_content(inner, w, cx));
        let body = if wide { row().items_stretch() } else { col() };
        body.gap(px(gap)).flex_none().w_full().child(weekly).child(quote)
    }
}

#[cfg(test)]
mod tests {
    use super::weekly_change;

    #[test]
    fn weekly_comparison_skips_empty_history_and_rounds_ties_towards_infinity() {
        assert_eq!(weekly_change(65, 0), None);
        assert_eq!(weekly_change(0, 40), Some(-100));
        assert_eq!(weekly_change(80, 80), Some(0));
        assert_eq!(weekly_change(7, 8), Some(-12));
        assert_eq!(weekly_change(9, 8), Some(13));
    }
}
