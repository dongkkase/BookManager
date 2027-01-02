//! Author navigation and the book shelf have separate scroll positions and search fields.
use super::*;
use crate::style::Visibility;
use crate::shell::BarButton;
use std::{cell::Cell, rc::Rc};
use crate::{Entry, Grid, Sort, interface, number, recent, settings, shelves::rows::Rows};
use chrono::{DateTime, Local};

#[derive(Default)]
pub(super) struct Directory {
    source: Option<(usize, usize, usize)>,
    query: String,
    ids: Vec<usize>,
    current: Option<usize>,
    last_added: i64,
    scroll: UniformListScrollHandle,
    focused: bool,
    hovered: bool,
    photo_hovered: bool,
    #[cfg(feature = "visual-checks")]
    photo_opacity: f32,
    actions: Option<Visibility>,
    photo: Option<Visibility>,
    measured: Rc<Cell<[f32; 2]>>,
}

struct Metrics {
    directory: f32,
    edge: f32,
    width: f32,
    padding: f32,
    top: f32,
    bottom: f32,
    gap: f32,
    cover: f32,
    cols: usize,
    step: f32,
}

impl Metrics {
    fn directory(width: f32) -> f32 {
        if width >= 950. { ((width - 40.) * 0.24).clamp(204., 296.).round() } else { 0. }
    }

    fn new(width: f32, scale: f32, list: bool, scrollbar: bool, measured: [f32; 2]) -> Self {
        let directory = Self::directory(width);
        let edge = if directory > 0. { 0. } else { 24. };
        let margins = if directory > 0. { directory + 65. } else { 56. };
        let width = (width - margins - if scrollbar { 10. } else { 0. }).max(120.);
        let padding = if width <= 600. { 14. } else { 20. };
        let available = (width - 2. * (padding + 1.)).max(1.);
        let image = (72. + scale * 1.08).round();
        let gap = if list { 0. } else { (image * 0.12).round().clamp(14., 24.) };
        let cols = if list { 1 } else { ((available + gap) / (image + gap)).floor().max(1.) as usize };
        let cover = (available + gap) / cols as f32 - gap;
        let profile = if measured[0] > 0. { measured[0] } else if width <= 700. { 273. } else { 182. };
        let toolbar = measured[1].max(32.);
        let top = edge + profile + 20. + 1. + padding + toolbar + 16. + if list { 1. } else { 0. };
        let bottom = edge + padding + 1. - gap;
        let step = if list { if width <= 480. { 89. } else { 103. } }
            else { cover * 1.42 + 7. + leading(interface::size(12.), 1.36) + gap };
        Self { directory, edge, width, padding, top, bottom, gap, cover, cols, step }
    }
}

struct ListItem {
    cover: f32,
    height: f32,
    padding: f32,
    gap: f32,
    title: f32,
    series: f32,
    width: f32,
}

impl ListItem {
    fn new(g: Grid) -> Self {
        // The list has a one-pixel border on each side. Narrow rows omit the trailing arrow.
        if g.step < 100. {
            Self { cover: 44., height: 64., padding: 12., gap: 12., title: 13., series: 11.,
                width: (g.cover - 2. - 24. - 44. - 12.).max(1.) }
        } else {
            Self { cover: 56., height: 78., padding: 16., gap: 16., title: 14., series: 12.,
                width: (g.cover - 2. - 32. - 56. - 32. - 12.).max(1.) }
        }
    }
}

fn owned() -> &'static str {
    if interface::current() == interface::language("en") { "In your library" } else { interface::tr("소장 도서") }
}

fn measure_panel(child: impl IntoElement, measured: &Rc<Cell<[f32; 2]>>, index: usize, cx: &Context<Desk>) -> Div {
    let measured = measured.clone();
    let entity = cx.entity_id();
    col().flex_none().w_full().child(child).on_children_prepainted(move |rows, w, _| {
        if let Some(bounds) = rows.first() {
            let mut panels = measured.get();
            let height = f32::from(bounds.size.height);
            if height > 0. && panels[index] != height {
                panels[index] = height;
                measured.set(panels);
                w.on_next_frame(move |_, cx| cx.notify(entity));
            }
        }
    })
}

