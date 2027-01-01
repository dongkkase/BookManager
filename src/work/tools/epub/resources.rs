use super::*;
use panel::Layout;

fn usage(r: &Resource) -> (&'static str, &'static str) {
    if r.removable() { return ("삭제 가능", "문서에서 참조를 찾지 못한 삭제 가능한 자료입니다."); }
    if r.cover { return ("삭제 제외", "표지는 미사용 자료 삭제에서 제외합니다. 이미지 변환 여부는 별도 설정입니다."); }
    if r.encrypted { return ("삭제 제외", "난독화·암호화된 자료는 변환·삭제 대상에서 제외합니다."); }
    if r.name.starts_with("META-INF/") || r.name == "mimetype" {
        return ("삭제 제외", "EPUB 구조·관리 파일은 미사용 자료 삭제 대상이 아닙니다.");
    }
    match r.protection {
        "참조됨" => ("참조됨", "본문·스타일 등의 참조를 확인했습니다. 실제 화면 표시·재생 여부를 뜻하지 않습니다."),
        "참조 확인 필요" => ("참조 확인 불가", "참조를 충분히 확인하지 못해 삭제하지 않습니다."),
        _ => ("삭제 제외", "미사용 자료 삭제는 이미지·폰트·음원만 지원합니다."),
    }
}

fn name_cell(r: &Resource, i: usize, c: Colors) -> Div {
    let kind = epub_label(r.kind.title());
    let symbol = match r.kind {
        Kind::Image => "ImageOutline", Kind::Font => "Type", Kind::Text => "FileText",
        Kind::Audio => "AudioLines", Kind::Other => "File",
    };
    let (usage, hint) = usage(r);
    let mut metadata = kind.to_string();
    if let Some((w, h)) = r.dimensions { metadata.push_str(&format!(" · {w} × {h} px")); }
    if r.cover { metadata.push_str(&format!(" · {}", interface::tr("표지"))); }
    let title = line(r.name.rsplit('/').next().unwrap_or(&r.name).to_owned(), 13., interface::list_weight(620.), c.ink)
        .id(("epub-asset-title", i));
    row().flex_1().min_w_0().gap(px(8.)).child(icon(symbol, 16., c.muted))
        .child(col().flex_1().min_w_0().gap(px(3.)).child(explain(title, r.name.clone(), c))
            .child(row().gap(px(7.)).child(explain(line(metadata.clone(), 11., 480., c.muted)
                .id(("epub-asset-type", i)), metadata, c))
                .child(explain(line(format!("·  {}", interface::tr(usage)), 11., 480., c.muted).flex_none()
                    .id(("epub-asset-usage", i)), hint, c))))
}

fn size_cell(text: String, manual: bool, header: bool, c: Colors) -> Div {
    row().w(relative(if manual { 0.12 } else { 0.16 })).flex_none().justify_end().px(px(8.))
        .child(label(text, if header { 11. } else { 12. }, if header { 560. } else { 460. }, c.muted)
            .min_w_0().text_right().when(header, |n| n.whitespace_normal().line_height(px(interface::size(11.) * 1.4)))
            .when(!header, |n| n.truncate()))
}

fn plan_cell(l: Layout, manual: bool) -> Div {
    // The fixed table shares the remaining width between the file and settings
    // columns after the two 12% sizes, including at enlarged interface scales.
    col().w(relative(if manual { 0.38 } else { 0.30 }))
        .flex_none().gap(px(4.)).px(px(9.)).pr(px(l.inset)).when(!manual, |n| n.items_end())
}

