use super::*;
use crate::style::title_hint;
use panel::{Layout, box_panel, storage};

#[derive(Clone, Copy)]
struct Columns {
    size: f32,
    preview: f32,
    state: f32,
    remove: f32,
}

impl Columns {
    fn new(total: f32) -> Self {
        let em = interface::size(11.);
        Self {
            size: (total * 0.1).clamp(7. * em, 12. * em),
            preview: (total * 0.1).clamp(8.5 * em, 12. * em),
            state: (total * 0.09).max(10. * em),
            remove: interface::size(60.).max(60.),
        }
    }

    fn header(&self, c: Colors) -> Div {
        let mut head = row().w_full().flex_none().h(px(interface::row_height(34.))).bg(rgb(c.panel))
            .border_b_1().border_color(rgb(c.line)).child(line(if interface::current() == 1 { "Name" } else { "파일명" }, 11., interface::list_weight(600.), c.muted).pl(px(16.)).flex_1());
        for (key, width) in [("페이지 수", self.size), ("용량", self.size), ("미리보기", self.preview),
            ("상태", self.state), ("제거", self.remove)] {
            head = head.child(center().w(px(width)).flex_none().child(line(key, 11., interface::list_weight(600.), c.muted)));
        }
        head
    }
}

impl Editor {
    pub(super) fn can_preview(&self, file: &Source) -> bool {
        self.report.is_none() && self.options.renumber && Media::of(&file.path) == Media::Comic && !file.members.is_empty()
    }

    fn row_status(&self, file: &Source, i: usize, c: Colors) -> (&'static str, u32) {
        if let Some(report) = &self.report && let Some(&position) = report.positions.get(&i)
            && let Some((_, _, saved)) = report.logs.get(position) {
            return if *saved { ("저장됨", c.good) }
                else if position >= report.saved + report.failed { ("중단됨", c.gold) } else { ("실패", c.danger) };
        }
        if self.selected(file).is_some() { ("표지 설정됨", c.good) } else { ("표지 선택 필요", c.muted) }
    }
}

