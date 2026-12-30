use super::*;
use crate::work::sharing::panel::hint;
use std::ops::Range;

pub(super) fn size_text(value: u64) -> String {
    if value < 1024 { return format!("{value} B"); }
    let (unit, scale) = if value < 1 << 20 { ("KiB", 1 << 10) }
        else if value < 1 << 30 { ("MiB", 1 << 20) }
        else { ("GiB", 1 << 30) };
    let tenths = (u128::from(value) * 10 + scale / 2) / scale;
    format!("{}.{:01} {unit}", tenths / 10, tenths % 10)
}

pub(super) fn entry_height(destination: bool) -> f32 {
    let padding = if destination { 17. } else { 15. };
    ((interface::size(12.) * 1.44).round() + padding).max(36.)
}

pub(super) fn section_heading(image: &'static str, title: &'static str, c: Colors) -> Div {
    row().w_full().flex_none().min_h(px(26.)).mb(px(10.)).gap(px(8.))
        .child(icon(image, interface::size(14.), c.muted)).child(label(title, 13., 620., c.ink)).child(grow())
}

pub(super) fn checkmark(checked: bool, c: Colors) -> Div {
    center().size(px(interface::size(15.))).flex_none().border_1().rounded(px(2.))
        .border_color(rgb(if checked { c.accent } else { c.edge }))
        .when(checked, |n| n.bg(rgb(c.accent)).child(icon("ToolCheck", interface::size(12.), c.button)))
}

impl Desk {
    fn transfer_row(&self, index: usize, cx: &Context<Self>) -> Div {
        let c = self.c;
        let Some(t) = self.work.share.direct.shipment.as_ref() else { return div(); };
        let Some(v) = t.plan.as_ref().and_then(|p| p.items.get(index)) else { return div(); };
        let checked = t.selected[index];
        let allowed = t.selectable(false, index);
        let amount = if v.skip.is_some() { interface::tr("제외됨").to_owned() }
            else if v.folder { interface::tr("폴더").to_owned() } else { size_text(v.total()) };
        let path = if v.folder { format!("{}/", v.relative) } else { v.relative.clone() };
        let item = row().relative().w_full().h(px(entry_height(false))).px(px(9.)).gap(px(8.))
            .when(index + 1 < t.selected.len(), |n| n.border_b_1().border_color(rgb(c.line)))
            .child(checkmark(checked, c).when(!allowed, |n| n.opacity(0.5)))
            .child(icon(if v.folder { "ToolFolder" } else { "ToolFile" }, interface::size(14.), if checked { c.accent } else { c.muted }))
            .child(line(path, 12., 450., if v.skip.is_some() { c.muted } else { c.ink }).flex_1().min_w_0())
            .child(label(amount, 12., 440., c.muted))
            .child(t.highlight(false, index, c))
            .id(("send-row", index)).hover(move |n| n.bg(rgb(c.hover)));
        let item = if allowed {
            item.cursor_pointer().active(move |n| n.bg(rgb(c.tint)))
                .on_click(cx.listener(move |s, _, w, cx| {
                    if let Some(t) = &mut s.work.share.direct.shipment && t.selectable(false, index) {
                        t.review_row = index;
                        t.review_focus.focus(w, cx);
                        t.change(Some(index), !t.selected[index]);
                        cx.notify();
                    }
                    cx.stop_propagation();
                }))
        } else { item };
        div().child(explain(item, v.relative.clone(), c))
    }

    pub(super) fn transfer_list(&self, t: &Dialog, dest: bool, count: usize, cx: &Context<Self>) -> Div {
        let c = self.c;
        let (id, scroll, focus, limit, thumb) = if dest {
            ("send-dest", &t.destination.scroll, &t.dest_focus, 190., 62)
        } else {
            ("send-list", &t.list, &t.review_focus, (self.height * 0.22).clamp(126., 230.), 61)
        };
        let content = count as f32 * entry_height(dest) + 2.;
        let height = content.min(limit);
        let list = uniform_list(id, count, cx.processor(move |s, range: Range<usize>, _, cx| {
            range.map(|i| if dest { s.destination_entry(i, cx) } else { s.transfer_row(i, cx) }).collect::<Vec<_>>()
        })).size_full().track_scroll(scroll);
        let handle = scroll.0.borrow().base_handle.clone();
        let previous = handle.max_offset();
        let measured = handle.clone();
        let owner = cx.entity_id();
        div().relative().w_full().flex_none().h(px(height)).border_1().rounded(px(4.)).border_color(rgb(c.line))
            .when(content > height, |n| n.pr(px(10.)))
            .when(t.next_row(dest, false, None).is_some(), |n| n.track_focus(focus))
            .on_children_prepainted(move |_, w, _| {
                if measured.max_offset() != previous { w.on_next_frame(move |_, cx| cx.notify(owner)); }
            })
            .child(list).child(self.scroll_thumb(&handle, height - 2., thumb, cx))
    }

