use super::*;
use crate::work::sharing::panel::sharing_face;

pub(super) fn size_text(value: u64) -> String {
    if value < 1024 { return format!("{value} B"); }
    let (unit, scale) = if value < 1 << 20 { ("KiB", 1 << 10) }
        else if value < 1 << 30 { ("MiB", 1 << 20) }
        else { ("GiB", 1 << 30) };
    let tenths = (u128::from(value) * 10 + scale / 2) / scale;
    format!("{}.{:01} {unit}", tenths / 10, tenths % 10)
}

pub(super) fn text_button(title: &str, c: Colors) -> Div {
    center().h(px(((interface::size(12.) * 1.44).round() + 8.).max(26.)))
        .px(px(6.)).rounded(c.round(8.)).border_1().border_color(rgba(0))
        .child(label(title.to_owned(), 12., 400., c.accent))
}

pub(super) fn section_heading(image: &'static str, title: &'static str, c: Colors) -> Div {
    row().w_full().flex_none().min_h(px(26.)).mb(px(10.)).gap(px(8.))
        .child(icon(image, interface::size(14.), c.muted)).child(label(title, 13., 600., c.ink)).child(grow())
}

pub(super) fn checkmark(checked: bool, c: Colors) -> Div {
    center().size(px(interface::size(15.))).flex_none().border_1().rounded(px(2.))
        .border_color(rgb(if checked { c.accent } else { c.edge }))
        .when(checked, |n| n.bg(rgb(c.accent)).child(icon("ToolCheck", interface::size(12.), c.button)))
}

impl Desk {
    pub(super) fn transfer_row(&self, t: &Dialog, index: usize, width: f32, w: &Window, cx: &Context<Self>) -> (Div, f32) {
        let c = self.c;
        let Some(v) = t.plan.as_ref().and_then(|p| p.items.get(index)) else { return (div(), 0.); };
        let checked = t.selected[index];
        let allowed = t.selectable(false, index);
        let amount = if v.skip.is_some() { interface::tr("제외됨").to_owned() }
            else if v.folder { interface::tr("폴더").to_owned() } else { size_text(v.total()) };
        let path = if v.folder { format!("{}/", v.relative) } else { v.relative.clone() };
        let icon_size = 14. * interface::scale();
        let amount = sharing_face(12., 400., c.muted).shape(&amount, w);
        let caption = shaped_height(&amount, w);
        let available = width - 18. - 3. * 8. - interface::size(15.) - icon_size - f32::from(amount.width);
        let (label, lines) = self.transfer_label((Passage::TransferFiles, index), &path,
            available, if v.skip.is_some() { c.muted } else { c.ink }, w, cx);
        let divider = index + 1 < t.selected.len();
        let height = (lines.max(caption).max(interface::size(15.) + 4.) + if divider { 15. } else { 14. }).max(36.);
        let item = row().relative().w_full().h(px(height)).px(px(9.)).gap(px(8.))
            .when(divider, |n| n.border_b_1().border_color(rgb(c.line)))
            .child(checkmark(checked, c).when(!allowed, |n| n.opacity(0.5)))
            .child(icon(if v.folder { "ToolFolder" } else { "ToolFile" }, icon_size, if checked { c.accent } else { c.muted }))
            .child(style::title_hint(label.id(("send-path", index)), v.relative.clone(), c))
            .child(shaped_caption(amount, caption))
            .child(t.highlight(false, index, c))
            .id(("send-row", index));
        let item = self.sharing_hover(item, ("send-row", index), Hover::Row, cx);
        let item = if allowed {
            item.cursor_pointer()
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
        (div().child(item), height)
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
        let face = sharing_face(12., 400., c.muted);
        let summary = |id: &'static str, title: String, expanded| {
            let (_, amount) = self.work.share.hover.hover(&id.into());
            let line = face.shape(&title, w);
            let height = shaped_height(&line, w);
            row().w_full().h(px(20. + height)).gap(px(4.)).flex_none()
                .child(icon(if expanded { "ToolCaretDown" } else { "ToolCaretRight" }, interface::size(12.), mix(c.muted, c.ink, amount)))
                .text_size(px(face.size)).line_height(px(height)).text_color(rgb(c.muted)).child(title)
        };
        let divider = || col().w_full().flex_none().mt(px(12.)).border_t_1().border_color(rgb(c.line));
        let files = summary("send-files", interface::tr("파일 목록 확인 · 제외").to_owned(), t.show_files);
        let mut block = divider().child(self.sharing_button(files, "send-files", Hover::Summary, cx, |s, _, _| {
            if let Some(t) = &mut s.work.share.direct.shipment { t.show_files = !t.show_files; }
        }));
        if t.show_files {
            let mut tools = row().gap(px(10.)).my(px(8.)).flex_none();
            for (all, title) in [(true, "전체 선택"), (false, "전체 해제")] {
                let title = sharing_face(12., 400., c.ink).shape(interface::readive(title), w);
                let height = shaped_height(&title, w);
                let node = outline(c).h(px((height + 14.).max(32.))).px(px(10.))
                    .child(shaped_caption(title, height));
                tools = if t.sending { tools.child(node.opacity(0.5)) }
                    else { tools.child(self.sharing_button(node, ("send-include", usize::from(all)), Hover::Outline, cx, move |s, _, _| {
                        if let Some(t) = &mut s.work.share.direct.shipment { t.change(None, all); }
                    })) };
            }
            block = block.child(transfer_hint("필요 없는 항목은 목록에서 체크를 해제하세요.", c)).child(tools)
                .child(self.transfer_list(t, false, plan.items.len(), w, cx));
        }
        let paths = summary("send-roots", interface::readive_sources(t.paths.len()), t.sources);
        let mut sources = divider().child(self.sharing_button(paths, "send-roots", Hover::Summary, cx, |s, _, _| {
            if let Some(t) = &mut s.work.share.direct.shipment { t.sources = !t.sources; }
        }));
        if t.sources {
            let width = self.transfer_width(t, false);
            let list_box = col().w_full().flex_none().pb(px(8.));
            // Keep small selections in the dialog's scroll flow. Large selections
            // need virtual rows whose heights follow each wrapped path.
            sources = sources.child(if t.paths.len() <= 32 {
                list_box.children((0..t.paths.len()).map(|i| self.transfer_source(i, width, w, cx)))
            } else {
                self.passages.mount_list();
                list_box.smooth_scroll(&t.source_list).child(list(t.source_list.clone(), cx.processor(move |s, i: usize, w, cx| {
                    s.transfer_source(i, width, w, cx).into_any_element()
                })).w_full().h(px(190.)))
            });
        }
        block.child(sources)
    }

