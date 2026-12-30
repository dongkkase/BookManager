use super::*;
use super::{layout::{check, Layout}, tree::Row};
use crate::style::{mix, title_hint};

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
                    .relative().when(focused, |n| n.child(div().absolute().inset_0().rounded(px(6.)).border_2().border_color(rgb(c.accent))))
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
                let box_node = check(file.checked, c).when(focused, |n| n.shadow(vec![BoxShadow {
                    color: rgb(c.accent).into(), offset: point(px(0.), px(0.)),
                    blur_radius: px(0.), spread_radius: px(2.), inset: false,
                }]));
                let checkbox = row_action(box_node, ("meta-check", j), cx, move |s, w, cx| {
                    s.work.metadata.tree.focus(i);
                    s.work.queues[2].toggle(j);
                    s.work.metadata.tree_focus.focus(w, cx);
                });
                let indent = ((layout.sidebar - 2.) * 0.09).clamp(18., 24.);
                row().relative().w_full().h(px(height)).gap(px(if slim { 6. } else { 10. }))
                    .pl(px(indent)).pr(px(if slim { 6. } else { ((layout.sidebar - 2.) * 0.06).min(18.) }))
                    .rounded(c.round(7.)).overflow_hidden()
                    .when_else(selected, |n| n.bg(rgb(c.tint))
                        .child(div().absolute().inset_0().rounded(c.round(7.)).border_1().border_color(rgb(mix(c.tint, c.accent, 0.22))))
                        .child(div().absolute().inset_0().rounded(c.round(7.)).border_l(px(3.)).border_color(rgb(c.accent))),
                        |n| n.child(div().absolute().left(px(12.)).top(px(1.)).bottom(px(1.)).w(px(1.)).bg(rgb(c.line))))
                    .child(checkbox).child(name).child(badge)
            }
        };
        let selected = match entry { Row::Group(g) => tree.selected == Some(g), Row::File(j) => queue.active == Some(j) };
        let row = row_action(content, ("meta-file", i), cx, move |s,w,cx| {
            s.metadata_select(entry, true, w, cx);
            // A file label focuses the list. Only a checkbox or folder button
            // takes a Tab stop where Space can change the queue.
            match entry {
                Row::Group(_) => s.work.metadata.tree_focus.focus(w, cx),
                Row::File(_) => s.work.metadata.tree_panel.focus(w, cx),
            }
        }).when(!selected, |n| n.hover(move |v| v.bg(rgb(c.hover))));
        div().w_full().child(title_hint(row, hint, c))
    }

    fn metadata_summary(&self, layout: Layout) -> Div {
        let c = self.c;
        let queue = &self.work.queues[2];
        let state = &self.work.metadata;
        let slim = layout.sidebar < 267.;
        let size = if layout.short { 46. } else { (self.height * 0.08).clamp(56., 74.) };
        let file = self.metadata_active();
        let cover = if let Some((_, preview)) = state.covers.current.as_ref().filter(|_| file.is_some()) {
            let natural = preview.size(0);
            let ratio = u32::from(natural.width) as f32 / u32::from(natural.height).max(1) as f32;
            let width = size.min(size * 1.5 * ratio);
            let height = (size * 1.5).min(size / ratio.max(0.001));
            let mut shadows = shadow(0x14273922, 1., 3.);
            shadows.extend(shadow(0x122a4312, 5., 12.));
            center().w(px(size)).h(px(size * 1.5)).child(div().w(px(width)).h(px(height)).rounded(px(6.)).bg(rgb(c.card)).shadow(shadows)
                .child(img(preview.clone()).size_full().rounded(px(6.)).object_fit(ObjectFit::Contain)))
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

    pub(super) fn metadata_tree(&self, layout: Layout, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let q = &self.work.queues[2];
        let state = &self.work.metadata;
        let slim = layout.sidebar < 267.;
        let toggle = row().h(px(48.)).flex_none().px(px(if slim { 9. } else { 14. })).gap(px(if slim { 5. } else { 9. }))
            .border_b_1().border_color(rgb(c.line)).child(icon("ListTree", 17., c.ink))
            .child(line(queue_title(), if slim { 12. } else { 13. }, interface::list_weight(680.), c.ink))
            .child(label(number(q.files.len()), 10.5, interface::list_weight(680.), c.muted).rounded(px(6.)).bg(rgb(c.soft)).px(px(6.)).py(px(2.)))
            .child(grow()).child(line(interface::translated!("{}개 체크", number(q.checked)), 11., 500., c.muted));
        let toggle = click(toggle, "meta-select-all", cx, |s, _, _| {
            let q = &mut s.work.queues[2];
            q.check_all(q.checked != q.files.len());
        }).hover(move |n| n.bg(rgb(c.soft)));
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
                let top = 10. + offset.min(next - m.header);
                rows = rows.child(self.metadata_row(root, w, cx).absolute().left_0().top(px(top)).occlude());
            }
        }
        let list = col().size_full().pl(px(7.)).pr(px(if height > visible { 17. } else { 7. }))
            .id("meta-tasks").track_focus(&state.tree_focus).overflow_y_scroll().child(rows);
        let body = self.scroll_region(list, &tree.scroll, 82, cx).overflow_hidden();
        card(c).w(px(layout.sidebar)).h_full().min_h_0().overflow_hidden()
            .child(toggle).child(self.metadata_summary(layout))
            .child(col().relative().flex_1().min_h_0().track_focus(&state.tree_panel).child(body)
                .when(state.tree_panel.is_focused(w) && w.last_input_was_keyboard(), |n| {
                    n.child(div().absolute().inset_0().border_2().border_color(rgb(c.accent)))
                }))
    }
}