    fn transfer_source(&self, i: usize, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let Some(path) = self.work.share.direct.shipment.as_ref().and_then(|t| t.paths.get(i)) else { return div(); };
        let size = interface::size(12.);
        let bullet = center().flex_none().w(px(18.)).h(px((size * 1.44).round()))
            .child(dot((size * 0.25).round(), c.muted));
        let face = Lettering::workspace(12., 400., c.muted);
        let paragraph = Paragraph::file_lines(&path.to_string_lossy(), face, width - 18., (size * 1.44).round(), w);
        row().w_full().items_start().flex_none().child(bullet)
            .child(self.selectable_paragraph(Passage::TransferPaths, i + 1, paragraph, cx).flex_1().min_w_0())
    }

    fn file_details(&self, t: &Dialog, plan: &Plan, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let summary = |title: String, expanded| {
            row().w_full().h(px(interface::row_height(38.))).gap(px(4.)).flex_none()
                .child(icon(if expanded { "ToolCaretDown" } else { "ToolCaretRight" }, interface::size(12.), c.muted))
                .text_size(px(interface::size(12.))).text_color(rgb(c.muted)).child(title)
        };
        let divider = || col().w_full().flex_none().mt(px(12.)).border_t_1().border_color(rgb(c.line));
        let files = summary(interface::tr("파일 목록 확인 · 제외").to_owned(), t.show_files);
        let mut block = divider().child(click(files, "send-files", cx, |s, _, _| {
            if let Some(t) = &mut s.work.share.direct.shipment { t.show_files = !t.show_files; }
        }).hover(move |n| n.text_color(rgb(c.ink))));
        if t.show_files {
            let mut tools = row().gap(px(10.)).my(px(8.)).flex_none();
            for (all, title) in [(true, "전체 선택"), (false, "전체 해제")] {
                let node = outline(c).h(px(interface::size(28.).max(32.))).px(px(10.))
                    .child(label(interface::readive(title), 12., 400., c.ink));
                tools = if t.sending { tools.child(node.opacity(0.5)) }
                    else { tools.child(button(node, ("send-include", usize::from(all)), c, cx, move |s, _, _| {
                        if let Some(t) = &mut s.work.share.direct.shipment { t.change(None, all); }
                    })) };
            }
            block = block.child(hint("필요 없는 항목은 목록에서 체크를 해제하세요.", c)).child(tools)
                .child(self.transfer_list(t, false, plan.items.len(), cx));
        }
        let paths = summary(interface::readive_sources(t.paths.len()), t.sources);
        let mut sources = divider().child(click(paths, "send-roots", cx, |s, _, _| {
            if let Some(t) = &mut s.work.share.direct.shipment { t.sources = !t.sources; }
        }).hover(move |n| n.text_color(rgb(c.ink))));
        if t.sources {
            // The review column uses 55% of the grid after the dialog gutters
            // and grid borders. Only the wide layout has a left divider.
            let grid = (self.width - 40.).min(940.) - 42. - if t.body.max_offset().y > px(0.) { 10. } else { 0. };
            let width = if self.width <= 700. { grid - 28. } else { grid * 0.55 - 29. };
            let list_box = col().w_full().flex_none().pb(px(8.));
            // Keep small selections in the dialog's scroll flow. Large selections
            // need virtual rows whose heights follow each wrapped path.
            sources = sources.child(if t.paths.len() <= 32 {
                list_box.children((0..t.paths.len()).map(|i| self.transfer_source(i, width, w, cx)))
            } else {
                self.passages.mount_list();
                list_box.child(list(t.source_list.clone(), cx.processor(move |s, i: usize, w, cx| {
                    s.transfer_source(i, width, w, cx).into_any_element()
                })).w_full().h(px(190.)))
            });
        }
        block.child(sources)
    }

