//! FolderToolbar and FolderMoreMenu use a compact dropdown, with independent
//! format, status, initial and visibility choices.
use super::*;
use crate::shell::BarButton;

pub(crate) fn heading(text: &'static str, c: Colors) -> Div {
    row().w_full().flex_none().h(px(interface::row_height(33.))).px(px(8.))
        .child(label(text, 12., 650., c.muted))
}

impl Desk {
    fn option_colors(&self, key: BarButton, active: bool) -> (u32, Rgba) {
        let c = self.c;
        let hover = self.bar_hover.amount(key);
        if active {
            (c.accent, rgb(mix(c.tint, c.hover, hover)))
        } else {
            (mix(c.ink, c.accent, hover), rgba((c.hover << 8) | (255. * hover) as u32))
        }
    }

    fn option(&self, key: BarButton, text: impl interface::Caption, active: bool) -> Div {
        let (ink, bg) = self.option_colors(key, active);
        row().w_full().flex_none().h(px(interface::row_height(33.))).rounded(px(7.)).px(px(9.)).gap(px(7.))
            .bg(bg).child(line(text, 13., 450., ink).flex_1())
            .when(active, |n| n.child(icon("Check", 15., ink)))
    }

    fn option_button(
        &self, id: usize, text: impl interface::Caption, active: bool, cx: &Context<Self>,
        action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static,
    ) -> Stateful<Div> {
        let key = BarButton::Browse(if self.menu == Menu::Group { "group-item" } else { "sort-item" }, id);
        let button = click(self.option(key, text, active), ("option", id), cx, move |s, w, cx| {
            s.menu = Menu::None;
            s.focus.focus(w, cx);
            action(s, w, cx);
        });
        keyboard::checked(active);
        self.bar_button(button, key, cx)
    }

    fn chip_button(
        &self, id: (&'static str, usize), text: impl interface::Caption, on: bool, cx: &Context<Self>,
        action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static,
    ) -> Stateful<Div> {
        let key = BarButton::Browse(id.0, id.1);
        let (ink, bg) = self.option_colors(key, on);
        let cell = center().flex_none().h(px(interface::row_height(33.))).px(px(9.)).rounded(px(7.))
            .bg(bg).child(label(text, 13., 450., ink));
        let target = if id.0 == "all-formats" { ElementId::from(id.0) } else { id.into() };
        let node = click(cell, target, cx, action);
        keyboard::checked(on);
        self.bar_button(node, key, cx)
    }
}

impl Menu {
    pub(super) fn dropdown_gap(self) -> f32 {
        match self {
            Self::Scope | Self::Target => 10.,
            Self::OrgFolders | Self::OrgRules => 0.,
            Self::ArchivePattern => 3.,
            _ if self.browse_dropdown() => 6.,
            _ => 4.,
        }
    }

    pub(crate) fn toolbar_dropdown(self) -> bool {
        self.browse_dropdown() && !matches!(self, Self::LayoutChoice(_))
    }

    pub(crate) fn browse_dropdown(self) -> bool {
        matches!(self, Self::NoteFilter(_) | Self::Filter | Self::Group | Self::Sort | Self::Initials | Self::More |
            Self::Layouts | Self::LayoutChoice(_) | Self::RecentOptions(_) | Self::Scope | Self::Target | Self::Language)
    }
}

impl Desk {
    pub(super) fn more_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let mut body = col().w_full().flex_none();
        let mut add = |id: usize, glyph: &'static str, text: &'static str, enabled: bool, checked: bool,
            action: fn(&mut Desk, &mut Window, &mut Context<Desk>)| {
            let color = if !enabled { c.disabled } else if checked { c.accent } else { c.ink };
            let item = row().w_full().h(px(interface::row_height(33.))).px(px(9.)).gap(px(9.)).flex_none()
                .rounded(c.round(7.)).when(checked, |n| n.bg(rgb(c.tint)))
                .child(icon(glyph, 16., color)).child(line(text, 13., 450., color).flex_1());
            let next = std::mem::replace(&mut body, div());
            body = if enabled {
                let entry = button(item, ("more-item", id), c, cx, move |s, w, cx| {
                    s.menu = Menu::None;
                    s.focus.focus(w, cx);
                    action(s, w, cx);
                });
                keyboard::checked(checked);
                next.child(entry)
            } else { next.child(item) };
        };
        let collection = b.route == Route::Collections;
        let busy = self.pending || self.work_busy() || self.checking_matches();
        add(0, "Columns3", "컬럼과 레이아웃", true, false, |s, w, cx| s.edit_layout(None, w, cx));
        add(1, "Download", "CSV 내보내기", !self.table.exporting, false, Self::export_table);
        if !collection {
            let (icon, title) = if self.right_detail { ("PanelBottom", "상세를 아래로") } else { ("PanelRight", "상세를 오른쪽으로") };
            add(2, icon, title, true, false, |s, _, _| s.toggle_right());
        }
        add(3, "SquareCheck", "결과 전체 선택", !b.entries.is_empty(), false, |s, _, _| s.browser.all(&s.lib));
        if !collection {
            let enabled = self.matching_enabled();
            add(4, "Files", if enabled { "중복 검사 끄기" } else { "중복 검사" },
                self.lib.local && !self.pending, enabled, Self::auto_matches);
            add(5, "ScanSearch", "누락 권수 확인", !busy && !self.lib.detecting_gaps, false, Self::check_missing_volumes);
            let files = !b.selection.indices.is_empty() && b.selection.indices.iter()
                .all(|&i| matches!(b.entries.get(i), Some(Entry::Book(id)) if *id < self.lib.registered().len()));
            add(6, "FilePenLine", "일괄 이름 변경", self.lib.local && files && !self.opening_book && !self.tracking_reader,
                false, Self::rename_selection);
        }
        body
    }

