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
                        key: selected.cloned().unwrap_or(path), title: folder.name.to_string(),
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
                key: key.into(), title: interface::tr(state::LABELS[i]).into(),
                count: Some(daily.options.formats[i]), selected: draft.formats.iter().any(|v| v == key),
            }).collect(),
        }
    }
}

fn radius(c: Colors) -> Pixels { c.round(8.).min(px(14.)) }

fn empty(text: &'static str, c: Colors) -> Div {
    label(text, 12., 400., c.muted).whitespace_normal().line_height(px(interface::size(19.2))).py(px(8.)).flex_none()
}

fn legend(text: &'static str, c: Colors) -> Div {
    label(text, 13., 600., c.ink).line_height(px(interface::size(19.))).mb(px(8.)).flex_none()
}

fn small(text: &'static str, c: Colors) -> Div {
    center().px(px(9.)).py(px(5.)).flex_none().border_1().border_color(rgb(c.line)).bg(rgb(c.soft)).rounded(radius(c))
        .child(label(text, 11., 400., c.ink).line_height(px(interface::size(16.))))
}

impl Desk {
    pub(crate) fn recommendation_scroll(&self, index: usize) -> ScrollHandle {
        if index == 67 { self.keys.scroll.clone() } else { self.daily.lists[index - 68].clone() }
    }

    pub(crate) fn reveal_daily_focus(&self, active: Option<(&str, Bounds<Pixels>)>, w: &Window, cx: &App) {
        if self.daily.query.focus_handle(cx).is_focused(w) {
            if let Some(bounds) = self.daily.query.read(cx).rendered_bounds() {
                keyboard::reveal(&self.keys.scroll, bounds.inset(px(-16.)));
            }
        } else if let Some((name, mut bounds)) = active {
            let nested = match name {
                "daily-library" => Some(0),
                "daily-genre" => Some(1),
                "daily-format" => Some(2),
                "restore-book" | "restore-series" => Some(3),
                "daily-all" | "exclude-book" | "exclude-series" => None,
                _ => return,
            };
            if let Some(list) = nested {
                bounds.origin.y += keyboard::reveal(&self.daily.lists[list], bounds);
            }
            keyboard::reveal(&self.keys.scroll, bounds.inset(px(-5.)));
        }
    }

    fn daily_filter(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let field = &self.daily.query;
        let focus = field.focus_handle(cx);
        let focused = focus.is_focused(w);
        let mut box_row = row().relative().w_full().flex_none().h(px(20. + interface::size(19.))).mb(px(8.))
            .px(px(11.)).border_1().border_color(rgb(c.line)).bg(rgb(c.soft)).rounded(radius(c)).cursor_text()
            .on_mouse_down(MouseButton::Left, cx.listener(move |_, _, w, cx| focus.focus(w, cx)))
            .child(div().flex_1().min_w_0().overflow_hidden().child(field.clone()));
        if !field.read(cx).content.is_empty() {
            box_row = box_row.child(center().id("clear-genre").size(px(15.)).rounded_full().cursor_pointer()
                .child(icon("X", 11., c.muted)).hover(move |s| s.bg(rgb(c.hover)))
                .on_click(cx.listener(|s, _, w, cx| {
                    s.daily.query.update(cx, |f, cx| f.reset(w, cx));
                    s.daily.query.focus_handle(cx).focus(w, cx);
                    cx.stop_propagation();
                })));
        }
        box_row.when(focused, |n| n.child(div().absolute().inset(px(-5.)).rounded(radius(c) + px(5.))
            .border_2().border_color(rgb(c.accent))))
    }

