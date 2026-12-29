use super::*;
use panel::Layout;

pub(super) fn notice(text: &str) -> String {
    match text {
        "저장 시 mimetype을 표준 형식으로 정리합니다." => interface::tr("EPUB 식별 파일의 ZIP 배치·압축 형식이 표준과 다릅니다. 결과를 저장할 때 표준 형식으로 정리합니다.").to_owned(),
        "난독화된 폰트는 원본을 유지합니다." => interface::tr("난독화된 폰트를 원본 그대로 유지합니다.").to_owned(),
        _ if text.starts_with("기존에 누락된 보조 자료 ") =>
            interface::tr("원본 EPUB에 없는 자료는 건너뛰고, 존재하는 자료만 최적화합니다. 기존 참조는 유지합니다.").to_owned(),
        _ if let Some(name) = text.strip_prefix("폰트 원본 유지 · ") => interface::translated!("폰트 원본 유지 · {}", name),
        _ if let Some(name) = text.strip_prefix("이미지 원본 유지 · ") => interface::translated!("이미지 원본 유지 · {}", name),
        _ => interface::tr(text).to_owned(),
    }
}

pub(super) fn chart_height(short: bool) -> f32 {
    (interface::size(12.) * 1.42).round() + 4. + interface::size(18.) * 1.3 + if short { 16. } else { 26. }
}

pub(super) fn comparison(original: u64, lower: u64, upper: u64, estimated: bool, c: Colors) -> Div {
    let range = if bytes(lower) == bytes(upper) { bytes(lower) } else { format!("{} – {}", bytes(lower), bytes(upper)) };
    let portion = if original == 0 { 1. } else { lower as f32 / original as f32 };
    let ratio = percent(original, original.saturating_sub(lower));
    let badge = if estimated { interface::translated!("최대 {}% 절감", ratio.trim_end_matches('%')) }
        else { interface::translated!("{}% 절감", ratio.trim_end_matches('%')) };
    let number_height = px(interface::size(18.) * 1.3);
    row().gap(px(16.)).w_full().bg(rgb(c.panel))
        .child(col().flex_none().gap(px(4.)).child(label("원본 용량", 12., 400., c.muted))
            .child(label(bytes(original), 18., interface::list_weight(700.), c.ink).line_height(number_height)))
        .child(div().flex_1().min_w_0().h(px(11.)).bg(rgb(c.line)).rounded_full()
            .child(div().h_full().w(relative(portion.clamp(0., 1.))).bg(rgb(c.accent)).rounded_full()))
        .child(col().gap(px(4.)).min_w_0().child(line(if estimated { "예상 결과 용량" } else { "저장 결과" }, 12., 400., c.muted))
            .child(line(range, 18., interface::list_weight(700.), c.accent).line_height(number_height)))
        .child(line(badge, 11., interface::list_weight(610.), c.accent).px(px(7.)).py(px(3.)).rounded(px(5.)).bg(rgb(c.tint)))
}

impl Desk {
    pub(super) fn epub_recheck(&self, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        self.epub_button(control(c).flex_none().child(icon("RefreshCw", 14., c.muted)).child(label(epub_label("다시 검사"), 12., 570., c.ink)),
            "epub-info-recheck", None, false, cx, Self::inspect_epub)
    }