    pub(super) fn review_box(&self, t: &Dialog, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let refresh = text_button(interface::readive("다시 검사"), c);
        let head = section_heading("ToolFile", "전송 확인", c);
        let head = if t.busy() { head.child(refresh.opacity(0.5)) }
            else { head.child(self.sharing_button(refresh, "send-rescan", Hover::Transparent, cx, Self::inspect_delivery)) };
        let mut area = col().w_full().min_w_0().p(px(14.)).bg(rgb(c.card)).child(head);
        let Some(plan) = &t.plan else {
            if t.scanning { area = area.child(self.delivery_wait("하위 폴더·파일·메타데이터·표지를 검사하는 중…", cx)); }
            return area;
        };
        let sum = t.summary;
        let mut stats = row().w_full().gap(px(10.)).py(px(12.)).flex_none();
        for (key, val, fraction) in [("파일", number(sum.files), 0.265), ("폴더", number(sum.folders), 0.265),
            ("전체 전송 용량", size_text(sum.bytes), 0.43)] {
            let value = sharing_face(16., 600., c.ink).shape(&val, w);
            stats = stats.child(col().w(relative(fraction)).min_w_0().gap(px(6.))
                .child(label(interface::readive(key), 12., 400., c.muted))
                .child(label(val, 16., 600., c.ink).line_height(px(shaped_height(&value, w))).whitespace_normal()));
        }
        area = area.child(stats);
        let extra = sum.metadata_bytes + sum.cover_bytes;
        if extra > 0 {
            area = area.child(transfer_hint(&interface::translated!("표지·메타데이터 {} 포함", size_text(extra)), c));
        }
        area = area.child(self.file_details(t, plan, w, cx));
        if t.skipped != 0 {
            let reason = interface::translated!("지원하지 않거나 접근할 수 없는 항목 {}개를 제외했습니다.", number(t.skipped));
            area = area.child(transfer_hint(&reason, c).mt(px(10.)).text_color(rgb(c.gold)));
        }
        if t.skipped != 0 || plan.blocked {
            area = area.child(transfer_hint("일부 항목은 형식·접근 권한·링크 또는 검사 한도 때문에 제외되었습니다. 파일 목록을 펼쳐 확인하세요.", c)
                .mt(px(10.)).text_color(rgb(c.gold)));
        }
        if plan.blocked || sum.blocked() {
            area = area.child(transfer_hint("전송 상한을 넘었거나 전체 범위를 확인하지 못했습니다. 파일 1,000개·폴더 300개·10 GiB·깊이 20 이하로 선택 범위를 줄여 다시 검사하세요.", c).mt(px(10.)).text_color(rgb(c.danger)));
        } else if sum.files == 0 {
            area = area.child(transfer_hint("전송할 파일을 하나 이상 선택해 주세요.", c).mt(px(10.)).text_color(rgb(c.gold)));
        }
        area
    }

