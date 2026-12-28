use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Selector {
    Period,
    Format,
    Status,
    Sort,
    Direction,
}

impl Selector {
    const ALL: [Self; 5] = [Self::Period, Self::Format, Self::Status, Self::Sort, Self::Direction];

    pub(crate) fn title(self, route: Route) -> &'static str {
        match self {
            Self::Period => route.activity_label(),
            Self::Format => "파일 형식",
            Self::Status => "읽기 상태",
            Self::Sort => "정렬 기준",
            Self::Direction => "정렬 방향",
        }
    }

    fn value(self, b: &Browser) -> String {
        match self {
            Self::Period => period(b.period),
            Self::Format => b.formats.first().cloned().unwrap_or_else(|| interface::tr("모든 형식").to_owned()),
            Self::Status => interface::tr(status(b.filter)).to_owned(),
            Self::Sort => interface::tr(sort_name(b.route, b.sort)).to_owned(),
            Self::Direction => interface::tr(order(b.descending)).to_owned(),
        }
    }
}

fn period(days: u8) -> String {
    if days == 0 { interface::tr("전체 기간").to_owned() } else { interface::translated!("최근 {}일", days) }
}

fn status(filter: Filter) -> &'static str {
    match filter {
        Filter::Off => "모든 상태",
        Filter::Unread => "읽지 않음",
        Filter::Done => "모두 읽음",
        other => other.label(),
    }
}

fn order(desc: bool) -> &'static str {
    if desc { "내림차순" } else { "오름차순" }
}

fn sort_name(route: Route, sort: Sort) -> &'static str {
    match sort {
        Sort::Activity => route.activity_label(),
        Sort::Progress => "읽기 진행률",
        other => other.text(),
    }
}

fn option(
    id: usize, text: impl interface::Caption, active: bool, c: Colors, cx: &Context<Desk>,
    action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static,
) -> (Stateful<Div>, SharedString) {
    let ink = if active { c.accent } else { c.ink };
    let caption = text.caption();
    let item = row().w_full().flex_none().h(px(header_hit().max(35.))).rounded(c.round(6.)).px(px(10.)).gap(px(10.))
        .group("recent-option").when(active, |n| n.bg(rgb(c.tint)))
        .child(center().size(px(14.)).flex_none().when(active, |n| n.child(icon("Check", 14., ink))))
        .child(line(caption.clone(), 13., 450., ink).flex_1()
            .group_hover("recent-option", move |n| n.text_color(rgb(c.accent))));
    let node = click(item, ("option", id), cx, action)
        .when(!active, |n| n.hover(move |n| n.bg(rgb(c.hover))));
    keyboard::checked(active);
    (node, caption)
}

// The virtual shelf, pointer hit testing and detail panel share the same top
// edge. Resolve the two levels of wrapping before any of them use that edge.
#[derive(Default)]
pub(crate) struct ToolbarLayout {
    pub(crate) views_below: bool,
    pub(crate) controls_height: f32,
    pub(crate) hint_height: f32,
    break_before: [bool; 6],
    count_below: bool,
    padding: f32,
}

impl ToolbarLayout {
    fn fit(inner: f32, fields: [f32; 6], count: f32, views: f32) -> Self {
        // A font fallback can add a few pixels to each caption. Use the compact
        // toolbar inset before moving the view switch to a second row.
        let sides = 2. * fields.len() as f32;
        let full = fields.iter().sum::<f32>() + 5. * 2. + 10. + count + 7. + views;
        let trim = if full > inner && full - inner <= sides * 2. {
            ((full - inner) / sides).ceil()
        } else { 0. };
        let mut result = Self {
            controls_height: footer_hit().max(29.), padding: 6. - trim, ..Self::default()
        };
        let mut used = 0.;
        for (index, width) in fields.into_iter().enumerate() {
            let width = width - trim * 2.;
            if index > 0 && used + 2. + width > inner {
                result.break_before[index] = true;
                result.controls_height += 2. + footer_hit().max(29.);
                used = 0.;
            }
            used += if used > 0. { 2. + width } else { width };
        }
        result.count_below = result.break_before.contains(&true) || used + 10. + count > inner;
        if result.count_below { result.controls_height += 6. + Self::line_height(); }
        result.views_below = result.count_below || used + 10. + count + 7. + views > inner;
        result
    }

    fn line_height() -> f32 { (interface::size(11.) * 1.45).round() }
}

