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

    pub(crate) fn width(self) -> f32 {
        match self {
            Self::Period => 110.,
            Self::Format | Self::Status => 107.,
            Self::Sort => 119.,
            Self::Direction => 104.,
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
) -> Stateful<Div> {
    let ink = if active { c.accent } else { c.ink };
    let item = row().w_full().flex_none().h(px(interface::row_height(35.))).rounded(c.round(6.)).px(px(10.)).gap(px(8.))
        .when(active, |n| n.bg(rgb(c.tint)))
        .child(center().size(px(16.)).flex_none().when(active, |n| n.child(icon("Check", 15., ink))))
        .child(line(text, 12., if active { 600. } else { 450. }, ink).flex_1());
    let node = button(item, ("option", id), c, cx, action);
    keyboard::checked(active);
    node
}

impl Desk {
    pub(crate) fn recent_options(&self, field: Selector, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let mut body = col().w_full().flex_none();
        match field {
            Selector::Period => {
                for days in [0, 14, 7, 3, 1] {
                    if days == 0 && b.route != Route::Recent { continue; }
                    body = body.child(option(days as usize, period(days), b.period == days, c, cx, move |s, w, cx| {
                        s.browser.period = days;
                        s.refresh(w, cx);
                    }));
                }
            }
            Selector::Format => {
                body = body.child(option(0, "모든 형식", b.formats.is_empty(), c, cx, |s, w, cx| {
                    s.browser.formats.clear();
                    s.refresh(w, cx);
                }));
                for (i, (format, _)) in b.format_choices.iter().enumerate() {
                    let key = format.clone();
                    body = body.child(option(i + 1, format.clone(), b.formats.contains(format), c, cx,
                        move |s, w, cx| {
                            s.browser.formats.clear();
                            s.browser.formats.insert(key.clone());
                            s.refresh(w, cx);
                        }));
                }
            }
            Selector::Status => {
                for (i, filter) in [Filter::Off, Filter::Unread, Filter::Reading, Filter::Done].into_iter().enumerate() {
                    body = body.child(option(i, status(filter), b.filter == filter, c, cx, move |s, w, cx| {
                        s.browser.filter = filter;
                        s.refresh(w, cx);
                    }));
                }
            }
            Selector::Sort if matches!(b.route, Route::Author(_)) => {
                for (i, (sort, caption)) in [(Sort::Title, "제목순"), (Sort::Activity, "최근 추가순")].into_iter().enumerate() {
                    body = body.child(option(i, caption, b.sort == sort, c, cx, move |s, w, cx| {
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
                    body = body.child(option(i, sort_name(b.route, sort), b.sort == sort, c, cx, move |s, w, cx| {
                        s.browser.sort = sort;
                        s.browser.descending = matches!(sort, Sort::Activity | Sort::Progress | Sort::Size | Sort::Date);
                        s.refresh(w, cx);
                    }));
                }
            }
            Selector::Direction => {
                for (i, desc) in [true, false].into_iter().enumerate() {
                    body = body.child(option(i, order(desc), b.descending == desc, c, cx, move |s, w, cx| {
                        s.browser.descending = desc;
                        s.refresh(w, cx);
                    }));
                }
            }
        }
        body
    }

    pub(crate) fn recent_toolbar(&self, cx: &Context<Self>) -> Stateful<Div> {
        let b = &self.browser;
        let c = self.c;
        let mut bar = row().id("recent-controls").flex_1().min_w_0().gap(px(4.)).overflow_x_scroll();
        for (i, field) in Selector::ALL.into_iter().enumerate() {
            let node = row().flex_none().h(px(29.)).px(px(9.)).gap(px(5.)).rounded(c.round(6.))
                .child(label(field.value(b), 12., 560., c.ink)).child(icon("ChevronDown", 11., c.muted));
            bar = bar.child(explain(button(node, ("recent-filter", i), c, cx, move |s, w, cx| {
                s.pop(Menu::RecentOptions(field), w, cx);
            }), field.title(b.route), c));
        }
        let total = b.route.size(&self.lib);
        let count = number(b.entries.len());
        let result = if total >= 1000 && b.route != Route::Recent {
            interface::translated!("최근 1,000개 중 {}개 표시", count)
        } else {
            interface::translated!("{} / {}개 표시", count, number(total))
        };
        bar.child(button(center().h(px(29.)).px(px(8.)).rounded(c.round(6.)).flex_none()
            .child(label("초기화", 12., 550., c.ink)), "clear-list", c, cx, Self::reset_list))
            .child(label(result, 11., 450., c.muted).ml(px(5.)).flex_none())
    }

    pub(crate) fn recent_hint(&self) -> Div {
        let text = match self.browser.route {
            Route::Recent => "최근 읽은 항목을 최대 50개 표시합니다. 마지막으로 읽은 날짜 기준입니다.",
            Route::Added => "현재 등록된 라이브러리 내 파일 중 최근 14일 동안 생성된 파일을 최대 1,000개 표시합니다. 파일 생성 날짜가 없으면 수정 날짜를 사용합니다.",
            _ => "현재 등록된 라이브러리 내 파일 중 최근 14일 동안 수정된 파일을 최대 1,000개 표시합니다. 파일 수정 날짜와 앱에서 도서 정보를 수정한 날짜 중 최신 날짜를 사용합니다.",
        };
        row().h(px(32.)).w_full().flex_none().px(px(12.)).child(line(text, 12., 400., self.c.muted))
    }
}
