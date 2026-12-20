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

fn date_label(value: &str, pattern: &str) -> Option<String> {
    chrono::DateTime::parse_from_rfc3339(value).ok().map(|v| v.with_timezone(&Local).format(pattern).to_string())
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
                let minutes = if self.month == 12 { MINUTES.get(i-1).copied().unwrap_or_default() }
                    else if (i-1+self.month).is_multiple_of(4) { 0 }
                    else { 16 + ((i-1)*29+self.month*7) % 83 };
                Day { date, seconds:minutes*60, active:minutes>0, completed:usize::from(i.is_multiple_of(3) && i<=limit) }
            }
        }).collect::<Vec<_>>();
        Month {
            first, offset:first.weekday().num_days_from_sunday() as usize, limit,
            selected:self.day.clamp(1,limit),
            peak:days.iter().map(|d| d.seconds).max().unwrap_or(0).max(60),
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

    pub fn calendar_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let delta = match key {
            "left" => -1, "right" => 1, "up" => -7, "down" => 7, _ => return false,
        };
        let month = self.month_data();
        self.day = month.selected.saturating_add_signed(delta).clamp(1,month.limit);
        cx.notify();
        true
    }

    pub(super) fn journal(&self, width: f32, gap: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let wide = width > 858.;
        let left = if wide { (width - gap) * 0.575 } else { width };
        let right = if wide { width - left - gap } else { width };
        let month = self.month_data();
        let first = month.first;
        let total = month.total;
        let completed = month.completed;
        let today = self.local_date();
        let next = first.checked_add_months(chrono::Months::new(1)).unwrap();
        let previous = first.checked_sub_months(chrono::Months::new(1)).unwrap();
        let mut heading = row().w_full().h(px(30.)).gap(px(9.)).mb(px(16.))
            .child(label("독서 기록",18.,720.,c.ink))
            .child(button(row().h_full().gap(px(4.)).px(px(6.)).rounded(px(6.))
                .child(icon("Info",14.,c.muted)).child(label("통계 안내",12.,580.,c.muted))
                .child(icon(if self.journal_details { "ChevronUp" } else { "ChevronDown" },12.,c.muted)),
                "tracking",c,cx,|s,_,_| {
                    s.journal_details = !s.journal_details;
                    if s.journal_details { s.home_scroll.scroll_to_bottom(); }
                }))
            .child(grow())
            .child(button(outline(c).child(label("이번 달",12.,560.,c.muted)),"today",c,cx,|s,w,cx| {
                s.today();
                s.calendar_focus.focus(w,cx);
            }));
        heading = if previous.year() >= 2000 {
            heading.child(button(square("ChevronLeft",c),"prev-month",c,cx,move |s,w,cx| {
                s.calendar_date(previous.year(),previous.month() as usize,1);
                s.calendar_focus.focus(w,cx);
            }))
        } else { heading.child(square("ChevronLeft",c).opacity(0.33)) };
        heading = heading.child(label(translated!("{}년 {}월",first.year(),first.month()),15.,680.,c.ink));
        heading = if next <= today {
            heading.child(button(square("ChevronRight",c),"next-month",c,cx,move |s,w,cx| {
                if next.month() == today.month() && next.year() == today.year() { s.today(); }
                else { s.calendar_date(next.year(),next.month() as usize,1); }
                s.calendar_focus.focus(w,cx);
            }))
        } else { heading.child(square("ChevronRight",c).opacity(0.33)) };
        let calendar = div().id("journal-grid").track_focus(&self.calendar_focus).flex_none()
            .child(self.calendar_grid(&month,left,cx));
        let daily = self.day_panel(&month,cx);
        let mut goals = card(c).p(px(24.)).w_full().h(px(197. - gap)).child(
            row().w_full().child(label("월간 목표", 16., 680., c.ink)).child(grow()).child(button(
                label("목표 수정", 12., 600., c.muted),
                "goal",
                c,
                cx,
                Self::edit_goal,
            )),
        );
        for (i, (title, value, goal, percent)) in [
            ("완독", translated!("{}권",completed), translated!("{}권", self.goals[0]), (completed * 100).checked_div(self.goals[0]).unwrap_or(0)),
            ("독서 시간", elapsed(total), duration(self.goals[1]), total.saturating_mul(100).checked_div(self.goals[1].saturating_mul(60)).unwrap_or(0)),
        ]
        .into_iter()
        .enumerate()
        {
            goals = goals
                .child(
                    row()
                        .w_full()
                        .mt(px(13.))
                        .mb(px(6.))
                        .gap(px(5.))
                        .child(label(title, 12., 530., c.muted))
                        .child(grow())
                        .child(label(value, 13., 670., c.ink))
                        .child(label(if self.goals[i] > 0 { format!("/ {goal}") } else { interface::tr("목표 미설정").into() }, 12., 500., c.muted)),
                )
                .child(percentage(
                    percent.min(100) as u8,
                    right - 50.,
                    5.,
                    if i == 0 { c.accent } else { c.good },
                    (c.line << 8) | 255,
                ));
        }
        let panels = col().w(px(right)).flex_none().gap(px(gap)).child(daily).child(goals);
        let body = if wide { row() } else { col() };
        let mut view = col().w_full().flex_none().child(heading);
        if self.lib.activity.stats.sync_error {
            view = view.child(row().gap(px(10.)).mb(px(12.))
                .child(line("일부 Readive 기록을 불러올 수 없습니다.",13.,560.,c.muted))
                .child(button(outline(c).child(label("다시 시도",12.,610.,c.accent)),"retry-activity",c,cx,Self::rescan)));
        }
        view.child(body.gap(px(gap)).child(calendar).child(panels))
            .when(self.journal_details,|node| node.child(self.tracking_details(&month,cx)))
    }

    fn calendar_grid(&self, month: &Month, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut summary = row().w_full().h(px(51.)).mb(px(14.));
        for (i,(caption,value)) in [
            ("독서 일수",translated!("{}일",month.active)),("독서 시간",elapsed(month.total)),("완독",translated!("{}권",month.completed))
        ].into_iter().enumerate() {
            if i != 0 { summary = summary.child(rule(c.line,34.)); }
            summary = summary.child(col().flex_1().items_center().child(label(caption,12.,530.,c.muted))
                .child(label(value,19.,720.,c.ink)));
        }
        let mut names = row().w_full().h(px(26.));
        for day in 0..7 { names = names.child(center().flex_1().child(label(interface::weekday(day).to_owned(),12.,590.,c.muted))); }
        let mut grid = card(c).p(px(22.)).w(px(width)).h(px(494.)).child(summary).child(names);
        for y in 0..(month.days.len() + month.offset).div_ceil(7) {
            let mut cells = row().w_full().flex_1().items_stretch().gap(px(5.)).mt(px(5.));
            for x in 0..7 {
                let Some(index) = (y*7+x).checked_sub(month.offset).filter(|&i| i<month.days.len()) else {
                    cells = cells.child(grow());
                    continue;
                };
                let day = index+1;
                let item = &month.days[index];
                let tint = if item.active { mix(c.card,c.accent,0.08 + 0.16 * item.seconds as f32 / month.peak as f32) } else { c.panel };
                let selected = month.selected == day;
                let mut node = col().flex_1().min_w_0().rounded(px(7.)).border_1()
                    .border_color(rgb(if selected { c.accent } else { tint })).bg(rgb(tint))
                    .px(px(if width<525. { 4. } else { 7. })).py(px(3.))
                    .child(label(day.to_string(),12.,650.,if selected { c.accent } else { c.ink }));
                if item.active || item.completed>0 {
                    let caption = if !item.active { translated!("{}권",item.completed) }
                        else if item.seconds<60 { elapsed(item.seconds) }
                        else { translated!("{}분",item.seconds/60) };
                    node = node.child(grow()).child(line(caption,11.,550.,c.ink));
                }
                cells = if day>month.limit { cells.child(node.opacity(0.38)) }
                    else { cells.child(button(node,("day",day),c,cx,move |s,w,cx| {
                        s.day = day;
                        s.calendar_focus.focus(w,cx);
                    })) };
            }
            grid = grid.child(cells);
        }
        let mut key = row().justify_end().w_full().mt(px(12.)).gap(px(4.)).child(label("짧게",11.,490.,c.muted));
        for ratio in [0.08,0.13,0.18,0.24] {
            key = key.child(dot(10.,mix(c.card,c.accent,ratio)).rounded(px(3.)));
        }
        grid.child(key.child(label("길게",11.,490.,c.muted)))
    }

    fn day_panel(&self, month: &Month, cx: &Context<Self>) -> Div {
        let c = self.c;
        let selected = month.selected;
        let day = &month.days[selected-1];
        let mut panel = card(c).p(px(22.)).w_full().h(px(297.)).child(
            row().gap(px(6.)).w_full().mb(px(12.))
                .child(label(translated!("{}월 {}일",month.first.month(),selected),16.,700.,c.ink))
                .child(label(translated!("{}요일",interface::weekday(selected-1+month.offset)),13.,540.,c.muted))
                .child(grow()).child(label(elapsed(day.seconds),16.,710.,c.accent)));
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
                        completed:index==0 && day.completed>0, ..Default::default()
                    });
                }
            }
            if remote>0 { sync = Some((remote,1,0)); }
        }
        if entries.is_empty() && sync.is_none() {
            return panel.child(center().flex_1().child(label("독서 기록이 없습니다.",13.,530.,c.muted)));
        }
        let mut list = col().id(SharedString::from(format!("daily-{}",day.date))).flex_1().min_h_0().w_full().overflow_y_scroll();
        for (i,item) in entries.iter().take(20).enumerate() {
            let (cover,title,subtitle) = if let Some(id) = item.book {
                let book = &self.lib.books[id];
                (self.book_cover(id,37.,55.,4.),book.title.clone(),book.credit())
            } else {
                (center().size(px(37.)).child(icon("BookOpen",20.,c.muted)),item.missing.clone(),"현재 서재에 없는 책".into())
            };
            let row = row().h(px(68.)).flex_none().rounded(px(6.)).w_full().gap(px(10.)).child(cover)
                .child(col().flex_1().min_w_0().gap(px(3.)).child(line(title,14.,640.,c.ink))
                    .child(line(subtitle,12.,510.,c.muted)))
                .when(item.completed,|node| node.child(label("완독",11.,640.,c.good)))
                .child(label(elapsed(item.seconds),13.,620.,c.muted));
            list = if let Some(id) = item.book {
                list.child(button(row,("day-book",i),c,cx,move |s,w,cx| s.read(id,w,cx)))
            } else { list.child(row) };
        }
        if entries.len()>20 {
            list = list.child(label(translated!("외 {}권",entries.len()-20),12.,530.,c.muted).my(px(4.)));
        }
        panel = panel.child(list);
        if let Some((seconds,books,turns)) = sync {
            panel = panel.child(row().mt(px(7.)).gap(px(9.)).w_full().h(px(43.)).flex_none().rounded(px(7.)).bg(rgb(c.tint))
                .px(px(10.)).child(icon("Smartphone",17.,c.accent))
                .child(col().flex_1().min_w_0().child(line("Readive",13.,650.,c.ink))
                    .child(line(translated!("동기화 합계 · {}권 · {}번 넘김",number(books),number(turns)),11.,520.,c.muted)))
                .child(label(elapsed(seconds),13.,650.,c.accent)));
        }
        panel
    }

    fn tracking_details(&self, month: &Month, cx: &Context<Self>) -> Div {
        let c = self.c;
        let stats = &self.lib.activity.stats;
        let mut graph = row().w_full().h(px(85.)).items_end().gap(px(3.)).mt(px(12.));
        for (i,day) in month.days.iter().enumerate() {
            let height = if day.seconds==0 { 1. } else { (day.seconds as f32 * 84. / month.peak as f32).max(3.) };
            let color = if i+1==month.selected { c.accent } else { mix(c.card,c.accent,0.28) };
            let target = col().flex_1().min_w_0().h_full().justify_end().rounded(px(4.))
                .child(div().w_full().rounded(px(3.)).h(px(height)).bg(rgb(color)));
            graph = if i<month.limit {
                graph.child(button(target,("month-bar",i),c,cx,move |s,w,cx| {
                    s.day = i+1;
                    s.calendar_focus.focus(w,cx);
                }))
            } else { graph.child(target.opacity(0.45)) };
        }
        let avg = month.total.checked_div(month.active).unwrap_or_default();
        let caption = if month.total>0 && avg==0 { interface::tr("1분 미만").into() } else { elapsed(avg) };
        let mut info = card(c).w_full().p(px(20.)).mt(px(14.))
            .child(row().w_full().child(label("일별 독서 시간",15.,680.,c.ink)).child(grow())
                .child(label(translated!("읽은 날 평균 {}",caption),13.,610.,c.muted)))
            .child(graph)
            .child(row().justify_between().w_full().mt(px(4.)).mb(px(12.))
                .child(label("1",11.,520.,c.muted)).child(label(month.days.len().div_ceil(2).to_string(),11.,520.,c.muted))
                .child(label(month.days.len().to_string(),11.,520.,c.muted)))
            .child(label("독서 일수에는 이 기기와 Readive에 기록이 있는 날을 포함합니다.",12.,530.,c.muted))
            .child(label("다른 기기의 시간은 일별 합계에만 더합니다. 완독 수는 현재 서재 기준입니다.",12.,530.,c.muted));
        let mut notes = Vec::new();
        if let Some(date) = date_label(&stats.started,"%Y.%m.%d") { notes.push(translated!("기록 시작 {}",date)); }
        if let Some(value) = stats.devices.get(&month.first.format("%Y-%m").to_string()) {
            notes.push(translated!("동기화한 기기 {}대",value));
        }
        if let Some(date) = date_label(&stats.last_sync,"%Y.%m.%d %H:%M") { notes.push(translated!("마지막 동기화 {}",date)); }
        if !notes.is_empty() { info = info.child(line(notes.join("  ·  "),12.,600.,c.ink).mt(px(6.))); }
        info
    }
}

#[cfg(test)]
mod tests {
    use super::{month_end,elapsed,NaiveDate};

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
