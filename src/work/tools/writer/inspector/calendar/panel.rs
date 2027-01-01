use super::*;

const YEAR_HEIGHT: f32 = 25.;
const MONTHS_HEIGHT: f32 = 102.;
const YEARS_VIEW: f32 = 225.;

pub(super) fn year_top(year: i32) -> f32 {
    (year - 1) as f32 * YEAR_HEIGHT
}

fn month_label(date: NaiveDate, language: usize) -> String {
    match language {
        1 => date.format("%b").to_string(),
        2 => format!("{}月", date.month()),
        _ => format!("{}월", date.month()),
    }
}

fn title(date: NaiveDate, language: usize) -> String {
    match language {
        1 => date.format("%B %Y").to_string(),
        2 => format!("{}年{}月", date.year(), date.month()),
        _ => format!("{}년 {}월", date.year(), date.month()),
    }
}

// Chromium gives its date picker the system locale and a fixed font size,
// independently of the editor's language and zoom.
fn text(value: impl Into<SharedString>, ink: u32, bold: bool) -> Div {
    div().font(interface::ui_font(if bold { 700. } else { 400. }))
        .text_size(px(12.)).line_height(px(16.)).text_color(rgb(ink)).whitespace_nowrap().child(value.into())
}

fn focus(node: Div, id: impl Into<ElementId>, w: &Window) -> Div {
    node.when(keyboard::was_focused(id, w), |n| n.border_1().border_color(rgb(0xc51720)))
}

fn cell(node: Div, value: String, selected: bool, current: bool, muted: bool, c: Colors) -> Div {
    let color = if selected { 0xffffff } else if muted { mix(c.card, c.ink, 0.6) }
        else if c.dark { c.ink } else { 0x000000 };
    node.rounded(px(2.))
        .when(current, |n| n.border_1().border_color(rgb(0x808080)))
        .when(selected, |n| n.bg(rgb(0x006fff)))
        .child(text(value, color, selected))
}

impl Desk {
    pub(in crate::work::tools::writer) fn book_calendar(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let cal = &self.studio().inspector.calendar;
        let cursor = cal.cursor;
        let today = Local::now().date_naive();
        let language = DateInput::language();
        let ink = if c.dark { c.ink } else { 0 };
        let blue = if c.dark { 0x65b3ff } else { 0x007aff };
        let period = row().h(px(24.)).gap(px(4.)).rounded(px(2.))
            .child(text(title(cursor, language), ink, true)).child(text("▾", ink, false));
        let mut header = row().w_full().h(px(44.)).flex_none();
        if let Some(month) = cal.period {
            let header = header.child(period.opacity(0.25));
            return col().h(px(276.)).px(px(11.)).child(header)
                .child(self.calendar_years(month, today, language, w, cx));
        }
        header = header.child(click(focus(period, "book-period", w), "book-period", cx,
            move |s, w, cx| s.show_calendar_period(cursor, w, cx)).cursor_pointer())
            .child(grow()).gap(px(4.));
        for next in [false, true] {
            let id = ("book-month", usize::from(next));
            let node = center().size(px(28.)).rounded(px(2.))
                .child(icon(if next { "ArrowDown" } else { "ArrowUp" }, 22., mix(c.card, ink, 0.78)));
            header = header.child(click(focus(node, id, w), id, cx,
                move |s, w, cx| s.move_calendar_month(next, w, cx))
                .hover(move |n| n.bg(rgb(c.hover))).active(move |n| n.bg(rgb(c.tint))));
        }
        let mut names = row().w_full().h(px(28.)).flex_none();
        for day in 0..7 {
            let name = interface::with_language(language, || interface::weekday(day));
            names = names.child(center().w(px(28.)).child(text(name, ink, false)));
        }
        let mut grid = col().h(px(276.)).px(px(11.)).child(header).child(names);
        let first = cursor.with_day(1).unwrap();
        let start = first.checked_sub_days(Days::new(first.weekday().num_days_from_sunday() as u64)).unwrap();
        for y in 0..6 {
            let mut week = row().w_full().h(px(28.)).flex_none();
            for x in 0..7 {
                let index = y * 7 + x;
                let day = start.checked_add_days(Days::new(index)).unwrap();
                if !(1..=9999).contains(&day.year()) {
                    week = week.child(div().size(px(28.)));
                    continue;
                }
                let muted = cursor.month() != day.month();
                let selected = cursor == day;
                let id = if muted { ("book-adjacent", index as usize) } else { ("book-day", day.day() as usize) };
                let value = cell(center().size(px(28.)), day.day().to_string(), selected, day == today, muted, c);
                week = week.child(click(focus(value, id, w), id, cx,
                    move |s, w, cx| s.commit_date(Some(day), w, cx))
                    .when(!selected, |n| n.hover(move |n| n.bg(rgb(mix(c.card, blue, 0.14))))));
                keyboard::checked(selected);
            }
            grid = grid.child(week);
        }
        let actions = [["삭제", "오늘"], ["Clear", "Today"], ["クリア", "今日"]][language];
        let action = |id: &'static str, title| focus(center().h(px(20.)).rounded(px(2.)).child(text(title, blue, false)), id, w);
        grid.child(row().w_full().h(px(36.)).flex_none().px(px(10.))
            .child(click(action("book-clear-date", actions[0]), "book-clear-date", cx,
                |s, w, cx| s.commit_date(None, w, cx)).cursor_pointer())
            .child(grow())
            .child(click(action("book-today", actions[1]), "book-today", cx,
                move |s, w, cx| s.commit_date(Some(today), w, cx)).cursor_pointer()))
    }

