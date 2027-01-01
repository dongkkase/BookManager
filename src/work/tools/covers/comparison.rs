use super::*;
use panel::{Layout, box_panel, storage};

impl Desk {
    pub(super) fn compare_art(&self, new: bool, l: Layout, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.covers;
        let q = &self.work.queues[SLOT];
        let preview = t.preview(new);
        let title_h = if l.compact { (interface::size(13.) * 1.45 + 11.).max(36.) }
            else { (interface::size(13.) * 1.45 + 19.).max(42.) };
        let wrap = l.preview < interface::size([159., 182., 210.][interface::current()]);
        let button_h = if wrap { (interface::size(12.) * 2.5 + 4.).max(style::header_hit()) } else { style::header_hit() };
        let actions_h = if new { (interface::size(12.) * 1.5 + 30. + button_h).max(74.) }
            else { (interface::size(12.) * 2.8 + 27.).max(62.) };
        let mut title = row().px(px(if l.compact { 10. } else { 16. })).gap(px(8.)).w_full()
            .h(px(title_h)).flex_none().border_b_1().border_color(rgb(c.line))
            .child(label(if new { "새 표지" } else { "기존 표지" }, 13., 680., if new { c.accent } else { c.ink })).child(grow());
        let Some(file) = q.active.and_then(|i| q.files.get(i)) else { return box_panel(c).child(title); };
        let media = Media::of(&file.path);
        let origin = t.scope.as_ref().and_then(|scope| t.origins.get(scope));
        if !new {
            let color = match media {
                Media::Comic => mix(c.ink, 0x8955ed, 0.65),
                Media::Book => c.good,
                Media::Pdf => c.gold,
                _ => c.accent,
            };
            title = title.child(label(intake::ext(&file.path).to_uppercase(), 10., 640., color)
                .rounded(px(4.)).px(px(6.)).py(px(2.)).bg(rgb(mix(c.card, color, 0.12))));
        } else if preview.content.is_some() {
            title = title.child(line(origin.map_or("이미지 파일", Origin::title), 11., 580., c.accent)
                .px(px(7.)).py(px(3.)).rounded(px(5.)).bg(rgb(c.tint)));
        }
        let panel = box_panel(c).flex_1().min_h_0().min_w_0().when(l.stacked, |n| n.h_full()).child(title);
        let backdrop = if new { mix(c.card, c.tint, 0.55) } else { c.panel };
        let mut frame = center().relative().w_full().flex_1().min_h_0().overflow_hidden().bg(rgb(backdrop)).p(px(12.));
        if let Some((asset, picture)) = preview.arrival.showing(&preview.content) {
            let (x, y) = asset.dimensions();
            let max_h = (l.preview_height - title_h - actions_h - 26.).max(36.);
            let ratio = ((l.preview - 26.) / x as f32).min(max_h / y as f32);
            frame = frame.child(picture.frame(x as f32 * ratio, y as f32 * ratio, false));
        } else if preview.busy || !preview.notice.is_empty() {
            let notice = if preview.busy { interface::tr("이미지를 불러오는 중…").to_owned() } else { preview.notice.clone() };
            frame = frame.child(label(notice, 12., 510., c.muted).whitespace_normal().text_center());
        } else {
            let text = if new { "이미지를 선택하면 여기에 표시됩니다." } else { "표지 이미지가 없습니다." };
            frame = frame.child(col().items_center().gap(px(10.)).child(icon("ImageOutline", 32., if new { c.accent } else { c.muted }))
                .child(label(text, if new { 12. } else { 11. }, 540., c.muted)
                    .max_w(px(interface::size(if new { 134. } else { 152. }))).text_center().whitespace_normal()));
        }
        if new && !self.split_web() && let Some(zone) = &t.transfer.zone { frame = frame.child(zone.layer()); }
        let controls = col().w_full().flex_none().h(px(actions_h)).border_t_1().border_color(rgb(c.line))
            .px(px(12.)).py(px(8.)).justify_center();
        let controls = if new {
            let summary = preview.content.as_ref().map(|(asset, _)| {
                let (x, y) = asset.dimensions();
                format!("{x} × {y} · {} KB", asset.size().div_ceil(1024))
            }).unwrap_or_else(|| interface::tr("원본 비율로 저장합니다.").to_owned());
            let mut buttons = row().w_full().gap(px(6.));
            for (i, (glyph, name, color)) in [("X", "선택 취소", c.ink), ("Pencil", "표지 편집", c.accent)].into_iter().enumerate() {
                let action = center().gap(px(5.)).h(px(button_h)).flex_1().rounded(px(8.)).min_w_0()
                    .when_else(i == 0, |n| n.border_1().border_color(rgb(c.line)), |n| n.bg(rgb(c.tint)))
                    .child(icon(glyph, 14., color)).child(label(name, 12., 580., color).min_w_0().line_height(px(interface::size(12.) * 1.25))
                        .text_center().whitespace_normal());
                if preview.content.is_none() || t.report.is_some() || i == 1 && preview.busy {
                    buttons = buttons.child(action.opacity(0.45));
                } else {
                    buttons = buttons.child(button(action, ("art-candidate", i), c, cx, move |s, w, cx| {
                        if i == 0 { s.clear_tool_image(w, cx); } else { s.edit_tool_image(true, w, cx); }
                    }));
                }
            }
            controls.gap(px(8.)).child(line(summary, 12., 500., c.muted).text_center().flex_none()).child(buttons)
        } else {
            let detail = match media {
                Media::Comic => {
                    let current = leaf::comic::cover_index(file.members.iter().map(|m| m.name.as_str()));
                    file.members.get(current).map(|m| m.name.clone()).unwrap_or_else(|| interface::tr("만화책").to_owned())
                }
                Media::Book => interface::tr("전자책 · EPUB").to_owned(),
                Media::Audio => interface::tr("오디오북").to_owned(),
                Media::Text => interface::tr("텍스트 · TXT").to_owned(),
                Media::Pdf => interface::tr("전자책 · PDF").to_owned(),
            };
            let method = t.policy().method(&file.path);
            let name = line(filename(&file.path), 12., 550., c.ink).id("art-current-file");
            let details = row().w_full().gap(px(5.)).child(line(detail, 12., 480., c.muted).flex_1())
                .child(label(storage(method), 11., 470., c.muted)).id("art-current-storage");
            let info = col().min_w_0().flex_1().gap(px(7.))
                .child(style::title_hint(name, file.path.to_string_lossy().into_owned(), c))
                .child(style::title_hint(details, help::storage_hint(media, method), c));
            let export = center().size(px(27.)).flex_none().rounded(px(5.)).child(icon("Download", 15., c.muted));
            let export = if preview.content.is_some() {
                button(export, "art-export", c, cx, |s, w, cx| s.export_tool_image(false, w, cx))
            } else { export.opacity(0.45).id("art-export-disabled") };
            let actions = row().w_full().items_end().gap(px(7.)).child(info)
                .child(style::title_hint(export, "표지 이미지 저장", c));
            controls.child(actions)
        };
        if new {
            frame = frame.child(arrival::measure(&t.anchors.target)).children(preview.arrival.highlight());
        }
        panel.child(frame).child(controls)
    }
}
