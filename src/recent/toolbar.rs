use super::*;
use crate::shell::BarButton;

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

impl Desk {
    fn recent_option(
        &self, id: usize, text: impl interface::Caption, active: bool, cx: &Context<Self>,
        action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static,
    ) -> (Stateful<Div>, SharedString) {
        let c = self.c;
        let key = BarButton::Context(self.menu, "option", id);
        let hover = self.bar_hover.amount(key);
        let ink = if active { c.accent } else { mix(c.ink, c.accent, hover) };
        let caption = text.caption();
        let item = row().w_full().flex_none().h(px(header_hit().max(35.))).rounded(px(6.)).px(px(10.)).gap(px(10.))
            .bg(if active { rgb(c.tint) } else { rgba((c.hover << 8) | (255. * hover) as u32) })
            .child(center().size(px(14.)).flex_none().when(active, |n| n.child(icon("Check", 14., ink))))
            .child(line(caption.clone(), 13., 450., ink).flex_1());
        let node = click(item, ("option", id), cx, action).focus_visible(move |n| n.bg(rgb(c.tint)));
        keyboard::checked(active);
        (self.bar_button(node, key, cx), caption)
    }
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
    gap: f32,
    row_gap: f32,
    captions: Vec<ShapedLine>,
    hint: Vec<ShapedLine>,
}

impl ToolbarLayout {
    fn new(width: f32) -> Self {
        let (padding, gap, row_gap) = if width <= 890. { (5., 2., 2.) }
            else if width <= 1080. { (6., 2., 4.) }
            else { (9., 4., 5.) };
        Self { controls_height: footer_hit().max(29.), padding, gap, row_gap, ..Self::default() }
    }

    fn fit(&mut self, inner: f32, fields: [f32; 6], count: f32, views: f32) {
        let mut used = 0.;
        for (index, width) in fields.into_iter().enumerate() {
            if index > 0 && used + self.gap + width > inner {
                self.break_before[index] = true;
                self.controls_height += self.row_gap + footer_hit().max(29.);
                used = 0.;
            }
            used += if used > 0. { self.gap + width } else { width };
        }
        self.count_below = self.break_before.contains(&true) || used + 10. + count > inner;
        if self.count_below { self.controls_height += 6. + Self::line_height(); }
        self.views_below = self.count_below || used + 10. + count + 7. + views > inner;
    }

    fn line_height() -> f32 { (interface::size(11.) * 1.45).round() }
}