    pub(super) fn review_box(&self, t: &Dialog, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let refresh = center().h(px(interface::row_height(26.))).px(px(6.)).rounded(c.round(6.))
            .child(label(interface::readive("다시 검사"), 12., 510., c.accent));
        let head = section_heading("ToolFile", "전송 확인", c);
        let head = if t.busy() { head.child(refresh.opacity(0.5)) }
            else { head.child(button(refresh, "send-rescan", c, cx, Self::inspect_delivery)) };
        let mut area = col().w_full().min_w_0().p(px(14.)).bg(rgb(c.card)).child(head);
        let Some(plan) = &t.plan else {
            if t.scanning { area = area.child(self.delivery_wait("하위 폴더·파일·메타데이터·표지를 검사하는 중…", cx)); }
            return area;
        };
        let sum = t.summary;
        let mut stats = row().w_full().gap(px(10.)).py(px(12.)).flex_none();
        for (key, val, fraction) in [("파일", number(sum.files), 0.265), ("폴더", number(sum.folders), 0.265),
            ("전체 전송 용량", size_text(sum.bytes), 0.43)] {
            stats = stats.child(col().w(relative(fraction)).min_w_0().gap(px(6.))
                .child(label(interface::readive(key), 12., 430., c.muted).line_height(px(interface::size(18.))))
                .child(label(val, 16., 610., c.ink).line_height(px(interface::size(23.))).whitespace_normal()));
        }
        area = area.child(stats);
        let extra = sum.metadata_bytes + sum.cover_bytes;
        if extra > 0 {
            area = area.child(hint(&interface::translated!("표지·메타데이터 {} 포함", size_text(extra)), c));
        }
        area = area.child(self.file_details(t, plan, w, cx));
        if t.skipped != 0 {
            let reason = interface::translated!("지원하지 않거나 접근할 수 없는 항목 {}개를 제외했습니다.", number(t.skipped));
            area = area.child(hint(&reason, c).mt(px(10.)).text_color(rgb(c.gold)));
        }
        if plan.blocked || sum.blocked() {
            area = area.child(hint("전송 상한을 넘었거나 전체 범위를 확인하지 못했습니다. 파일 1,000개·폴더 300개·10 GiB·깊이 20 이하로 선택 범위를 줄여 다시 검사하세요.", c).mt(px(10.)).text_color(rgb(c.danger)));
        } else if sum.files == 0 {
            area = area.child(hint("전송할 파일을 하나 이상 선택해 주세요.", c).mt(px(10.)).text_color(rgb(c.gold)));
        }
        area
    }

    pub(super) fn transfer_confirmation(&self, t: &Dialog, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut group = col().w_full().flex_none().mt(px(16.)).pt(px(14.)).border_t_1().border_color(rgb(c.line));
        if let Some(device) = &t.device && t.destination.selection().is_some() {
            let target = format!("{} · {}", device.name, interface::translated!("저장 위치: {}", t.destination.path()));
            let node = text_style(12., 400., c.accent).w_full().mb(px(8.)).whitespace_normal();
            group = group.child(self.selectable(node, Passage::TransferPaths, t.paths.len() + 1, target, cx));
        }
        if t.summary.large() {
            let action = row().w_full().items_start().gap(px(9.)).child(checkmark(t.large, c).mt(px(3.)))
                .child(hint("대량 전송입니다. 파일 100개·폴더 30개·2 GiB 중 하나를 초과하는 이 전송을 진행합니다.", c).text_color(rgb(c.gold)).flex_1());
            group = if t.sending || t.summary.blocked() || t.plan.as_ref().is_some_and(|p| p.blocked) {
                group.child(action.opacity(0.5))
            } else {
                group.child(button(action, "send-large", c, cx, |s, _, _| {
                    if let Some(t) = &mut s.work.share.direct.shipment { t.large = !t.large; }
                }))
            };
        }
        let text = format!("{} {}", interface::tr("PC의 원본 파일은 그대로 유지됩니다."), interface::tr("수신 기기에서도 남은 공간과 전송 범위를 확인한 뒤 다운로드합니다."));
        group.child(hint(&text, c).mt(px(8.)))
    }
}

#[cfg(test)]
mod tests {
    use super::size_text;

    #[test]
    fn uses_legacy_binary_units_and_decimal_rounding() {
        assert_eq!(size_text(1023), "1023 B");
        assert_eq!(size_text(1280), "1.3 KiB");
        assert_eq!(size_text(102336), "99.9 KiB");
        assert_eq!(size_text(1 << 20), "1.0 MiB");
        assert_eq!(size_text(10 << 30), "10.0 GiB");
    }
}
