use super::*;
use panel::{action, text};

fn bytes(value: u64) -> String {
    let (unit, scale) = if value >= 1 << 30 { ("GiB", 1 << 30) }
        else if value >= 1 << 20 { ("MiB", 1 << 20) }
        else { ("KiB", 1 << 10) };
    format!("{:.1} {unit}", value as f64 / scale as f64)
}

fn section(title: impl interface::Caption, c: Colors) -> Div {
    layout::surface(c).flex_none().p(px(18.)).gap(px(8.))
        .child(label(title, 14., interface::list_weight(670.), c.ink).whitespace_normal().mb(px(2.)))
}

impl Desk {
    pub(super) fn tag_preview(&self, plan: &batch::Plan, cx: &Context<Self>) -> Div {
        let c = self.c;
        let space = if plan.backup {
            interface::translated!("추가 백업 용량 약 {} · 파일에 추가될 총용량 약 {} · 파일별 준비 공간 최대 약 {} + 여유 공간",
                bytes(plan.copies), bytes(plan.growth), bytes(plan.temporary))
        } else {
            interface::translated!("백업 용량 없음 · 파일에 추가될 총용량 약 {} · 파일별 준비 공간 최대 약 {} + 여유 공간",
                bytes(plan.growth), bytes(plan.temporary))
        };
        let note = if plan.backup {
            "원본 전체를 같은 폴더의 bak/tag-cleanup-*에 보관하고 검증한 뒤 메타데이터를 추가합니다. 백업은 자동 삭제하지 않습니다."
        } else {
            "백업을 남기지 않습니다. 저장 완료 후 원본 복원 기능은 제공하지 않습니다. 새 메타데이터와 작은 준비 파일을 저장할 여유 공간은 필요합니다."
        };
        let mut panel = section(interface::translated!("변경 대상 {}개", number(plan.len())), c)
            .track_focus(&self.work.tools.tags.preview_focus)
            .child(text(space, c))
            .child(text(note, c).p(px(10.)).border_l(px(3.)).when(!plan.backup, |n| n.rounded(px(8.)).text_color(rgb(c.gold))).border_color(rgb(if plan.backup { c.accent } else { c.gold }))
                .bg(rgb(if plan.backup { c.soft } else { mix(c.card, c.gold, 0.1) })))
            .child(text("이미지는 다시 복사하지 않습니다. 새 메타데이터를 추가하므로 이전 XML 데이터는 내부에 남고 파일 용량은 조금 늘어납니다.", c));
        if plan.skipped > 0 {
            panel = panel.child(text(interface::translated!("번호 또는 전체 권수를 확정하지 못한 {}개 파일은 해당 값을 유지합니다.", number(plan.skipped)), c));
        }
        if plan.len() == 0 { return panel.child(text("바뀌는 값이 없습니다.", c)); }
        panel = panel.child(label("변경 예시 (최대 20개)", 12., interface::list_weight(700.), c.ink).mb(px(4.)));
        let narrow = self.width <= 900.;
        let t = &self.work.tools.tags;
        let mut samples = col().id("tag-samples").w_full().max_h(px(380.)).px(px(12.))
            .track_scroll(&t.samples).overflow_y_scroll()
            .when(t.samples.max_offset().y > px(0.), |n| n.track_focus(&t.samples_focus)
                .focus(move |n| n.bg(rgb(mix(c.soft, c.tint, 0.4)))));
        for (i, (path, before, edits)) in plan.samples().enumerate() {
            let mut file = col().gap(px(8.)).py(px(12.)).flex_none().when(i > 0, |n| n.border_t_1().border_color(rgb(c.line)))
                .child(label(path.display().to_string(), 13., interface::list_weight(700.), c.ink).whitespace_normal());
            for field in ["volume", "number", "volume_count", "genre", "tags"] {
                let Some(after) = edits.get(field) else { continue; };
                let name = match field { "genre" => "장르", "tags" => "태그", "volume" => "권", "number" => "화", _ => "전체 권수" };
                let display = |v: &str| if v.is_empty() { tag_label("없음").to_owned() } else { v.to_owned() };
                let old = interface::translated!("변경 전: {}", display(get(before, field)));
                let new = interface::translated!("변경 후: {}", display(after));
                let pair = if narrow { col() } else { row().gap(px(12.)) };
                file = file.child(pair.w_full()
                    .child(label(tag_label(name), 13., interface::list_weight(600.), c.ink).when(!narrow, |n| n.w(relative(0.12)).min_w(px(70.)).flex_none()))
                    .child(text(old, c).when(!narrow, |n| n.flex_1()))
                    .when(!narrow, |n| n.child(icon("ArrowRight", 16., c.accent)))
                    .child(text(new, c).text_color(rgb(c.accent)).when(!narrow, |n| n.flex_1())));
            }
            samples = samples.child(file);
        }
        let check = t.samples.clone();
        let geometry = |handle: &ScrollHandle| (handle.bounds().size.height, handle.max_offset().y, handle.offset().y);
        let previous = geometry(&check);
        let entity = cx.entity_id();
        panel.child(col().relative().flex_none().rounded(px(6.)).bg(rgb(c.soft)).border_1().border_color(rgb(c.line))
            .on_children_prepainted(move |_, w, _| {
                if geometry(&check) != previous { w.on_next_frame(move |_, cx| cx.notify(entity)); }
            })
            .child(samples.on_scroll(cx.listener(|_, _, _, cx| cx.notify())))
            .child(self.scroll_thumb(&t.samples, f32::from(previous.0), 80, cx)))
    }

