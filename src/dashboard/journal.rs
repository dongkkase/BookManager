use super::*;

use crate::interface::translated;

struct Month {
    first: NaiveDate,
    offset: usize,
    limit: usize,
    days: Vec<Day>,
    selected: usize,
    peak: usize,
    total: usize,
    completed: usize,
    active: usize,
}

struct Day {
    date: String,
    seconds: usize,
    completed: usize,
    active: bool,
}

fn month_end(first: NaiveDate, today: NaiveDate) -> (usize,usize) {
    let end = first.checked_add_months(chrono::Months::new(1)).unwrap().pred_opt().unwrap();
    (end.day() as usize, end.min(today).day() as usize)
}

fn tracking_label(time: chrono::NaiveDateTime, synced: bool) -> String {
    use chrono::Timelike;
    let pattern = match (interface::current(), synced) {
        (1, false) => "%b %-d, %Y",
        (2, false) => "%Y年%-m月%-d日",
        (_, false) => "%Y년 %-m월 %-d일",
        (1, true) => "%b %-d, %Y, %-I:%M %p",
        (2, true) => "%Y/%m/%d %-H:%M",
        (_, true) if time.hour() < 12 => "%Y. %-m. %-d. 오전 %-I:%M",
        (_, true) => "%Y. %-m. %-d. 오후 %-I:%M",
    };
    time.format(pattern).to_string()
}

fn date_label(value: &str, synced: bool) -> Option<String> {
    let local = chrono::DateTime::parse_from_rfc3339(value).ok()?.with_timezone(&Local);
    Some(tracking_label(local.naive_local(), synced))
}

fn month_caption(first: NaiveDate) -> String {
    match interface::current() {
        1 => first.format("%B %Y").to_string(),
        2 => first.format("%Y年%-m月").to_string(),
        _ => first.format("%Y년 %-m월").to_string(),
    }
}

fn date_caption(date: NaiveDate) -> String {
    match interface::current() {
        1 => date.format("%B %-d").to_string(),
        2 => date.format("%-m月%-d日").to_string(),
        _ => date.format("%-m월 %-d일").to_string(),
    }
}

fn weekday(date: NaiveDate) -> String {
    let short = interface::weekday(date.weekday().num_days_from_sunday() as usize);
    match interface::current() {
        1 => date.format("%A").to_string(),
        2 => format!("{short}曜日"),
        _ => format!("{short}요일"),
    }
}

impl Month {
    fn label(&self, day: usize) -> String {
        let date = self.first.with_day(day as u32).unwrap();
        let name = interface::weekday(date.weekday().num_days_from_sunday() as usize);
        let when = match interface::current() {
            1 => format!("{name}, {}", date_caption(date)),
            _ => format!("{}({name})", date_caption(date)),
        };
        let entry = &self.days[day - 1];
        translated!("{} · {} · 완독 {}권", when, elapsed(entry.seconds), entry.completed)
    }
}

impl Desk {
    fn local_date(&self) -> NaiveDate {
        if self.lib.local { Local::now().date_naive() } else { NaiveDate::from_ymd_opt(2026,12,17).unwrap() }
    }

    fn month_data(&self) -> Month {
        let today = self.local_date();
        let first = NaiveDate::from_ymd_opt(self.year,self.month as u32,1).unwrap().min(today.with_day(1).unwrap());
        let (count,limit) = month_end(first,today);
        let activity = &self.lib.activity;
        let days = (1..=count).map(|i| {
            let date = first.with_day(i as u32).unwrap().to_string();
            if self.lib.local {
                let completed = activity.completions.get(&date).copied().unwrap_or_default()
                    + activity.local_completed.get(&date).copied().unwrap_or_default();
                Day { seconds:activity.seconds(&date), active:activity.active(&date), date, completed }
            } else {
                let minutes = if i > limit { 0 } else if self.month == 12 { MINUTES.get(i-1).copied().unwrap_or_default() }
                    else if (i-1+self.month).is_multiple_of(4) { 0 }
                    else { 16 + ((i-1)*29+self.month*7) % 83 };
                Day { date, seconds:minutes*60, active:minutes>0, completed:usize::from(i.is_multiple_of(3) && i<=limit) }
            }
        }).collect::<Vec<_>>();
        Month {
            first, offset:first.weekday().num_days_from_sunday() as usize, limit,
            selected:self.day.clamp(1,limit),
            peak:days.iter().map(|d| d.seconds).max().unwrap_or(0),
            total:days.iter().map(|d| d.seconds).sum(),
            completed:days.iter().map(|d| d.completed).sum(),
            active:days.iter().filter(|d| d.active).count(), days,
        }
    }