impl Desk {
    fn epub_resource_actions(&self, i: usize, item: &Book, data: &Analysis, l: Layout, toggle_height: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let r = &data.resources[i];
        let g = item.settings.general;
        let a = item.settings.action(r, data.fixed);
        let mut plan = plan_cell(l, g.manual);
        let mut first = row().flex_wrap().min_h(px(21.)).gap_x(px(8.)).gap_y(px(4.)).when(!g.manual, |n| n.justify_end());
        if !g.manual || !a.convert {
            let (title, ink, background) = if a.remove { ("삭제 예정", c.danger, mix(c.card, c.danger, 0.09)) }
                else if a.convert && r.kind == Kind::Font { ("폰트 압축 대상", c.accent, c.tint) }
                else if a.convert { ("이미지 변환 대상", c.accent, c.tint) }
                else if r.name == "mimetype" && data.warnings.iter().any(|w| w.contains("mimetype")) { ("EPUB 형식 정리", c.accent, c.tint) }
                else if a.repack { ("ZIP 재압축 대상", c.accent, c.tint) }
                else { ("개별 변환 없음", c.muted, c.soft) };
            let badge = line(epub_label(title), 11., interface::list_weight(600.), ink).bg(rgb(background)).px(px(7.)).py(px(3.)).rounded(px(5.))
                .id(("epub-plan", i));
            first = first.child(explain(badge, if title == "EPUB 형식 정리" { "EPUB 식별 파일의 ZIP 순서와 압축 형식을 표준에 맞춥니다." } else { epub_label(title) }, c));
        }
        let image = r.kind == Kind::Image;
        let specific = item.settings.resources.get(&r.name);
        let reason = if r.encrypted { "난독화·암호화된 자료는 변환·삭제 대상에서 제외합니다." }
            else if !r.reason.is_empty() { if image && !matches!(r.media.as_str(), "image/jpeg" | "image/png") {
                "지원하지 않는 이미지 형식입니다."
            } else { r.reason.as_str() } }
            else if r.cover && g.cover_excluded { "표지 이미지의 품질과 크기는 변경하지 않습니다." }
            else if image && !g.images { "이미지 최적화가 꺼져 있습니다." }
            else if r.kind == Kind::Font && !g.fonts { "폰트 압축이 꺼져 있습니다." }
            else if g.manual && specific.is_some_and(|v| v.enable == Some(false)) { "자료별 설정에서 이미지·폰트 변환을 제외했습니다." }
            else { "" };
        if g.manual && matches!(r.kind, Kind::Image | Kind::Font) {
            let option = row().group("checkbox-label").flex_none().h(px(toggle_height)).gap(px(5.))
                .child(style::native_checkbox(interface::size(15.), a.convert, c))
                .child(label(if image { "이미지 변환" } else { "폰트 압축" }, 11., 540., c.ink));
            let enabled = !a.remove && !r.encrypted && r.reason.is_empty() && (!r.cover || !g.cover_excluded)
                && if image { g.images } else { g.fonts };
            let control = if enabled { button(option, ("epub-item-convert", i), c, cx, move |s, _, cx| {
                s.work.tools.epub.change_one(i, cx, |edit| edit.enable = Some(!a.convert));
            }) } else { option.opacity(0.5).id(("epub-inactive", i)) };
            first = first.child(explain(control,
                interface::tr(if reason.is_empty() { "이 선택은 이미지·폰트 변환만 제어합니다. ZIP 재압축과 미사용 자료 삭제는 별도 설정입니다." } else { reason }).to_owned(), c));
        }
        if g.manual && r.removable() {
            let option = row().group("checkbox-label").flex_none().h(px(toggle_height)).gap(px(5.))
                .child(style::native_checkbox(interface::size(15.), a.remove, c))
                .child(label("미사용 자료 삭제", 11., 540., c.ink));
            first = first.child(explain(button(option, ("epub-item-remove", i), c, cx, move |s, _, cx| {
                s.work.tools.epub.change_one(i, cx, |edit| edit.remove = Some(!a.remove));
            }), "참조가 없는 자료만 최적화 실행 시 삭제합니다. 표지·암호화 자료와 사용 여부가 불확실한 자료는 유지합니다.", c));
        }
        if g.manual && specific.is_some() {
            first = first.child(explain(button(square("RotateCcw", c).size(px(24.)), ("epub-item-reset", i), c, cx,
                move |s, _, cx| s.work.tools.epub.change_one(i, cx, |edit| *edit = Exception::default())), "이 자료의 변환·삭제 설정을 공통 설정으로 되돌립니다.", c));
        }
        plan = plan.child(first);
        if g.manual && image && !a.remove && r.reason.is_empty() && !r.encrypted {
            let mut fields = row().gap_x(px(10.)).gap_y(px(4.)).flex_wrap();
            let overrides = self.work.tools.epub.overrides.get(&i).filter(|_| a.convert);
            for (index, caption) in ["JPEG 품질", "긴 변"].into_iter().enumerate() {
                if index == 0 && r.media != "image/jpeg" { continue; }
                let input = if let Some(pair) = overrides {
                    self.epub_number(&pair[index], true, index == 0, cx)
                } else {
                    field(c).h(px(interface::size(28.))).w(px(59.)).rounded(px(6.)).justify_center()
                        .child(label([a.quality as u32, a.dimension][index].to_string(), 11., 450., c.muted))
                };
                let block = row().gap(px(5.)).child(label(caption, 11., 520., c.ink)).child(input)
                    .when(index == 1, |n| n.child(label("px", 11., 420., c.muted)));
                let block = if let Some(pair) = overrides {
                    TextInput::label(&pair[index], block, cx)
                } else { block.id(("epub-measure", i * 2 + index)) };
                fields = fields.child(explain(block, if index == 1 { "긴 변의 최대 크기: 256~8192 px. 0은 원본 크기를 유지합니다." } else { "품질을 낮추면 용량이 줄어들 수 있지만 이미지 선명도도 낮아질 수 있습니다." }, c));
            }
            plan = plan.child(fields.when(!a.convert, |n| n.opacity(0.56)));
        }
        if !reason.is_empty() && !a.remove && !(g.manual && image && r.reason.is_empty() && !r.encrypted) {
            plan = plan.child(label(interface::tr(reason).to_owned(), 11., 440., c.muted).whitespace_normal());
        }
        plan
    }

