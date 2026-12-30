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

// Store only complete ISO dates in the project. Each field keeps its own draft
// so that a missing year or a partially typed month can be corrected in place.
#[derive(Default)]
pub(in crate::work::tools::writer) struct DateInput {
    values: [Option<u32>; 3],
    position: std::cell::Cell<usize>,
    typed: std::cell::Cell<Option<(std::time::Instant, u32, usize)>>,
}

impl DateInput {
    fn language() -> usize {
        interface::collation::system_language().unwrap_or_else(interface::current)
    }

    fn order() -> [usize; 3] {
        if Self::language() == 1 { [1, 2, 0] } else { [0, 1, 2] }
    }

    pub(in crate::work::tools::writer) fn part(&self) -> usize {
        Self::order()[self.position.get()]
    }

    pub(in crate::work::tools::writer) fn enter(&self, reverse: bool) {
        self.select(if reverse { 2 } else { 0 });
    }

    fn select(&self, position: usize) {
        self.typed.set(None);
        self.position.set(position);
    }

    pub(in crate::work::tools::writer) fn move_by(&self, reverse: bool) -> bool {
        if let Some(next) = self.position.get().checked_add_signed(if reverse { -1 } else { 1 }).filter(|&v| v < 3) {
            self.select(next);
            true
        } else { false }
    }

    pub(super) fn load(&mut self, text: &str) {
        self.typed.set(None);
        self.values = match NaiveDate::parse_from_str(text, "%Y-%m-%d").ok().filter(|n| (1..=9999).contains(&n.year())) {
            Some(d) => [Some(d.year() as u32), Some(d.month()), Some(d.day())],
            None => [None; 3],
        };
    }

    fn date(&self) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(self.values[0]? as i32, self.values[1]?, self.values[2]?)
    }

    pub(super) fn iso(&self) -> String {
        self.date().map(|d| d.to_string()).unwrap_or_default()
    }

    fn caption(&self, part: usize) -> String {
        match self.values[part] {
            Some(n) if part == 0 => format!("{n:04}"),
            Some(n) => format!("{n:02}"),
            None => [["연도", "월", "일"], ["yyyy", "mm", "dd"], ["年", "月", "日"]][Self::language()][part].to_owned(),
        }
    }

    fn adjust(&mut self, key: &str, year: u32) -> bool {
        let part = self.part();
        let limit = [9999, 12, 31][part];
        let old = self.typed.take();
        match key {
            "backspace" | "delete" => self.values[part] = None,
            "up" | "down" => {
                self.values[part] = Some(match self.values[part] {
                    None if part == 0 => year,
                    None if key == "down" => limit,
                    None => 1,
                    Some(n) if key == "up" => n % limit + 1,
                    Some(1) => limit,
                    Some(n) => n - 1,
                });
            }
            _ => {
                let Ok(digit @ 0..=9) = key.parse::<u32>() else { return false; };
                let (mut n, mut count) = old.filter(|(t, ..)| t.elapsed().as_millis() < 1000)
                    .map_or((digit, 1), |(_, n, count)| (n * 10 + digit, count + 1));
                if n > limit { n = digit; count = 1; }
                self.values[part] = (n > 0).then_some(n);
                let digits = if part == 0 { 4 } else { 2 };
                if count == digits || n * 10 > limit {
                    self.move_by(false);
                } else {
                    self.typed.set(Some((std::time::Instant::now(), n, count)));
                }
            }
        }
        true
    }
}