impl Desk {
    fn author_metrics(&self, width: f32, height: f32) -> Metrics {
        let scale = self.scales[crate::View::Grid as usize];
        let measured = self.portraits.directory.measured.get();
        let metrics = |scroll| Metrics::new(width, scale, self.browser.author_list, scroll, measured);
        let m = metrics(false);
        let count = self.browser.entries.len();
        let content = if count == 0 { 150. } else { m.step * count.div_ceil(m.cols) as f32 };
        if m.top + content + m.bottom > height { metrics(true) } else { m }
    }

    pub(crate) fn author_grid(&self, width: f32, height: f32, origin: f32) -> Grid {
        let height = if Metrics::directory(width) > 0. { (height - 40.).max(1.) } else { height };
        let m = self.author_metrics(width, height);
        Grid { width, height, origin, cols: m.cols, cover: m.cover, step: m.step, tile_width: m.cover }
    }

    pub(crate) fn author_book_edges(&self) -> (f32, f32, f32) {
        let m = self.author_metrics(self.grid.width, self.grid.height);
        (m.top, m.bottom + self.author_more_height(), m.gap)
    }

    fn author_more_height(&self) -> f32 {
        if self.browser.author_pending.is_empty() { return 0.; }
        24. + 18. + leading(interface::size(12.), 1.4) + 8.
    }

    fn author_more(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let more = match interface::current() {
            1 => "Show more",
            2 => "もっと見る",
            _ => "더 보기",
        };
        let remaining = self.browser.author_pending.len();
        let button = center().rounded(px(8.)).px(px(22.)).border_1().border_color(rgb(c.line))
            .bg(rgb(c.soft)).h(px(self.author_more_height() - 32.))
            .child(label(format!("{more} ({remaining})"), 12., 400., c.ink));
        center().w_full().my(px(8.)).child(click(button, "author-more", cx, |s, w, cx| {
            let index = s.browser.entries.len();
            s.browser.more_author_books();
            if w.last_input_was_keyboard() && index < s.browser.entries.len() {
                s.author_focus.index = index;
                s.author_focus.shelf.focus(w, cx);
            }
            cx.notify();
        }))
    }

    pub(crate) fn set_author_layout(&mut self, list: bool, w: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.browser.route, Route::Author(_)) { return; }
        self.browser.author_list = list;
        self.grid = self.measure_grid();
        self.grid_scroll = UniformListScrollHandle::new();
        if let Some(i) = self.browser.selection.active { self.reveal(i, ScrollStrategy::Nearest); }
        if !self.toolbar_target(w).is_some_and(|(name, _)| matches!(name, "author-grid" | "author-list")) {
            self.focus.focus(w, cx);
        }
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