    fn epub_resource_controls(&self, l: Layout, item: &Book, data: &Analysis, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.epub;
        let manual = item.settings.general.manual;
        let mut title = row().gap(px(8.)).min_w_0().when(!l.tabs, |n| n.child(line("내부 자료", 14., interface::list_weight(670.), c.ink)));
        let count = interface::translated!("전체 {}개 중 {}개", number(data.resources.len()), number(t.resources.len()));
        title = title.child(line(count, 11., 450., c.muted)).child(grow());
        let mut filters = row().gap(px(8.)).min_w_0()
            .child(self.epub_search("epub-clear-resources", &t.filters.assets, w, cx).flex_1())
            .child(self.tool_select(ToolChoice::Epub(0), t.filters.kind, 2, true, cx).w(px(interface::size(110.))))
            .child(self.tool_select(ToolChoice::Epub(1), t.filters.order, 3, true, cx).w(px(interface::size(108.))));
        if t.filters.kind != 0 || !t.filters.assets.read(cx).content.trim().is_empty() {
            filters = filters.child(explain(button(square("RotateCcw", c), "epub-res-reset", c, cx, |s, w, cx| {
                let t = &mut s.work.tools.epub;
                t.asset_reset_origin.focus(w, cx);
                t.filters.kind = 0;
                t.filters.assets.update(cx, |v, cx| v.set("", w, cx));
                t.list(true, cx);
            }), "필터 초기화", c));
        }
        // Keep the former reset position in the Tab order after the button disappears.
        filters = filters.child(div().absolute().size_0().track_focus(&t.asset_reset_origin));
        let action = control(c).child(icon(if manual { "RotateCcw" } else { "Settings2" }, 15., c.ink))
            .child(line(if manual { "자료별 설정 초기화" } else { "자료별 설정" }, 12., 580., c.ink));
        let enabled = !manual || !item.settings.resources.is_empty();
        let n = if enabled {
            self.epub_button(action, "epub-res-mode", None, false, cx, move |s, _, cx| {
                let t = &mut s.work.tools.epub;
                if !manual { t.mode(true, cx); }
                else if let Some(item) = t.selected_mut() {
                    item.settings.resources.clear();
                    t.changed(cx);
                }
            })
        } else { action.opacity(0.5).id("epub-reset-off") };
        let action = explain(n, if manual { "이 EPUB의 모든 자료별 변환·삭제 설정을 초기화합니다. 필터로 숨겨진 자료에도 적용합니다." } else { "공통 설정 기준의 처리 대상입니다. 자료별로 변경하려면 ‘자료별 설정’을 선택하세요." }, c);
        let bar = if l.right - 2. <= 60. * interface::size(12.) {
            // Keep the search fields before the mode button in the tab order.
            col().flex_col_reverse().gap(px(7.)).child(filters.w_full()).child(title.child(action))
        } else {
            row().gap(px(12.)).child(title.flex_1())
                .child(filters.w(px((l.right - 2. * l.inset - 336.).min(530.)))).child(action)
        };
        bar.flex_none().px(px(l.inset)).py(px(if l.short { 6. } else { 11. })).border_b_1().border_color(rgb(c.line))
    }