    pub fn journal_probe(&self) -> serde_json::Value {
        let month = self.month_data();
        let day = &month.days[month.selected-1];
        let entries = self.lib.activity.entries_for_day(&day.date);
        let synced = self.lib.activity.stats.synced.get(&day.date);
        serde_json::json!({
            "seconds":month.total,"readingDays":month.active,"completedBooks":month.completed,
            "date":day.date,"selectedSeconds":day.seconds,"bookCount":entries.len(),
            "syncedSeconds":synced.map_or(0,|s|s.seconds),"syncedBookCount":synced.map_or(0,|s|s.books),
            "pageTurnCount":synced.map_or(0,|s|s.turns),
            "devices":self.lib.activity.stats.devices.get(&month.first.format("%Y-%m").to_string()).copied().unwrap_or(0),
        })
    }

    fn retry_activity(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.lib.activity.stats.retrying { return; }
        let shared = self.lib.shared.clone();
        let root = self.lib.snapshot.as_ref().map(|s| s.root.clone());
        let generation = self.generation;
        self.lib.activity.stats.retrying = true;
        let task = cx.background_spawn(async move {
            let mut db = match (shared, root) {
                (Some(link), _) => link.read()?,
                (_, Some(root)) => snapshot::open(&root)?,
                _ => anyhow::bail!("독서 기록을 불러오지 못했습니다."),
            };
            let tx = db.transaction()?;
            let stats = snapshot::Activity::read_synced(&tx)?;
            tx.commit()?;
            Ok::<_, anyhow::Error>(stats)
        });
        cx.spawn_in(w, async move |desk, cx| {
            let result = task.await;
            let _ = desk.update_in(cx, |s, _, cx| {
                let activity = &mut s.lib.activity;
                if generation != s.generation || !activity.stats.retrying { return; }
                activity.stats.retrying = false;
                if let Ok(stats) = result { activity.apply_synced(stats); }
                if activity.stats.sync_error { s.message("독서 기록을 불러오지 못했습니다.", cx); }
                cx.notify();
            });
        }).detach();
    }

    pub(crate) fn reveal_calendar_focus(&self) {
        let cells = self.calendar_cells.borrow();
        if let Some(bounds) = self.day.checked_sub(1).and_then(|i| cells.get(i)) && bounds.size.height > px(0.) {
            keyboard::reveal_navigation(&self.home_scroll, bounds.dilate(px(5.)));
        }
    }

    pub fn calendar_key(&mut self, key: &str, w: &Window, cx: &mut Context<Self>) -> bool {
        let delta = match key {
            "left" => -1, "right" => 1, "up" => -7, "down" => 7, _ => return false,
        };
        let month = self.month_data();
        self.select_day(month.selected.saturating_add_signed(delta).clamp(1, month.limit));
        let before = self.home_scroll.offset();
        self.reveal_calendar_focus();
        crate::style::scroll::reveal(&self.home_scroll, before, w, cx);
        cx.notify();
        true
    }

