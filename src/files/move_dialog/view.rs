use super::*;
use crate::shell::BarButton;

fn leading_small() -> f32 { leading(interface::size(12.), 1.5) }
fn select_height() -> f32 { (leading_small() + 12.).ceil().max(32.) }
fn series_row_height() -> f32 { leading_small() * 2. + 27. }

fn text(value: String, size: f32, weight: f32, ink: u32) -> Div {
    let face = Lettering::listing(size, weight, ink);
    face.ellipsis(value, leading(face.size, 1.5))
}

fn field_heights(height: f32, folder: bool, stacked: bool) -> (f32, f32, f32) {
    let line = leading_small();
    let header = leading(interface::size(17.), 1.5).max(28.) + 29.;
    let summary = 27. + leading(interface::size(11.), 1.5) + leading(interface::size(14.), 1.5);
    let summaries = if stacked { summary * 3. + 16. } else { summary };
    // Reserve the preview section's 140px minimum before the checkbox takes
    // its vertical padding. The label itself always fits at enlarged sizes.
    let room = height - 2. - header - 63. - 32. - summaries - 24. - line - 8. - select_height();
    let option = if folder { 0. } else {
        (line * 2. + 23.).min((room - 12. - 140.).max(48.))
    };
    let section = (room - if folder { 0. } else { option + 12. }).max(140.);
    (summary, option, section - line - 8.)
}

pub(super) fn path_text(path: &Path) -> String { path.to_string_lossy().nfc().collect() }

impl MoveDialog {
    fn rows(&self) -> usize {
        if self.folder { self.draft.folder_plans.len() } else { self.draft.rows.len() }
    }

    fn preview(&self, index: usize) -> Option<(&Path, &Path)> {
        if self.folder {
            let (source, dest) = self.draft.folder_plans.get(index)?;
            Some((source, dest))
        } else {
            let change = &self.draft.rows.get(index)?.change;
            Some((&change.from, &change.to))
        }
    }
}

impl Desk {
    fn move_dropdown(&self, target: usize, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let h = select_height();
        let field = row().w_full().h(px(h)).pl(px(14.)).pr(px(2.)).rounded(px(4.)).bg(rgb(c.panel))
            .border_1().border_color(rgb(c.line)).gap(px(7.))
            .child(div().flex_1().min_w_0().overflow_hidden().child(shaped_caption(
                Lettering::listing(12., 400., c.ink).shape(&path_text(&self.lib.folders[target].path), w), leading_small())))
            .child(icon("ChevronDown", 14., c.ink));
        row().flex_none().w_full().child(self.file_select_field(field, "move-destination", cx))
    }

    fn move_rows(&self, d: &MoveDialog, height: f32, cx: &Context<Self>) -> Stateful<Div> {
        // The viewport is one tab stop regardless of row count. The focus
        // outline sits outside the clipped virtual list and its scrollbar.
        let viewport = div().relative().w_full().flex_none().child(self.move_list(d, height, cx));
        keyboard::focusable(viewport, "move-preview", cx)
    }

    fn move_list(&self, d: &MoveDialog, height: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let series = d.target.is_none();
        let line = leading_small();
        let header = self.move_preview_header();
        let h = if series { series_row_height() } else { header.max(34.) };
        let viewport = (height - 2. - header).max(1.);
        let scroll = d.scroll.0.borrow().base_handle.clone();
        let empty_height = line + 40.;
        let overflow = if d.rows() == 0 { empty_height > viewport } else { d.rows() as f32 * h > viewport };
        let mut list = col().w_full().flex_none().relative().rounded(px(if series { 4. } else { 8. })).border_1().border_color(rgb(c.line))
            .overflow_hidden().bg(rgb(c.panel)).when(overflow, |n| n.pr(px(10.)));
        if !series {
            let column = |title| div().flex_1().min_w_0().px(px(10.))
                .child(text(interface::tr(title).to_owned(), 12., 800., c.ink));
            list = list.child(row().w_full().h(px(header)).flex_none().border_b_1().border_color(rgb(c.line))
                .child(column("Source (현재 경로)")).child(rule(c.line, header))
                .child(column("Destination (이동할 경로)")));
        }
        if let Some(msg) = &d.error {
            return list.child(center().h(px(viewport)).p(px(12.)).child(label(msg.clone(),12.,480.,c.danger).whitespace_normal()));
        }
        let content = if d.rows() == 0 {
            let msg = if d.loading { "라이브러리 이동 준비 중..." } else { "이동할 수 있는 항목이 없습니다. 다른 위치를 선택하세요." };
            let message = Lettering::listing(12., 400., c.muted).aligned(interface::tr(msg).to_owned(), line, TextAlign::Center);
            div().id("move-empty").w_full().h(px(viewport)).overflow_y_scroll().smooth_scroll(&scroll)
                .child(div().h(px(empty_height)).p(px(20.)).child(message)).into_any_element()
        } else {
            self.move_preview_rows(d, series, h, cx).w_full().h(px(viewport)).smooth_scroll(&d.scroll).into_any_element()
        };
        let extent = scroll.max_offset().y;
        let check = scroll.clone();
        let entity = cx.entity_id();
        list.child(content).when(overflow, |n| n
            .on_children_prepainted(move |_, w, _| {
                if extent != check.max_offset().y { w.on_next_frame(move |_, cx| cx.notify(entity)); }
            })
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
            .child(self.scroll_thumb(&scroll, viewport + header, 77, cx).h(px(viewport + header))))
    }

