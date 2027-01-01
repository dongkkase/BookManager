use super::*;
use chrono::{Datelike, Days, Local, Months, NaiveDate};

const MENU: Menu = Menu::ToolChoice(ToolChoice::Writer(Choice::Date));

fn shift(value: NaiveDate, key: &str) -> Option<NaiveDate> {
    let next = match key {
        "left" => value.pred_opt(), "right" => value.succ_opt(),
        "up" => value.checked_sub_days(Days::new(7)), "down" => value.checked_add_days(Days::new(7)),
        "home" => value.with_day(1), "end" => Some(month_end(value)),
        "pageup" => value.checked_sub_months(Months::new(1)),
        "pagedown" => value.checked_add_months(Months::new(1)),
        _ => return None,
    };
    Some(next.filter(|n| (1..=9999).contains(&n.year())).unwrap_or(value))
}

mod panel;
use panel::year_top;

#[derive(Default)]
pub(super) struct Calendar {
    start: NaiveDate,
    cursor: NaiveDate,
    preview: bool,
    period: Option<NaiveDate>,
}

impl Calendar {
    fn open(value: Option<NaiveDate>, today: NaiveDate) -> Self {
        let start = value.unwrap_or(today);
        Self { start, cursor: start, ..Self::default() }
    }

    fn show(&mut self, date: NaiveDate) {
        self.cursor = date;
        self.preview = true;
        self.period = None;
    }

    fn cancel(&mut self) -> bool {
        if self.period.take().is_some() { return true; }
        if !self.preview { return false; }
        self.cursor = self.start;
        self.preview = false;
        true
    }

    fn next_control(&self, active: Option<&ElementId>, reverse: bool) -> ElementId {
        let controls: [ElementId; 6] = [
            ("book-day", self.cursor.day() as usize).into(), "book-clear-date".into(),
            "book-today".into(), "book-period".into(), ("book-month", 0usize).into(),
            ("book-month", 1usize).into(),
        ];
        let at = controls.iter().position(|v| Some(v) == active).unwrap_or(0);
        controls[(at + if reverse { controls.len() - 1 } else { 1 }) % controls.len()].clone()
    }
}

fn month_end(date: NaiveDate) -> NaiveDate {
    let next = date.with_day(1).unwrap().checked_add_months(Months::new(1)).unwrap();
    next.pred_opt().unwrap()
}

