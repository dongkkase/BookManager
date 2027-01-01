use super::*;

#[derive(Clone,Copy)]
enum Group { Libraries, Genres, Formats }

impl Group {
    fn items(self,draft:&mut Preferences)->&mut Vec<String> {
        match self {
            Self::Libraries=>&mut draft.libraries,
            Self::Genres=>&mut draft.genres,
            Self::Formats=>&mut draft.formats,
        }
    }

    fn toggle(self,draft:&mut Preferences,key:&str) {
        let values=self.items(draft);
        if let Some(i)=values.iter().position(|s|s==key) { values.remove(i); }
        else { values.push(key.to_owned()); }
    }
}

const MULTIPLE: &str = "여러 항목을 고를 수 있습니다. 선택하지 않으면 전체에서 추천합니다.";

struct OptionItem {
    key: String,
    title: String,
    count: Option<usize>,
    selected: bool,
}

impl Group {
    fn item(self) -> &'static str {
        match self {
            Self::Libraries => "daily-library",
            Self::Genres => "daily-genre",
            Self::Formats => "daily-format",
        }
    }

    fn options(self, desk: &Desk, query: &str) -> Vec<OptionItem> {
        let daily = &desk.daily;
        let draft = &daily.draft;
        match self {
            Self::Libraries => {
                let mut seen = HashSet::new();
                let mut items = Vec::new();
                for &root in &desk.lib.roots {
                    let folder = &desk.lib.folders[root];
                    let path = folder.path.to_string_lossy().into_owned();
                    let id = state::path_key(&path);
                    let selected = draft.libraries.iter().find(|v| state::path_key(v) == id);
                    if !seen.insert(id) { continue; }
                    items.push(OptionItem {
                        // The preferences dialog lists registered paths, including roots with an alias.
                        key: selected.cloned().unwrap_or_else(|| path.clone()), title: path,
                        count: None, selected: selected.is_some(),
                    });
                }
                for path in draft.libraries.iter().filter(|v| !seen.contains(&state::path_key(v))) {
                    items.push(OptionItem { key: path.clone(), title: path.clone(), count: None, selected: true });
                }
                items
            }
            Self::Genres => {
                let mut items: Vec<_> = daily.options.genres.iter()
                    .filter(|(_, title, _)| query.is_empty() || state::normalized(title).contains(query))
                    .map(|(key, title, count)| OptionItem {
                        key: key.clone(), title: title.clone(), count: Some(*count), selected: draft.genres.contains(key),
                    }).collect();
                for key in &draft.genres {
                    if key.contains(query) && !daily.options.genres.iter().any(|v| v.0 == *key) {
                        items.push(OptionItem { key: key.clone(), title: key.clone(), count: Some(0), selected: true });
                    }
                }
                items
            }
            Self::Formats => state::TYPES.iter().enumerate().map(|(i, &key)| OptionItem {
                key: key.into(), title: preference_label(state::LABELS[i]).into(),
                count: Some(daily.options.formats[i]), selected: draft.formats.iter().any(|v| v == key),
            }).collect(),
        }
    }
}