    pub(super) fn tag_recovery(&self, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.tags;
        let c = self.c;
        if t.recovery.is_empty() {
            return row().gap(px(8.)).flex_none().min_h(px(interface::row_height(25.))).px(px(2.))
                .child(icon("ToolCircleCheck", 12., c.muted)).child(line("확인이 필요한 작업이 없습니다.", 12., 400., c.muted));
        }
        let mut body = section(interface::translated!("확인이 필요한 작업 {}개", number(t.recovery.len())), c)
            .child(text("완료된 저장은 검증 후 재검사를 허용합니다. 중간에 끊긴 저장은 원본과 추가 데이터가 기록에 일치할 때만 미완성 부분을 제거해 복구합니다. 다른 변경이 있으면 중단하며 백업은 삭제하지 않습니다.", c));
        let pages = t.recovery.len().div_ceil(100);
        let page = t.recovery_page.min(pages - 1);
        for (i, task) in t.recovery.iter().enumerate().skip(page * 100).take(100) {
            let log = task.log.clone();
            let location = action(c, false).child(label("복구 기록 위치 열기", 13., interface::list_weight(630.), c.ink));
            let resolve = action(c, false).child(label("상태 확인·복구 후 재검사 허용", 13., interface::list_weight(630.), c.ink));
            let backup = task.backup.as_ref().map(|p| p.display().to_string())
                .unwrap_or_else(|| tag_label("원본 백업 없음").to_owned());
            body = body.child(hairline(c.line))
                .child(label(task.path.display().to_string(), 13., interface::list_weight(630.), c.ink).whitespace_normal())
                .child(text(backup, c))
                .child(row().flex_wrap().gap(px(8.)).child(button(location, ("tag-journal", i), c, cx, move |_, _, cx| cx.reveal_path(&log)))
                    .child(button(resolve, ("tag-recover", i), c, cx, move |s, w, cx| s.resolve_cbz(i, w, cx))));
        }
        if pages > 1 {
            let mut nav = center().gap(px(6.));
            for (i, title) in ["이전", "다음"].into_iter().enumerate() {
                let next = if i == 0 { page.saturating_sub(1) } else { (page + 1).min(pages - 1) };
                if next != page {
                    nav = nav.child(button(action(c, false).child(label(title, 12., interface::list_weight(630.), c.ink)), ("tag-journal-page", i), c, cx,
                        move |s, _, _| s.work.tools.tags.recovery_page = next));
                }
            }
            body = body.child(nav);
        }
        body
    }

    pub(super) fn tag_result(&self, summary: &Summary, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.tags;
        let result = interface::translated!("저장 {}개 · 오류 {}개 · 남은 파일 {}개",
            number(summary.saved), number(summary.errors), number(summary.skipped));
        let mut body = section(tag_label("작업 결과"), c).child(text(result, c));
        if summary.blocked {
            body = body.child(text("저장장치 오류 또는 저장 후 확인 실패로 작업을 멈췄습니다. 표시된 파일과 작업 기록을 확인하세요.", c)
                .text_color(rgb(c.danger)));
        }
        let hint = if t.add { "다시 검사하면 저장한 항목을 확인할 수 있습니다. 같은 항목은 중복 저장하지 않습니다." }
            else { "다시 검사하면 남은 항목을 확인할 수 있습니다. 이미 삭제된 항목은 다시 수정하지 않습니다." };
        body = body.child(text(hint, c));
        for (i, file) in summary.lines.iter().enumerate().skip(t.result_page * PAGE).take(PAGE) {
            let path = file.path.clone();
            let mut entry = col().gap(px(8.)).pt(px(12.)).border_t_1().border_color(rgb(c.line))
                .child(label(path.display().to_string(), 13., interface::list_weight(600.), c.ink).whitespace_normal())
                .child(text(file.note.clone(), c).when(!file.ok, |n| n.text_color(rgb(c.danger))))
                .when_some(file.journal.clone(), |n, journal| n.child(row().child(button(
                    action(c, false).child(label("복구 기록 위치 열기", 13., interface::list_weight(630.), c.ink)), ("tag-history", i), c, cx,
                    move |_, _, cx| cx.reveal_path(&journal)))));
            if let Some(backup) = file.backup.clone() {
                entry = entry.child(text(format!("{}: {}", tag_label("원본 백업"), backup.display()), c))
                    .child(row().child(button(action(c, false).child(label("백업 위치 열기", 13., interface::list_weight(630.), c.ink)),
                        ("tag-show-backup", i), c, cx, move |_, _, cx| cx.reveal_path(&backup))));
            }
            body = body.child(entry);
        }
        if summary.lines.len() > PAGE {
            body = body.child(self.tag_pages(t.result_page, summary.lines.len().div_ceil(PAGE), false, cx));
        }
        body
    }
}