    pub(super) fn group_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut body = col().w_full().child(heading("그룹화", c));
        for (i, (g, _)) in Group::OPTIONS.into_iter().enumerate() {
            let text = if g == Group::Off { "없음" } else { g.label() };
            body = body.child(self.option_button(i, text, g == self.browser.group, cx, move |s, w, cx| {
                s.browser.group = g;
                s.browser.folded.clear();
                s.refresh(w, cx);
            }));
        }
        body
    }

    pub(super) fn sort_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let mut body = col().w_full().child(heading("정렬 기준", c));
        let activity = b.route.activity_sort().then_some(Sort::Activity);
        for (i, sort) in activity.into_iter().chain(Sort::BROWSE).enumerate() {
            let text = if sort == Sort::Activity { b.route.activity_label() } else { sort.text() };
            body = body.child(self.option_button(i, text, sort == b.sort, cx, move |s, w, cx| {
                s.browser.sort = sort;
                s.browser.descending = false;
                s.refresh(w, cx);
            }));
        }
        let key = BarButton::Browse("toggle-sort", 0);
        let (ink, _) = self.option_colors(key, false);
        let order = self.option(key, "오름차순/내림차순 전환", false)
            .child(icon(if b.descending { "ArrowDown" } else { "ArrowUp" }, 15., ink));
        let toggle = click(order, "toggle-sort", cx, |s, w, cx| s.set_sort(s.browser.sort, w, cx));
        body.child(hairline(c.line).my(px(6.))).child(self.bar_button(toggle, key, cx))
    }

    pub(super) fn initial_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let mut choices = row().w_full().flex_wrap().gap_y(px(2.));
        for (i, key) in std::iter::once(None).chain(b.initial_choices.iter().map(|&(key, _)| Some(key))).enumerate() {
            let title = key.map(library::initial_label).unwrap_or_else(|| interface::tr("전체").to_owned());
            let cell = self.chip_button(("pick-initial", i), title, key == b.initial_filter, cx, move |s, w, cx| {
                s.browser.initial_filter = key.filter(|_| key != s.browser.initial_filter);
                s.refresh(w, cx);
            }).w(relative(0.2)).px_0();
            choices = choices.child(if let Some(ch) = key {
                explain(cell, format!("{} · {}", library::initial_label(ch), number(b.initial_choices[i - 1].1)), c)
            } else { cell });
        }
        col().w_full().child(heading("제목 초성", c)).child(choices)
    }

    fn update_filter(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let focus = w.focused(cx);
        self.browser.folded.clear();
        self.refresh(w, cx);
        self.menu = Menu::Filter;
        if let Some(focus) = focus { w.focus(&focus, cx); }
    }

    pub(super) fn filter_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let mut formats = row().w_full().flex_wrap()
            .child(self.chip_button(("all-formats", 0), "전체", b.formats.is_empty(), cx, |s, w, cx| {
                s.browser.formats.clear();
                s.update_filter(w, cx);
            }));
        let extra = b.formats.iter().filter(|name| !b.format_choices.iter().any(|(v, _)| v == *name)).map(|key| (key, 0));
        for (i, (name, n)) in b.format_choices.iter().map(|(key, n)| (key, *n)).chain(extra).enumerate() {
            let key = name.clone();
            let cell = self.chip_button(("filter-format", i), name.clone(), b.formats.contains(name), cx, move |s, w, cx| {
                if !s.browser.formats.remove(&key) { s.browser.formats.insert(key.clone()); }
                s.update_filter(w, cx);
            });
            formats = formats.child(explain(cell, format!("{name} · {}", number(n)), c));
        }
        let mut status = row().w_full().flex_wrap();
        for (i, f) in [Filter::Off, Filter::Unread, Filter::Reading, Filter::Done].into_iter().enumerate() {
            let name = if f == Filter::Off { "전체" } else { f.label() };
            status = status.child(self.chip_button(("filter-status", i), name, f == b.filter, cx, move |s, w, cx| {
                s.browser.filter = f;
                s.update_filter(w, cx);
            }));
        }
        let folder = matches!(b.route, Route::Folder(_)) && !b.full_search();
        let mut display = row().w_full().flex_wrap();
        for (i, (text, hint, on)) in [
            ("하위 폴더 포함", "하위 폴더의 파일도 목록에 함께 표시합니다.", folder && b.recursive),
            ("파일만 보기", "목록에서 폴더를 숨기고 파일만 표시합니다.", b.files_only),
            ("메타데이터 없음", "메타데이터가 없는 파일만 보기", b.missing_metadata),
        ].into_iter().enumerate() {
            let enabled = i > 0 || folder && !self.pending && !self.checking_matches();
            let width = if i == 2 || interface::scale() > 1.2 { 1. } else { 0.5 };
            let key = BarButton::Browse("filter-display", i);
            let (ink, bg) = self.option_colors(key, on);
            let entry = row().w(relative(width)).h(px(interface::row_height(33.))).gap(px(7.))
                .rounded(px(7.)).px(px(9.)).bg(bg)
                .child(icon(if on { "SquareCheck" } else { "Square" }, 15., ink))
                .child(line(text, 13., 450., ink).flex_1());
            if !enabled { display = display.child(entry.opacity(0.5)); continue; }
            let toggle = click(entry, ("filter-display", i), cx, move |s, w, cx| {
                match i {
                    0 => s.browser.recursive = !s.browser.recursive,
                    1 => s.browser.files_only = !s.browser.files_only,
                    _ => s.browser.missing_metadata = !s.browser.missing_metadata,
                }
                s.update_filter(w, cx);
            });
            keyboard::checked(on);
            display = display.child(explain(self.bar_button(toggle, key, cx), hint, c));
        }
        let count = number(b.export_rows().len());
        let show = if b.folders > 0 { interface::translated!("{}개 보기", count) }
            else { interface::translated!("{}권 보기", count) };
        let reset_key = BarButton::Browse("filter-reset", 0);
        let results_key = BarButton::Browse("filter-results", 0);
        let reset = center().h(px(interface::row_height(33.))).px(px(9.)).rounded(px(7.))
            .bg(self.option_colors(reset_key, false).1).child(label("필터 초기화", 13., 600., c.accent));
        let footer = row().w_full().mt(px(12.)).border_t_1().border_color(rgb(c.line))
            .pt(px(12.)).px(px(6.)).pb(px(4.)).gap(px(8.)).justify_between().flex_wrap();
        let footer = if folder && b.recursive && (self.pending || self.checking_matches()) {
            footer.child(reset.opacity(0.5))
        } else {
            let clear = click(reset, "filter-reset", cx, move |s, w, cx| {
                s.browser.formats.clear();
                s.browser.initial_filter = None;
                s.browser.filter = Filter::Off;
                s.browser.missing_metadata = false;
                s.browser.files_only = false;
                if folder { s.browser.recursive = false; }
                s.refresh(w, cx);
            });
            footer.child(self.bar_button(clear, reset_key, cx))
        };
        let bg = mix(c.accent, c.ink, self.bar_hover.amount(results_key) * 0.14);
        let results = center().min_w(px(70.)).h(px(interface::row_height(36.))).px(px(9.)).rounded(px(7.))
            .bg(rgb(bg)).child(label(show, 13., 600., c.button));
        let close = click(results, "filter-results", cx, |s, w, cx| {
            s.menu = Menu::None;
            s.focus.focus(w, cx);
        });
        col().w_full().flex_none().child(heading("파일 형식", c)).child(formats)
            .child(heading("읽기 상태", c)).child(status)
            .child(heading("표시 항목", c)).child(display)
            .child(footer.child(self.bar_button(close, results_key, cx)))
    }

    pub(super) fn search_choices(&self, scope: bool, cx: &Context<Self>) -> Div {
        use find::Target;
        let c = self.c;
        let mut body = col().w_full();
        for (i, target) in [Target::Metadata, Target::Content, Target::All].into_iter().enumerate() {
            if scope && i == 2 { break; }
            let global = i == 1;
            let title = if !scope { target.label() } else if global { "전체 서재" } else { "현재 위치" };
            let selected = if scope { global == self.browser.global_search } else { target == self.browser.target };
            let key = BarButton::Browse(if scope { "scope-option" } else { "target-option" }, i);
            let (ink, bg) = self.option_colors(key, selected);
            let cell = row().w_full().h(px(interface::row_height(34.))).px(px(10.)).rounded(px(6.)).gap(px(5.))
                .bg(bg)
                .child(center().w(px(14.)).when(selected, |n| n.child(icon("Check", 14., c.accent))))
                .child(label(title, 13., if selected { 600. } else { 450. }, ink));
            let toggle = click(cell, ("option", i), cx, move |s, w, cx| {
                if selected { s.menu = Menu::None; return; }
                if scope {
                    s.browser.global_search = global;
                    s.browser.reset_filters();
                    s.browser.folded.clear();
                    s.apply_search(String::new(), w, cx);
                } else {
                    s.browser.target = target;
                    s.browser.query.clear();
                    s.find.invalidate(&mut s.browser);
                    s.refresh(w, cx);
                }
            });
            body = body.child(self.bar_button(toggle, key, cx));
            keyboard::checked(selected);
        }
        body
    }
}