    pub(super) fn journal(&mut self, width: f32, gap: f32, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let available = self.width - self.left();
        let wide = !layout::stacked(available, interface::scale());
        let right = if wide { ((width - gap) / 2.35).max(305.) } else { width };
        let left = if wide { width - gap - right } else { width };
        let pad = (available * 0.02).clamp(18., 28.);
        let month = self.month_data();
        let first = month.first;
        let today = self.local_date();
        let next = first.checked_add_months(chrono::Months::new(1)).unwrap();
        let previous = first.checked_sub_months(chrono::Months::new(1)).unwrap();
        let today_key = shell::BarButton::Dashboard("today", 0);
        let prev_key = shell::BarButton::Dashboard("prev-month", 0);
        let next_key = shell::BarButton::Dashboard("next-month", 0);
        let nav = |key, symbol, enabled| {
            let t = if enabled { self.bar_hover.amount(key) } else { 0. };
            center().w(px(29.)).h(px(30.)).rounded(px(8.))
                .bg(rgba((c.soft << 8) | (255. * t) as u32))
                .child(icon(symbol, 16., mix(c.muted, c.accent, t)))
                .when(!enabled, |n| n.opacity(0.4))
        };
        let mut heading = row().w_full().flex_wrap().flex_none().gap(px(10.)).mb(px(16.))
            .child(lettering::section("독서 기록", c, w));
        let t = self.bar_hover.amount(today_key);
        let current = center().min_h(px(30.)).px(px(10.)).py(px(3.)).border_1().border_color(rgb(c.line))
            .rounded(c.round(8.)).bg(rgba((c.soft << 8) | (t * 255.) as u32))
            .child(shaped_caption(Lettering::workspace(13., 480., mix(c.ink, c.accent, t))
                .shape(interface::tr("이번 달"), w), leading(interface::size(13.), 1.5)));
        let mut controls = row().ml_auto().gap(px(if available <= 520. { 3. } else { 8. }))
            .child(self.bar_button(click(current, "today", cx, |s, _, _| s.today()), today_key, cx));
        let prev_button = nav(prev_key, "ChevronLeft", previous.year() >= 2000);
        controls = if previous.year() >= 2000 {
            controls.child(self.bar_button(click(prev_button, "prev-month", cx, move |s, _, _| {
                s.calendar_date(previous.year(), previous.month() as usize, 1);
            }), prev_key, cx))
        } else { controls.child(prev_button) };
        let face = lettering::control(15., 615., c.ink);
        controls = controls.child(center().min_w(px(95.))
            .child(shaped_caption(face.shape(&month_caption(first), w), leading(face.size, 1.5))));
        let next_button = nav(next_key, "ChevronRight", next <= today);
        controls = if next <= today {
            controls.child(self.bar_button(click(next_button, "next-month", cx, move |s, _, _| {
                if next.month() == today.month() && next.year() == today.year() { s.today(); }
                else { s.calendar_date(next.year(), next.month() as usize, 1); }
            }), next_key, cx))
        } else { controls.child(next_button) };
        heading = heading.child(controls);
        let mut view = col().id("dashboard-journal").track_focus(&self.journal_focus).w_full().flex_none().child(heading);
        if self.lib.activity.stats.sync_error {
            view = view.child(row().gap(px(10.)).mb(px(12.))
                .child(line("독서 기록을 불러오지 못했습니다.", 12., 450., c.muted))
                .child(button(label("다시 시도", 12., 560., c.accent), "retry-activity", c, cx, Self::retry_activity)
                    .when(self.lib.activity.stats.retrying, |n| n.opacity(0.5))));
        }
        let calendar = self.calendar_grid(&month, left, pad, w, cx).w(px(left));
        let panels = col().w(px(right)).flex_none().gap(px(gap))
            .child(self.day_panel(&month, pad, wide, w, cx))
            .child(self.goal_card(month.completed, month.total, right, pad, w, cx));
        let tracking = lettering::control(11., 450., c.muted);
        let body = if wide { row().items_stretch() } else { col() };
        view.child(body.w_full().flex_none().gap(px(gap)).child(calendar).child(panels))
            .child(row().mt(px(13.)).child(click(row().gap(px(6.)).py(px(3.))
                .child(icon("Info", 14., c.muted))
                .child(shaped_caption(tracking.shape(interface::tr("기록 안내"), w), leading(tracking.size, 1.5)))
                .child(label(if self.journal_details { "−" } else { "+" }, 11., 450., c.muted).ml(px(2.))),
                "tracking", cx, |s, _, _| s.journal_details = !s.journal_details)))
            .when(self.journal_details, |node| node.child(self.tracking_details(&month, width, w)))
    }