impl Desk {
    pub(crate) fn recent_options(&self, field: Selector, w: &Window, cx: &Context<Self>) -> (Div, f32) {
        let c = self.c;
        let b = &self.browser;
        let mut options = Vec::new();
        match field {
            Selector::Period => {
                for days in [0, 14, 7, 3, 1] {
                    if days == 0 && b.route != Route::Recent { continue; }
                    options.push(option(days as usize, period(days), b.period == days, c, cx, move |s, w, cx| {
                        s.browser.period = days;
                        s.refresh(w, cx);
                    }));
                }
            }
            Selector::Format => {
                options.push(option(0, "모든 형식", b.formats.is_empty(), c, cx, |s, w, cx| {
                    s.browser.formats.clear();
                    s.refresh(w, cx);
                }));
                for (i, (format, _)) in b.format_choices.iter().enumerate() {
                    let key = format.clone();
                    options.push(option(i + 1, format.clone(), b.formats.contains(format), c, cx,
                        move |s, w, cx| {
                            s.browser.formats.clear();
                            s.browser.formats.insert(key.clone());
                            s.refresh(w, cx);
                        }));
                }
            }
            Selector::Status => {
                for (i, filter) in [Filter::Off, Filter::Unread, Filter::Reading, Filter::Done].into_iter().enumerate() {
                    options.push(option(i, status(filter), b.filter == filter, c, cx, move |s, w, cx| {
                        s.browser.filter = filter;
                        s.refresh(w, cx);
                    }));
                }
            }
            Selector::Sort if matches!(b.route, Route::Author(_)) => {
                for (i, (sort, caption)) in [(Sort::Title, "제목순"), (Sort::Activity, "최근 추가순")].into_iter().enumerate() {
                    options.push(option(i, caption, b.sort == sort, c, cx, move |s, w, cx| {
                        s.browser.sort = sort;
                        s.browser.descending = sort == Sort::Activity;
                        s.refresh(w, cx);
                    }));
                }
            }
            Selector::Sort => {
                let mut choices = vec![Sort::Activity, Sort::Column(8), Sort::Title, Sort::Author, Sort::Column(7),
                    Sort::Format, Sort::Size, Sort::Date];
                if b.route == Route::Recent { choices.push(Sort::Progress); }
                if !choices.contains(&b.sort) { choices.push(b.sort); }
                for (i, sort) in choices.into_iter().enumerate() {
                    options.push(option(i, sort_name(b.route, sort), b.sort == sort, c, cx, move |s, w, cx| {
                        s.browser.sort = sort;
                        s.browser.descending = matches!(sort, Sort::Activity | Sort::Progress | Sort::Size | Sort::Date);
                        s.refresh(w, cx);
                    }));
                }
            }
            Selector::Direction => {
                for (i, desc) in [true, false].into_iter().enumerate() {
                    options.push(option(i, order(desc), b.descending == desc, c, cx, move |s, w, cx| {
                        s.browser.descending = desc;
                        s.refresh(w, cx);
                    }));
                }
            }
        }
        // Include the check mark and spacing on both the menu and the row.
        let mut width = self.keys.anchor().map_or(0., |r| f32::from(r.size.width));
        let mut body = col().w_full().flex_none();
        for (item, text) in options {
            width = width.max(56. + plain_width(w, &text, 13., 450.));
            body = body.child(item);
        }
        (body, width)
    }

    fn recent_count(&self) -> String {
        let b = &self.browser;
        let total = b.route.size(&self.lib);
        let count = number(b.entries.len());
        if total >= 1000 && b.route != Route::Recent {
            interface::translated!("최근 1,000개 중 {}개 표시", count)
        } else {
            interface::translated!("{} / {}개 표시", count, number(total))
        }
    }

    pub(crate) fn measure_recent_toolbar(&self, w: &Window) -> ToolbarLayout {
        let width = self.browse_width();
        let inner = width - 2. * f32::from(self.browse_padding());
        let mut fields = [0.; 6];
        for (i, field) in Selector::ALL.into_iter().enumerate() {
            let weight = if self.menu == Menu::RecentOptions(field) { 650. } else { 550. };
            fields[i] = plain_width(w, &field.value(&self.browser), 11., weight) + 17. + interface::size(9.);
        }
        fields[5] = caption_width(w, "초기화", 11., 550.) + 12.;
        let count = plain_width(w, &self.recent_count(), 11., 500.);
        let mut layout = ToolbarLayout::fit(inner, fields, count, self.recent_view_width(w, width));
        let size = px(interface::size(11.));
        let line = px(ToolbarLayout::line_height());
        let text: SharedString = interface::tr(self.recent_hint_text()).into();
        let run = TextRun { len: text.len(), font: interface::ui_font(500.), color: rgb(self.c.muted).into(),
            background_color: None, underline: None, strikethrough: None };
        let wrap = px((width - 24.).floor().max(1.));
        let rows = w.text_system().shape_text(text, size, &[run], Some(wrap), None).unwrap_or_default();
        let height = rows.iter().fold(px(0.), |h, row| h + row.size(line).height);
        layout.hint_height = 16. + f32::from(height.max(line));
        layout
    }