    fn calendar_years(&self, period: NaiveDate, today: NaiveDate, language: usize, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let scroll = &self.keys.inner;
        let offset = f32::from(-scroll.offset().y);
        let height = YEAR_HEIGHT * 9999. + MONTHS_HEIGHT;
        // The selected year expands by three rows. Keep those twelve buttons
        // mounted for keyboard input, and draw only the nearby year headers.
        let start = (((offset - MONTHS_HEIGHT) / YEAR_HEIGHT).floor() as i32).max(1);
        let end = (((offset + YEARS_VIEW) / YEAR_HEIGHT).ceil() as i32 + 2).min(9999);
        let mut years = col().w_full().relative().h(px(height)).flex_none();
        for year in start..=end {
            let top = year_top(year) + if year > period.year() { MONTHS_HEIGHT } else { 0. };
            let value = period.with_year(year).unwrap();
            years = years.child(row().absolute().top(px(top)).w(px(180.)).h(px(YEAR_HEIGHT)).pl(px(8.))
                .bg(rgb(mix(c.card, c.ink, 0.075))).border_b_1().border_color(rgb(mix(c.card, c.ink, 0.18)))
                .child(text(year.to_string(), c.ink, true)).id(("book-period-year", year as usize))
                .hover(move |n| n.bg(rgb(c.hover)))
                .on_click(cx.listener(move |s, _, w, cx| s.show_calendar_period(value, w, cx))));
        }
        let mut months = col().absolute().top(px(year_top(period.year()) + YEAR_HEIGHT)).w(px(180.));
        for y in 0..3 {
            let mut line = row().h(px(34.)).flex_none();
            for x in 0..4 {
                let month = period.with_month(4 * y + x + 1).unwrap();
                let id = ("book-period-month", month.month() as usize);
                let selected = month == period;
                let current = month == today.with_day(1).unwrap();
                let value = cell(center().w(px(45.)).h_full(), month_label(month, language), selected, current, false, c);
                line = line.child(click(focus(value, id, w), id, cx,
                    move |s, w, cx| s.pick_calendar_period(month, w, cx))
                    .when(!selected, |n| n.hover(move |n| n.bg(rgb(c.hover)))));
                keyboard::checked(selected);
            }
            months = months.child(line);
        }
        let body = col().size_full().id("book-calendar-years").overflow_y_scroll().smooth_scroll(scroll)
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify())).child(years.child(months));
        col().w_full().h(px(YEARS_VIEW)).flex_none().child(self.scroll_layer(body, scroll, 90, cx))
    }
}