fn preference_label(text: &'static str) -> &'static str {
    match (interface::current(), text) {
        (1, "라이브러리") => "Libraries",
        (1, "장르") => "Genres",
        (1, "오디오북") => "Audiobooks",
        (2, "만화") => "漫画",
        _ => interface::tr(text),
    }
}

fn radius(c: Colors) -> Pixels { c.round(6.).min(px(14.)) }

fn preference_list(name: &str) -> Option<usize> {
    match name {
        "daily-library" => Some(0),
        "daily-genre" => Some(1),
        "daily-format" => Some(2),
        "restore-book" | "restore-series" => Some(3),
        _ => None,
    }
}

fn normal(size: f32) -> f32 { (interface::size(size) * 1.44).round() }

fn paragraph(text: &'static str, size: f32, width: f32, c: Colors, w: &Window) -> Div {
    let face = Lettering { size: interface::size(size), weight: 400., ink: c.muted, spacing: 0. };
    let lines = face.normal_lines(interface::tr(text), px(width), None, w);
    if size == 12. { return shaped_paragraph(lines, width, leading(face.size, 1.6)); }
    col().flex_none().children(lines.into_iter().map(|line| {
        let height = shaped_height(&line, w);
        shaped_caption(line, height)
    }))
}

fn small_height() -> f32 { (normal(11.) + 12.).max(interface::size(24.)) }

fn empty(text: &'static str, c: Colors) -> Div {
    label(text, 12., 400., c.muted).whitespace_normal().line_height(px(leading(interface::size(12.), 1.6))).py(px(8.)).flex_none()
}

fn legend(text: &'static str, c: Colors, w: &Window) -> Div {
    let face = Lettering { size: interface::size(13.), weight: interface::list_weight(600.), ink: c.ink, spacing: 0. };
    shaped_caption(face.shape(preference_label(text), w), normal(13.)).mb(px(8.))
}

fn small(text: &'static str, c: Colors) -> Div {
    center().px(px(9.)).h(px(small_height())).flex_none().border_1().border_color(rgb(c.line)).bg(rgb(c.soft)).rounded(radius(c))
        .child(label(text, 11., 400., c.ink))
}

impl Desk {
    pub(crate) fn recommendation_scroll(&self, index: usize) -> ScrollHandle {
        if index == 67 { self.keys.scroll.clone() } else { self.daily.lists[index - 68].clone() }
    }

    pub(crate) fn daily_scroll_key(&self, active: Option<&str>, key: &str, w: &Window, cx: &mut App) -> bool {
        if self.daily.query.focus_handle(cx).is_focused(w) {
            if !matches!(key, "pageup" | "pagedown") { return false; }
        } else if let Some(index) = active.and_then(preference_list) {
            // At a list boundary the next keystroke scrolls the surrounding form.
            if crate::style::scroll::vertical(&self.daily.lists[index], key, w, cx)
                .is_some_and(|change| change != px(0.)) { return true; }
        } else if !matches!(active, Some("daily-all" | "exclude-book" | "exclude-series")) {
            return false;
        }
        Self::scroll_area_key(&self.keys.scroll, key, w, cx)
    }

    pub(crate) fn reveal_daily_focus(&self, active: Option<(&str, Bounds<Pixels>)>, w: &Window, cx: &mut App) {
        let [libraries, genres, formats, excluded] = &self.daily.lists;
        let animate = crate::style::scroll::capture([libraries, genres, formats, excluded, &self.keys.scroll]);
        if self.daily.query.focus_handle(cx).is_focused(w) {
            if let Some(bounds) = self.daily.query.read(cx).rendered_bounds() {
                keyboard::reveal_navigation(&self.keys.scroll, bounds.dilate(px(10.)));
            }
        } else if let Some((name, mut bounds)) = active {
            if let Some(list) = preference_list(name) {
                if list < 3 {
                    let side = px(interface::size(15.));
                    bounds = Bounds::new(point(bounds.left() + px(11.), bounds.center().y - side * 0.5), size(side, side));
                }
                bounds.origin.y += keyboard::reveal_navigation(&self.daily.lists[list], bounds);
            } else if !matches!(name, "daily-all" | "exclude-book" | "exclude-series") {
                return;
            }
            keyboard::reveal_navigation(&self.keys.scroll, bounds);
        }
        animate(w, cx);
    }

    fn daily_filter(&mut self, w: &mut Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let field = &self.daily.query;
        let focus = field.focus_handle(cx);
        let focused = focus.is_focused(w);
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        let amount = self.daily.search_focus.ease_out(focused, 300., reduced, w);
        let box_row = row().relative().w_full().flex_none().h(px(20. + normal(13.))).mb(px(8.))
            .px(px(11.)).border_1().border_color(rgb(mix(c.line, c.accent, amount))).bg(rgb(c.soft))
            .rounded(radius(c)).cursor_text()
            .on_mouse_down(MouseButton::Left, cx.listener(move |_, _, w, cx| focus.focus(w, cx)))
            .child(self.inline_search("clear-genre", field, 13., w, cx));
        box_row.when(focused, |n| n.child(div().absolute().inset(px(-6.))
            .rounded(if radius(c) == px(0.) { px(0.) } else { radius(c) + px(5.) })
            .border_2().border_color(rgb(c.accent))))
    }

    fn preference_group(&mut self, group: Group, width: f32, w: &mut Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let draft = &self.daily.draft;
        let query = state::normalized(&self.daily.query.read(cx).content);
        let (title, hint, all, no_options) = match group {
            Group::Libraries => ("라이브러리", MULTIPLE, draft.libraries.is_empty(), "등록된 라이브러리가 없습니다."),
            Group::Genres => ("장르", "등록된 장르를 기준으로 고릅니다. 여러 장르는 하나만 일치해도 포함됩니다.",
                draft.genres.is_empty(), if query.is_empty() {
                    "장르가 등록된 책이 없습니다. 책의 메타데이터에서 장르를 추가할 수 있습니다."
                } else { "일치하는 장르가 없습니다." }),
            Group::Formats => ("도서 형식", MULTIPLE, draft.formats.is_empty(), ""),
        };
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        let amount = self.daily.group_highlight[group as usize].ease_out(all, 300., reduced, w);
        let color = mix(c.muted, c.accent, amount);
        let text = Lettering { size: interface::size(11.), weight: 400., spacing: 0., ink: color }
            .shape(interface::tr("전체"), w);
        let hint_width = width - f32::from(text.width) - 34.;
        let reset = click(center().px(px(9.)).h(px((10. + normal(11.)).max(interface::size(24.))))
            .flex_none().rounded(px(20.)).border_1()
            .border_color(rgb(mix(c.line, c.accent, amount))).bg(rgb(c.soft))
            .child(shaped_caption(text, normal(11.))),
            ("daily-all", group as usize), cx, move |s, _, _| {
                if !s.daily.loading() { group.items(&mut s.daily.draft).clear(); }
            });
        keyboard::checked(all);
        let mut panel = col().w_full().flex_none().child(legend(title, c, w))
            .child(row().w_full().flex_none().gap(px(14.)).mb(px(10.))
                .child(div().flex_1().min_w_0().child(paragraph(hint, 11., hint_width, c, w))).child(reset));
        if matches!(group, Group::Genres) { panel = panel.child(self.daily_filter(w, cx)); }
        let items = group.options(self, &query);
        if items.is_empty() { return panel.child(empty(no_options, c).mx(px(3.)).my(px(3.))); }
        let columns = if self.width <= 540. { 1 } else { 2 };
        let side = interface::size(15.);
        let height = 20. + normal(12.).max(side);
        let total = (height + 7.) * items.len().div_ceil(columns) as f32 - 1.;
        let mut list = col().id(("daily-options", group as usize)).size_full().overflow_y_scroll().gap(px(7.)).p(px(3.))
            .when(total > 190., |n| n.pr(px(13.)));
        let mut choices = items.into_iter().enumerate();
        while choices.len() != 0 {
            let mut pair = row().w_full().flex_none().h(px(height)).gap(px(7.));
            for _ in 0..columns {
                let Some((index, item)) = choices.next() else { pair = pair.child(grow()); break; };
                let selected = item.selected;
                let border = if selected { c.accent } else { c.line };
                let caption = Lettering { size: interface::size(12.), weight: 400., spacing: 0., ink: c.ink };
                let target = row().w_full().h_full().group("checkbox-label").gap(px(8.)).px(px(10.))
                    .rounded(radius(c)).border_1().border_color(rgb(border)).bg(rgb(c.soft))
                    .child(crate::style::native_checkbox(side, selected, c))
                    .child(caption.ellipsis(item.title, normal(12.)).flex_1())
                    .when_some(item.count, |n, count| n.child(label(number(count), 10., 400., c.muted)));
                let key = item.key;
                let toggle = key.clone();
                let button = click(target, (group.item(), index), cx, move |s, _, _| {
                    if !s.daily.loading() { group.toggle(&mut s.daily.draft, &toggle); }
                });
                keyboard::checked(selected);
                let control = if matches!(group, Group::Libraries) { title_hint(button, key, c) } else { button };
                pair = pair.child(div().flex_1().min_w_0().h_full().child(control));
            }
            list = list.child(pair);
        }
        panel.child(self.scroll_region(list, &self.daily.lists[group as usize], 68 + group as usize, cx)
            .flex_none().h(px(total.min(190.))))
    }

    pub fn open_preferences(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.pending || self.saving_catalog || self.daily.loading() {return;}
        self.daily.draft=self.daily.saved.preferences.clone();
        let draft = &self.daily.draft;
        self.daily.group_highlight = [&draft.libraries, &draft.genres, &draft.formats]
            .map(|items| Visibility::new(items.is_empty()));
        self.daily.search_focus = Visibility::new(false);
        self.daily.query.update(cx,|f,cx|f.reset(w,cx));
        self.daily.error=None;
        self.daily.lists = Default::default();
        self.pop(Menu::Recommendations,w,cx);
        cx.on_next_frame(w, |s, _, cx| { if s.menu == Menu::Recommendations { cx.notify(); } });
    }

    pub(super) fn exclude_current(&mut self,series:bool) {
        let Some(&id)=self.lib.suggestions.get(self.suggestion) else {return};
        if self.daily.loading() {return;}
        if series {
            let title=self.lib.field(id,metadata::Field::Series);
            if !title.trim().is_empty() {
                self.daily.draft.exclude_series(state::normalized(title),volume::clean(title).into_owned());
            }
        } else if let Some(path)=self.lib.path(id) {
            self.daily.draft.exclude_book(path.to_string_lossy().into_owned(),self.lib.books[id].title.clone());
        }
    }

    fn preference_exclusions(&self, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let draft = &self.daily.draft;
        let mut panel = col().w_full().flex_none().child(legend("추천에서 제외", c, w))
            .child(paragraph("제외한 책과 시리즈는 새 추천에서 건너뜁니다. 적용하면 오늘의 추천에도 반영됩니다.", 12., width, c, w));
        if let Some(&id) = self.lib.suggestions.get(self.suggestion) && let Some(path) = self.lib.path(id) {
            let key = state::path_key(&path.to_string_lossy());
            let series = self.lib.field(id, metadata::Field::Series);
            let series_key = state::normalized(series);
            let title = self.lib.books[id].title.clone();
            let current = col().w_full().flex_none().p(px(12.)).my(px(12.)).gap(px(10.))
                .border_1().border_color(rgb(c.line)).rounded(radius(c)).bg(rgb(c.soft))
                .child(title_hint(line(title.clone(), 12., 700., c.ink).w_full().id("recommendation-title"), title, c));
            // When an exclusion disables its own button, keep the next Tab
            // beside that button instead of returning to the top of the form.
            let book = div().id("exclude-book-anchor").track_focus(&self.daily.exclusion_focus[0]);
            let book = if draft.excluded_books.iter().any(|v| v.key == key) {
                book.child(small("책 제외됨", c).opacity(0.5))
            } else {
                book.child(click(small("이 책 제외", c), "exclude-book", cx, |s, w, cx| {
                    s.exclude_current(false);
                    s.daily.exclusion_focus[0].focus(w, cx);
                }))
            };
            let mut commands = row().w_full().gap(px(7.)).flex_wrap().child(book);
            if !series_key.is_empty() {
                let selected = draft.excluded_series.iter().any(|v| v.key == series_key);
                let option = if selected { small("시리즈 제외됨", c).opacity(0.5).id("series-excluded") } else {
                    click(small("이 시리즈 제외", c), "exclude-series", cx, |s, w, cx| {
                        s.exclude_current(true);
                        s.daily.exclusion_focus[1].focus(w, cx);
                    })
                };
                commands = commands.child(div().id("exclude-series-anchor").track_focus(&self.daily.exclusion_focus[1])
                    .child(title_hint(option, series.to_owned(), c)));
            }
            panel = panel.child(current.child(commands));
        }
        let count = draft.excluded_books.len() + draft.excluded_series.len();
        if count == 0 { return panel.child(empty("제외한 책과 시리즈가 없습니다.", c)); }
        let h = (17. + small_height()) * count as f32;
        let mut entries = col().id("daily-exclusions").overflow_y_scroll().size_full().when(h > 190., |l| l.pr(px(10.)));
        for (series, items) in [(false, &draft.excluded_books), (true, &draft.excluded_series)] {
            for (i, item) in items.iter().enumerate() {
                let (kind, target) = if series { ("시리즈", "restore-series") } else { ("책", "restore-book") };
                let content = row().flex_1().min_w_0().gap(px(8.)).child(label(kind, 10., 400., c.muted).flex_none())
                    .child(line(item.title.clone(), 12., 400., c.ink).flex_1());
                let mut entry = row().w_full().flex_none().gap(px(16.)).py(px(8.)).border_b_1().border_color(rgb(c.line));
                entry = if series { entry.child(content) } else {
                    entry.child(title_hint(content.id(("excluded-book", i)), item.path.clone(), c))
                };
                entries = entries.child(entry.child(click(small("복구", c), (target, i), cx, move |s, _, _| {
                    if s.daily.loading() { return; }
                    let list = if series { &mut s.daily.draft.excluded_series } else { &mut s.daily.draft.excluded_books };
                    if i < list.len() { list.remove(i); }
                })));
            }
        }
        panel.child(self.scroll_region(entries, &self.daily.lists[3], 71, cx).flex_none().h(px(h.min(190.))))
    }

    pub fn recommendation_preferences(&mut self, w: &mut Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let pending = self.daily.loading();
        let width = (self.width - 36.).min(650.);
        let height = (self.height - 40.).min(850.);
        let pad = if self.width <= 540. { 18. } else { 26. };
        let content_width = width - pad * 2. - 12.;
        let close = center().w(px(32.)).h(px(interface::size(24.).max(32.))).flex_none().border_1().border_color(rgb(c.line))
            .bg(rgb(c.soft)).rounded(radius(c)).child(icon("ToolXmark", 14. * interface::scale(), c.ink));
        let header = row().items_start().w_full().flex_none().gap(px(18.)).px(px(pad)).pt(px(24.)).pb(px(18.))
            .border_b_1().border_color(rgb(c.line))
            .child(col().flex_1().min_w_0().child(label("오늘의 추천", 11., 400., c.accent).line_height(px(normal(13.))))
                .child(shaped_caption(Lettering { size: interface::size(20.), weight: interface::list_weight(700.), spacing: 0., ink: c.ink }
                    .shape(interface::tr("추천 취향 조절"), w), normal(20.)).mt(px(5.)).mb(px(7.)))
                .child(paragraph("읽지 않은 첫 권과 단독권 중에서 원하는 책을 찾아보세요. 변경한 조건은 적용한 뒤부터 사용합니다.",
                    12., content_width - 40., c, w)))
            .child(click(close, "close-daily", cx, Self::close_daily));
        let body = col().id("preference-body").size_full().overflow_y_scroll().pl(px(pad)).pr(px(pad + 10.))
            .py(px(20.)).gap(px(24.))
            .child(self.preference_group(Group::Libraries, content_width, w, cx))
            .child(self.preference_group(Group::Genres, content_width, w, cx))
            .child(self.preference_group(Group::Formats, content_width, w, cx))
            .child(self.preference_exclusions(content_width, w, cx));
        let action = |name: &'static str, color| {
            let face = Lettering { size: interface::size(12.), weight: 400., ink: color, spacing: 0. };
            let line = face.shape(interface::tr(name), w);
            let height = shaped_height(&line, w);
            center().flex_none().px(px(14.)).py(px(8.))
                .rounded(radius(c)).border_1().border_color(rgb(c.line)).bg(rgb(c.soft))
                .child(shaped_caption(line, height))
        };
        let footer = col().w_full().flex_none().px(px(pad)).pt(px(17.)).pb(px(15.)).border_t_1().border_color(rgb(c.line)).gap(px(12.))
            .when_some(self.daily.error.clone(), |f, error| f.child(label(error, 12., 400., c.danger).whitespace_normal()))
            .child(row().w_full().items_stretch().gap(px(8.))
                .child(click(action("조건 초기화", c.muted).bg(rgba(0)).border_color(rgba(0)), "daily-reset", cx, |s, _, _| {
                    if !s.daily.loading() { s.daily.draft = Preferences::default(); }
                })).child(grow())
                .child(click(action("취소", c.ink), "cancel-daily", cx, Self::close_daily))
                .child(click(action(if pending { "저장 중…" } else { "적용" }, 0x20252d)
                    .border_color(rgb(0xd9c294)).bg(rgb(0xd9c294)), "apply-daily", cx, |s, w, cx| {
                        if !s.daily.loading() { s.start_daily(Request::Apply, w, cx); }
                    })));
        let panel = col().relative().w(px(width)).bg(rgb(c.card)).occlude().overflow_hidden()
            .border_1().border_color(rgb(c.line)).rounded(c.round(8.)).shadow(shadow(0x00000066, 24., 40.))
            .on_mouse_move(cx.listener(Self::drag_in_panel))
            .child(header).child(self.scroll_region(body, &self.keys.scroll, 67, cx)).child(footer)
            .when(pending, |p| p.child(div().absolute().size_full().occlude().bg(rgba((c.card << 8) | 76))));
        center().absolute().size_full().occlude().bg(rgba(0x060b1499))
            .child(self.keys.wrap_dialog(panel.h(px(height))))
    }
}

#[cfg(feature = "visual-checks")]
impl Daily {
    pub(crate) fn genre_field(&self) -> &Entity<TextInput> { &self.query }

    pub(crate) fn exercise_genres(&mut self, op: &str, w: &mut Window, cx: &mut Context<Desk>) {
        if op == "daily-many" {
            self.options.genres = (1..=24).map(|id| {
                let label = format!("genre {id}");
                (label.clone(), label, id)
            }).collect();
        } else {
            self.query.update(cx, |field, cx| field.set("ＧＥＮＲＥ 24", w, cx));
        }
    }

    pub(crate) fn preference_probe(&self, w: &Window, cx: &App) -> serde_json::Value {
        serde_json::json!({
            "search": self.query.focus_handle(cx).is_focused(w),
            "query": self.query.read(cx).content.to_string(),
            "libraries": self.draft.libraries.len(), "formats": self.draft.formats,
            "genres": self.draft.genres, "excluded": self.draft.excluded_books.len(),
            "scroll": -f32::from(self.lists[1].offset().y),
            "limit": f32::from(self.lists[1].max_offset().y),
        })
    }
}
