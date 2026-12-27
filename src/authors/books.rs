//! Author navigation and the book shelf have separate scroll positions and search fields.
use super::*;
use crate::style::Visibility;
use crate::{Browser, Entry, Grid, Sort, interface, number, recent, settings, shelves::rows::Rows};
use chrono::{DateTime, Local};

#[derive(Default)]
pub(super) struct Directory {
    source: Option<(usize, usize)>,
    query: String,
    ids: Vec<usize>,
    current: Option<usize>,
    last_added: i64,
    scroll: UniformListScrollHandle,
    focused: bool,
    hovered: bool,
    photo_hovered: bool,
    actions: Option<Visibility>,
    photo: Option<Visibility>,
}

struct Metrics {
    directory: f32,
    edge: f32,
    width: f32,
    profile: f32,
    toolbar: f32,
    gap: f32,
    cover: f32,
    cols: usize,
}

impl Metrics {
    fn new(width: f32, scale: f32, list: bool) -> Self {
        let directory = if width >= 950. { ((width - 40.) * 0.24).clamp(204., 296.).round() } else { 0. };
        let edge = if directory > 0. { 20. } else { 24. };
        let width = if directory > 0. { width - directory - 65. } else { width - 66. };
        let width = width.max(120.);
        let profile = if width <= 700. { 250. } else { 182. };
        let toolbar = if width < 520. { 104. } else { 68. };
        let available = (width - 40.).max(1.);
        let image = (72. + scale * 1.08).round();
        let gap = if list { 0. } else { (image * 0.12).round().clamp(14., 24.) };
        let cols = if list { 1 } else { ((available + gap) / (image + gap)).floor().max(1.) as usize };
        let cover = (available + gap) / cols as f32 - gap;
        Self { directory, edge, width, profile, toolbar, gap, cover, cols }
    }

    fn top(&self) -> f32 { self.edge + self.profile + 20. + self.toolbar }
}

impl Desk {
    fn author_metrics(&self, width: f32) -> Metrics {
        Metrics::new(width, self.scales[crate::View::Grid as usize], self.browser.author_list)
    }

    pub(crate) fn author_grid(&self, width: f32, height: f32, origin: f32) -> Grid {
        let m = self.author_metrics(width);
        let step = if self.browser.author_list { 101. }
            else { (m.cover * 1.42).round() + 7. + (interface::size(12.) * 1.45).round() + m.gap };
        Grid { width, height, origin, cols: m.cols, cover: m.cover, step, tile_width: m.cover }
    }

    pub(crate) fn author_book_top(&self, width: f32) -> f32 { self.author_metrics(width).top() }

