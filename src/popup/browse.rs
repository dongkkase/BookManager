//! FolderToolbar and FolderMoreMenu use a compact dropdown, with independent
//! format, status, initial and visibility choices.
use super::*;
use crate::shell::BarButton;

pub(crate) fn list_item_height() -> Pixels {
    px(header_hit().max(33.))
}

// ToolbarDropdown.css sets -.022em on the list. The headings inherit
// the same pixel spacing even though their own font is smaller.
pub(crate) fn menu_face(points: f32, weight: f32, ink: u32) -> Lettering {
    let mut face = Lettering::listing(points, weight, ink);
    face.spacing = -0.022 * interface::size(13.) / face.size;
    face
}

fn menu_label(text: impl interface::Caption, weight: f32, ink: u32, w: &Window) -> Div {
    let face = menu_face(13., weight, ink);
    shaped_caption(face.shape(&text.caption(), w), face.size * 1.4)
}

pub(crate) fn heading(text: &'static str, c: Colors) -> Div {
    row().w_full().flex_none().h(px(16. + 1.4 * interface::size(12.))).px(px(8.))
        .child(menu_face(12., 650., c.muted).ellipsis(interface::tr(text).to_owned(), 1.4 * interface::size(12.)).flex_1())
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
        row().w_full().flex_none().h(list_item_height()).rounded(px(7.)).px(px(9.)).gap(px(7.))
            .bg(bg).child(menu_face(13., 450., ink).ellipsis(text.caption().to_string(), 1.4 * interface::size(13.)).flex_1())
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
        &self, id: (&'static str, usize), text: impl interface::Caption, on: bool, w: &Window, cx: &Context<Self>,
        action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static,
    ) -> Stateful<Div> {
        let key = BarButton::Browse(id.0, id.1);
        let (ink, bg) = self.option_colors(key, on);
        let cell = center().flex_none().h(list_item_height()).px(px(9.)).rounded(px(7.))
            .bg(bg).child(menu_label(text, 450., ink, w));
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
            Self::ArchivePattern | Self::RecentOptions(_) => 3.,
            _ if self.browse_dropdown() => 6.,
            _ => 4.,
        }
    }

    pub(crate) fn toolbar_dropdown(self) -> bool {
        self.browse_dropdown()
    }

    pub(crate) fn browse_dropdown(self) -> bool {
        matches!(self, Self::NoteFilter(_) | Self::Filter | Self::Group | Self::Sort | Self::Initials | Self::More |
            Self::Layouts | Self::RecentOptions(_) | Self::Scope | Self::Target | Self::Language)
    }
}

impl Desk {
    fn more_labels(&self) -> [&'static str; 7] {
        ["컬럼과 레이아웃", "CSV 내보내기",
            if self.right_detail { "상세를 아래로" } else { "상세를 오른쪽으로" },
            "결과 전체 선택", if self.matching_enabled() { "중복 검사 끄기" } else { "중복 검사" },
            "누락 권수 확인", "일괄 이름 변경"]
    }