    fn preference_group(&self, group: Group, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.daily;
        let draft = &d.draft;
        let query = state::normalized(&d.query.read(cx).content);
        let (title, hint, all, no_options) = match group {
            Group::Libraries => ("라이브러리", MULTIPLE, draft.libraries.is_empty(), "등록된 라이브러리가 없습니다."),
            Group::Genres => ("장르", "등록된 장르를 기준으로 고릅니다. 여러 장르는 하나만 일치해도 포함됩니다.",
                draft.genres.is_empty(), if query.is_empty() {
                    "장르가 등록된 책이 없습니다. 책의 메타데이터에서 장르를 추가할 수 있습니다."
                } else { "일치하는 장르가 없습니다." }),
            Group::Formats => ("도서 형식", MULTIPLE, draft.formats.is_empty(), ""),
        };
        let color = if all { c.accent } else { c.muted };
        let reset = click(center().px(px(9.)).py(px(4.)).flex_none().rounded_full().border_1()
            .border_color(rgb(if all { c.accent } else { c.line })).bg(rgb(c.soft))
            .child(label("전체", 11., 400., color).line_height(px(interface::size(16.)))),
            ("daily-all", group as usize), cx, move |s, _, _| {
                if !s.daily.loading() { group.items(&mut s.daily.draft).clear(); }
            });
        keyboard::checked(all);
        let mut panel = col().w_full().flex_none().child(legend(title, c))
            .child(row().w_full().flex_none().gap(px(14.)).mb(px(10.))
                .child(label(hint, 11., 400., c.muted).whitespace_normal().flex_1()).child(reset));
        if matches!(group, Group::Genres) { panel = panel.child(self.daily_filter(w, cx)); }
        let items = group.options(self, &query);
        if items.is_empty() { return panel.child(empty(no_options, c).mx(px(3.)).my(px(3.))); }
        let columns = if self.width <= 540. { 1 } else { 2 };
        let height = 20. + interface::size(17.).max(15.);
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
                let check = center().size(px(15.)).flex_none().border_1().rounded(px(3.))
                    .bg(rgb(if selected { c.accent } else { c.card }))
                    .border_color(rgb(if selected { c.accent } else { mix(c.card, c.ink, 0.52) }))
                    .when(selected, |n| n.child(icon("Check", 13., c.button)))
                    .when(!selected, |n| n.group_hover("daily-option", move |n| n.border_color(rgb(c.ink))));
                let target = row().w_full().h_full().group("daily-option").gap(px(8.)).px(px(10.))
                    .rounded(radius(c)).border_1().border_color(rgb(border)).bg(rgb(c.soft))
                    .child(check).child(line(item.title, 12., 400., c.ink).flex_1())
                    .when_some(item.count, |n, count| n.child(label(number(count), 10., 400., c.muted)));
                let key = item.key;
                let toggle = key.clone();
                let button = click(target, (group.item(), index), cx, move |s, _, _| {
                    if !s.daily.loading() { group.toggle(&mut s.daily.draft, &toggle); }
                });
                keyboard::checked(selected);
                let control = if matches!(group, Group::Libraries) { explain(button, key, c) } else { button };
                pair = pair.child(div().flex_1().min_w_0().h_full().child(control));
            }
            list = list.child(pair);
        }
        panel.child(self.scroll_region(list, &d.lists[group as usize], 68 + group as usize, cx)
            .flex_none().h(px(total.min(190.))))
    }

    pub fn open_preferences(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.pending || self.saving_catalog || self.daily.loading() {return;}
        self.daily.draft=self.daily.saved.preferences.clone();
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

    fn preference_exclusions(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let draft = &self.daily.draft;
        let mut panel = col().w_full().flex_none().child(legend("추천에서 제외", c))
            .child(label("제외한 책과 시리즈는 새 추천에서 건너뜁니다. 적용하면 오늘의 추천에도 반영됩니다.", 12., 400., c.muted)
                .whitespace_normal().line_height(px(interface::size(19.2))));
        if let Some(&id) = self.lib.suggestions.get(self.suggestion) && let Some(path) = self.lib.path(id) {
            let key = state::path_key(&path.to_string_lossy());
            let series = self.lib.field(id, metadata::Field::Series);
            let series_key = state::normalized(series);
            let title = self.lib.books[id].title.clone();
            let current = col().w_full().flex_none().p(px(12.)).my(px(12.)).gap(px(10.))
                .border_1().border_color(rgb(c.line)).rounded(radius(c)).bg(rgb(c.soft))
                .child(explain(line(title.clone(), 12., 700., c.ink).id("recommendation-title"), title, c));
            let mut commands = row().w_full().gap(px(7.)).flex_wrap();
            if draft.excluded_books.iter().any(|v| v.key == key) {
                commands = commands.child(small("책 제외됨", c).opacity(0.5));
            } else {
                commands = commands.child(click(small("이 책 제외", c), "exclude-book", cx, |s, _, _| s.exclude_current(false)));
            }
            if !series_key.is_empty() {
                let selected = draft.excluded_series.iter().any(|v| v.key == series_key);
                let option = if selected { small("시리즈 제외됨", c).opacity(0.5).id("series-excluded") } else {
                    click(small("이 시리즈 제외", c), "exclude-series", cx, |s, _, _| s.exclude_current(true))
                };
                commands = commands.child(explain(option, series.to_owned(), c));
            }
            panel = panel.child(current.child(commands));
        }
        let count = draft.excluded_books.len() + draft.excluded_series.len();
        if count == 0 { return panel.child(empty("제외한 책과 시리즈가 없습니다.", c)); }
        let h = (29. + interface::size(16.)) * count as f32;
        let mut entries = col().id("daily-exclusions").overflow_y_scroll().size_full().when(h > 190., |l| l.pr(px(10.)));
        for (series, items) in [(false, &draft.excluded_books), (true, &draft.excluded_series)] {
            for (i, item) in items.iter().enumerate() {
                let (kind, target) = if series { ("시리즈", "restore-series") } else { ("책", "restore-book") };
                let content = row().flex_1().gap(px(8.)).child(label(kind, 10., 400., c.muted))
                    .child(line(item.title.clone(), 12., 400., c.ink));
                let mut entry = row().w_full().flex_none().gap(px(16.)).py(px(8.)).border_b_1().border_color(rgb(c.line));
                entry = if series { entry.child(content) } else {
                    entry.child(explain(content.id(("excluded-book", i)), item.path.clone(), c))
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

    pub fn recommendation_preferences(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let pending = self.daily.loading();
        let width = (self.width - 36.).min(650.);
        let height = (self.height - 40.).min(850.);
        let pad = if self.width <= 540. { 18. } else { 26. };
        let close = center().size(px(32.)).flex_none().border_1().border_color(rgb(c.line))
            .bg(rgb(c.soft)).rounded(radius(c)).child(icon("X", 15., c.ink));
        let header = row().items_start().w_full().flex_none().gap(px(18.)).px(px(pad)).pt(px(24.)).pb(px(18.))
            .border_b_1().border_color(rgb(c.line))
            .child(col().flex_1().child(label("오늘의 추천", 11., 400., c.accent).line_height(px(interface::size(19.))))
                .child(label("추천 취향 조절", 20., 700., c.ink).mt(px(5.)).mb(px(7.)))
                .child(label("읽지 않은 첫 권과 단독권 중에서 원하는 책을 찾아보세요. 변경한 조건은 적용한 뒤부터 사용합니다.", 12., 400., c.muted)
                    .line_height(px(interface::size(19.2))).whitespace_normal()))
            .child(click(close, "close-daily", cx, Self::close_daily));
        let body = col().id("preference-body").size_full().overflow_y_scroll().pl(px(pad)).pr(px(pad + 10.))
            .py(px(20.)).gap(px(24.))
            .child(self.preference_group(Group::Libraries, w, cx))
            .child(self.preference_group(Group::Genres, w, cx))
            .child(self.preference_group(Group::Formats, w, cx))
            .child(self.preference_exclusions(cx));
        let action = |name: &'static str, color| center().flex_none().px(px(14.)).py(px(8.))
            .rounded(radius(c)).border_1().border_color(rgb(c.line)).bg(rgb(c.soft))
            .child(label(name, 12., 400., color).line_height(px(interface::size(17.))));
        let footer = col().w_full().flex_none().px(px(pad)).py(px(17.)).border_t_1().border_color(rgb(c.line)).gap(px(12.))
            .when_some(self.daily.error.clone(), |f, error| f.child(label(error, 12., 400., c.danger).whitespace_normal()))
            .child(row().w_full().gap(px(8.))
                .child(click(action("조건 초기화", c.muted).bg(rgba(0)).border_color(rgba(0)), "daily-reset", cx, |s, _, _| {
                    if !s.daily.loading() { s.daily.draft = Preferences::default(); }
                })).child(grow())
                .child(click(action("취소", c.ink), "cancel-daily", cx, Self::close_daily))
                .child(click(action(if pending { "저장 중…" } else { "적용" }, 0x20252d)
                    .border_color(rgb(0xd9c294)).bg(rgb(0xd9c294)), "apply-daily", cx, |s, w, cx| {
                        if !s.daily.loading() { s.start_daily(Request::Apply, w, cx); }
                    })));
        let panel = col().relative().w(px(width)).h(px(height)).bg(rgb(c.card)).occlude().overflow_hidden()
            .border_1().border_color(rgb(c.line)).rounded(c.round(12.)).shadow(shadow(0x00000066, 24., 80.))
            .on_mouse_move(cx.listener(Self::drag_in_panel))
            .child(header).child(self.scroll_region(body, &self.keys.scroll, 67, cx)).child(footer)
            .when(pending, |p| p.child(div().absolute().size_full().occlude().bg(rgba((c.card << 8) | 76))));
        center().absolute().size_full().occlude().bg(rgba(0x060b1499)).child(self.keys.wrap_dialog(panel))
    }
}

#[cfg(feature = "visual-checks")]
impl Daily {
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
        })
    }
}