    #[cfg(feature = "visual-checks")]
    pub(crate) fn author_profile_fading(&self) -> bool {
        let dir = &self.portraits.directory;
        matches!(self.browser.route, Route::Author(_)) && self.work.folder() && self.menu == Menu::None
            && [dir.actions.as_ref(), dir.photo.as_ref()].into_iter().flatten().any(Visibility::running)
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn author_photo_opacity(&self) -> f32 {
        self.portraits.directory.photo_opacity
    }

    fn prepare_directory(&mut self, id: usize) {
        let list = &mut self.portraits.directory;
        let source = (self.generation, self.lib.authors.len(), interface::current());
        if list.source != Some(source) || list.query != self.browser.query {
            list.ids = self.lib.author_directory(&self.browser.query);
            list.query.clone_from(&self.browser.query);
            list.source = Some(source);
            list.current = None;
        }
        if list.current != Some(id) {
            list.current = Some(id);
            list.last_added = self.lib.author_items[id].iter()
                .map(|&i| Route::Author(id).date(&self.lib, i)).max().unwrap_or_default();
            if let Some(slot) = list.ids.iter().position(|&author| author == id) {
                list.scroll.scroll_to_item(slot, ScrollStrategy::Center);
            }
        }
    }

    pub(crate) fn author_directory_ids(&self) -> &[usize] {
        &self.portraits.directory.ids
    }

    pub(crate) fn author_directory_scroll(&self) -> ScrollHandle {
        self.portraits.directory.scroll.0.borrow().base_handle.clone()
    }

    pub(crate) fn reveal_directory_author(&self, index: usize) {
        self.portraits.directory.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
    }

    fn author_directory(&self, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let list = &self.portraits.directory;
        let rows = uniform_list("author-list", list.ids.len(), cx.processor(|s, range: std::ops::Range<usize>, w, cx| {
            let list = &s.portraits.directory;
            let c = s.c;
            range.filter_map(|i| {
                let id = *list.ids.get(i)?;
                let (name, count) = s.lib.authors.get(id)?;
                let active = Some(id) == list.current;
                let focused = s.author_focus.index == i && s.keys.focus_visible(&s.author_focus.directory, w);
                let initials = Lettering::workspace(11., 400., c.accent);
                let letters = initials.normal_lines(&directory::initials(name), px(28.), Some(2), w);
                let key = BarButton::Browse("author-directory", id);
                let hover = s.bar_hover.amount(key);
                let item = row().h(px((interface::size(12.) * 3.).max(46.))).w_full().rounded(px(8.)).px(px(9.)).gap(px(10.))
                    // A transparent row leaves the adjacent author's outline visible.
                    .when(active, |n| n.bg(rgb(c.tint)))
                    .when(!active && hover > 0., |n| n.bg(rgba((c.hover << 8) | (255. * hover) as u32)))
                    .child(center().size(px(30.)).flex_none().rounded_full().border_1().border_color(rgb(c.line))
                        .bg(rgb(c.card)).flex_col().when(letters.len() > 1, |n| n.justify_start())
                        .children(letters.into_iter().map(|line| shaped_caption(line, leading(initials.size, 1.25)))))
                    .child(Lettering::listing(12., 600., if active { c.accent } else { c.ink })
                        .ellipsis(name.clone(), leading(interface::size(12.), 1.5)).flex_1())
                    .child(label(number(*count), 11., 450., c.muted))
                    .relative().when(focused, |n| n.child(visible_ring(c.accent, 12., 4.)))
                    .id(("directory-author", id)).cursor_pointer()
                    .on_click(cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        if s.browser.route != Route::Author(id) { s.go(Route::Author(id), w, cx); }
                    }));
                Some(s.bar_button(item, key, cx))
            }).collect::<Vec<_>>()
        })).size_full().smooth_scroll(&list.scroll);
        let scroll = self.author_directory_scroll();
        let body = div().size_full().when(scroll.max_offset().y > px(0.), |n| n.pr(px(10.))).child(rows);
        col().w(px(width)).flex_none().my(px(20.)).ml(px(20.)).mr(px(19.)).pt(px(12.)).pb(px(9.)).px(px(7.))
            .border_1().border_color(rgb(c.line)).rounded(px(13.)).bg(c.surface(c.card)).overflow_hidden()
            .child(row().min_h(px(20.)).mt(px(2.)).mb(px(11.)).px(px(10.)).gap(px(8.)).flex_none()
                .child(label("저자", 14., interface::list_weight(700.), c.ink))
                .child(label(number(list.ids.len()), 11., 550., c.muted).px(px(7.)).py(px(2.)).rounded(px(7.)).bg(rgb(c.soft))))
            .when(!list.ids.is_empty(), |n| n.track_focus(&self.author_focus.directory))
            .child(self.scroll_layer(body, &scroll, 89, cx))
    }

    fn author_toolbar(&self, m: &Metrics, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let count = self.browser.entries.len() + self.browser.author_pending.len();
        let list = self.browser.author_list;
        let heading = row().flex_none().gap(px(8.)).child(label(owned(), 13., interface::list_weight(600.), c.ink))
            .child(label(number(count), 11., interface::list_weight(600.), c.muted).px(px(7.)));
        let compact = m.width <= 600.;
        let focused = self.author_book_search.focus_handle(cx).is_focused(w);
        let search = row().h(px(32.)).w(px(220.)).flex_none().text_size(px(interface::size(12.))).when(compact, |n| n.flex_1().min_w(px(120.)))
            .gap(px(8.)).px(px(10.)).rounded(px(7.))
            .border_1().border_color(rgb(if focused { c.accent } else { c.line })).bg(rgb(c.panel))
            .child(icon("ToolMagnifyingGlass", interface::size(12.), c.muted))
            .child(self.inline_search("clear-author-book", &self.author_book_search, 12., w, cx));
        let search = TextInput::label(&self.author_book_search, search, cx);
        let key = BarButton::Browse("author-sort", 0);
        let hover = self.bar_hover.amount(key);
        let sort = row().flex_none().h(px(interface::size(24.))).gap(px(5.)).px(px(10.)).rounded(px(3.))
            .border_1().border_color(rgb(c.edge)).bg(rgb(mix(c.soft, c.hover, hover)))
            .child(label(if self.browser.sort == Sort::Activity { "최근 추가순" } else { "제목순" },
                11., 800., c.ink).line_height(px(interface::size(11.))))
            .child(icon("ToolCaretDown", interface::size(9.), c.ink));
        let sort = self.bar_button(click(sort, "author-sort", cx, |s, w, cx| {
            s.pop(Menu::RecentOptions(recent::Selector::Sort), w, cx);
        }), key, cx);
        let mut switch = row().items_start().h(px(32.)).flex_none().p(px(2.)).gap(px(2.)).border_1().border_color(rgb(c.line))
            .rounded(px(7.)).bg(rgb(c.panel));
        for (is_list, name, caption) in [(false, "ToolTableCells", "표지 보기"), (true, "ToolList", "목록 보기")] {
            let active = list == is_list;
            let item = center().h(px(interface::size(24.).max(26.))).w(px(30.)).rounded(px(4.))
                .when(active, |n| n.bg(rgb(mix(c.soft, c.accent, 0.14))))
                .child(icon(name, interface::size(12.).min(22.), if active { c.accent } else { c.muted }));
            let button = click(item, if is_list { "author-list" } else { "author-grid" }, cx,
                move |s, w, cx| s.set_author_layout(is_list, w, cx));
            switch = switch.child(title_hint(button, caption, c));
        }
        let controls = row().flex_wrap().gap(px(8.)).when(compact, |n| n.w_full()).child(search).child(sort).child(switch);
        row().w_full().flex_none().flex_wrap().gap(px(12.)).justify_between().child(heading).child(controls)
    }

    fn profile_panel(&mut self, id: usize, m: &Metrics, w: &mut Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        let dir = &mut self.portraits.directory;
        let opacity = dir.actions.get_or_insert_with(|| Visibility::new(false))
            .frame(dir.hovered || dir.focused, 160., reduced, w);
        let photo = dir.photo.get_or_insert_with(|| Visibility::new(false))
            .frame(dir.photo_hovered || crate::keyboard::was_focused("author-avatar", w), 160., reduced, w);
        #[cfg(feature = "visual-checks")]
        { dir.photo_opacity = photo; }
        let added = dir.last_added;
        let (name, count) = &self.lib.authors[id];
        let profile = self.lib.profiles.current(name);
        let manual = self.lib.profiles.manual.contains_key(&key(name));
        let compact = m.width <= 700.;
        let (pw, ph, padding, gap, title_size) = if m.width <= 480. { (80., 100., 16., 16., 22.) }
            else if m.width <= 600. { (96., 120., 18., 18., 24.) }
            else { (112., 136., 22., 24., 28.) };
        let portrait = div().relative().w(px(pw)).h(px(ph)).flex_none()
            .child(self.author_portrait(id, pw, ph, Some(cx)))
            .when(photo > 0., |n| n.child(center().flex_col().gap(px(if pw == 80. { 6. } else { 9. }))
                .absolute().inset_0().bg(rgba(0x00000099)).opacity(photo).rounded(px(9.))
                .child(icon("ToolCamera", if pw == 80. { 24. } else { interface::size(28.) }, 0xffffff))
                .child(label("사진 변경", if pw == 80. { 11. } else { 12. }, 500., 0xffffff).whitespace_normal().text_center())));
        let avatar = click(portrait, "author-avatar", cx,
            move |s, w, cx| s.edit_author(id, Tab::Pictures, w, cx))
            .hover_listener_mode(gpui::HoverListenerMode::InputModalityIndependent)
            .on_hover(cx.listener(|s, hover: &bool, _, cx| {
                s.portraits.directory.photo_hovered = *hover;
                cx.notify();
            }));
        let action = |id: &'static str, glyph: &'static str, name: &'static str| {
            let key = BarButton::Browse(id, 0);
            let hover = self.bar_hover.amount(key);
            let ink = if id == "edit-author" { c.accent } else { mix(c.muted, c.accent, hover) };
            let node = center().flex_none().gap(px(6.)).px(px(7.)).py(px(5.)).min_h(px(30.)).rounded(px(6.))
                .border_1().border_color(rgba((c.line << 8) | (255. * hover) as u32))
                .bg(rgba((c.soft << 8) | (255. * hover) as u32))
                .when(!glyph.is_empty(), |n| n.child(icon(glyph, interface::size(12.), ink)))
                .when(!name.is_empty(), |n| n.child(label(name, 11., 400., ink).line_height(px(leading(interface::size(11.), 1.4)))));
            (node, key)
        };
        let (edit, button_key) = action("edit-author", "ToolUser", "프로필 변경");
        let mut actions = row().flex_wrap().max_w_full().gap(px(5.)).opacity(opacity)
            .when(pw != 80., |n| n.ml_auto().justify_end())
            .child(self.bar_button(click(edit, "edit-author", cx,
                move |s, w, cx| s.edit_author(id, Tab::Find, w, cx)), button_key, cx));
        if profile.is_some() {
            let (clear, button_key) = action("author-clear", "", "이니셜로 표시");
            actions = actions.child(self.bar_button(click(clear, "author-clear", cx,
                move |s, w, cx| s.change_profile_source(id, false, w, cx)), button_key, cx));
        }
        if manual {
            let (restore, button_key) = action("author-restore", "RotateCcw", "");
            actions = actions.child(explain(self.bar_button(click(restore, "author-restore", cx,
                move |s, w, cx| s.change_profile_source(id, true, w, cx)), button_key, cx), "자동으로 찾기", c));
        }
        let titles = col().min_w_0().max_w_full().gap(px(6.))
            .child(label("저자 프로필", 11., 400., c.muted))
            .child(label(name.clone(), title_size, interface::list_weight(700.), c.ink).whitespace_normal()
                .line_height(px(leading(title_size * interface::scale(), 1.3))));
        let mut labels = col().flex_1().min_w_0().py(px(2.))
            .child(row().items_start().flex_wrap().justify_between().gap(px(12.)).w_full().child(titles).child(actions));
        if let Some(p) = profile {
            let dates = [p.birth_date.as_str(), p.death_date.as_str()].into_iter()
                .filter(|date| !date.is_empty()).collect::<Vec<_>>().join(" – ");
            let mut meta = row().gap_x(px(12.)).gap_y(px(6.)).flex_wrap().mt(px(9.));
            if *name != p.name { meta = meta.child(label(p.name.clone(), 12., 400., c.muted).whitespace_normal()); }
            if !dates.is_empty() { meta = meta.child(label(dates.clone(), 12., 400., c.muted)); }
            if search::profile_reference(p) {
                let link = p.source_url.clone();
                let link_text = row().gap(px(5.)).child(label(search::label(&p.provider), 12., 400., c.muted))
                    .child(icon("ToolArrowUpRightFromSquare", 10., c.muted));
                meta = meta.child(click(link_text, "author-reference", cx, move |_, _, cx| cx.open_url(&link))
                    .hover(move |n| n.text_color(rgb(c.accent)).underline()));
            }
            if *name != p.name || !dates.is_empty() || search::profile_reference(p) { labels = labels.child(meta); }
            if !p.description.is_empty() {
                let size = if m.width <= 480. { 12. } else { 13. };
                labels = labels.child(label(p.description.clone(), size, 400., c.ink).mt(px(12.))
                    .line_height(px(leading(interface::size(size), 1.7))).whitespace_normal());
            }
            if search::reference(&p.image_source_url) {
                let link = p.image_source_url.clone();
                let credit = [p.image_artist.as_str(), p.image_license.as_str()].into_iter()
                    .filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                let source = if interface::current() == interface::language("ja") { "画像の出典" } else { "사진 출처" };
                labels = labels.child(row().mt(px(8.)).flex_wrap().gap(px(8.)).child(button(label(source, 11., 500., c.muted).underline(),
                    "photo-reference", c, cx, move |_, _, cx| cx.open_url(&link))).child(label(credit, 11., 400., c.muted).whitespace_normal()));
            }
        }
        let info = row().items_start().min_w_0().gap(px(gap)).child(avatar).child(labels)
            .when_else(compact, |n| n.w_full(), |n| n.flex_1());
        let mut stats = if compact { row().items_start().border_t_1().pt(px(16.)).w_full().gap(px(16.)) }
            else { col().border_l_1().pl(px(24.)).min_w(px(144.)).gap(px(18.)) };
        let quantity = if compact { 22. } else { 26. };
        let key_label = |text| label(text, 11., 400., c.muted).line_height(px(leading(interface::size(11.), 1.5)));
        stats = stats.flex_none().border_color(rgb(c.line))
            .child(col().gap(px(5.)).when(compact, |n| n.flex_1()).child(key_label(owned()))
                .child(label(number(*count), quantity, interface::list_weight(600.), c.accent)
                    .line_height(px(leading(quantity * interface::scale(), 1.2)))));
        if let Some(date) = DateTime::from_timestamp_millis(added).filter(|_| added > 0) {
            let pattern = match interface::current() {
                i if i == interface::language("ko") => "%Y. %-m. %-d.",
                i if i == interface::language("ja") => "%Y/%-m/%-d",
                _ => "%-m/%-d/%Y",
            };
            stats = stats.child(col().gap(px(5.)).when(compact, |n| n.flex_1().border_l_1()
                .border_color(rgb(c.line)).pl(px(16.))).child(key_label(interface::tr("최근 추가")))
                .child(label(date.with_timezone(&Local).format(pattern).to_string(), 14., 500., c.accent)
                    .line_height(px(leading(interface::size(14.), 1.5))).whitespace_normal()));
        }
        card(c).w_full().items_start().p(px(padding)).rounded(px(13.))
            .when_else(compact, |n| n.gap(px(if pw == 112. { 20. } else { gap })), |n| n.flex_row().gap(px(24.)))
            .child(info).child(stats).id("author-profile")
            .hover_listener_mode(gpui::HoverListenerMode::InputModalityIndependent)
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

    pub(crate) fn author_list_extra(&self, ix: usize, w: &Window) -> f32 {
        let Entry::Book(id) = self.browser.entries[ix] else { return 0.; };
        let m = ListItem::new(self.grid);
        let height = leading(interface::size(m.title), 1.5);
        let title = &self.lib.books[id].title;
        let series = self.lib.series_title(id);
        let extra = if !series.is_empty() && series != title { 6. + leading(interface::size(m.series), 1.5) } else { 0. };
        if height * 2. + extra <= m.height { return 0.; }
        let face = Lettering::listing(m.title, 600., self.c.ink);
        let lines = if face.shape(title, w).width > px(m.width) { 2. } else { 1. };
        (lines * height + extra - m.height).max(0.)
    }

    fn author_book(&self, ix: usize, id: usize, g: Grid, step: f32, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let selected = self.browser.selection.active == Some(ix);
        let focused = selected && self.keys.focus_visible(&self.focus, w)
            || self.author_focus.index == ix && self.keys.focus_visible(&self.author_focus.shelf, w);
        let entry = Entry::Book(id);
        let title = &self.lib.books[id].title;
        let list = self.browser.author_list;
        let key = BarButton::Browse("author-book", ix);
        let content = if list {
            let compact = g.step < 100.;
            let m = ListItem::new(g);
            let (width, height) = (m.cover, m.height);
            let series = self.lib.series_title(id);
            let face = Lettering::listing(m.title, 600., c.ink);
            let lines = face.normal_lines(title, px(m.width), Some(2), w);
            let description = col().gap(px(6.)).min_w_0().flex_1()
                .child(col().children(lines.into_iter().map(|line| shaped_caption(line, leading(face.size, 1.5)))))
                .when(!series.is_empty() && series != title, |n| n.child(line(series.to_owned(), m.series, 400., c.muted)
                    .line_height(px(leading(interface::size(m.series), 1.5)))));
            let cover = if self.lib.local && !self.has_picture(id) {
                self.file_art(width, height, false).border_color(rgba(0))
            } else {
                self.book_cover(id, width, height, 4.).opacity(self.shelf_effects.opacity(id))
            };
            let bg = if selected { mix(c.panel, c.accent, 0.09) } else { mix(c.card, c.soft, self.bar_hover.amount(key)) };
            row().w(px(g.cover - 2.)).h(px(step - 1.)).gap(px(m.gap)).px(px(m.padding)).relative().bg(rgb(bg))
                .when(ix > 0, |n| n.child(div().absolute().left_0().top(px(-1.)).w_full().h(px(1.)).bg(rgb(c.line))))
                .child(cover.rounded(px(4.)).shadow(shadow(0x00000022, 2., 3.))).child(description)
                .when(!compact, |n| n.child(icon("ToolAngleRight", interface::size(12.), if selected { c.accent } else { c.muted })))
                .when(selected, |n| n.child(div().absolute().left_0().top_0().w(px(3.)).h_full().bg(rgb(c.accent))))
                .when(focused, |n| n.child(visible_ring(c.accent, 0., 0.)))
        } else {
            let (lift, light) = self.shelf_effects.values(ix, entry);
            let face = Lettering::listing(12., 650., if selected { c.accent } else { c.ink });
            let lines = face.normal_lines(title, px(g.cover), Some(2), w);
            let pic = self.shelf_jacket(id, g.cover, g.cover * 1.42, light).relative();
            let card = crate::shelves::animate_cover(col().relative().gap(px(7.)).w_full(), lift, light, |card| {
                card.child(pic)
                    .child(col().children(lines.into_iter().map(|line| shaped_caption(line, leading(face.size, 1.36)))))
                    .when(selected, |n| n.child(div().absolute().inset(px(-3.)).rounded(px(8.)).rounded_l(px(6.))
                        .border_2().border_color(rgb(c.accent))))
            });
            col().w(px(g.cover)).relative().flex_none().rounded(px(4.))
                .when(selected, |n| n.bg(rgb(c.tint)).shadow(vec![outline_ring(c.tint, 5.)])).child(card)
                .when(focused, |n| n.child(visible_ring(c.accent, 9., 5.)))
        };
        let item = content.id(("author-book", ix)).cursor_pointer()
            .on_mouse_down(MouseButton::Right, cx.listener(move |s, _, w, cx| {
                cx.stop_propagation();
                s.context_row(ix, w, cx);
            }))
            .on_click(cx.listener(move |s, event: &ClickEvent, w, cx| {
                cx.stop_propagation();
                if event.click_count() >= 2 { s.show_entry(entry, w, cx); }
                else {
                    s.choose(ix, false, false, w, cx);
                    s.author_focus.index = ix;
                    s.author_focus.shelf.focus(w, cx);
                }
            }));
        if list { self.bar_button(item, key, cx) }
        else { item.hover_listener_mode(gpui::HoverListenerMode::InputModalityIndependent).on_hover(cx.listener(move |s, over: &bool, _, cx| {
            if s.shelf_effects.hover(ix, entry, crate::View::Grid, *over) { cx.notify(); }
        })) }
    }

    pub(crate) fn author_detail(&mut self, id: usize, g: Grid, rows: &Rows, scroll: &ScrollHandle,
        w: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.lib.authors.get(id).is_none() || self.lib.author_items.get(id).is_none() {
            return div().size_full();
        }
        self.prepare_directory(id);
        self.request_author(id, w, cx);
        let c = self.c;
        let m = self.author_metrics(g.width, g.height);
        let mut panel = row().items_stretch().size_full().bg(c.surface(c.panel));
        if m.directory > 0. {
            panel = panel.child(self.author_directory(m.directory, cx));
        } else {
            panel = panel.px(px(28.));
        }
        let top = rows.offset(scroll).max(0.);
        let shift = top + f64::from(f32::from(scroll.offset().y));
        let count = self.browser.entries.len();
        let lines = count.div_ceil(g.cols);
        let visible = rows.overlap(top, top + f64::from(g.height), 0.);
        let first = visible.start.saturating_sub(1).min(lines);
        let end = (visible.end + 1).min(lines);
        self.visible = (first * g.cols).min(count)..(end * g.cols).min(count);
        let measured = self.portraits.directory.measured.clone();
        let profile = measure_panel(self.profile_panel(id, &m, w, cx), &measured, 0, cx);
        let toolbar = measure_panel(self.author_toolbar(&m, w, cx), &measured, 1, cx);
        let height = if count == 0 { 150. } else { (rows.physical_height() as f32 - m.top - m.bottom - m.gap - self.author_more_height()).max(1.) };
        let list = self.browser.author_list;
        let mut body = div().relative().w_full().h(px(height)).flex_none()
            .when(count > 0, |n| n.track_focus(&self.author_focus.shelf));
        if count == 0 {
            body = body.child(center().size_full().child(label(crate::interface::tr("목록에 파일이나 폴더가 없습니다."), 12., 400., c.muted)));
        }
        for line in first..end {
            let start = line * g.cols;
            let y = (rows.top(start) - shift) as f32 - m.top;
            let step = rows.row_step(start);
            let mut items = row().items_start().h(px(step)).absolute().top(px(y)).left_0().gap(px(m.gap));
            for ix in start..(start + g.cols).min(count) {
                if let Entry::Book(book) = self.browser.entries[ix] {
                    self.request_cover(book, w, cx);
                    items = items.child(self.author_book(ix, book, g, step, w, cx));
                }
            }
            body = body.child(items);
        }
        if list && count > 0 {
            body = body.h(px(height + 1.)).rounded(px(10.)).border_1().border_color(rgb(c.line)).overflow_hidden();
        }
        let books = card(c).w_full().p(px(m.padding)).gap(px(16.)).rounded(px(13.)).child(toolbar).child(body)
            .when(!self.browser.author_pending.is_empty(), |n| n.child(self.author_more(cx)));
        let block = col().w(px(m.width)).flex_none().py(px(m.edge)).gap(px(20.)).child(profile).child(books);
        let viewport = col().relative().flex_1().overflow_hidden().when(m.directory > 0., |n| n.my(px(20.)).mr(px(20.)))
            .child(col().id("author-shelf").size_full().smooth_scroll(scroll).overflow_y_scroll()
                .on_scroll(cx.listener(|_, _, _, cx| cx.notify())).child(block))
            .child(self.scroll_thumb(scroll, g.height, 1, cx));
        panel.child(viewport)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn wrapping_the_profile_or_toolbar_shifts_the_shelf_without_scaling_the_covers() {
        let normal = super::Metrics::new(1056., 75., false, true, [182., 32.]);
        let large = super::Metrics::new(1056., 75., false, true, [206., 37.]);
        assert_eq!((normal.width, normal.cols, normal.cover), (737., 4, 160.25));
        assert_eq!((normal.top, large.top), (271., 300.));
        assert_eq!(normal.step, large.step);
        let list = super::Metrics::new(1056., 75., true, false, [182., 32.]);
        assert_eq!((list.width, list.step), (747., 103.));
        let narrow = super::Metrics::new(475., 75., true, true, [250., 76.]);
        assert_eq!((narrow.directory, narrow.step, narrow.padding), (0., 89., 14.));
    }

    #[test]
    fn author_shelf_uses_the_browse_width_and_keeps_book_bounds_inside_the_card() {
        for width in [320., 670., 949., 950., 1216., 1792.] {
            for scale in [10., 50., 100., 150.] {
                let m = super::Metrics::new(width, scale, false, true, [0.; 2]);
                assert_eq!(m.directory > 0., width >= 950.);
                assert!((m.cover * m.cols as f32 + m.gap * (m.cols - 1) as f32 - m.width + 2. * (m.padding + 1.)).abs() < 0.01);
                assert_eq!(super::Metrics::new(width, scale, true, false, [0.; 2]).cols, 1);
            }
        }
    }
}