    pub(super) fn transfer_confirmation(&self, t: &Dialog, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut group = col().w_full().flex_none().mt(px(16.)).pt(px(14.)).border_t_1().border_color(rgb(c.line));
        if let Some(device) = &t.device && t.destination.ready() {
            let target = format!("{} · {}", device.name, interface::translated!("저장 위치: {}", t.destination.selected_name()));
            // Adjacent paragraph margins collapse unless the confirmation checkbox intervenes.
            let node = text_style(12., 400., c.accent).w_full().whitespace_normal()
                .line_height(px(leading(interface::size(12.), 1.6)))
                .when(t.summary.large(), |n| n.mb(px(8.)));
            group = group.child(self.selectable(node, Passage::TransferPaths, t.paths.len() + 1, target, cx));
        }
        if t.summary.large() {
            let action = row().w_full().items_start().gap(px(9.)).child(checkmark(t.large, c).my(px(2.)))
                .child(label("대량 전송입니다. 파일 100개·폴더 30개·2 GiB 중 하나를 초과하는 이 전송을 진행합니다.", 13., 400., c.gold)
                    .line_height(px(leading(interface::size(13.), 1.6))).whitespace_normal().min_w_0().flex_1());
            group = if t.sending || t.summary.blocked() || t.plan.as_ref().is_some_and(|p| p.blocked) {
                group.child(action.opacity(0.5))
            } else {
                group.child(click(action, "send-large", cx, |s, _, _| {
                    if let Some(t) = &mut s.work.share.direct.shipment { t.large = !t.large; }
                }))
            };
        }
        let text = format!("{} {}", interface::tr("PC의 원본 파일은 그대로 유지됩니다."), interface::tr("수신 기기에서도 남은 공간과 전송 범위를 확인한 뒤 다운로드합니다."));
        group.child(transfer_hint(&text, c).mt(px(8.)))
    }
}

#[cfg(test)]
mod tests {
    use super::{Destination, size_text};

    #[test]
    fn selected_destination_respects_the_mobile_utf16_limit_without_splitting_a_character() {
        let mut dest = Destination {
            trail: vec![(None, "가".repeat(254)), (Some("shelf".into()), "나".repeat(251)),
                (Some("leaf".into()), "𠮷田".into())],
            revision: "r1".into(),
            ..Default::default()
        };
        let page = dest.selection().unwrap();
        assert_eq!(page["name"].as_str().unwrap().encode_utf16().count(), 511);
        assert_eq!(page["collectionId"], "leaf");
        dest.trail[0].1.pop();
        let name = dest.selected_name();
        assert_eq!(name.encode_utf16().count(), 512);
        assert!(name.ends_with('𠮷'));
        dest.failed = true;
        assert!(dest.selection().is_none());
    }

    #[test]
    fn uses_legacy_binary_units_and_decimal_rounding() {
        assert_eq!(size_text(1023), "1023 B");
        assert_eq!(size_text(1280), "1.3 KiB");
        assert_eq!(size_text(102336), "99.9 KiB");
        assert_eq!(size_text(1 << 20), "1.0 MiB");
        assert_eq!(size_text(10 << 30), "10.0 GiB");
    }
}