    fn group_label(group: Group) -> &'static str {
        if group == Group::Off { "없음" } else { group.label() }
    }

    fn sort_choices(&self) -> impl Iterator<Item = (Sort, &'static str)> {
        let route = self.browser.route;
        route.activity_sort().then_some(Sort::Activity).into_iter().chain(Sort::BROWSE)
            .map(move |sort| (sort, if sort == Sort::Activity { route.activity_label() } else { sort.text() }))
    }

    pub(super) fn toolbar_menu_width(&self, menu: Menu, w: &Window) -> f32 {
        let em = interface::size(13.);
        let text = |s: &str| f32::from(menu_face(13., 450., 0).shape(interface::tr(s), w).width);
        // Two 8px panel insets, borders and two 9px row insets. The list
        // reserves the checkmark column even when no option is selected.
        let row = 2. * (8. + 1. + 9.);
        let choice = |label| row + text(label) + 7. + 15.;
        let width = match menu {
            Menu::Sort => self.sort_choices().map(|(_, label)| choice(label))
                .fold(choice("오름차순/내림차순 전환"), f32::max),
            Menu::Group => Group::OPTIONS.into_iter().map(|(g, _)| choice(Self::group_label(g)))
                .fold(0., f32::max),
            Menu::More => self.more_labels().into_iter().enumerate()
                .filter(|(i, _)| self.browser.route != Route::Collections || matches!(i, 0 | 1 | 3))
                .map(|(_, label)| row + 16. + 9. + text(label)).fold(0., f32::max),
            Menu::Layouts if self.table.saved.named.is_empty() =>
                (row + text("레이아웃 편집").max(text("현 레이아웃 저장")))
                    .max(34. + f32::from(menu_face(12., 650., 0).shape(interface::tr("레이아웃 관리"), w).width)),
            Menu::Layouts => (28. * em).min(340.),
            Menu::Filter => (21.4 * em).max(278.),
            Menu::Initials => (17. * em).max(222.),
            Menu::Scope | Menu::Target => (13. * em).max(165.),
            _ => unreachable!("no folder toolbar menu for {menu:?}"),
        };
        let min_width = if matches!(menu, Menu::Scope | Menu::Target) { 0. } else { 172. };
        let anchor = self.keys.anchor().map_or(0., |r| f32::from(r.size.width));
        width.max(anchor).max(min_width).min((self.width - self.left() - 16.).max(1.))
    }

    pub(super) fn more_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let mut body = col().w_full().flex_none();
        let labels = self.more_labels();
        let mut add = |id: usize, glyph: &'static str, enabled: bool, checked: bool,
            action: fn(&mut Desk, &mut Window, &mut Context<Desk>)| {
            let key = BarButton::Browse("more-item", id);
            let (ink, bg) = self.option_colors(key, checked);
            let color = if enabled { ink } else { c.ink };
            let busy = (id == 4 && self.checking_matches()) || (id == 5 && self.lib.detecting_gaps);
            let symbol = center().size(px(16.)).flex_none();
            let symbol = if busy && !cx.global::<settings::Motion>().reduced(cx) {
                symbol.child(icon("SupportSpinner", 15., color).with_animation(("more-check", id),
                    Animation::new(Duration::from_millis(800)).repeat().with_max_fps(30.),
                    |n,t| n.with_transformation(Transformation::rotate(radians(t * std::f32::consts::TAU)))))
            } else if busy {
                symbol.child(icon("SupportSpinner", 15., color))
            } else {
                symbol.child(icon(glyph, 16., color))
            };
            let item = row().w_full().h(list_item_height()).px(px(9.)).gap(px(9.)).flex_none()
                .rounded(px(7.)).when_else(enabled, |n| n.bg(bg), |n| n.opacity(0.5))
                .child(symbol)
                .child(menu_face(13., 450., color).ellipsis(interface::tr(labels[id]).to_owned(), 1.4 * interface::size(13.)).flex_1());
            let next = std::mem::replace(&mut body, div());
            let entry = if enabled {
                let entry = click(item, ("more-item", id), cx, move |s, w, cx| {
                    s.menu = Menu::None;
                    s.focus.focus(w, cx);
                    action(s, w, cx);
                });
                keyboard::checked(checked);
                self.bar_button(entry, key, cx)
            } else { item.id(("more-item", id)) };
            body = next.child(match id {
                1 => explain(entry, "현재 목록과 표시 중인 열을 CSV 파일로 저장합니다.", c),
                4 => explain(entry, "등록한 라이브러리와 파일명을 비교해 중복 후보를 표시합니다.", c),
                6 if !enabled => explain(entry, "목록에서 이름을 변경할 파일을 선택하세요.", c),
                _ => entry,
            });
        };
        let collection = b.route == Route::Collections;
        let scanning = self.pending || self.scanning_folder().is_some();
        let busy = scanning || self.work_busy() || self.checking_matches();
        add(0, "Columns3", true, false, |s, w, cx| s.edit_layout(None, w, cx));
        add(1, "Download", !self.table.exporting, false, Self::export_table);
        if !collection {
            add(2, if self.right_detail { "PanelBottom" } else { "PanelRight" }, true, false, |s, _, _| s.toggle_right());
        }
        add(3, "SquareCheck", !b.entries.is_empty(), false, |s, w, cx| s.select_shelf(false, w, cx));
        if !collection {
            let enabled = self.matching_enabled();
            add(4, "Files", self.lib.local && !scanning, enabled, Self::auto_matches);
            add(5, "ScanSearch", !busy && !self.lib.detecting_gaps, false, Self::check_missing_volumes);
            let files = !b.selection.indices.is_empty() && b.selection.indices.iter()
                .all(|&i| matches!(b.entries.get(i), Some(Entry::Book(id))
                    if (!b.route.reading_list() || *id < self.lib.registered().len()) && self.lib.books[*id].file.is_some()));
            add(6, "FilePenLine", self.writable_files() && files && !self.opening_book && !self.tracking_reader,
                false, Self::rename_selection);
        }
        body
    }

    pub(super) fn group_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut body = col().w_full().child(heading("그룹화", c));
        for (i, (g, _)) in Group::OPTIONS.into_iter().enumerate() {
            let text = Self::group_label(g);
            body = body.child(self.option_button(i, text, g == self.browser.group, cx, move |s, w, cx| {
                s.browser.group = g;
                s.browser.folded.clear();
                s.reorder_shelf(w, cx);
            }));
        }
        body
    }

    pub(super) fn sort_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let mut body = col().w_full().child(heading("정렬 기준", c));
        for (i, (sort, text)) in self.sort_choices().enumerate() {
            body = body.child(self.option_button(i, text, sort == b.sort, cx, move |s, w, cx| {
                s.browser.sort = sort;
                s.browser.descending = false;
                s.reorder_shelf(w, cx);
            }));
        }
        let key = BarButton::Browse("toggle-sort", 0);
        let (ink, _) = self.option_colors(key, false);
        let order = self.option(key, "오름차순/내림차순 전환", false)
            .child(icon(if b.descending { "ArrowDown" } else { "ArrowUp" }, 15., ink));
        let toggle = click(order, "toggle-sort", cx, |s, w, cx| s.set_sort(s.browser.sort, w, cx));
        body.child(hairline(c.line).my(px(6.))).child(self.bar_button(toggle, key, cx))
    }

    pub(super) fn initial_options(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let mut choices = row().w_full().flex_wrap().gap_y(px(2.));
        for (i, key) in std::iter::once(None).chain(b.initial_choices.iter().map(|&(key, _)| Some(key))).enumerate() {
            let title = key.map(library::initial_label).unwrap_or_else(|| interface::tr("전체").to_owned());
            let cell = self.chip_button(("pick-initial", i), title, key == b.initial_filter, w, cx, move |s, w, cx| {
                s.browser.initial_filter = key.filter(|_| key != s.browser.initial_filter);
                s.refresh(w, cx);
            }).w(relative(0.2)).px_0();
            choices = choices.child(if let Some(ch) = key {
                title_hint(cell, format!("{} · {}", library::initial_label(ch), number(b.initial_choices[i - 1].1)), c)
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

    pub(super) fn filter_options(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let mut formats = row().w_full().flex_wrap()
            .child(self.chip_button(("all-formats", 0), "전체", b.formats.is_empty(), w, cx, |s, w, cx| {
                s.browser.formats.clear();
                s.update_filter(w, cx);
            }));
        let extra = b.formats.iter().filter(|name| !b.format_choices.iter().any(|(v, _)| v == *name)).map(|key| (key, 0));
        for (i, (name, n)) in b.format_choices.iter().map(|(key, n)| (key, *n)).chain(extra).enumerate() {
            let key = name.clone();
            let cell = self.chip_button(("filter-format", i), name.clone(), b.formats.contains(name), w, cx, move |s, w, cx| {
                if !s.browser.formats.remove(&key) { s.browser.formats.insert(key.clone()); }
                s.update_filter(w, cx);
            });
            formats = formats.child(title_hint(cell, format!("{name} · {}", number(n)), c));
        }
        let mut status = row().w_full().flex_wrap();
        for (i, f) in [Filter::Off, Filter::Unread, Filter::Reading, Filter::Done].into_iter().enumerate() {
            let name = match f {
                Filter::Off => "전체",
                Filter::Done if interface::current() == 1 => "Completed",
                _ => f.label(),
            };
            status = status.child(self.chip_button(("filter-status", i), name, f == b.filter, w, cx, move |s, w, cx| {
                s.browser.filter = f;
                s.update_filter(w, cx);
            }));
        }
        let folder = matches!(b.route, Route::Folder(_)) && !b.full_search();
        let scanning = self.pending || self.scanning_folder().is_some() || self.checking_matches();
        let mut display = row().w_full().flex_wrap();
        for (i, (text, hint, on)) in [
            ("하위 폴더 포함", "하위 폴더의 파일도 목록에 함께 표시합니다.", folder && b.recursive),
            ("파일만 보기", "목록에서 폴더를 숨기고 파일만 표시합니다.", b.files_only),
            ("메타데이터 없음", "메타데이터가 없는 파일만 보기", b.missing_metadata),
        ].into_iter().enumerate() {
            let enabled = i > 0 || folder && !scanning;
            let key = BarButton::Browse("filter-display", i);
            let (ink, bg) = self.option_colors(key, on);
            let entry = row().flex_grow(1.).flex_shrink_0().flex_basis(relative(0.45)).max_w_full()
                .min_h(list_item_height()).gap(px(7.)).py(px(3.))
                .rounded(px(7.)).px(px(9.)).bg(bg)
                .child(icon(if on { "SquareCheck" } else { "Square" }, 15., ink))
                .child(label(text, 13., 450., ink).line_height(px(interface::size(13.) * 1.4)).whitespace_normal().min_w_0());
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
        let reset = center().h(list_item_height()).px(px(9.)).rounded(px(7.))
            .bg(self.option_colors(reset_key, false).1).child(menu_label("필터 초기화", 600., c.accent, w));
        let footer = row().w_full().mt(px(12.)).border_t_1().border_color(rgb(c.line))
            .pt(px(12.)).px(px(6.)).pb(px(4.)).gap(px(8.)).justify_between().flex_wrap();
        let footer = if folder && b.recursive && scanning {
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
        let results = center().min_w(px(70.)).h(px(header_hit().max(36.))).px(px(9.)).rounded(px(7.))
            .bg(rgb(bg)).child(menu_label(show, 600., c.button, w));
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
            let title = if scope { interface::search_scope(global) } else { target.label() };
            let selected = if scope { global == self.browser.global_search } else { target == self.browser.target };
            let key = BarButton::Browse(if scope { "scope-option" } else { "target-option" }, i);
            let focus = self.bar_hover.amount(BarButton::Context(self.menu, "option", i));
            let hover = self.bar_hover.amount(key);
            let bg = if selected { rgb(c.tint) } else {
                rgba((mix(c.hover, c.tint, focus) << 8) | (255. * hover.max(focus)) as u32)
            };
            let face = Lettering::listing(13., if selected { 600. } else { 450. }, if selected { c.accent } else { c.ink });
            let cell = row().w_full().h(px(header_hit().max(34.))).px(px(10.)).rounded(px(6.)).gap(px(5.))
                .bg(bg)
                .child(center().w(px(14.)).when(selected, |n| n.child(icon("Check", 14., c.accent))))
                .child(face.ellipsis(interface::tr(title).to_owned(), leading(face.size, 1.4)).flex_1());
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