    pub(crate) fn recent_toolbar(&self, cx: &Context<Self>) -> Div {
        let b = &self.browser;
        let c = self.c;
        let layout = &b.recent_layout;
        let mut bar = col().gap(px(2.)).when_else(layout.views_below, |n| n.w_full().flex_none(), |n| n.flex_1());
        let mut row_items = row().gap(px(2.)).flex_none();
        for (i, field) in Selector::ALL.into_iter().enumerate() {
            if layout.break_before[i] {
                bar = bar.child(row_items);
                row_items = row().gap(px(2.)).flex_none();
            }
            let open = self.menu == Menu::RecentOptions(field);
            let ink = if open { c.accent } else { c.ink };
            let node = row().flex_none().h(px(footer_hit().max(29.))).px(px(layout.padding)).gap(px(5.)).rounded(c.round(3.))
                .when(open, |n| n.bg(rgb(c.tint)))
                .max_w_full().child(line(field.value(b), 11., if open { 650. } else { 550. }, ink))
                .child(icon("ToolCaretDown", interface::size(9.), ink));
            row_items = row_items.child(explain(button(node, ("recent-filter", i), c, cx, move |s, w, cx| {
                s.pop(Menu::RecentOptions(field), w, cx);
            }), field.title(b.route), c));
        }
        if layout.break_before[5] {
            bar = bar.child(row_items);
            row_items = row().gap(px(2.)).flex_none();
        }
        row_items = row_items.child(button(center().h(px(footer_hit().max(29.))).px(px(layout.padding)).rounded(c.round(3.)).flex_none()
            .child(label("초기화", 11., 550., c.ink)), "clear-list", c, cx, Self::reset_list));
        let count = line(self.recent_count(), 11., 500., c.muted).line_height(px(ToolbarLayout::line_height()));
        if layout.count_below {
            bar.child(row_items).child(count.mt(px(4.)))
        } else {
            bar.child(row_items.child(count.ml(px(8.))))
        }
    }

    fn recent_hint_text(&self) -> &'static str {
        match self.browser.route {
            Route::Recent => "최근 읽은 항목을 최대 50개 표시합니다. 마지막으로 읽은 날짜 기준입니다.",
            Route::Added => "현재 등록된 라이브러리 내 파일 중 최근 14일 동안 생성된 파일을 최대 1,000개 표시합니다. 파일 생성 날짜가 없으면 수정 날짜를 사용합니다.",
            _ => "현재 등록된 라이브러리 내 파일 중 최근 14일 동안 수정된 파일을 최대 1,000개 표시합니다. 파일 수정 날짜와 앱에서 도서 정보를 수정한 날짜 중 최신 날짜를 사용합니다.",
        }
    }

    pub(crate) fn recent_hint(&self) -> Div {
        row().h(px(self.browser.recent_layout.hint_height)).w_full().flex_none().px(px(12.))
            .child(label(self.recent_hint_text(), 11., 500., self.c.muted).whitespace_normal()
                .line_height(px(ToolbarLayout::line_height())).w_full())
    }
}

#[cfg(test)]
mod tests {
    use super::ToolbarLayout;

    #[test]
    fn reader_toolbar_wraps_views_then_count_then_individual_filters() {
        let fit = |width| ToolbarLayout::fit(width, [100.; 6], 120., 270.);
        let single = fit(1017.);
        assert!(!single.views_below && !single.count_below);
        assert_eq!(single.padding, 6.);
        let compact = fit(993.);
        assert_eq!(compact.padding, 4.);
        assert!(!compact.views_below && !compact.count_below);
        let stacked = fit(992.);
        assert!(stacked.views_below && !stacked.count_below);
        assert_eq!(stacked.controls_height, single.controls_height);
        let two_rows = fit(735.);
        assert!(two_rows.views_below && two_rows.count_below);
        assert!(!two_rows.break_before.contains(&true));
        let narrow = fit(304.);
        assert_eq!(narrow.break_before, [false, false, false, true, false, false]);
        assert_eq!(narrow.controls_height - two_rows.controls_height, 31.);
    }
}