fn shift_period(date: NaiveDate, key: &str) -> Option<NaiveDate> {
    let delta: i32 = match key {
        "left" => -1, "right" => 1, "up" => -4, "down" => 4,
        "home" => -(date.month0() as i32), "end" => 11 - date.month0() as i32,
        "pageup" => -12, "pagedown" => 12,
        _ => return None,
    };
    let step = Months::new(delta.unsigned_abs());
    let next = if delta < 0 { date.checked_sub_months(step) } else { date.checked_add_months(step) };
    Some(next.filter(|n| (1..=9999).contains(&n.year())).unwrap_or(date))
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
        let open = self.menu == MENU;
        let focused = open || handle.is_focused(w);
        let mut preview = DateInput::default();
        let text = if open && inspector.calendar.preview {
            preview.load(&inspector.calendar.cursor.to_string());
            &preview
        } else { input };
        let korean = DateInput::language() == 0;
        let mut field = row().w_full().h(px(interface::size(28.).max(34.))).px(px(9.))
            .rounded(px(5.)).border_1().border_color(rgb(c.line)).bg(rgb(c.soft)).cursor_text()
            .when(open, |n| n.shadow(crate::style::choice_ring(c, false, true)));
        for (index, part) in DateInput::order().into_iter().enumerate() {
            let selected = focused && part == input.part();
            let segment = label(text.caption(part), 11., 400., c.ink)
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
        let title = label(editor_label("발행일"), 11., 400., c.muted).line_height(px(inspector_step()));
        col().w_full().gap(px(7.)).flex_none().child(TextInput::label(&inspector.fields[4], title, cx)).child(field)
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
        let value = self.studio().inspector.publication.date();
        self.studio_mut().inspector.calendar = Calendar::open(value, Local::now().date_naive());
        self.open_toolbar_menu("book-published", MENU, &self.writer_panel_scroll(55), w, cx);
        self.focus_calendar_day(w, cx);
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

    fn focus_calendar_day(&self, w: &mut Window, cx: &mut Context<Self>) {
        cx.on_next_frame(w, |s, w, cx| {
            if s.menu == MENU && s.studio().inspector.calendar.period.is_none() {
                s.focus_book_day(s.studio().inspector.calendar.cursor.day(), w, cx);
            }
        });
        cx.notify();
    }

    fn move_calendar_month(&mut self, forward: bool, w: &mut Window, cx: &mut Context<Self>) {
        let cal = &mut self.studio_mut().inspector.calendar;
        let key = if forward { "pagedown" } else { "pageup" };
        if let Some(next) = shift(cal.cursor, key) { cal.show(next); }
        self.focus_popup_option(("book-month", usize::from(forward)), w, cx);
        cx.notify();
    }

    fn show_calendar_period(&mut self, date: NaiveDate, w: &mut Window, cx: &mut Context<Self>) {
        let cal = &mut self.studio_mut().inspector.calendar;
        let changed = cal.period.is_none_or(|p| p.year() != date.year());
        cal.period = date.with_day(1);
        if changed {
            self.keys.inner.set_offset(point(px(0.), px(-year_top(date.year()))));
        }
        cx.on_next_frame(w, |s, w, cx| {
            if s.menu == MENU && let Some(month) = s.studio().inspector.calendar.period {
                s.focus_popup_option(("book-period-month", month.month() as usize), w, cx);
            }
        });
        cx.notify();
    }

    fn pick_calendar_period(&mut self, date: NaiveDate, w: &mut Window, cx: &mut Context<Self>) {
        let cal = &mut self.studio_mut().inspector.calendar;
        let day = cal.cursor.day().min(month_end(date).day());
        cal.show(date.with_day(day).unwrap());
        self.focus_calendar_day(w, cx);
    }

    pub(crate) fn book_calendar_key(
        &mut self, event: &KeyDownEvent, active: Option<ElementId>, w: &mut Window, cx: &mut Context<Self>,
    ) -> bool {
        let key = event.keystroke.key.as_str();
        let calendar = &self.studio().inspector.calendar;
        if key == "escape" {
            if event.is_held { return true; }
            if !self.studio_mut().inspector.calendar.cancel() { return false; }
            self.focus_calendar_day(w, cx);
        } else if let Some(period) = calendar.period {
            if let Some(next) = shift_period(period, key) {
                self.show_calendar_period(next, w, cx);
            }
        } else if key == "tab" {
            let target = calendar.next_control(active.as_ref(), event.keystroke.modifiers.shift);
            self.focus_popup_option(target, w, cx);
        } else if matches!(&active, Some(ElementId::NamedInteger(name, _)) if name == "book-day")
            && let Some(next) = shift(calendar.cursor, key) {
            self.studio_mut().inspector.calendar.show(next);
            self.focus_calendar_day(w, cx);
        }
        true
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
    fn calendar_navigation_keeps_the_original_value_until_confirmation() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let mut calendar = Calendar::open(None, today);
        assert!(!calendar.preview);
        let next = shift(today, "down").unwrap();
        calendar.show(next);
        assert_eq!(next, NaiveDate::from_ymd_opt(2027, 1, 6).unwrap());
        calendar.period = Some(shift_period(next.with_day(1).unwrap(), "up").unwrap());
        assert_eq!(calendar.period, NaiveDate::from_ymd_opt(2026, 9, 1));
        assert!(calendar.cancel());
        assert_eq!(calendar.cursor, next);
        assert!(calendar.preview);
        assert!(calendar.cancel());
        assert_eq!(calendar.cursor, today);
        assert!(!calendar.preview);
        assert!(!calendar.cancel());
    }

    #[::core::prelude::v1::test]
    fn calendar_tabs_wrap_in_both_directions_and_dates_respect_the_iso_limits() {
        let day = NaiveDate::from_ymd_opt(2024, 2, 29).unwrap();
        let cal = Calendar::open(Some(day), day);
        let first = ("book-day", 29usize).into();
        let mut active = cal.next_control(Some(&first), false);
        assert_eq!(active, "book-clear-date".into());
        for _ in 1..6 { active = cal.next_control(Some(&active), false); }
        assert_eq!(active, first);
        assert_eq!(cal.next_control(Some(&active), true), ("book-month", 1usize).into());
        let first = NaiveDate::from_ymd_opt(1, 1, 1).unwrap();
        let last = NaiveDate::from_ymd_opt(9999, 12, 31).unwrap();
        assert_eq!(shift(first, "left"), Some(first));
        assert_eq!(shift(last, "right"), Some(last));
        assert_eq!(shift_period(first, "pageup"), Some(first));
        assert_eq!(shift_period(last, "pagedown"), Some(last));
        assert_eq!(month_end(last), last);
    }

    #[::core::prelude::v1::test]
    fn keyboard_moves_by_week_and_clamps_the_day_in_short_months() {
        let march = NaiveDate::from_ymd_opt(2024, 3, 31).unwrap();
        assert_eq!(shift(march, "pageup"), NaiveDate::from_ymd_opt(2024, 2, 29));
        assert_eq!(shift(march, "down"), NaiveDate::from_ymd_opt(2024, 4, 7));
        assert_eq!(shift(march, "end"), Some(march));
        assert_eq!(shift(march, "home"), NaiveDate::from_ymd_opt(2024, 3, 1));
    }
}