    fn calendar_grid(&mut self, month: &Month, width: f32, pad: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        if self.calendar_highlights.len() != month.days.len() {
            self.calendar_highlights.clear();
            self.calendar_highlights.extend((1..=month.days.len()).map(|day| style::Visibility::new(day == month.selected)));
        }
        let available = self.width - self.left();
        let compact = available <= 520.;
        let stat = if compact { interface::size(16.) } else { (available * 0.0165).clamp(18., 25.) * interface::scale() };
        let inset = if compact { 6. } else if available <= 960. { 10. } else { (available * 0.02).clamp(14., 40.) };
        let ratios = if available <= 960. { [1., 1.5, 1.] } else { [1., 1.3, 1.] };
        let inner = width - 2. * (1. + if available <= 400. { 10. } else { pad });
        let edges = [inset, 2. * inset + 1., inset + 1.];
        let figure = Lettering { size: stat, weight: interface::list_weight(625.), spacing: -0.038, ink: c.ink };
        let mut summary = row().w_full().items_stretch().mb(px(19.)).flex_none();
        for (i, (symbol, caption, value)) in [
            ("CalendarCheck", "독서 일수", if interface::current() == 2 { format!("{}日", month.active) } else { translated!("{}일", month.active) }),
            ("Clock3", "독서 시간", elapsed(month.total)),
            ("BookCheck", "완독", book_count(month.completed)),
        ].into_iter().enumerate() {
            let fraction = ratios[i] / (2. + ratios[1]);
            let space = (inner * fraction - edges[i]).max(1.);
            let lines = figure.normal_lines(&value, px(space), None, w);
            summary = summary.child(col().w(relative(fraction)).gap(px(8.))
                .when(i > 0, |n| n.border_l_1().border_color(rgb(c.line)).pl(px(inset)))
                .when(i < 2, |n| n.pr(px(inset)))
                .child(row().gap(px(if compact { 4. } else { 8. }))
                    .when(available > 400., |n| n.child(icon(symbol, 14., c.accent)))
                    .child(label(caption, if compact { 11. } else { 12. }, 455., c.muted).whitespace_normal()
                        .line_height(px(leading(interface::size(if compact { 11. } else { 12. }), 1.5)))))
                .child(lettering::paragraph(lines, space, leading(stat, 1.25))));
        }
        let gap = if compact { 3. } else { 6. };
        let mut weekdays = row().w_full().h(px(27.)).flex_none().gap(px(gap));
        for day in 0..7 {
            let color = match day { 0 => c.danger, 6 => c.accent, _ => c.muted };
            weekdays = weekdays.child(center().flex_1().child(label(interface::weekday(day), 12., 450., color)));
        }
        let mut grid = insight_card(c, pad, w).when(available <= 400., |n| n.px(px(10.))).child(summary).child(weekdays);
        let mut dates = col().id("journal-grid").track_focus(&self.calendar_focus).w_full().flex_none();
        let height = (available * 0.047).clamp(49., 66.);
        let today = self.local_date();
        let current_month = month.first == today.with_day(1).unwrap();
        let focused = self.calendar_focus.is_focused(w) && (w.last_input_was_keyboard()
            || self.keys.keyboard_focus.as_ref().is_some_and(|focus| focus == &self.calendar_focus));
        for y in 0..(month.offset + month.days.len()).div_ceil(7) {
            let mut cells = row().w_full().flex_none().items_stretch().gap(px(gap)).mt(px(gap));
            for x in 0..7 {
                let Some(index) = (y * 7 + x).checked_sub(month.offset).filter(|&i| i < month.days.len()) else {
                    cells = cells.child(grow());
                    continue;
                };
                let day = index + 1;
                let item = &month.days[index];
                let selected = month.selected == day;
                let highlight = self.calendar_highlights[index].ease_out(selected, 300., reduced, w);
                #[cfg(feature = "visual-checks")]
                if self.calendar_highlights[index].running() {
                    self.animated_days |= 1 << index;
                }
                let color = mix(c.ink, c.button, highlight);
                let current = current_month && day == today.day() as usize;
                let tint = if item.active {
                    let amount = (16. * item.seconds as f32 / month.peak.max(1) as f32).round();
                    mix(c.card, c.accent, (8. + amount) / 100.)
                } else { c.card };
                let radius = if compact { 7. } else { 10. };
                let mut node = col().flex_1().relative().items_center().justify_center().gap(px(3.))
                    .min_h(px(height)).rounded(px(radius)).bg(rgb(mix(tint, c.accent, highlight)))
                    .child(label(day.to_string(), 13., if current { 770. } else { 585. }, color)
                        .line_height(px(leading(interface::size(13.), 1.25))))
                    .when(current, |n| n.child(dot(if compact { 4. } else { 5. }, color).absolute()
                        .right(px(if compact { 3. } else { 7. })).top(px(if compact { 4. } else { 7. }))))
                    .when(selected && focused, |n| n.child(div().absolute().inset(px(-5.)).rounded(px(radius + 5.))
                        .border_2().border_color(rgb(c.accent))));
                if item.active || item.completed > 0 {
                    let caption = if !item.active { book_count(item.completed) }
                        else if item.seconds < 60 { elapsed(item.seconds) }
                        else { minute_count(item.seconds / 60) };
                    node = node.child(label(caption, if compact { 10. } else { 11. }, if selected { 650. } else { 420. }, color)
                        .line_height(px(leading(interface::size(if compact { 10. } else { 11. }), 1.25))).whitespace_normal().text_center());
                }
                // Only the selected date is in the tab order. Arrow keys move its focus ring.
                let node = node.id(("day", day));
                cells = if day > month.limit {
                    cells.child(title_hint(node.opacity(0.86), month.label(day), c))
                } else {
                    let key = shell::BarButton::Dashboard("day", day);
                    let amount = self.bar_hover.amount(key);
                    let button = node.cursor_pointer()
                        .when(amount > 0., |s| s.shadow(vec![BoxShadow {
                            color: rgba((c.accent << 8) | (amount * 255.).round() as u32).into(),
                            inset: true, offset: point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(amount),
                        }]))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.select_day(day);
                            s.calendar_focus.focus(w, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }));
                    cells.child(title_hint(self.bar_button(button, key, cx), month.label(day), c))
                };
            }
            let positions = self.calendar_cells.clone();
            let offset = month.offset;
            dates = dates.child(cells.on_children_prepainted(move |row, _, _| {
                let mut days = positions.borrow_mut();
                for (x, bounds) in row.iter().enumerate() {
                    if let Some(i) = (y * 7 + x).checked_sub(offset) && i < days.len() {
                        days[i] = *bounds;
                    }
                }
            }));
        }
        let legend = |title: &'static str| label(title, 11., 450., c.muted)
            .line_height(px(leading(interface::size(11.), 1.5)));
        let mut key = row().justify_end().w_full().mt(px(14.)).gap(px(4.)).child(legend("짧게"));
        for (i, ratio) in [0.08, 0.13, 0.18, 0.24].into_iter().enumerate() {
            key = key.child(dot(10., mix(c.card, c.accent, ratio)).w(px(16.)).rounded(px(3.))
                .when(i == 0, |n| n.ml(px(4.))).when(i == 3, |n| n.mr(px(4.))));
        }
        grid = grid.child(dates).child(grow());
        grid.child(key.child(legend("길게")))
    }

    fn day_panel(&self, month: &Month, pad: f32, wide: bool, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let selected = month.selected;
        let day = &month.days[selected - 1];
        let date = month.first.with_day(selected as u32).unwrap();
        let available = self.width - self.left();
        let title = Lettering { spacing: -0.035, ..lettering::control(16., 630., c.ink) };
        let mut weekday_face = lettering::control(13., 425., c.muted);
        weekday_face.spacing = title.spacing * title.size / weekday_face.size;
        let duration = lettering::control(15., 595., c.accent);
        let mut panel = insight_card(c, pad, w).w_full().when(wide, |n| n.flex_grow(1.))
            .child(row().w_full().gap(px(8.)).mb(px(15.)).flex_wrap().justify_between()
                .child(row().gap(px(6.))
                    .child(shaped_caption(title.shape(&date_caption(date), w), leading(title.size, 1.3)))
                    .child(shaped_caption(weekday_face.shape(&weekday(date), w), leading(weekday_face.size, 1.3))
                        .mt(px((title.size - weekday_face.size) * 0.75))))
                .child(shaped_caption(duration.shape(&elapsed(day.seconds), w), leading(duration.size, 1.5))));
        let mut entries = self.lib.activity.entries_for_day(&day.date);
        let mut sync = self.lib.activity.stats.synced.get(&day.date).map(|s| (s.seconds,s.books,s.turns));
        if !self.lib.local && day.seconds>0 {
            let remote = if selected.is_multiple_of(3) { 0 } else { day.seconds * 22 / 100 };
            let local = day.seconds - remote;
            let second = if local>1800 { local/3 } else { 0 };
            for (index,time) in [local-second,second].into_iter().enumerate() {
                if time>0 {
                    entries.push(snapshot::DayBook {
                        book:Some([0,3,4,8][(selected+3+index)%4]), seconds:time,
                        completed:index==0 && day.completed>0,
                    });
                }
            }
            if remote>0 { sync = Some((remote,1,0)); }
        }
        if entries.is_empty() && sync.is_none() {
            return panel.child(center().flex_grow(1.).min_h(px(92.)).bg(rgb(c.soft)).rounded(px(8.)).p(px(16.))
                .child(label("이날은 기록된 독서가 없습니다.", 13., 450., c.muted).whitespace_normal().text_center()));
        }
        let max = if wide { (available * 0.155).clamp(174., 254.) } else { 240. };
        let mut list = col().id(SharedString::from(format!("daily-{}", day.date))).max_h(px(max))
            .w_full().flex_none().overflow_y_scroll()
            .when(self.day_scroll.max_offset().y > px(0.), |n| n.pr(px(10.)));
        let title_height = leading(interface::size(14.), 1.5);
        let credit_height = leading(interface::size(12.), 1.5);
        let mut edge = 0.;
        for (i, item) in entries.iter().take(20).enumerate() {
            let (cover, title, subtitle) = if let Some(id) = item.book {
                let book = &self.lib.books[id];
                (self.book_cover(id, 38., 57., 4.), book.title.clone(), book.credit())
            } else {
                (center().w(px(38.)).h(px(57.)).child(icon("BookDashed", 20., c.muted)),
                    interface::tr("현재 라이브러리에 없는 책").to_owned(), String::new())
            };
            let color = if item.book.is_some() { c.ink } else { c.muted };
            let text_height = title_height + if subtitle.is_empty() { 0. } else { 4. + credit_height };
            let height = snapped_height(&mut edge, text_height.max(57.) + 2. * 9. + 1., w.scale_factor());
            let entry = row().h(px(height)).py(px(9.)).flex_none().w_full().gap(px(if available <= 520. { 6. } else { 12. }))
                .border_b_1().border_color(rgb(mix(c.card, c.line, 0.7))).child(cover)
                .child(col().flex_1().min_w_0().gap(px(4.)).child(line(title.clone(), 14., 590., color)
                    .line_height(px(title_height))
                    .when(item.book.is_some(), |n| n.group_hover("journal-entry", move |n| n.text_color(rgb(c.accent)))))
                    .when(!subtitle.is_empty(), |n| n.child(line(subtitle, 12., 425., c.muted)
                        .line_height(px(credit_height)))))
                .when(item.completed, |n| n.child(title_hint(center().id(("day-done", i)).child(icon("BookCheck", 15., c.good)), "완독", c)))
                .child(label(elapsed(item.seconds), 13., interface::list_weight(630.), color))
                .child(icon("ChevronRight", 14., c.muted));
            list = if let Some(id) = item.book {
                list.child(title_hint(click(entry.group("journal-entry"), ("day-book", i), cx, move |s, w, cx| s.read(id, w, cx)), title, c))
            } else { list.child(entry) };
        }
        if entries.len() > 20 {
            list = list.child(label(translated!("외 {}권", entries.len() - 20), 12., 450., c.muted).my(px(4.)));
        }
        // The day list owns wheel gestures even at its first and last row.
        panel = panel.child(self.scroll_region(list, &self.day_scroll, 98, cx).flex_none()
            .on_scroll(|_, _, cx| cx.stop_propagation()));
        if let Some((seconds, books, _)) = sync {
            let title = translated!("리디브 동기화 기록 · {} · {}권", elapsed(seconds), books);
            panel = panel.child(grow()).child(title_hint(row().id("journal-sync").w_full().pt(px(13.)).pl(px(3.)).pb(px(1.))
                .gap(px(8.)).flex_wrap().child(icon("Smartphone", 15., c.muted)).child(label("Readive", 13., 555., c.ink))
                .child(label("동기화한 일별 합계", 11., 490., c.muted)).child(grow())
                .child(label(elapsed(seconds), 13., 630., c.ink).when(available > 520., |n| n.mr(px(26.)))), title, c));
        }
        panel
    }

    fn tracking_details(&self, month: &Month, width: f32, w: &Window) -> Div {
        let c = self.c;
        let stats = &self.lib.activity.stats;
        let mut graph = row().w_full().h(px(84.)).items_end().gap(px(4.)).border_b_1().border_color(rgb(c.line));
        for (i, day) in month.days.iter().enumerate() {
            let ratio = if day.seconds == 0 { 0. } else { (day.seconds as f32 / month.peak.max(60) as f32).max(0.03) };
            let bar = col().id(("month-bar", i)).flex_1().h_full().justify_end()
                .child(div().w_full().rounded_t(px(3.)).h(relative(ratio)).bg(rgb(c.accent))
                    .when(i + 1 != month.selected, |n| n.opacity(0.48)));
            graph = graph.child(title_hint(bar, month.label(i + 1), c));
        }
        let avg = month.total.checked_div(month.active).unwrap_or_default();
        let average = if month.total > 0 && avg == 0 { interface::tr("1분 미만").into() } else { elapsed(avg) };
        let text = |value: String| label(value, 11., 450., c.muted).line_height(px(interface::size(16.5)));
        let chart = col().w_full().max_w(px(740.)).pl(px(18.)).my(px(15.)).gap(px(6.)).flex_none()
            .child(row().justify_between().w_full().flex_wrap().child(text(interface::tr("날짜별 독서 시간").into()))
                .child(text(format!("{} {average}", interface::tr("읽은 날의 평균")))))
            .child(graph)
            .child(row().justify_between().w_full().child(text("1".into()))
                .child(text(month.days.len().div_ceil(2).to_string())).child(text(month.days.len().to_string())));
        let mut notes = col().w_full().pl(px(18.)).gap(px(3.)).flex_none();
        let size = interface::size(11.);
        let face = Lettering { size, weight: 450., ink: c.muted, spacing: -0.02 * interface::size(13.) / size };
        let note = |value: String| {
            let space = (width - 18.).max(1.);
            let lines = face.normal_lines(&value, px(space), None, w);
            lettering::paragraph(lines, space, leading(size, 1.65))
        };
        if let Some(date) = date_label(&stats.started, false) {
            notes = notes.child(note(translated!("BookManager 기록 시작: {}. 기록되지 않은 독서 시간과 완료일은 추정하지 않습니다.", date)));
        }
        for text in [
            "내장 뷰어와 오디오·본문 낭독의 실제 사용 시간을 기록합니다. 문서는 5분간 조작이 없으면 기록을 멈춥니다.",
            "연결된 리디브와 기기별·날짜별 독서 기록을 동기화합니다. 리디브 기록은 일별 합계로 표시하며 책별 시간은 추정하지 않습니다. 월간 목표 설정은 BookManager에 저장합니다.",
        ] {
            notes = notes.child(note(interface::tr(text).into()));
        }
        if let Some(date) = date_label(&stats.last_sync, true) {
            notes = notes.child(note(translated!("마지막 리디브 동기화: {}", date)));
        }
        col().w_full().flex_none().child(chart).child(notes)
    }
}