impl Desk {
    pub(crate) fn recent_options(&self, field: Selector, w: &Window, cx: &Context<Self>) -> (Div, f32) {
        let b = &self.browser;
        let mut options = Vec::new();
        match field {
            Selector::Period => {
                for days in [0, 14, 7, 3, 1] {
                    if days == 0 && b.route != Route::Recent { continue; }
                    options.push(self.recent_option(days as usize, period(days), b.period == days, cx, move |s, w, cx| {
                        s.browser.period = days;
                        s.refresh(w, cx);
                    }));
                }
            }
            Selector::Format => {
                options.push(self.recent_option(0, "모든 형식", b.formats.is_empty(), cx, |s, w, cx| {
                    s.browser.formats.clear();
                    s.refresh(w, cx);
                }));
                for (i, (format, _)) in b.format_choices.iter().enumerate() {
                    let key = format.clone();
                    options.push(self.recent_option(i + 1, format.clone(), b.formats.contains(format), cx,
                        move |s, w, cx| {
                            s.browser.formats.clear();
                            s.browser.formats.insert(key.clone());
                            s.refresh(w, cx);
                        }));
                }
            }
            Selector::Status => {
                for (i, filter) in [Filter::Off, Filter::Unread, Filter::Reading, Filter::Done].into_iter().enumerate() {
                    options.push(self.recent_option(i, status(filter), b.filter == filter, cx, move |s, w, cx| {
                        s.browser.filter = filter;
                        s.refresh(w, cx);
                    }));
                }
            }
            Selector::Sort if matches!(b.route, Route::Author(_)) => {
                for (i, (sort, caption)) in [(Sort::Title, "제목순"), (Sort::Activity, "최근 추가순")].into_iter().enumerate() {
                    options.push(self.recent_option(i, caption, b.sort == sort, cx, move |s, w, cx| {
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
                    options.push(self.recent_option(i, sort_name(b.route, sort), b.sort == sort, cx, move |s, w, cx| {
                        s.browser.sort = sort;
                        s.browser.descending = matches!(sort, Sort::Activity | Sort::Progress | Sort::Size | Sort::Date);
                        s.refresh(w, cx);
                    }));
                }
            }
            Selector::Direction => {
                for (i, desc) in [true, false].into_iter().enumerate() {
                    options.push(self.recent_option(i, order(desc), b.descending == desc, cx, move |s, w, cx| {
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
        let mut layout = ToolbarLayout::new(width);
        let mut fields = [0.; 6];
        let c = self.c;
        // The narrow shelf hides UiIcon chevrons. Recent lists use a
        // Font Awesome caret, which retains its gap at every width.
        let caret = layout.gap + 2. + 9. * interface::scale();
        let normal = Lettering::listing(11., 550., c.ink);
        let muted = Lettering::listing(11., 500., c.muted);
        for (i, field) in Selector::ALL.into_iter().enumerate() {
            let face = if self.menu == Menu::RecentOptions(field) { Lettering::workspace(11., 650., c.accent) } else { normal };
            let text = face.shape(&field.value(&self.browser), w);
            fields[i] = f32::from(text.width) + 2. * layout.padding + caret;
            layout.captions.push(text);
        }
        let reset = normal.shape(interface::tr("초기화"), w);
        fields[5] = f32::from(reset.width) + 2. * layout.padding;
        layout.captions.push(reset);
        let count = muted.shape(&self.recent_count(), w);
        layout.fit(inner, fields, f32::from(count.width), self.view_controls_width(w, width));
        layout.captions.push(count);
        layout.hint = muted.normal_lines(interface::tr(self.recent_hint_text()), px((width - 24.).max(1.)), None, w);
        layout.hint_height = 16. + ToolbarLayout::line_height() * layout.hint.len().max(1) as f32;
        layout
    }

    pub(crate) fn recent_toolbar(&self, cx: &Context<Self>) -> Div {
        let b = &self.browser;
        let c = self.c;
        let layout = &b.recent_layout;
        let mut bar = col().gap(px(layout.row_gap)).when_else(layout.views_below, |n| n.w_full().flex_none(), |n| n.flex_1());
        let mut row_items = row().gap(px(layout.gap)).flex_none();
        let height = px(footer_hit().max(29.));
        let button = |i: usize, open, key| {
            let hover = self.bar_hover.amount(key);
            let bg = if open { rgb(c.tint) } else { rgba((c.hover << 8) | (255. * hover) as u32) };
            row().flex_none().h(height).px(px(layout.padding)).gap(px(layout.gap + 2.)).rounded(px(6.)).bg(bg)
                .child(shaped_caption(layout.captions[i].clone(), interface::size(11.)))
        };
        for (i, field) in Selector::ALL.into_iter().enumerate() {
            if layout.break_before[i] {
                bar = bar.child(row_items);
                row_items = row().gap(px(layout.gap)).flex_none();
            }
            let key = BarButton::Browse("recent-filter", i);
            let open = self.menu == Menu::RecentOptions(field);
            let node = button(i, open, key)
                .child(icon("ToolCaretDown", 9. * interface::scale(), if open { c.accent } else { c.ink }));
            row_items = row_items.child(self.bar_button(click(node, ("recent-filter", i), cx, move |s, w, cx| {
                s.pop(Menu::RecentOptions(field), w, cx);
            }).when(!open, |n| n.focus_visible(move |n| n.bg(rgb(c.hover)))), key, cx));
        }
        if layout.break_before[5] {
            bar = bar.child(row_items);
            row_items = row().gap(px(layout.gap)).flex_none();
        }
        let reset = BarButton::Browse("clear-list", 0);
        let clear = click(button(5, false, reset), "clear-list", cx, Self::reset_list)
            .focus_visible(move |n| n.bg(rgb(c.hover)));
        row_items = row_items.child(self.bar_button(clear, reset, cx));
        let count = shaped_caption(layout.captions[6].clone(), ToolbarLayout::line_height());
        if layout.count_below {
            bar.child(row_items).child(count.mt(px(6. - layout.row_gap)))
        } else {
            bar.child(row_items.child(count.ml(px(10. - layout.gap))))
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
        let layout = &self.browser.recent_layout;
        row().h(px(layout.hint_height)).w_full().flex_none().px(px(12.))
            .child(shaped_paragraph(layout.hint.clone(), self.browse_width() - 24., ToolbarLayout::line_height()))
    }
}

#[cfg(test)]
mod tests {
    use super::ToolbarLayout;

    #[test]
    fn reader_toolbar_wraps_views_then_count_then_individual_filters() {
        let fit = |width| {
            let mut layout = ToolbarLayout::new(1056.);
            layout.fit(width, [100.; 6], 120., 270.);
            layout
        };
        let single = fit(1017.);
        assert!(!single.views_below && !single.count_below);
        assert_eq!(single.padding, 6.);
        let stacked = fit(1016.);
        assert_eq!(stacked.padding, single.padding);
        assert!(stacked.views_below && !stacked.count_below);
        assert_eq!(stacked.controls_height, single.controls_height);
        let two_rows = fit(735.);
        assert!(two_rows.views_below && two_rows.count_below);
        assert!(!two_rows.break_before.contains(&true));
        let narrow = fit(304.);
        assert_eq!(narrow.break_before, [false, false, false, true, false, false]);
        assert_eq!(narrow.controls_height - two_rows.controls_height, 33.);
        let mut small = ToolbarLayout::new(890.);
        small.fit(304., [100.; 6], 120., 270.);
        assert_eq!((small.padding, small.gap, small.row_gap), (5., 2., 2.));
        assert_eq!(small.controls_height - two_rows.controls_height, 31.);
        let wide = ToolbarLayout::new(1081.);
        assert_eq!((wide.padding, wide.gap, wide.row_gap), (9., 4., 5.));
    }
}