    pub(super) fn epub_summary(&self, l: Layout, item: &Book, data: &Analysis, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.epub;
        let e = item.estimate;
        let version = format!("EPUB {}", data.version);
        let name = line(item.name.clone(), 14., interface::list_weight(650.), c.ink).flex_1().id("epub-title");
        let title = row().flex_none().px(px(l.inset)).gap(px(10.)).h(px(l.header())).border_b_1().border_color(rgb(c.line))
            .child(explain(name, item.path.display().to_string(), c))
            .when(!item.checked, |n| n.child(line("실행 대상 아님", 11., 570., c.gold)))
            .child(self.epub_recheck(cx))
            .child(line(version, 11., interface::list_weight(630.), c.accent).rounded(px(5.)).bg(rgb(c.tint)).px(px(7.)).py(px(3.)));
        let mut info = col().flex_none().w_full().child(title);
        let tone = mix(c.card, c.gold, 0.1);
        if data.fixed {
            info = info.child(label("고정 레이아웃 EPUB입니다. 공통 설정에서는 원본 이미지 크기를 유지합니다. 자료별 설정에서 크기를 줄이면 확대 시 선명도가 낮아질 수 있습니다.", 11., 460., c.gold).whitespace_normal().px(px(l.inset)).py(px(7.)).bg(rgb(tone)));
        }
        if !data.warnings.is_empty() {
            let warning = row().gap(px(5.)).px(px(l.inset)).min_h(px(interface::row_height(31.))).bg(rgb(tone))
                .child(label(if t.warnings { "▼" } else { "▶" }, 9., 500., c.gold))
                .child(icon("AlertTriangle", 14., c.gold))
                .child(label(format!("{} ({})", interface::tr("확인 사항"), data.warnings.len()), 11., interface::list_weight(600.), c.gold));
            info = info.child(click(warning, "epub-info-warnings", cx, |s, _, _| {
                let t = &mut s.work.tools.epub;
                t.warnings = !t.warnings;
            }));
            if t.warnings {
                let mut warnings = col().px(px(l.inset)).pb(px(11.)).gap(px(6.)).bg(rgb(tone));
                for text in &data.warnings {
                    warnings = warnings.child(row().items_start().gap(px(8.)).pl(px(4.))
                        .child(label("•", 11., interface::list_weight(600.), c.gold))
                        .child(label(notice(text), 11., 460., c.gold).flex_1().min_w_0().whitespace_normal()));
                }
                if !data.missing.is_empty() {
                    warnings = warnings.child(label(interface::translated!("원본에서 찾을 수 없는 자료 ({}개)", data.missing.len()), 11., interface::list_weight(700.), c.gold));
                    for name in data.missing.iter().take(100) {
                        let path = name.split_once(" → ").map_or(name.as_str(), |(_, path)| path);
                        warnings = warnings.child(label(path.to_owned(), 11., 460., c.gold)
                            .font_family(if cfg!(target_os = "macos") { "Menlo" } else { "Consolas" }).whitespace_normal());
                    }
                }
                info = info.child(warnings);
            }
        }
        let sizes = comparison(item.size(), item.size().saturating_sub(e.maximum), item.size(), true, c)
            .px(px(l.inset)).h(px(chart_height(l.short))).id("epub-estimates");
        info = info.child(explain(sizes, "설정에 따른 추정치이며 실제 결과와 다를 수 있습니다. 파일 변환과 저장은 최적화 실행을 눌렀을 때만 진행합니다.", c));
        let savings = row().gap(px(6.)).child(label("예상 절감량", 11., 410., c.muted))
            .child(label(bytes(e.likely), 12., interface::list_weight(610.), c.ink)).id("epub-savings");
        let mut composition = row().px(px(l.inset)).gap(px(5.)).flex_wrap()
            .min_h(px((interface::size(12.) * 1.42).round().max(23.) + if l.short { 9. } else { 19. })).border_t_1().border_color(rgb(c.line))
            .child(explain(savings, interface::translated!("예상 범위 {} ~ {}", bytes(0), bytes(e.maximum)), c)).child(grow());
        for (offset, kind) in Kind::ALL.into_iter().enumerate() {
            let size = e.total[kind as usize];
            if size == 0 { continue; }
            let index = offset + 4;
            let selected = t.filters.kind == index;
            let color = [c.accent, 0x9675c9, 0x4caa90, 0xcf9144, c.muted][offset];
            let name = epub_label(kind.title());
            let n = row().gap(px(4.)).rounded(px(5.)).p(px(4.)).when(selected, |n| n.bg(rgb(c.tint)))
                .child(div().size(px(7.)).rounded_full().bg(rgb(color)))
                .child(label(format!("{name} {}", bytes(size)), 11., 500., if selected { c.accent } else { c.muted }));
            let hint = if selected { interface::tr("자료 종류 필터 해제").to_string() }
                else { interface::translated!("{} 자료만 보기", name) };
            composition = composition.child(explain(button(n, ("epub-info-group", offset), c, cx, move |s, _, cx| {
                let t = &mut s.work.tools.epub;
                t.show_resources = true;
                t.set_choice(0, if selected { 0 } else { index }, cx);
                if l.stacked { t.body.scroll_to_bottom(); }
            }), hint, c));
        }
        info = info.child(composition);
        let pane = layout::surface(c).w_full().flex_none().overflow_hidden();
        if l.stacked || !data.fixed && data.warnings.is_empty() { return pane.child(info); }
        let height = if l.tabs { (self.height * 0.31).max(180.) } else { (self.height * 0.28).max(176.) };
        let content = col().w_full().max_h(px(height - 2.)).id("epub-summary").overflow_y_scroll().child(info);
        pane.child(self.scroll_region(content, &t.summary, 42, cx).flex_none())
    }
}