    pub(crate) fn set_author_layout(&mut self, list: bool, w: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.browser.route, Route::Author(_)) { return; }
        self.browser.author_list = list;
        self.grid = self.measure_grid();
        self.grid_scroll = UniformListScrollHandle::new();
        if let Some(i) = self.browser.selection.active { self.reveal(i, ScrollStrategy::Nearest); }
        self.focus.focus(w, cx);
        cx.notify();
    }

    pub(crate) fn set_profile_focus(&mut self, focused: bool) {
        let directory = &mut self.portraits.directory;
        directory.focused = focused;
        if !matches!(self.browser.route, Route::Author(_)) {
            directory.current = None;
            directory.hovered = false;
            directory.photo_hovered = false;
            directory.actions = None;
            directory.photo = None;
        }
    }

    fn prepare_directory(&mut self, id: usize) {
        let list = &mut self.portraits.directory;
        let source = (self.generation, self.lib.authors.len());
        if list.source != Some(source) || list.query != self.browser.query {
            let mut index = Browser { route: Route::Authors, sort: Sort::Title, descending: false,
                query: self.browser.query.clone(), ..Browser::default() };
            index.rebuild(&self.lib);
            list.ids = index.entries.into_iter().filter_map(|entry| {
                if let Entry::Author(id) = entry { Some(id) } else { None }
            }).collect();
            list.query.clone_from(&self.browser.query);
            list.source = Some(source);
            list.current = None;
        }
        if list.current != Some(id) {
            list.current = Some(id);
            list.last_added = self.lib.author_items[id].iter()
                .map(|&i| Route::Author(id).date(&self.lib, i)).max().unwrap_or_default();
            if let Some(slot) = list.ids.iter().position(|&author| author == id) {
                list.scroll.scroll_to_item(slot, ScrollStrategy::Nearest);
            }
        }
    }

    fn author_directory(&self, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let list = &self.portraits.directory;
        let rows = uniform_list("author-list", list.ids.len(), cx.processor(|s, range: std::ops::Range<usize>, _, cx| {
            let list = &s.portraits.directory;
            let c = s.c;
            range.filter_map(|i| {
                let id = *list.ids.get(i)?;
                let (name, count) = s.lib.authors.get(id)?;
                let active = Some(id) == list.current;
                Some(row().h(px(interface::size(36.).max(46.))).w_full().rounded(c.round(8.)).px(px(9.)).gap(px(10.))
                    .when(active, |n| n.bg(rgb(c.tint)))
                    .child(center().size(px(30.)).flex_none().rounded_full().border_1().border_color(rgb(c.line))
                        .bg(rgb(c.card)).child(label(directory::initials(name), 11., 500., c.accent)))
                    .child(line(name.clone(), 12., 600., if active { c.accent } else { c.ink }).flex_1())
                    .child(label(number(*count), 11., 450., c.muted))
                    .id(("directory-author", id)).cursor_pointer()
                    .hover(move |n| n.bg(rgb(if active { c.tint } else { c.hover })))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        if s.browser.route != Route::Author(id) { s.go(Route::Author(id), w, cx); }
                    })))
            }).collect::<Vec<_>>()
        })).flex_1().w_full().track_scroll(&list.scroll);
        col().w(px(width)).flex_none().my(px(20.)).ml(px(20.)).mr(px(19.)).pt(px(12.)).pb(px(9.)).px(px(7.))
            .border_1().border_color(rgb(c.line)).rounded(c.round(13.)).bg(c.surface(c.card)).overflow_hidden()
            .child(row().h(px(24.)).mb(px(8.)).px(px(10.)).gap(px(8.))
                .child(label("저자", 13., 650., c.ink))
                .child(label(number(list.ids.len()), 11., 550., c.muted).px(px(7.)).py(px(2.)).rounded(c.round(7.)).bg(rgb(c.soft))))
            .child(rows)
    }

    fn author_toolbar(&self, m: &Metrics, cx: &Context<Self>) -> Div {
        let c = self.c;
        let count = self.browser.entries.len();
        let list = self.browser.author_list;
        let heading = row().flex_none().gap(px(12.)).child(label("소장 도서", 14., 650., c.ink))
            .child(label(number(count), 12., 600., c.muted));
        let search = row().h(px(32.)).w(px(220.)).min_w_0().gap(px(7.)).px(px(9.)).rounded(c.round(7.))
            .border_1().border_color(rgb(c.line)).bg(rgb(c.panel)).text_color(rgb(c.ink))
            .child(icon("Search", 13., c.muted)).child(div().flex_1().min_w_0().overflow_hidden().child(self.author_book_search.clone()));
        let sort = button(row().flex_none().h(px(27.)).gap(px(6.)).px(px(10.)).rounded(c.round(6.)).border_1()
            .border_color(rgb(c.line)).bg(rgb(c.soft))
            .child(label(if self.browser.sort == Sort::Activity { "최근 추가순" } else { "제목순" }, 11., 600., c.ink))
            .child(icon("ChevronDown", 10., c.ink)), "author-sort", c, cx, |s, w, cx| {
                s.pop(Menu::RecentOptions(recent::Selector::Sort), w, cx);
            });
        let mut switch = row().h(px(32.)).flex_none().p(px(2.)).border_1().border_color(rgb(c.line))
            .rounded(c.round(7.)).bg(rgb(c.panel));
        for (key, name, caption) in [(false, "Grid2X2", "표지 보기"), (true, "List", "목록 보기")] {
            let active = list == key;
            let item = center().h_full().w(px(31.)).rounded(c.round(5.)).when(active, |n| n.bg(rgb(c.tint)))
                .child(icon(name, 15., if active { c.accent } else { c.muted }));
            switch = switch.child(explain(button(item, if key { "author-list" } else { "author-grid" }, c, cx,
                move |s, w, cx| s.set_author_layout(key, w, cx)), caption, c));
        }
        let controls = row().min_w_0().gap(px(8.)).child(search).child(sort).child(switch);
        let bar = if m.width < 520. { col().gap(px(8.)) } else { row().justify_between() };
        bar.w_full().flex_none().h(px(m.toolbar)).px(px(19.)).pt(px(17.)).pb(px(17.)).child(heading).child(controls)
    }

    fn profile_panel(&mut self, id: usize, m: &Metrics, w: &mut Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        let dir = &mut self.portraits.directory;
        let opacity = dir.actions.get_or_insert_with(|| Visibility::new(false))
            .frame(dir.hovered || dir.focused, 160., reduced, w);
        let photo = dir.photo.get_or_insert_with(|| Visibility::new(false))
            .frame(dir.photo_hovered || self.keys.author_photo_focused(w), 160., reduced, w);
        let added = dir.last_added;
        let (name, count) = &self.lib.authors[id];
        let profile = self.lib.profiles.current(name);
        let manual = self.lib.profiles.manual.contains_key(&key(name));
        let compact = m.width <= 700.;
        let portrait = self.author_portrait(id, 112., 136., Some(cx))
            .when(photo > 0., |n| n.child(center().flex_col().gap(px(9.)).absolute().inset_0().bg(rgba(0x00000099)).opacity(photo)
                .child(icon("ToolCamera", 28., 0xffffff)).child(label("사진 변경", 12., 500., 0xffffff))));
        let avatar = explain(click(portrait, "author-avatar", cx,
            move |s, w, cx| s.edit_author(id, Tab::Pictures, w, cx)), "사진 변경", c)
            .on_hover(cx.listener(|s, hover: &bool, _, cx| {
                s.portraits.directory.photo_hovered = *hover;
                cx.notify();
            }));
        let mut actions = row().gap(px(5.)).opacity(opacity)
            .child(button(chip("ToolUser", "프로필 변경", c), "edit-author", c, cx,
                move |s, w, cx| s.edit_author(id, Tab::Find, w, cx)));
        if profile.is_some() {
            actions = actions.child(button(outline(c).child(label("이니셜로 표시", 11., 550., c.muted)),
                "author-clear", c, cx, move |s, w, cx| s.change_profile_source(id, false, w, cx)));
        }
        if manual {
            actions = actions.child(explain(button(square("RotateCcw", c), "author-restore", c, cx,
                move |s, w, cx| s.change_profile_source(id, true, w, cx)), "자동으로 찾기", c));
        }
        let mut labels = col().flex_1().min_w_0().gap(px(5.)).overflow_hidden()
            .child(label("저자 프로필", 11., 450., c.muted))
            .child(line(name.clone(), 28., 730., c.ink));
        if let Some(p) = profile {
            let dates = [p.birth_date.as_str(), p.death_date.as_str()].into_iter()
                .filter(|date| !date.is_empty()).collect::<Vec<_>>().join(" – ");
            let mut meta = row().gap(px(8.)).overflow_hidden();
            if *name != p.name { meta = meta.child(line(p.name.clone(), 12., 550., c.muted)); }
            if !dates.is_empty() { meta = meta.child(label(dates, 12., 480., c.muted)); }
            if search::profile_reference(p) {
                let link = p.source_url.clone();
                meta = meta.child(button(label(search::label(&p.provider), 11., 550., c.accent),
                    "author-reference", c, cx, move |_, _, cx| cx.open_url(&link)));
            }
            labels = labels.child(meta);
            if !p.description.is_empty() { labels = labels.child(line(p.description.clone(), 12., 450., c.ink)); }
            if search::reference(&p.image_source_url) {
                let link = p.image_source_url.clone();
                let credit = [p.image_artist.as_str(), p.image_license.as_str()].into_iter()
                    .filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                labels = labels.child(row().gap(px(8.)).child(button(label("사진 출처", 11., 500., c.muted).underline(),
                    "photo-reference", c, cx, move |_, _, cx| cx.open_url(&link))).child(line(credit, 11., 450., c.muted)));
            }
        }
        let info = row().relative().items_start().h(px(136.)).min_w_0().gap(px(24.)).flex_1()
            .child(avatar).child(labels)
            .child(actions.absolute().right_0().when(m.width >= 820., |n| n.top_0())
                .when(m.width < 820., |n| n.bottom_0().bg(rgb(c.card))));
        let mut stats = if compact { row().border_t_1().pt(px(8.)).w_full() }
            else { col().border_l_1().pl(px(24.)).w(px(144.)) };
        stats = stats.flex_none().border_color(rgb(c.line)).gap(px(14.))
            .child(col().gap(px(4.)).child(label("소장 도서", 11., 450., c.muted))
                .child(label(number(*count), 26., 650., c.accent)));
        if let Some(date) = DateTime::from_timestamp_millis(added).filter(|_| added > 0) {
            let pattern = match interface::current() {
                i if i == interface::language("ko") => "%Y. %-m. %-d.",
                i if i == interface::language("ja") => "%Y/%-m/%-d",
                _ => "%-m/%-d/%Y",
            };
            stats = stats.child(col().gap(px(5.)).child(label("최근 추가", 11., 450., c.muted))
                .child(label(date.with_timezone(&Local).format(pattern).to_string(), 14., 650., c.accent)));
        }
        card(c).w_full().h(px(m.profile)).p(px(22.)).rounded(c.round(13.))
            .when(!compact, |n| n.flex_row().gap(px(24.))).when(compact, |n| n.gap(px(8.)))
            .child(info).child(stats).id("author-profile")
            .on_hover(cx.listener(|s, hover: &bool, _, cx| {
                s.portraits.directory.hovered = *hover;
                cx.notify();
            }))
    }

    fn change_profile_source(&mut self, id: usize, automatic: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.lib.profiles.error || self.pending || self.saving_catalog { return; }
        self.edit_author(id, Tab::Edit, w, cx);
        if let Some(editor) = self.portraits.editor.as_mut().filter(|editor| editor.author == id) {
            editor.hide = !automatic;
            editor.restore = automatic;
            self.author_save(w, cx);
        }
    }

    fn author_book(&self, ix: usize, id: usize, g: Grid, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let selected = self.browser.selection.active == Some(ix);
        let entry = Entry::Book(id);
        let title = &self.lib.books[id].title;
        let content = if self.browser.author_list {
            let series = self.lib.series_title(id);
            let description = col().gap(px(6.)).flex_1().child(line(title.clone(), 13., 600., c.ink))
                .when(!series.is_empty() && series != title, |n| n.child(line(series.to_owned(), 12., 450., c.muted)));
            row().w(px(g.cover)).h(px(g.step)).gap(px(16.)).px(px(15.)).border_1().border_color(rgb(c.line))
                .when(ix == 0, |n| n.rounded_t(c.round(10.)))
                .when(ix + 1 == self.browser.entries.len(), |n| n.rounded_b(c.round(10.)))
                .child(self.picture(entry, 56., 78., false, false)).child(description)
                .child(icon("ChevronRight", 12., if selected { c.accent } else { c.muted }))
        } else {
            col().w(px(g.cover)).flex_none().gap(px(7.)).rounded(c.round(7.))
                .child(self.picture(entry, g.cover, (g.cover * 1.42).round(), selected, false))
                .child(line(title.clone(), 12., 650., c.ink))
        };
        content.when(selected, |n| n.bg(rgb(c.tint)))
            .when(selected && self.browser.author_list, |n| n.relative().child(div().absolute().left_0().top_0()
                .w(px(3.)).h_full().rounded_full().bg(rgb(c.accent))))
            .id(("author-book", ix)).cursor_pointer()
            .hover(move |n| n.bg(rgb(if selected { c.tint } else { c.hover })))
            .on_mouse_down(MouseButton::Right, cx.listener(move |s, _, w, cx| {
                cx.stop_propagation();
                s.context_row(ix, w, cx);
            }))
            .on_click(cx.listener(move |s, event: &ClickEvent, w, cx| {
                cx.stop_propagation();
                if event.click_count() >= 2 { s.show_entry(entry, w, cx); }
                else { s.choose(ix, false, false, w, cx); }
            }))
    }

    pub(crate) fn author_detail(&mut self, id: usize, g: Grid, rows: &Rows, scroll: &ScrollHandle,
        w: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.lib.authors.get(id).is_none() || self.lib.author_items.get(id).is_none() {
            return div().size_full();
        }
        self.prepare_directory(id);
        self.request_author(id, w, cx);
        let c = self.c;
        let m = self.author_metrics(g.width);
        let mut panel = row().items_stretch().size_full().bg(c.surface(c.panel));
        if m.directory > 0. {
            panel = panel.child(self.author_directory(m.directory, cx));
        } else {
            panel = panel.pl(px(28.));
        }
        let top = rows.offset(scroll).max(0.);
        let shift = top + f64::from(f32::from(scroll.offset().y));
        let count = self.browser.entries.len();
        let lines = count.div_ceil(g.cols);
        let visible_row = |y: f64| ((y - f64::from(m.top())) / f64::from(g.step)).floor().max(0.) as usize;
        let first = visible_row(top).saturating_sub(1).min(lines);
        let end = (visible_row(top + f64::from(g.height)) + 2).min(lines);
        self.visible = (first * g.cols).min(count)..(end * g.cols).min(count);
        let height = (rows.physical_height() as f32).max(m.top() + 100.);
        let profile = self.profile_panel(id, &m, w, cx);
        let mut books = card(c).relative().w_full().h(px(height - m.top() + m.toolbar - (m.gap - 1.).max(0.)))
            .rounded(c.round(13.)).child(self.author_toolbar(&m, cx));
        if count == 0 {
            books = books.child(center().h(px(54.)).child(label("목록에 파일이나 폴더가 없습니다.", 12., 450., c.muted)));
        }
        for line in first..end {
            let start = line * g.cols;
            let y = (rows.top(start) - shift) as f32 - m.top() + m.toolbar;
            let mut items = row().items_start().h(px(g.step)).absolute().top(px(y)).left(px(19.)).gap(px(m.gap));
            for ix in start..(start + g.cols).min(count) {
                if let Entry::Book(book) = self.browser.entries[ix] {
                    self.request_cover(book, w, cx);
                    items = items.child(self.author_book(ix, book, g, cx));
                }
            }
            books = books.child(items);
        }
        let block = col().w(px(m.width)).flex_none().pt(px(m.edge)).gap(px(20.)).h(px(height))
            .child(profile).child(books);
        let viewport = col().relative().flex_1().overflow_hidden()
            .child(col().id("author-shelf").size_full().track_scroll(scroll).overflow_y_scroll()
                .on_scroll(cx.listener(|_, _, _, cx| cx.notify())).child(block))
            .child(self.scroll_thumb(scroll, g.height, 1, cx));
        panel.child(viewport)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn author_shelf_uses_the_browse_width_and_keeps_book_bounds_inside_the_card() {
        for width in [320., 670., 949., 950., 1216., 1792.] {
            for scale in [10., 50., 100., 150.] {
                let m = super::Metrics::new(width, scale, false);
                assert_eq!(m.directory > 0., width >= 950.);
                assert!((m.cover * m.cols as f32 + m.gap * (m.cols - 1) as f32 - m.width + 40.).abs() < 0.01);
                assert_eq!(super::Metrics::new(width, scale, true).cols, 1);
            }
        }
    }
}
