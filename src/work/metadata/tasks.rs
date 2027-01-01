use super::*;
use super::{layout::{check, Layout}, tree::Row};
use crate::style::{mix, title_hint};

pub(super) const FILE_INDENT: f32 = 29.;

fn queue_title() -> String {
    ["작업 목록", "Work queue", "作業リスト"][interface::current()].to_owned()
}

fn extension_badge(file: &Source) -> String {
    file.path.extension().unwrap_or_default().to_string_lossy().to_ascii_uppercase()
}

// One focus handle owns this virtual tree. Registering the visible rows as
// toolbar buttons as well would add a second sequence of Tab stops.
fn row_action(node: Div, id: (&'static str, usize), cx: &Context<Desk>,
    action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static) -> Stateful<Div> {
    let node = node.id(id);
    if keyboard::is_passive() { return node; }
    node.cursor_pointer().on_click(cx.listener(move |desk, _, w, cx| {
        cx.stop_propagation();
        action(desk, w, cx);
        cx.notify();
    }))
}

impl Desk {
    fn metadata_row(&self, i: usize, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let tree = &self.work.metadata.tree;
        let queue = &self.work.queues[2];
        let layout = Layout::new(self);
        let slim = layout.sidebar < 267.;
        let entry = tree.rows[i];
        let focused = i == tree.cursor && self.work.metadata.tree_focus.is_focused(w) && w.last_input_was_keyboard();
        let hint = match entry {
            Row::Group(g) => tree.groups[g].name.clone(),
            Row::File(j) => queue.files[j].path.to_string_lossy().into_owned(),
        };
        let content = match entry {
            Row::Group(g) => {
                let group = &tree.groups[g];
                let selected = tree.selected == Some(g);
                let closed = tree.closed(g);
                row().h(px(layout.control.max(36.))).w_full().gap(px(6.)).pl(px(7.)).pr(px(12.))
                    .rounded(px(6.)).bg(rgb(if selected { c.tint } else { c.panel }))
                    .relative().when(focused, |n| n.child(div().absolute().inset(px(-4.)).rounded(px(10.)).border_2().border_color(rgb(c.accent))))
                    .child(icon(if closed { "ChevronRight" } else { "ChevronDown" }, 12., c.muted))
                    .child(icon(if closed { "Folder" } else { "FolderOpen" }, 16., c.muted))
                    .child(line(group.name.clone(), 12., interface::list_weight(650.), if selected { c.accent } else { c.ink }).flex_1())
                    .child(label(number(group.files.len()), 11., 570., c.muted))
            }
            Row::File(j) => {
                let file = &queue.files[j];
                let selected = queue.active == Some(j);
                let dirty = file.meta.as_ref().is_some_and(|draft| draft.dirty(&file.fields));
                let stem = file.path.file_stem().unwrap_or_default().to_string_lossy();
                let (head, suffix) = rules::display_stem(&stem);
                let date = rules::date(file.media(), &file.fields);
                let ink = if selected { c.accent } else { c.ink };
                let height = tree::Metrics::new().file;
                let title = row().min_w_0().w_full().overflow_hidden()
                    .child(line(head.to_owned(), 12., 570., ink))
                    .when(!suffix.is_empty(), |n| n.child(line(suffix.to_owned(), 12., 570., ink).flex_none().max_w(relative(0.75))));
                let name = col().flex_1().min_w_0().gap(px(4.))
                    .child(title_hint(title.id(("meta-filename", j)), filename(&file.path), c))
                    .child(line(date, 11., 460., if selected { c.accent } else { c.muted }));
                let badge = col().h_full().flex_none().pt(px(9.)).gap(px(4.)).items_end()
                    .child(label(extension_badge(file), 10., interface::list_weight(650.), mix(c.ink, 0x8955ed, 0.65)).rounded(px(4.))
                        .px(px(if slim { 3. } else { 5. })).py(px(2.)).bg(rgb(mix(c.card, 0x8156df, 0.11))))
                    .when(dirty, |n| n.child(title_hint(dot(6., c.gold).id(("meta-draft", j)), "수정 중", c)))
                    .when_some(tags::supported(&file.path, file.stamp.size), |n, reason| {
                        n.child(title_hint(center().id(("meta-read-only", j)).child(icon("AlertCircle", 12., c.gold)), reason, c))
                    });
                let box_node = check(file.checked, c).when(focused, |n| {
                    n.relative().child(div().absolute().inset(px(-4.)).border_2().border_color(rgb(c.accent)))
                });
                let checkbox = row_action(box_node, ("meta-check", j), cx, move |s, w, cx| {
                    s.work.metadata.tree.focus(i, w, cx);
                    s.work.queues[2].toggle(j);
                    s.work.metadata.tree_focus.focus(w, cx);
                });
                let last = !matches!(tree.rows.get(i+1), Some(Row::File(_)));
                row().relative().w_full().h(px(height)).gap(px(if slim { 6. } else { 10. }))
                    .pl(px(FILE_INDENT)).pr(px(if slim { 6. } else { ((layout.sidebar - 2.) * 0.06).min(18.) }))
                    .rounded(c.round(7.)).overflow_hidden()
                    .when(selected, |n| n.bg(rgb(c.tint))
                        .child(div().absolute().inset_0().rounded(c.round(7.)).border_1().border_color(rgb(mix(c.tint, c.accent, 0.22))))
                        .child(div().absolute().inset_0().rounded(c.round(7.)).border_l(px(3.)).border_color(rgb(c.accent))))
                    .child(crate::work::panel::tree_branch(13., height, last, c))
                    .child(checkbox).child(name).child(badge)
            }
        };
        let selected = match entry { Row::Group(g) => tree.selected == Some(g), Row::File(j) => queue.active == Some(j) };
        let row = row_action(content, ("meta-file", i), cx, move |s,w,cx| {
            s.metadata_select(entry, true, w, cx);
            // Both file labels and group buttons move focus back to the tree.
            s.work.metadata.tree_panel.focus(w, cx);
        }).when(!selected, |n| n.hover(move |v| v.bg(rgb(c.hover))));
        div().w_full().child(title_hint(row, hint, c))
    }

    fn enlarge_metadata_cover(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.metadata_active() else { return; };
        let covers = &self.work.metadata.covers;
        let Some(image) = covers.summary() else { return; };
        let original = covers.current.as_ref().map(|v| v.0.clone());
        let name = get(&file.fields, "title");
        let title = if name.trim().is_empty() { filename(&file.path) } else { name.to_owned() };
        let author = get(&file.fields, "writer").to_owned();
        self.preview_metadata_cover(image.clone(), original, title, author, w, cx);
    }

    fn metadata_summary(&self, layout: Layout, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let queue = &self.work.queues[2];
        let state = &self.work.metadata;
        let slim = layout.sidebar < 267.;
        let size = if layout.short { 46. } else { (self.height * 0.08).clamp(56., 74.) };
        let file = self.metadata_active();
        let cover = if let Some(preview) = state.covers.summary().filter(|_| file.is_some()) {
            let natural = preview.size(0);
            let ratio = u32::from(natural.width) as f32 / u32::from(natural.height).max(1) as f32;
            let width = size.min(size * 1.5 * ratio);
            let height = (size * 1.5).min(size / ratio.max(0.001));
            let mut shadows = shadow(0x14273922, 1., 3.);
            shadows.extend(shadow(0x122a4312, 5., 12.));
            let key = shell::BarButton::Metadata("summary-cover", 0);
            let focused = keyboard::was_focused("meta-summary-cover", w);
            let over = if focused { 1. } else { self.bar_hover.amount(key) };
            let (zoom, ink) = crate::cover::magnifier(c, over);
            let zoom = zoom.bottom(px(4.)).right(px(4.)).size(px(20.)).child(icon("ZoomIn", 14., ink));
            let image = self.thumbnails.fit(preview.clone(), width, height, true);
            let button = div().relative().w(px(width)).h(px(height)).rounded(px(6.)).bg(rgb(c.card)).shadow(shadows)
                .child(img(image).size_full().rounded(px(6.)).object_fit(ObjectFit::Contain))
                .when(width.min(height) >= 26., |n| n.child(zoom))
                .when(!keyboard::is_passive(), |n| n.child(self.preview.anchor()));
            let button = click(button, "meta-summary-cover", cx, Self::enlarge_metadata_cover);
            center().w(px(size)).h(px(size * 1.5)).child(title_hint(self.bar_button(button, key, cx), "표지 크게 보기", c))
        } else { self.file_art(size, size * 1.5, file.is_none()) };
        let title_height = 1.42 * interface::size(13.);
        let detail_height = 1.4 * interface::size(11.);
        let reserved = (2. * (title_height + detail_height) + 12.).max(size * 1.5);
        let mut text = col().min_w_0().flex_1().min_h(px(reserved)).justify_center().gap(px(6.));
        let info = |title: String| label(title, 13., interface::list_weight(650.), c.ink).whitespace_normal()
            .line_height(px(title_height)).line_clamp(2).text_ellipsis().max_h(px(2. * title_height)).overflow_hidden();
        if let Some(file) = file {
            let media = file.media();
            let kind = interface::tr(match media {
                Media::Book => "EPUB", Media::Comic => "만화", Media::Text => "TXT",
                Media::Pdf => "PDF", Media::Audio => "오디오북",
            });
            let pages = get(&file.fields, "page_count").parse::<usize>().unwrap_or_default();
            let label = if media != Media::Audio && pages > 0 {
                format!("{kind} · {}", interface::page_count(pages))
            } else { kind.to_owned() };
            let format = if media == Media::Comic { "ComicInfo".into() } else { extension_badge(file) };
            let date = rules::date(media, &file.fields);
            text = text.child(info(filename(&file.path))).child(line(label, 11., 500., c.muted))
                .child(line(format!("{format} · {}", date.chars().take(10).collect::<String>()), 11., 500., c.muted));
            if let Some(reason) = tags::supported(&file.path, file.stamp.size) {
                text = text.child(line(reason, 11., 650., c.gold));
            }
        } else {
            let group = state.tree.selected.and_then(|g| state.tree.groups.get(g));
            let title = group.map_or_else(queue_title, |g| g.name.clone());
            let count = group.map_or(queue.files.len(), |g| g.files.len());
            let checked = group.map_or(queue.checked, |g| g.checked(queue));
            text = text.child(info(title)).child(line(interface::translated!("{}개 파일", number(count)), 11., 500., c.muted))
                .child(line(interface::translated!("{}개 체크", number(checked)), 11., 500., c.muted));
        }
        let pad = if slim { 10. } else { 16. };
        row().w_full().flex_none().px(px(pad)).py(px(if layout.short { 8. } else { pad })).gap(px(if slim { 9. } else { 16. }))
            .border_b_1().border_color(rgb(c.line))
            .bg(linear_gradient(105., linear_color_stop(rgb(mix(c.card, c.accent, 0.035)), 0.), linear_color_stop(rgb(c.card), 1.)))
            .child(cover.flex_none().rounded(px(6.))).child(text)
    }

    pub(crate) fn metadata_tree_scroll(&self) -> ScrollHandle {
        self.work.metadata.tree.scroll.clone()
    }

    fn metadata_queue_buttons(&self, layout: Layout, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let q = &self.work.queues[2];
        let all = q.checked == q.files.len() && !q.files.is_empty();
        let closed = self.work.metadata.tree.all_closed();
        let select = if all { "전체 해제" } else { "전체 선택" };
        let fold = if closed { "전체 펼치기" } else { "전체 접기" };
        let count = format!("{}/{}", number(q.checked), number(q.files.len()));
        let width = (layout.sidebar - 2. - 16. - 6.) * 0.5;
        let face = style::Lettering::workspace(12., 600., c.ink);
        let small = style::Lettering::workspace(11., 600., c.accent);
        let count_width = f32::from(small.shape(&count, w).width);
        let room = width - 12.;
        let stack = f32::from(face.shape(interface::tr(select), w).width) + count_width + 6. > room;
        let height = if stack { (face.size + small.size) * 1.32 + 10. } else { layout.action() };
        let frame = |key| {
            let hover = self.bar_hover.amount(key);
            let ink = mix(c.ink, c.accent, hover);
            let button = center().w(px(width)).h(px(height)).flex_none().rounded(px(8.)).gap(px(5.))
                .border_1().border_color(rgb(mix(c.line, c.accent, hover * 0.5))).bg(rgb(mix(c.card, c.hover, hover)));
            (button, ink)
        };
        let select_key = shell::BarButton::Metadata("select-all", 0);
        let (button, ink) = frame(select_key);
        let counter = label(count, 11., 600., c.accent)
            .text_size(px(small.size * (room / count_width.max(1.)).min(1.)));
        let button = button.when(stack, |n| n.flex_col().gap_0())
            .child(label(select, 12., 600., ink)).child(counter);
        let toggle = click(button, "meta-select-all", cx, |s, _, _| {
            let q = &mut s.work.queues[2];
            q.check_all(q.checked != q.files.len());
        });
        let fold_key = shell::BarButton::Metadata("fold-all", 0);
        let (button, ink) = frame(fold_key);
        let show_icon = f32::from(face.shape(interface::tr(fold), w).width) + 20. <= room;
        let button = button.when(show_icon, |n| n.child(icon(if closed { "ListTree" } else { "ListCollapse" }, 15., ink)))
            .child(label(fold, 12., 600., ink).whitespace_normal().text_center());
        let groups = click(button, "meta-fold-all", cx, |s, w, cx| {
            let tree = &mut s.work.metadata.tree;
            let before = tree.scroll.offset();
            tree.toggle_groups(s.work.queues[2].active);
            crate::style::scroll::reveal(&tree.scroll, before, w, cx);
        });
        row().w_full().flex_none().gap(px(6.)).p(px(8.)).border_b_1().border_color(rgb(c.line))
            .child(title_hint(self.bar_button(toggle, select_key, cx), select, c))
            .child(title_hint(self.bar_button(groups, fold_key, cx), fold, c))
    }

    pub(super) fn metadata_tree(&self, layout: Layout, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let state = &self.work.metadata;
        let tree = &state.tree;
        let m = tree::Metrics::new();
        let height = m.height(tree);
        let visible = f32::from(tree.scroll.bounds().size.height);
        let offset = m.offset(tree);
        let mut rows = div().relative().w_full().flex_none().h(px(height));
        if !tree.rows.is_empty() {
            let first = m.at(tree, offset - 10.);
            let last = m.at(tree, offset + if visible > 0. { visible } else { self.height });
            let group = match tree.rows[first] {
                Row::Group(g) => g,
                Row::File(i) => tree.parent(i),
            };
            let root = tree.groups[group].row;
            let pin = offset > m.top(tree, root) && !tree.closed(group);
            for i in first..=last {
                if pin && i == root { continue; }
                rows = rows.child(self.metadata_row(i, w, cx).absolute().left_0().top(px(10. + m.top(tree, i))));
            }
            if pin {
                let next = tree.groups.get(group + 1).map_or(height - 20., |g| m.top(tree, g.row));
                let top = 10. + offset.min(next - m.header - tree::Metrics::GROUP_GAP);
                rows = rows.child(self.metadata_row(root, w, cx).absolute().left_0().top(px(top)).occlude());
            }
        }
        let list = col().size_full().pl(px(7.)).pr(px(if height > visible { 17. } else { 7. }))
            .id("meta-tasks").track_focus(&state.tree_focus).overflow_y_scroll().child(rows);
        let body = self.scroll_region(list, &tree.scroll, 82, cx).overflow_hidden();
        card(c).w(px(layout.sidebar)).h_full().min_h_0().overflow_hidden()
            .child(self.metadata_queue_buttons(layout, w, cx)).child(self.metadata_summary(layout, w, cx))
            .child(col().relative().flex_1().min_h_0().track_focus(&state.tree_panel).child(body)
                .when(state.tree_panel.is_focused(w) && w.last_input_was_keyboard(), |n| {
                    n.child(div().absolute().inset(px(-4.)).border_2().border_color(rgb(c.accent)))
                }))
    }
}
