use super::*;
use chrono::{Datelike, Days, Local, Months, NaiveDate};

const MENU: Menu = Menu::ToolChoice(ToolChoice::Writer(Choice::Date));

fn shift(value: NaiveDate, key: &str) -> Option<NaiveDate> {
    let day = value.weekday().num_days_from_sunday() as u64;
    let next = match key {
        "left" => value.pred_opt(), "right" => value.succ_opt(),
        "up" => value.checked_sub_days(Days::new(7)), "down" => value.checked_add_days(Days::new(7)),
        "home" => value.checked_sub_days(Days::new(day)), "end" => value.checked_add_days(Days::new(6 - day)),
        "pageup" => value.checked_sub_months(Months::new(1)),
        "pagedown" => value.checked_add_months(Months::new(1)),
        _ => return None,
    };
    Some(next.filter(|n| (1..=9999).contains(&n.year())).unwrap_or(value))
}

impl Desk {
    pub(super) fn open_book_calendar(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let value = &self.studio().inspector.fields[4].read(cx).content;
        let date = NaiveDate::parse_from_str(value, "%Y-%m-%d").ok().filter(|n| (1..=9999).contains(&n.year()))
            .unwrap_or_else(|| Local::now().date_naive());
        self.studio_mut().inspector.date = date;
        self.pop(MENU, w, cx);
    }

    fn commit_date(&mut self, date: Option<NaiveDate>, w: &mut Window, cx: &mut Context<Self>) {
        self.menu = Menu::None;
        self.restore_control(true, w, cx);
        let field = &self.studio().inspector.fields[4];
        field.update(cx, |f, cx| f.set(&date.map(|n| n.to_string()).unwrap_or_default(), w, cx));
        field.focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    pub(crate) fn book_date_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.menu != MENU { return false; }
        let current = self.studio().inspector.date;
        let Some(next) = shift(current, key) else { return false; };
        self.studio_mut().inspector.date = next;
        cx.on_next_frame(w, move |s, w, cx| {
            if s.menu == MENU { s.focus_book_day(next.day(), w, cx); }
        });
        cx.notify();
        true
    }

    pub(in crate::work::tools::writer) fn book_calendar(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let cursor = self.studio().inspector.date;
        let today = Local::now().date_naive();
        let mut header = row().w_full().h(px(34.)).child(label(
            interface::translated!("{}년 {}월", cursor.year(), cursor.month()), 13., 620., c.ink)).child(grow());
        for next in [false, true] {
            let node = center().size(px(28.)).rounded(px(5.)).child(icon(
                if next { "ChevronRight" } else { "ChevronLeft" }, 14., c.ink));
            header = header.child(explain(button(node, ("book-month", usize::from(next)), c, cx, move |d, w, cx| {
                d.book_date_key(if next { "pagedown" } else { "pageup" }, w, cx);
            }), if next { "다음 달" } else { "이전 달" }, c));
        }
        let mut names = row().w_full().h(px(25.));
        for day in 0..7 {
            names = names.child(center().flex_1().child(label(interface::weekday(day).to_owned(), 11., 500., c.muted)));
        }
        let mut grid = col().w_full().p(px(6.)).child(header).child(names);
        let first = cursor.with_day(1).unwrap();
        let offset = first.weekday().num_days_from_sunday();
        for y in 0..6u32 {
            let mut week = row().w_full().h(px(interface::row_height(30.)));
            for x in 0..7u32 {
                let Some(day) = (7 * y + x).checked_sub(offset).and_then(|i| first.with_day(i + 1)) else {
                    week = week.child(div().flex_1());
                    continue;
                };
                let selected = cursor == day;
                let cell = center().flex_1().h_full().rounded(px(5.))
                    .when(selected, |n| n.bg(rgb(c.tint)))
                    .when(today == day, |n| n.border_1().border_color(rgb(c.accent)))
                    .child(label(day.day().to_string(), 12., 500., if selected { c.accent } else { c.ink }));
                week = week.child(button(cell, ("book-day", day.day() as usize), c, cx, move |s, w, cx| s.commit_date(Some(day), w, cx)));
                keyboard::checked(selected);
            }
            grid = grid.child(week);
        }
        let action = |title| center().h(px(30.)).px(px(7.)).rounded(px(5.)).child(label(title, 12., 500., c.accent));
        grid.child(row().w_full().mt(px(4.))
            .child(button(action("지우기"), "book-clear-date", c, cx, |s, w, cx| s.commit_date(None, w, cx)))
            .child(grow()).child(button(action("오늘"), "book-today", c, cx, move |s, w, cx| s.commit_date(Some(today), w, cx))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn keyboard_moves_by_week_and_clamps_the_day_in_short_months() {
        let march = NaiveDate::from_ymd_opt(2024, 3, 31).unwrap();
        assert_eq!(shift(march, "pageup"), NaiveDate::from_ymd_opt(2024, 2, 29));
        assert_eq!(shift(march, "down"), NaiveDate::from_ymd_opt(2024, 4, 7));
        assert_eq!(shift(march, "end"), NaiveDate::from_ymd_opt(2024, 4, 6));
        assert_eq!(shift(march, "home"), Some(march));
    }
}