    fn epub_resource_pages(&self, l: Layout, manual: bool, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.epub;
        let c = self.c;
        let total = t.resources.len();
        let hint = if manual { "이미지·폰트 변환과 미사용 자료 삭제를 각각 선택합니다. ZIP 재압축은 공통 설정을 따릅니다." } else { "변환·재압축은 더 작아질 때 반영합니다. 폰트 변환·자료 삭제에 필요한 참조 정보는 함께 갱신됩니다." };
        let note = row().min_w_0().flex_1().flex_basis(px(230.)).gap(px(8.)).child(icon("Info", 14., c.accent))
            .child(label(hint, 11., 440., c.muted).min_w_0().flex_1().whitespace_normal()
                .line_height(px(style::leading(interface::size(11.), 1.45))));
        let range = if total == 0 { ["0개", "0", "0件"][interface::current()].to_owned() }
            else { interface::translated!("{}–{} / {}개", number(t.page * PAGE + 1), number(((t.page + 1) * PAGE).min(total)), number(total)) };
        let mut nav = row().flex_wrap().gap_x(px(10.)).gap_y(px(6.)).flex_none().border_t_1().border_color(rgb(c.line))
            .px(px(l.inset)).py(px(if l.short { 5. } else { 9. }))
            .child(note).child(line(range, 11., 470., c.muted).flex_none());
        let pages = total.div_ceil(PAGE);
        if pages > 1 {
            nav = nav.child(line(interface::translated!("{} / {} 페이지", t.page + 1, pages), 11., 460., c.muted));
            for (i, title) in ["이전", "다음"].into_iter().enumerate() {
                let leading = style::leading(interface::size(11.), 1.25);
                let btn = control(c).flex_none().px(px(6.)).h(px((leading + 6.).max(27.)))
                    .when(i == 0, |n| n.child(icon("ChevronLeft", 14., c.ink)))
                    .child(label(title, 11., 570., c.ink).line_height(px(leading)))
                    .when(i == 1, |n| n.child(icon("ChevronRight", 14., c.ink)));
                let next = if i == 0 { t.page.saturating_sub(1) } else { (t.page + 1).min(pages - 1) };
                nav = if next == t.page { nav.child(btn.opacity(0.48)) } else {
                    nav.child(self.epub_button(btn, "epub-res-page", Some(i), false, cx, move |s, _, _| {
                        let t = &mut s.work.tools.epub;
                        t.page = next;
                        t.assets.set_offset(Point::default());
                    }))
                };
            }
        }
        nav
    }