impl Desk {
    fn art_row_action(&self, r: usize, column: usize, node: Div, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let t = &self.work.tools.covers;
        let on = t.queue_ring && t.queue_button == Some((r, column));
        let index = r * 3 + column;
        let key = shell::BarButton::ToolAction("art-row-button", index);
        let color = if column == 2 { mix(c.card, c.danger, 0.11) } else { c.hover };
        let background = rgba((color << 8) | (255. * self.bar_hover.amount(key)).round() as u32);
        let group = matches!(t.groups.rows.get(r), Some(Row::Group(_)));
        let check = !group && column == 0;
        let radius = if group && column < 2 { 3. } else { 6. };
        let node = if check { node.group("checkbox-label") } else { node.rounded(px(radius)) };
        let (edge, outset) = if check { (0., 4.) } else if group { (radius, 0.) } else { (radius + 4., 4.) };
        let control = node.relative().when(on, |n| n.child(style::visible_ring(c.accent, edge, outset)))
            .id(("art-row-button", index)).cursor_pointer().when(!check, |n| n.bg(background))
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.stop_propagation()))
            .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                s.art_row_command(r, column, e.click_count() == 2, w, cx);
                cx.stop_propagation();
            }));
        self.bar_button(control, key, cx)
    }

    fn art_row(&self, r: usize, columns: Columns, cx: &Context<Self>) -> Option<Div> {
        let c = self.c;
        let q = &self.work.queues[SLOT];
        let t = &self.work.tools.covers;
        let geometry = t.groups.geometry();
        let height = match *t.groups.rows.get(r)? { Row::Group(_) => geometry.group, Row::File(_) => geometry.file };
        let base = row().w_full().h(px(height)).flex_none().border_b_1().border_color(rgb(c.line));
        let remove_ink = mix(c.muted, c.danger, self.bar_hover.amount(shell::BarButton::ToolAction("art-row-button", r * 3 + 2)));
        let remove = center().size(px(27.)).flex_none().child(icon("X", 15., remove_ink));
        let remove = self.art_row_action(r, 2, remove, cx);
        match *t.groups.rows.get(r)? {
            Row::Group(g) => {
                let group = &t.groups.items[g];
                let collapsed = t.groups.closed.contains(&group.path);
                let open = center().w(px(24.)).h(px(26.)).flex_none()
                    .child(icon(if collapsed { "ChevronRight" } else { "ChevronDown" }, 14., c.muted));
                let open = self.art_row_action(r, 0, open, cx);
                let path = group.path.to_string_lossy().into_owned();
                let name = row().flex_1().min_w_0().h(px((interface::size(12.) * 1.4 + 6.).max(26.))).gap(px(6.)).px(px(5.))
                    .child(icon(if collapsed { "Folder" } else { "FolderOpen" }, 16., c.muted))
                    .child(line(filename(&group.path), 13., 590., c.ink).max_w(px(210.)))
                    .child(line(path.clone(), 12., 440., c.muted).flex_1());
                let mut content = base.occlude().bg(rgb(c.panel)).pl(px(8.)).gap(px(4.))
                    .child(open)
                    .child(title_hint(self.art_row_action(r, 1, name, cx), path.clone(), c))
                    .child(label(interface::translated!("{}/{}개 선택", number(group.count), number(group.indexes.len())), 12., 500., c.muted));
                if t.by_group {
                    let chosen = t.candidates.contains_key(&Scope::Group(group.path.clone()));
                    let status = if chosen { "표지 설정됨" } else { "표지 선택 필요" };
                    let badge = label(status, 11., 600., if chosen { c.good } else { c.muted }).rounded(px(6.))
                        .px(px(7.)).py(px(2.)).when(chosen, |n| n.bg(rgb(mix(c.card, c.good, 0.1))));
                    content = content.child(badge);
                }
                let hint = interface::translated!("{} 그룹을 목록에서 제거", filename(&group.path));
                Some(content.child(center().w(px(columns.remove)).child(title_hint(remove, hint, c))))
            }
            Row::File(i) => {
                let file = &q.files[i];
                let active = q.active == Some(i);
                let method = t.policy().method(&file.path);
                let color = if active { c.accent } else { c.ink };
                let cell = |text: String| center().flex_none().w(px(columns.size)).child(line(text, 12., 500., color));
                let side = interface::size(15.);
                let check = center().size(px(side)).flex_none().child(style::native_checkbox(side, file.checked, c));
                let file_name = line(filename(&file.path), 12., 530., color)
                    .id(("art-file-name", i));
                let mut title = row().flex_1().min_w_0().gap(px(8.)).pl(px(18.))
                    .child(self.art_row_action(r, 0, check, cx))
                    .child(title_hint(file_name, file.path.to_string_lossy().into_owned(), c));
                if matches!(method, Method::Linked | Method::Text | Method::Convert) {
                    let badge = label(storage(method), 10., 610., c.gold).flex_none().id(("art-storage", i))
                        .rounded(px(4.)).bg(rgb(mix(c.card, c.gold, 0.11))).px(px(6.)).py(px(2.));
                    title = title.child(title_hint(badge, help::storage_hint(Media::of(&file.path), method), c));
                }
                let comic = Media::of(&file.path) == Media::Comic;
                let pages = if comic { number(file.members.len()) } else { "—".to_string() };
                let preview_ink = if t.can_preview(file) {
                    mix(c.accent, c.ink, self.bar_hover.amount(shell::BarButton::ToolAction("art-row-button", r * 3 + 1)))
                } else { c.muted };
                let preview = center().gap(px(5.)).px(px(5.)).h(px(27.))
                    .child(icon("Eye", 14., preview_ink)).child(line("미리보기", 12., 510., preview_ink));
                let (preview, hint) = if t.can_preview(file) {
                    (self.art_row_action(r, 1, preview, cx), filename_preview_label())
                } else {
                    let hint = if !comic { "이 파일은 페이지 파일명 변경을 지원하지 않습니다." }
                        else { "페이지 파일명 연속 번호로 변경을 켜면 미리보기를 볼 수 있습니다." };
                    let disabled = preview.opacity(0.45).id(("art-preview-disabled", i)).cursor_default()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
                    (disabled, hint)
                };
                let (text, ink) = t.row_status(file, i, c);
                let status = center().flex_none().gap(px(5.)).w(px(columns.state)).child(dot(5., ink)).child(line(text, 12., 550., ink));
                let row_key = shell::BarButton::ToolAction("art-file-row", i);
                let background = if active { c.tint } else { mix(c.card, c.hover, self.bar_hover.amount(row_key)) };
                let row = base.child(div().w(px(3.)).flex_none().h_full().when(active, |n| n.bg(rgb(c.accent))))
                    .bg(rgb(background)).child(title).child(cell(pages))
                    .child(cell(format!("{:.1} MB", file.stamp.size as f64 / 1048576.)))
                    .child(center().flex_none().w(px(columns.preview)).child(title_hint(preview, hint, c)))
                    .child(title_hint(status.id(("art-status", i)), text, c))
                    .child(center().w(px(columns.remove)).child(title_hint(remove, "목록에서 제거", c)))
                    .id(("art-select", i)).cursor_pointer()
                    .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| s.tool_select_file(i, false, w, cx)));
                Some(div().w_full().child(self.bar_button(row, row_key, cx)))
            }
        }
    }

    #[cfg(feature = "visual-checks")]
    pub(super) fn art_preview_point(&self, index: usize) -> Point<Pixels> {
        let q = &self.work.queues[SLOT];
        let view = q.scroll.0.borrow().base_handle.bounds();
        let columns = Columns::new(f32::from(view.size.width));
        let geometry = self.work.tools.covers.groups.geometry();
        point(view.right() - px(columns.remove + columns.state + columns.preview / 2.),
            view.top() + px(geometry.group + geometry.file * (index as f32 + 0.5)))
    }

    pub(super) fn art_queue(&self, l: Layout, window: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.covers;
        let q = &self.work.queues[SLOT];
        let total = interface::translated!("총 {}개 파일", number(q.files.len()));
        let count = center().w_full().flex_none().h(px((interface::size(11.) * 1.5 + 2.).max(27.))).border_t_1().border_color(rgb(c.line))
            .bg(rgb(c.panel)).child(label(total, 11., 550., c.muted));
        let panel = box_panel(c).w_full().child(self.art_options(l, window, cx));
        if q.files.is_empty() {
            // Keep the former table position for Tab without adding a stop to an empty list.
            let panel = panel.child(div().absolute().size_0().track_focus(&t.queue_origin));
            return panel.child(self.tool_empty("표지 추가 및 교체", "상단에서 파일·폴더를 추가하거나 여기에 파일을 놓으세요.",
                "만화책 · EPUB · TXT · PDF · 오디오북", false, false, cx)).child(count);
        }
        let handle = q.scroll.0.borrow().base_handle.clone();
        let check = handle.clone();
        let geometry = t.groups.geometry();
        let extent = geometry.offset(t.groups.rows.len());
        let (height, top) = (f32::from(handle.bounds().size.height), -f32::from(handle.offset().y));
        let bar = height > 0. && extent > height;
        let width = (l.main - if bar { 12. } else { 2. }).floor().max(interface::size(588.).max(608.));
        let columns = Columns::new(width);
        let mut content = div().relative().h(px(extent)).w_full().flex_none();
        if let Some((heading, pinned, range)) = geometry.window(top, height) {
            let mut rows = col().absolute().top(px(geometry.offset(range.start))).w_full();
            for r in range { rows = rows.children(self.art_row(r, columns, cx)); }
            content = content.child(rows).child(div().absolute().top(px(pinned)).w_full()
                .children(self.art_row(heading, columns, cx)));
        }
        let rows = col().size_full().id("art-file-list").overflow_y_scroll().smooth_scroll(&handle)
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify())).child(content);
        let table = col().flex_none().w(px(width)).h_full().child(columns.header(c)).child(div().flex_1().min_h_0().child(rows));
        let scroll = row().id("art-wide").size_full().child(table);
        let focus = t.queue_ring && t.queue_button.is_none();
        let entity = cx.entity_id();
        let frame = div().relative().min_h_0().flex_1().track_focus(&t.queue_focus).overflow_hidden()
            .on_children_prepainted(move |_, w, _| {
                if check.bounds().size.height != px(height) || check.offset().y != px(-top) {
                    w.on_next_frame(move |_, cx| cx.notify(entity));
                }
            })
            .when(bar, |n| n.pr(px(10.)).child(self.scroll_thumb(&handle, height, 48, cx)
                .top(px(interface::row_height(34.))).h(px(height))))
            .child(self.horizontal_strip(shell::Strip::CoverFiles, scroll, cx).size_full().min_h_0())
            .when(focus, |n| n.child(div().absolute().inset_0().border_1().border_color(rgb(c.accent))));
        let measured = t.table_chrome.clone();
        panel.child(frame).child(count).on_children_prepainted(move |children, w, _| {
            if let [options, _, count] = children.as_slice() {
                let height = f32::from(options.size.height + count.size.height) + 2.;
                if (height - measured.replace(height)).abs() >= 0.5 { w.refresh(); }
            }
        })
    }
}