#[cfg(test)]
mod tests {
    use super::{month_end,elapsed,NaiveDate};

    #[test]
    fn journal_units_follow_the_dashboard_language() {
        for (lang, minutes, hours, books) in [
            (0, "0분", "1시간 3분", "2권"),
            (1, "0 min", "1 hr 3 min", "2 books"),
            (2, "0分", "1時間3分", "2冊"),
        ] {
            crate::interface::with_language(lang, || {
                assert_eq!(elapsed(0), minutes);
                assert_eq!(elapsed(3839), hours);
                assert_eq!(super::book_count(2), books);
            });
        }
    }

    #[test]
    fn journal_dates_distinguish_the_recording_start_from_the_last_sync() {
        let day = NaiveDate::from_ymd_opt(2026, 2, 4).unwrap();
        for (lang, start, morning, evening) in [
            (0, "2026년 2월 4일", "2026. 2. 4. 오전 12:06", "2026. 2. 4. 오후 1:06"),
            (1, "Feb 4, 2026", "Feb 4, 2026, 12:06 AM", "Feb 4, 2026, 1:06 PM"),
            (2, "2026年2月4日", "2026/02/04 0:06", "2026/02/04 13:06"),
        ] {
            crate::interface::with_language(lang, || {
                let midnight = day.and_hms_opt(0, 6, 0).unwrap();
                assert_eq!(super::tracking_label(midnight, false), start);
                assert_eq!(super::tracking_label(midnight, true), morning);
                assert_eq!(super::tracking_label(day.and_hms_opt(13, 6, 59).unwrap(), true), evening);
                assert_eq!(super::date_label("", false), None);
            });
        }
    }

    #[test]
    fn month_bounds_include_leap_day_but_exclude_the_future() {
        let date = |year,month,day| NaiveDate::from_ymd_opt(year,month,day).unwrap();
        let today = date(2026,2,19);
        assert_eq!(month_end(date(2024,2,1),today),(29,29));
        assert_eq!(month_end(date(2025,12,1),today),(31,31));
        assert_eq!(month_end(date(2026,2,1),today),(28,19));
        assert_eq!(elapsed(59),"1분 미만");
        assert_eq!(elapsed(119),"1분");
        assert_eq!(elapsed(3661),"1시간 1분");
    }
}