    fn move_preview_rows(&self, d: &MoveDialog, series: bool, h: f32, cx: &Context<Self>) -> UniformList {
        let c = self.c;
        uniform_list("move-preview-list", d.rows(), cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
            range.filter_map(|i| {
                let d = s.files.movement.as_ref()?;
                let (from, to) = d.preview(i)?;
                let cell = |path: &Path, destination: bool| {
                    let title = path_text(path);
                    let value = if series && destination { format!("→ {title}") } else { title.clone() };
                    let weight = if series && !destination { 700. } else { 400. };
                    let tone = if destination { c.accent } else { c.ink };
                    let node = div().flex_1().min_w_0().px(px(if series { 12. } else { 10. }))
                        .child(text(value, 12., weight, tone)).id(("move-path", i * 2 + usize::from(destination)));
                    title_hint(node, title, c)
                };
                let key = BarButton::Context(Menu::MoveFiles, "move-row", i);
                let bg = if series || i % 2 == 0 { c.panel } else { c.soft };
                let item = div().w_full().h(px(h)).flex().border_color(rgb(c.line))
                    .when(!series || i + 1 < d.rows(), |n| n.border_b_1())
                    .bg(rgb(if series { bg } else { mix(bg, c.tint, s.bar_hover.amount(key)) }));
                let item = item.when(series, |n| n.flex_col().gap(px(6.)).py(px(10.)))
                    .when(!series, |n| n.items_center())
                    .child(cell(from, false))
                    .when(!series, |n| n.child(rule(c.line, h)))
                    .child(cell(to, true));
                Some(item.id(("move-row", i)).when(!series, |n| s.bar_button(n, key, cx)))
            }).collect::<Vec<_>>()
        }))
    }

    pub(crate) fn move_preview_header(&self) -> f32 {
        if self.move_destination_visible() { 17. + leading_small() } else { 0. }
    }

    pub(crate) fn move_preview_scroll(&self) -> Option<ScrollHandle> {
        let d = self.files.movement.as_ref()?;
        (!d.reviewing).then(|| d.scroll.0.borrow().base_handle.clone())
    }

    fn move_body(&self, d: &MoveDialog, target: usize, height: f32, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let stacked = self.width <= 680.;
        let (header, option_height, preview) = field_heights(height, d.folder, stacked);
        let summary = |title, value: Div| {
            col().gap(px(5.)).h(px(header)).py(px(10.)).px(px(12.)).rounded(px(9.)).bg(rgb(c.panel))
                .border_1().border_color(rgb(c.line)).min_w_0()
                .when(stacked, |n| n.w_full()).when(!stacked, |n| n.flex_1())
                .child(text(interface::tr(title).to_owned(), 11., 400., c.muted).flex_none())
                .child(value.flex_none())
        };
        let count = interface::translated!("{}개", number(d.paths.len()));
        let mode = interface::tr(if d.folder { "폴더 이동" } else { "파일 이동" });
        let path = path_text(&self.lib.folders[target].path);
        let destination = text(path.clone(), 14., 600., c.ink).id("move-target-path");
        let headings = div().w_full().flex_none().flex().gap(px(8.)).when(stacked, |n| n.flex_col())
            .child(summary("대상", text(count, 14., 600., c.accent)))
            .child(summary("방식", text(mode.to_owned(), 14., 600., c.ink)))
            .child(summary("대상 라이브러리", div().child(title_hint(destination, path, c))));
        let caption = |glyph, title| row().h(px(leading_small())).gap(px(7.)).flex_none()
            .child(icon(glyph, 12. * interface::scale(), c.gold)).child(label(title, 12., interface::list_weight(600.), c.ink));
        let target_label = caption("ToolFolder", "이동할 라이브러리 선택:");
        let mut body = col().w_full().p(px(16.)).min_h_0().flex_1().gap(px(12.)).id("move-form")
            .smooth_scroll(&self.keys.scroll).overflow_y_scroll().child(headings)
            .child(col().w_full().flex_none().gap(px(8.))
                .child(row().child(self.file_select_label(target_label, true, cx)))
                .child(self.move_dropdown(target, w, cx)));
        if !d.folder {
            let option = row().group("checkbox-label").w_full().px(px(12.)).h(px(option_height)).flex_none().rounded(px(4.))
                .gap(px(10.)).bg(rgb(c.panel)).border_1().border_color(rgb(c.line))
                .child(native_checkbox(interface::size(15.), d.parent, c))
                .child(col().gap(px(3.)).flex_1()
                    .child(text(interface::tr("옵션").to_owned(), 12., 700., c.ink).flex_none())
                    .child(text(interface::tr("현 폴더 이름으로 폴더 생성하고 이동").to_owned(), 12., 400., c.muted).flex_none()));
            body = body.child(click(option, "move-parent", cx, |s, _, cx| {
                if let Some(d) = &mut s.files.movement { d.parent = !d.parent; s.build_moves(cx); }
            }));
            keyboard::checked(d.parent);
        }
        let excluded = d.draft.excluded.len();
        let summary = caption("ToolList","이동 경로 미리보기:").w_full().child(grow())
            .when(excluded > 0, |n| {
                let reason = if d.draft.excluded.iter().all(|(_,why)| why == "같은 위치 또는 자기 하위 경로") {
                    interface::translated!("동일한 경로나 하위 경로 {}개 제외",number(excluded))
                } else { interface::translated!("{}개 제외",number(excluded)) };
                let face = Lettering::listing(11., 400., c.gold);
                n.child(shaped_caption(face.shape(&reason, w), leading(face.size, 1.5)).mr(px(5.)))
            })
            .child(label(interface::translated!("{}개 경로",number(d.rows())),11.,400.,c.muted));
        body.child(col().gap(px(8.)).w_full().flex_none().child(summary).child(self.move_rows(d,preview,cx)))
    }

    pub(crate) fn move_view(&self, w: &Window, cx: &Context<Self>) -> Div {
        let Some(d) = &self.files.movement else { return div() };
        if d.reviewing { return self.conflict_view(d, w, cx); }
        let c = self.c;
        let active = !d.loading && d.error.is_none() && !d.draft.rows.is_empty() && self.lib.shared.is_some();
        use crate::popup::FolderAction;
        let footer = row().w_full().min_h(px(63.)).py(px(14.)).px(px(20.)).flex_none().gap(px(8.))
            .rounded_b(px(13.)).bg(rgb(c.panel)).border_t_1().border_color(rgb(c.line)).child(grow())
            .child(self.folder_action(("move-cancel", "취소"), FolderAction::Normal, true, w, cx, Self::close_folder_dialog))
            .child(self.folder_action(("move-now", "확인"), FolderAction::Primary, active, w, cx, Self::confirm_moves));
        if let Some(target) = d.target {
            let width = (self.width - 32.).min(860.);
            let height = if self.width <= 680. { (self.height - 24.).min(620.) } else { (self.height - 32.).min(560.) };
            self.folder_card("라이브러리로 이동",width,cx).w(px(width)).h(px(height))
                .child(self.move_body(d,target,height,w,cx)).child(footer)
        } else {
            let max_height = (self.height - 40.).min(620.);
            let header = leading(interface::size(17.), 1.5).max(28.) + 29.;
            let room = max_height - header - 63. - 2. - 32. - 10. - leading_small();
            let h = (d.rows().max(1) as f32 * series_row_height() + 2.).min(self.height * 0.54).min(room.max(60.));
            let label_text = interface::translated!("총 {}개의 파일을 다음 폴더로 이동합니다. 진행하시겠습니까?",number(d.rows()));
            self.folder_card("책 제목 기반 시리즈 분류", 760., cx).max_h(px(max_height))
                .child(col().p(px(16.)).w_full().min_h_0().gap(px(10.)).id("series-summary")
                    .smooth_scroll(&self.keys.scroll).overflow_y_scroll()
                    .child(text(label_text, 12., 400., c.ink)).child(self.move_rows(d, h, cx)))
                .child(footer)
        }
    }
}