impl Desk {
    pub(super) fn publication_field(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let inspector = &self.studio().inspector;
        let input = &inspector.publication;
        let handle = inspector.fields[4].focus_handle(cx);
        let focused = handle.is_focused(w);
        let korean = DateInput::language() == 0;
        let mut field = row().w_full().h(px(interface::size(28.).max(34.))).px(px(9.))
            .rounded(px(5.)).border_1().border_color(rgb(c.line)).bg(rgb(c.soft)).cursor_text();
        for (index, part) in DateInput::order().into_iter().enumerate() {
            let selected = focused && part == input.part();
            let segment = label(input.caption(part), 11., 400., c.ink)
                .when(selected, |n| n.bg(rgb(mix(c.soft, c.danger, 0.24))))
                .id(("book-date-part", index)).on_mouse_down(MouseButton::Left,
                    cx.listener(move |d, _, w, cx| {
                        let inspector = &d.studio().inspector;
                        inspector.publication.select(index);
                        inspector.fields[4].focus_handle(cx).focus(w, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }));
            field = field.child(segment);
            if korean || index < 2 {
                field = field.child(label(if korean { ". " } else { "/" }, 11., 400., c.ink));
            }
        }
        let calendar = center().size(px(interface::size(15.))).cursor_pointer().id("book-date-picker")
            .child(icon("CalendarDays", interface::size(11.).max(12.), c.ink))
            .on_mouse_down(MouseButton::Left, cx.listener(|d, _, w, cx| {
                d.open_book_calendar(w, cx);
                cx.stop_propagation();
            }));
        let field = keyboard::focusable_with_handle(field.child(grow()).child(calendar), "book-published", &handle, cx)
            .on_mouse_down(MouseButton::Left, cx.listener(move |_, _, w, cx| {
                handle.focus(w, cx);
                cx.stop_propagation();
            }));
        col().w_full().gap(px(7.)).flex_none().child(label(editor_label("발행일"), 11., 400., c.muted).line_height(px(inspector_step()))).child(field)
    }

    pub(super) fn publication_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if mods.control || mods.platform { return key != "s"; }
        if key == "space" || key == "down" && mods.alt || key == "f4" {
            self.open_book_calendar(w, cx);
        } else {
            let inspector = &mut self.studio_mut().inspector;
            let input = &mut inspector.publication;
            if matches!(key, "left" | "right") {
                input.move_by(key == "left");
            } else if input.adjust(key, Local::now().year() as u32) {
                let iso = input.iso();
                let field = &inspector.fields[4];
                if field.read(cx).content.as_ref() != iso {
                    field.update(cx, |f, cx| f.set(&iso, w, cx));
                }
            }
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
        true
    }

    fn open_book_calendar(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let value = &self.studio().inspector.fields[4].read(cx).content;
        let date = NaiveDate::parse_from_str(value, "%Y-%m-%d").ok().filter(|n| (1..=9999).contains(&n.year()))
            .unwrap_or_else(|| Local::now().date_naive());
        self.studio_mut().inspector.date = date;
        self.open_toolbar_menu("book-published", MENU, &self.writer_panel_scroll(55), w, cx);
        cx.on_next_frame(w, move |s, w, cx| {
            if s.menu == MENU { s.focus_book_day(date.day(), w, cx); }
        });
    }

    fn commit_date(&mut self, date: Option<NaiveDate>, w: &mut Window, cx: &mut Context<Self>) {
        self.menu = Menu::None;
        self.restore_control(true, w, cx);
        let iso = date.map(|n| n.to_string()).unwrap_or_default();
        self.studio_mut().inspector.publication.load(&iso);
        let field = &self.studio().inspector.fields[4];
        field.update(cx, |f, cx| f.set(&iso, w, cx));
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
    fn publication_date_preserves_other_segments_and_uses_iso_for_complete_dates() {
        let mut input = DateInput::default();
        let position = |part| DateInput::order().iter().position(|&value| value == part).unwrap();
        input.enter(false);
        assert!(!input.move_by(true));
        assert!(input.move_by(false));
        assert!(input.move_by(false));
        assert!(!input.move_by(false));
        input.load("2024-02-29");
        input.select(position(0));
        input.adjust("up", 2024);
        assert!(input.iso().is_empty());
        input.select(position(2));
        input.adjust("down", 2024);
        assert_eq!(input.iso(), "2025-02-28");
        input.select(position(1));
        input.adjust("delete", 2024);
        assert!(input.iso().is_empty());
        input.adjust("1", 2024);
        input.adjust("2", 2024);
        assert_eq!(input.iso(), "2025-12-28");
        input.select(position(0));
        for digit in ["2", "0", "2", "6"] { input.adjust(digit, 2024); }
        assert_eq!(input.iso(), "2026-12-28");
        input.load("");
        assert!(input.values.iter().all(Option::is_none));
    }

    #[::core::prelude::v1::test]
    fn keyboard_moves_by_week_and_clamps_the_day_in_short_months() {
        let march = NaiveDate::from_ymd_opt(2024, 3, 31).unwrap();
        assert_eq!(shift(march, "pageup"), NaiveDate::from_ymd_opt(2024, 2, 29));
        assert_eq!(shift(march, "down"), NaiveDate::from_ymd_opt(2024, 4, 7));
        assert_eq!(shift(march, "end"), NaiveDate::from_ymd_opt(2024, 4, 6));
        assert_eq!(shift(march, "home"), Some(march));
    }
}
