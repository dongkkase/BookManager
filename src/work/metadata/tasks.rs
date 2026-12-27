use super::*;
use super::{layout::{check, Layout}, tree::Row};
use crate::style::mix;

fn extension_badge(file: &Source) -> String {
    file.path.extension().unwrap_or_default().to_string_lossy().to_ascii_uppercase()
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
        let content = match entry {
            Row::Group(g) => {
                let group = &tree.groups[g];
                let selected = tree.selected == Some(g);
                let closed = tree.closed(g);
                row().h(px(layout.control.max(36.))).w_full().gap(px(6.)).pl(px(7.)).pr(px(12.))
                    .rounded(px(6.)).bg(rgb(if selected { c.tint } else { c.panel }))
                    .when(focused, |n| n.border_2().border_color(rgb(c.accent)))
                    .child(icon(if closed { "ChevronRight" } else { "ChevronDown" }, 12., c.muted))
                    .child(icon(if closed { "Folder" } else { "FolderOpen" }, 16., c.muted))
                    .child(line(group.name.clone(), 12., 650., if selected { c.accent } else { c.ink }).flex_1())
                    .child(label(number(group.files.len()), 11., 570., c.muted))
            }
            Row::File(j) => {
                let file = &queue.files[j];
                let selected = queue.active == Some(j);
                let dirty = file.meta.as_ref().is_some_and(|draft| draft.dirty(&file.fields));
                let title = file.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let date = rules::date(file.media(), &file.fields);
                let ink = if selected { c.accent } else { c.ink };
                let height = (interface::size(12.) * 2.8 + 14.).max(54.);
                let name = col().flex_1().min_w_0().gap(px(4.))
                    .child(line(title, 12., 570., ink))
                    .child(line(date, 11., 460., if selected { c.accent } else { c.muted }));
                let badge = col().h_full().flex_none().pt(px(9.)).gap(px(4.)).items_end()
                    .child(label(extension_badge(file), 10., 650., mix(c.ink, 0x8955ed, 0.65)).rounded(px(4.))
                        .px(px(if slim { 3. } else { 5. })).py(px(2.)).bg(rgb(mix(c.card, 0x8156df, 0.11))))
                    .when(dirty, |n| n.child(dot(6., c.gold)));
                let box_node = check(file.checked, c).when(focused, |n| n.shadow(vec![BoxShadow {
                    color: rgb(c.accent).into(), offset: point(px(0.), px(0.)),
                    blur_radius: px(0.), spread_radius: px(2.), inset: false,
                }]));
                let checkbox = click(box_node, ("meta-check", j), cx, move |s, w, cx| {
                    s.work.metadata.tree.focus(i);
                    s.work.queues[2].toggle(j);
                    s.work.metadata.tree_focus.focus(w, cx);
                });
                let indent = ((layout.sidebar - 2.) * 0.09).clamp(18., 24.);
                row().relative().w_full().h(px(height)).gap(px(if slim { 6. } else { 10. }))
                    .pl(px(indent)).pr(px(if slim { 6. } else { ((layout.sidebar - 2.) * 0.06).min(18.) }))
                    .rounded(c.round(7.)).overflow_hidden()
                    .when_else(selected, |n| n.bg(rgb(c.tint)).border_1().border_color(rgb(mix(c.tint, c.accent, 0.22)))
                        .pl(px(indent - 1.)).shadow(vec![BoxShadow {
                            color: rgb(c.accent).into(), offset: point(px(-3.), px(0.)),
                            blur_radius: px(0.), spread_radius: px(0.), inset: false,
                        }]),
                        |n| n.child(div().absolute().left(px(12.)).top(px(1.)).bottom(px(1.)).w(px(1.)).bg(rgb(c.line))))
                    .child(checkbox).child(name).child(badge)
            }
        };
        let selected = match entry { Row::Group(g) => tree.selected == Some(g), Row::File(j) => queue.active == Some(j) };
        let row = click(content, ("meta-file", i), cx, move |s,w,cx| {
            s.metadata_select(entry, true, w, cx);
            s.work.metadata.tree_focus.focus(w, cx);
        }).when(!selected, |n| n.hover(move |v| v.bg(rgb(c.hover))));
        div().w_full().child(row)
    }

    fn metadata_summary(&self, layout: Layout) -> Div {
        let c = self.c;
        let queue = &self.work.queues[2];
        let state = &self.work.metadata;
        let slim = layout.sidebar < 267.;
        let size = if layout.short { 46. } else { (self.height * 0.08).clamp(56., 74.) };
        let file = self.metadata_active();
        let cover = if let Some((_, preview)) = state.covers.current.as_ref().filter(|_| file.is_some()) {
            center().w(px(size)).h(px(size * 1.5)).child(img(preview.clone()).size_full().object_fit(ObjectFit::Contain))
        } else { self.file_art(size, size * 1.5, file.is_none()) };
        let mut text = col().min_w_0().flex_1().gap(px(7.));
        let info = |title: String| label(title, 13., 650., c.ink).whitespace_normal()
            .line_height(px(interface::size(18.))).max_h(px(interface::size(36.))).overflow_hidden();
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
            let title = group.map_or_else(|| interface::tr("작업 목록").to_owned(), |g| g.name.clone());
            let count = group.map_or(queue.files.len(), |g| g.files.len());
            let checked = group.map_or(queue.checked, |g| g.checked(queue));
            text = text.child(info(title)).child(line(interface::translated!("{}개 파일", number(count)), 11., 500., c.muted))
                .child(line(interface::translated!("{}개 체크", number(checked)), 11., 500., c.muted));
        }
        let pad = if slim { 10. } else { 16. };
        row().w_full().flex_none().px(px(pad)).py(px(if layout.short { 13. } else { 16. })).gap(px(pad))
            .border_b_1().border_color(rgb(c.line))
            .bg(linear_gradient(105., linear_color_stop(rgb(mix(c.card, c.accent, 0.035)), 0.), linear_color_stop(rgb(c.card), 1.)))
            .child(cover.flex_none().rounded(px(6.)).shadow(shadow(0x122a431f, 4., 12.))).child(text)
    }

    pub(super) fn metadata_tree(&self, layout: Layout, cx: &Context<Self>) -> Div {
        let c = self.c;
        let q = &self.work.queues[2];
        let state = &self.work.metadata;
        let slim = layout.sidebar < 267.;
        let toggle = row().h(px(48.)).flex_none().px(px(if slim { 9. } else { 14. })).gap(px(if slim { 5. } else { 9. }))
            .border_b_1().border_color(rgb(c.line)).child(icon("ListTree", 17., c.ink))
            .child(line("작업 목록", if slim { 12. } else { 13. }, 680., c.ink))
            .child(label(number(q.files.len()), 10.5, 680., c.muted).rounded(px(6.)).bg(rgb(c.soft)).px(px(6.)).py(px(2.)))
            .child(grow()).child(line(interface::translated!("{}개 체크", number(q.checked)), 11., 500., c.muted));
        let toggle = click(toggle, "meta-select-all", cx, |s, _, _| {
            let q = &mut s.work.queues[2];
            q.check_all(q.checked != q.files.len());
        }).hover(move |n| n.bg(rgb(c.soft)));
        let mut body = div().id("meta-tasks").min_h_0().flex_1().track_focus(&state.tree_focus);
        if let Some(view) = &state.tree.viewport {
            body = body.child(list(view.clone(), cx.processor(|s, i: usize, w, cx| {
                s.metadata_row(i, w, cx).into_any_element()
            })).size_full().py(px(10.)).px(px(7.)));
        }
        card(c).w(px(layout.sidebar)).h_full().min_h_0().overflow_hidden()
            .child(toggle).child(self.metadata_summary(layout)).child(body)
    }
}