    pub(super) fn epub_resources(&self, l: Layout, item: &Book, data: &Analysis, w: &Window, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.epub;
        let c = self.c;
        let manual = item.settings.general.manual;
        let gutter = if t.assets.max_offset().y > px(0.) { 10. } else { 0. };
        let head = row().w_full().pr(px(gutter)).min_h(px(32.)).py(px(5.)).flex_none().bg(rgb(c.panel))
            .border_b_1().border_color(rgb(c.line)).child(line("파일", 11., 570., c.muted).flex_1().pl(px(l.inset)))
            .child(explain(size_cell(interface::tr("EPUB 내 용량").into(), manual, true, c).id("epub-packed"),
                "현재 EPUB 안에서 이 자료가 차지하는 압축된 크기입니다.", c))
            .child(explain(size_cell(interface::tr("압축 해제 크기").into(), manual, true, c).id("epub-raw"),
                "현재 자료의 압축을 풀었을 때의 크기입니다.", c))
            .child(plan_cell(l, manual).child(line(if manual { "자료별 설정" } else { "실행 시 처리" }, 11., 560., c.muted)));
        let mut rows = col().id("epub-assets").size_full().overflow_y_scroll();
        let mut edge = 0.;
        let toggle = style::leading(interface::size(11.), 1.4).max(interface::size(15.));
        for &i in t.resources.iter().skip(t.page * PAGE).take(PAGE) {
            let toggle_height = style::snapped_height(&mut edge, toggle, w.scale_factor());
            let r = &data.resources[i];
            let removing = item.settings.action(r, data.fixed).remove;
            let entry = row().w_full().pr(px(gutter)).min_h(px(54.)).flex_none().py(px(3.)).border_b_1()
                .border_color(rgb(c.line)).when(removing, |n| n.bg(rgb(mix(c.card, c.danger, 0.06))))
                .child(name_cell(r, i, c).py(px(2.)).pl(px(l.inset)))
                .child(size_cell(bytes(r.packed), manual, false, c))
                .child(size_cell(bytes(r.size), manual, false, c))
                .child(self.epub_resource_actions(i, item, data, l, toggle_height, cx))
                .id(("epub-asset", i)).hover(move |n| n.bg(rgb(c.hover)));
            rows = rows.child(entry);
        }
        if t.resources.is_empty() {
            let text = if data.resources.is_empty() { "해당 자료가 없습니다." } else { "조건에 맞는 자료가 없습니다." };
            rows = rows.child(center().gap(px(8.)).h(px(80.)).child(icon("SearchX", 22., c.muted)).child(label(text, 12., 540., c.muted)));
        }
        let pane = layout::surface(c).overflow_hidden().w_full().when(l.tabs, |n| n.rounded_t(px(0.)).border_t_0());
        let table = col().min_w(px(interface::size(if manual { 610. } else { 500. }).max(500.))).w_full().flex_1().min_h(px(98.))
            .child(head).child(self.scroll_region(rows, &t.assets, 44, cx));
        let table = col().w_full().flex_1().min_h(px(98.)).id("epub-wide-table")
            .track_focus(&t.table_focus)
            .child(table);
        let table = self.horizontal_strip(shell::Strip::EpubAssets, table, cx)
            .flex_1().min_h(px(98.)).w_full().relative()
            .when(t.table_ring, |n| n.child(div().absolute().inset_0().border_2().border_color(rgb(c.accent))));
        let toolbar = self.epub_resource_controls(l, item, data, w, cx);
        let pages = self.epub_resource_pages(l, manual, cx);
        if l.stacked {
            return pane.flex_none().child(toolbar)
                .child(col().h(px((self.height * 0.48).clamp(250., 500.))).flex_none().child(table)).child(pages);
        }
        let inner = col().id("epub-data").size_full().overflow_y_scroll().child(toolbar).child(table).child(pages);
        pane.flex_1().min_h_0().child(self.scroll_region(inner, &t.resource_pane, 43, cx))
    }
}
