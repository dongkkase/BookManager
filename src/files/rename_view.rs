use super::*;
use interface::size;
use crate::shell::BarButton;

fn control_height() -> f32 { size(28.).max(30.) }
fn rule_width() -> f32 { (size(12.) * 21.).max(285.) }
fn rule_line() -> f32 { leading(size(12.), 1.5) }

fn caption(text: &str, points: f32, weight: f32, ink: u32, w: &Window) -> Div {
    let face = Lettering::listing(points, weight, ink);
    let face = if points == 15. { Lettering { spacing: -0.035, ..face } } else { face };
    shaped_caption(face.shape(text, w), leading(face.size, if points == 12. { 1.5 } else { 1.35 }))
}

fn hint_text(text: &str, width: f32, color: u32, w: &Window) -> Div {
    let face = Lettering::listing(11., 450., color);
    shaped_paragraph(face.normal_lines(text, px(width), None, w), width, leading(face.size, 1.55))
}

fn input_outline(node: Div, focused: bool, c: Colors) -> Div {
    node.border_1().border_color(rgb(if focused { c.accent } else { c.edge }))
        .rounded(px(4.)).bg(rgb(c.card))
        .when(focused, |n| n.shadow(vec![BoxShadow {
            color: rgb(c.tint).into(), inset: false, offset: Point::default(),
            blur_radius: px(0.), spread_radius: px(2.),
        }]))
}

fn surface(c: Colors) -> u32 { mix(c.card, c.line, 0.32) }

impl Desk {
    fn pattern_field(&self, index: usize, enabled: bool, w: &Window, cx: &App) -> Div {
        let c = self.c;
        let field = &self.files.inputs[index];
        let focused = enabled && field.focus_handle(cx).is_focused(w);
        let field_box = row().text_size(px(size(12.))).font(interface::ui_font(450.)).h(px(control_height()))
            .px(px(10.)).min_w_0().flex_none();
        let input = input_outline(field_box, focused, c);
        let input = match index {
            0 | 1 => input.w_full(),
            2 => input.w(px((size(12.) * 6.).max(74.))),
            _ => input.w(px((size(12.) * 4.4).max(53.))),
        };
        if enabled { input.child(field.clone()) }
        else { input.opacity(0.5).child(line(field.read(cx).content.clone(), 12., 450., c.ink)) }
    }

    fn rename_flag(&self, index: usize, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.files;
        let mode = &d.mode;
        let (title, checked, id) = [
            ("대소문자 구분", mode.case, "name-case"),
            ("정규식", mode.regex, "name-regex"),
            ("폴더명으로 이름 바꾸기", d.before_folder.is_some(), "name-parent"),
            ("숫자 자릿수 맞춤", mode.pad, "name-pad"),
            ("순번 추가", mode.sequence, "name-sequence"),
        ][index];
        let square = center().size(px(size(15.).max(15.))).rounded(px(2.)).flex_none()
            .border_1().border_color(rgb(if checked { c.accent } else { mix(c.ink, c.line, 0.48) }))
            .bg(rgb(if checked { c.accent } else { c.card }))
            .when(checked, |n| n.child(icon("Check", size(12.).max(13.), c.button)));
        let control = row().gap(px(7.)).h(px(rule_line())).child(square)
            .child(caption(interface::tr(title), 12., 450., c.ink, w));
        if index == 2 && d.sources[0].parent().is_empty() { return control.opacity(0.5); }
        row().flex_none().child(click(control, id, cx, move |s, w, cx| s.rename_option(index, w, cx))
            .active(|n| n.opacity(0.7)))
    }

    fn sequence_position(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.files;
        let width = (size(12.) * 6.2).max(72.);
        let height = control_height();
        let name = |before| if before { "앞" } else { "뒤" };
        let focused = d.mode.sequence && (d.position_open.is_some() || keyboard::was_focused("name-position", w));
        let field = row().w(px(width)).h(px(height)).pl(px(14.)).pr(px(2.)).gap(px(6.))
            .child(caption(interface::tr(name(d.mode.before)), 12., 450., c.ink, w)).child(grow())
            .child(icon("ChevronDown", 15., c.ink));
        let field = input_outline(field, focused, c);
        let mut slot = row().relative().flex_none();
        if !d.mode.sequence { return slot.child(field.opacity(0.5)); }
        slot = slot.child(click(field, "name-position", cx, |s,_,cx| {
            if let Some(before) = s.files.position_open { s.rename_position(before, cx); }
            else { s.files.position_open = Some(s.files.mode.before); }
        }));
        if let Some(selected) = d.position_open {
            let mut list = col().w(px(width.max(100.))).p(px(4.)).occlude()
                .bg(rgb(c.card)).border_1().border_color(rgb(c.line)).rounded(px(7.)).shadow(c.floating_shadow());
            for (id, before) in [true, false].into_iter().enumerate() {
                let option = row().w_full().h(px(height)).gap(px(6.)).px(px(6.)).rounded(px(4.))
                    .when(selected == before, |n| n.bg(rgb(c.tint)))
                    .child(center().w(px(14.)).when(before == d.mode.before, |n| n.child(icon("Check", 14., c.accent))))
                    .child(line(name(before), 12., 500., c.ink));
                list = list.child(option.id(("sequence-place", id)).cursor_pointer().hover(move |n| n.bg(rgb(c.hover)))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |s,_,_,cx| {
                        s.rename_position(before, cx);
                        cx.stop_propagation();
                    })));
            }
            slot = slot.child(div().absolute().left_0().top(px(height + 2.)).child(gpui::deferred(
                gpui::anchored().snap_to_window_with_margin(px(6.)).child(list)
            ))).on_mouse_down_out(cx.listener(|s,_,_,cx| {
                s.files.position_open = None;
                cx.notify();
            }));
        }
        slot
    }

    fn rename_rules(&self, stacked: bool, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.files;
        let mut rules = col().flex_none().gap(px(11.))
            .when(stacked, |n| n.w_full())
            .when(!stacked, |n| n.w(px(rule_width())).pr(px(19.)).border_r_1().border_color(rgb(c.line)));
        if d.drafts.is_empty() {
            let mut presets = row().w_full().flex_wrap().gap(px(8.));
            for (i, title) in ["앞에 순번", "두 부분 바꾸기", "초기화"].into_iter().enumerate() {
                if i == 2 { presets = presets.child(grow()); }
                let key = BarButton::Context(self.menu, "name-preset", i);
                let amount = self.bar_hover.amount(key);
                let ink = mix(c.muted, c.accent, amount);
                let fill = if i < 2 { surface(c) } else { c.card };
                let cell = center().rounded(px(7.)).h(px((leading(size(11.), 1.35) + 10.).max(size(24.))))
                    .px(px(7.)).gap(px(6.)).flex_none().bg(rgb(mix(fill, c.tint, amount)))
                    .when(i == 2, |n| n.child(icon("RotateCcw", 14., ink)))
                    .child(caption(interface::tr(title), 11., 550., ink, w));
                let button = click(cell, ("name-preset", i), cx, move |s, w, cx| s.rename_preset(i, w, cx));
                presets = presets.child(self.bar_button(button, key, cx));
            }
            rules = rules.child(presets);
        }
        let mut patterns = col().w_full().flex_none().gap(px(10.));
        for (i, name) in ["기존 형식","새 형식"].into_iter().enumerate() {
            patterns = patterns.child(col().w_full().flex_none().gap(px(7.))
                .child(caption(interface::tr(name), 12., 640., c.ink, w))
                .child(self.pattern_field(i, true, w, cx)));
        }
        let hint = d.error.as_deref().unwrap_or(if d.mode.regex {
            r"괄호로 묶은 부분은 새 형식에서 \1, \2로 사용합니다."
        } else { "기존 형식에서 %1, %2로 찾은 부분을 새 형식에 다시 쓸 수 있습니다." });
        let options = || row().w_full().flex_none().flex_wrap().gap_x(px(15.)).gap_y(px(10.));
        let flags = options().py(px(13.)).border_y_1().border_color(rgb(c.line))
            .child(self.rename_flag(0, w, cx)).child(self.rename_flag(1, w, cx)).child(self.rename_flag(2, w, cx))
            .child(row().when(!stacked, |n| n.w_full().justify_between()).gap(px(7.)).flex_none()
                .child(self.rename_flag(3, w, cx)).child(self.pattern_field(3,d.mode.pad,w,cx)));
        let slot = |name, field| row().flex_none().gap(px(7.)).child(caption(interface::tr(name), 12., 450., c.ink, w)).child(field);
        let seq = options().child(row().flex_none().when(!stacked, |n| n.w_full()).child(self.rename_flag(4, w, cx)))
            .child(slot("시작", self.pattern_field(2,d.mode.sequence,w,cx)))
            .child(slot("자릿수", self.pattern_field(4,d.mode.sequence,w,cx)))
            .child(slot("위치", self.sequence_position(w, cx)));
        rules.child(patterns)
            .child(hint_text(interface::tr(hint), width, if d.error.is_some() { c.danger } else { c.muted }, w))
            .child(flags).child(seq)
    }

    pub(crate) fn rename_preview_header(&self) -> f32 { size(28.).max(34.) }

    fn rename_preview(&self, available: f32, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let dialog = &self.files;
        let row_height = self.rename_preview_header();
        let content = (dialog.preview.rows.len() + 1) as f32 * row_height;
        let height = (content + 2.).clamp(132., (self.height * 0.42).clamp(162., 465.));
        let horizontal = if dialog.rename_columns().max_offset().x > px(0.) { 10. } else { 0. };
        let viewport = height - 2. - horizontal;
        let overflow = content > viewport;
        let inner_width = (available - 2. - if overflow { 10. } else { 0. }).max(size(12.) * 32.).max(480.);
        let status = (size(12.) * 7.).max(87.);
        let widths = dialog.widths.unwrap_or([
            inner_width * 0.30, inner_width * 0.35, status, inner_width * 0.35 - status,
        ]);
        let width = widths.iter().sum::<f32>();
        let mut header = row().flex_none().w_full().h(px(row_height)).bg(rgb(mix(c.card,c.line,0.63)))
            .id("rename-heading").group("rename-head");
        for (slot, name) in ["이전 파일 이름", "새 파일 이름", "상태", "경로"].into_iter().enumerate() {
            let width = widths[slot];
            let handle = center().h_full().w(px(9.)).flex_none().id(("rename-adjust",slot)).cursor_col_resize()
                .group("rename-handle")
                .child(div().h(px(row_height - 12.)).w(px(2.)).ml(px(4.))
                    .group_hover("rename-head", move |n| n.bg(rgb(c.edge)))
                    .group_hover("rename-handle", move |n| n.bg(rgb(c.accent))))
                .on_mouse_down(MouseButton::Left, cx.listener(move |s,e:&MouseDownEvent,w,cx| {
                    cx.stop_propagation();
                    s.files.widths = Some(widths);
                    if e.click_count > 1 {
                        let mut widest = caption_width(w, name, 12., 800.);
                        for (i, source) in s.files.sources.iter().enumerate() {
                            let result = s.files.preview.rows.get(i);
                            let path;
                            let value = match slot {
                                0 => source.old.as_str(),
                                1 => result.map_or("", |r| r.next.as_str()),
                                2 => result.map_or("", |r| interface::tr(r.state.text())),
                                _ => { path = source.path.to_string_lossy(); path.as_ref() }
                            };
                            widest = widest.max(plain_width(w,value,12.,800.));
                            if widest >= 692. { break; }
                        }
                        s.files.resize(slot, widest.ceil() + 28.);
                    } else { s.drag = Some(Drag::RenameWidth(slot, f32::from(e.position.x), width)); }
                    cx.notify();
                }));
            header = header.child(row().w(px(width)).h_full().pl(px(9.)).flex_none()
                .child(Lettering::listing(11., 620., c.muted)
                    .ellipsis(interface::tr(name).to_owned(), leading(size(11.), 1.35)).flex_1()).child(handle));
        }
        let body = uniform_list("rename-list", dialog.preview.rows.len(),
            cx.processor(move |s, range:std::ops::Range<usize>, w, _| {
                let d = &s.files;
                range.filter_map(|i| {
                    let source = d.sources.get(i)?;
                    let row_data = d.preview.rows.get(i)?;
                    let state = row_data.state;
                    let good = state == preview::State::Ready;
                    let tone = match state {
                        preview::State::Ready => c.accent,
                        preview::State::Same => c.muted,
                        _ => c.danger,
                    };
                    let badge_fill = match state {
                        preview::State::Same => surface(c),
                        preview::State::Ready => c.tint,
                        _ => mix(c.card, c.danger, 0.11),
                    };
                    let status = interface::tr(state.text()).to_owned();
                    let badge = center().min_w_0().bg(rgb(badge_fill)).rounded(px(5.)).px(px(5.)).py(px(3.))
                        .child(caption(&status, 11., 600., tone, w));
                    let status_cell = row().w(px(widths[2])).px(px(9.)).min_w_0().overflow_hidden().flex_none()
                        .child(badge).id(("rename-cell", i * 4 + 2));
                    let cell = |slot: usize, value: String, font, weight, ink| {
                        let face = Lettering::listing(font, weight, ink);
                        let field = div().w(px(widths[slot])).flex_none().px(px(9.))
                            .child(face.ellipsis(value.clone(), leading(face.size, 1.35))).id(("rename-cell", i * 4 + slot));
                        explain(field, value, c)
                    };
                    Some(row().w_full().h(px(row_height)).border_t_1().border_color(rgb(c.line))
                        .id(("rename-preview", i)).hover(move |n| n.bg(rgb(c.panel)))
                        .child(cell(0, source.old.clone(), 12.,480.,c.ink))
                        .child(cell(1, row_data.next.clone(), 12., if good { 600. } else { 480. }, if good { c.accent } else { c.ink }))
                        .child(explain(status_cell, status, c))
                        .child(cell(3, source.path.to_string_lossy().nfc().collect(), 11.,480.,c.muted)))
                }).collect::<Vec<_>>()
            })).w_full().h(px(viewport - row_height)).track_scroll(&dialog.scroll);
        let table = div().w_full().flex_none().id("rename-horizontal")
            .child(col().w(px(width)).flex_none().child(header).child(body));
        let scroll = dialog.rename_scroll();
        let extent = scroll.max_offset().y;
        let check = scroll.clone();
        let entity = cx.entity_id();
        let panel = col().w_full().relative().flex_none().rounded(px(5.)).border_1().border_color(rgb(c.line))
            .overflow_hidden().bg(rgb(c.card)).when(overflow, |n| n.pr(px(10.)))
            .child(self.horizontal_strip(shell::Strip::RenamePreview, table, cx))
            .when(overflow, |n| n.on_children_prepainted(move |_, w, _| {
                if extent != check.max_offset().y { w.on_next_frame(move |_, cx| cx.notify(entity)); }
            }).on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                .child(self.scroll_thumb(&scroll, viewport, 77, cx).h(px(viewport))));
        keyboard::focusable(div().relative().w_full().flex_none().child(panel), "name-preview", cx)
    }

    fn rename_results(&self, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.files;
        let issues = d.preview.rows.iter().filter(|r| !matches!(r.state, preview::State::Same | preview::State::Ready)).count();
        let total = interface::translated!("{}개 중", number(d.sources.len()));
        let ready = interface::translated!("{}개 변경", number(d.ready()));
        let heading = row().w_full().flex_none().flex_wrap().gap(px(8.)).justify_between()
            .child(caption(interface::tr("미리보기"), 15., 680., c.ink, w))
            .child(row().gap(px(3.)).child(caption(&total, 12., 450., c.muted, w))
                .child(caption(&ready, 12., 700., c.accent, w))
                .when(issues > 0, |n| n.child(caption("·", 12., 450., c.danger, w))
                    .child(caption(&interface::translated!("{}개 오류", number(issues)), 12., 450., c.danger, w))));
        let hint = if d.drafts.is_empty() {
            interface::translated!("정상 항목만 변경합니다. 최근 변경은 {}로 취소할 수 있습니다.",
                if cfg!(target_os="macos") { "Cmd+Z" } else { "Ctrl+Z" })
        } else { interface::tr("완료 저장 경로를 기준으로 이름을 검사합니다. 정상 항목만 작업 목록에 반영합니다.").to_owned() };
        col().w(px(width)).min_w_0().flex_none().gap(px(10.)).child(heading)
            .child(self.rename_preview(width,cx))
            .child(row().w_full().items_start().gap(px(9.))
                .child(div().mt(px(size(11.) * 0.15)).child(icon("Info", 14., c.muted)))
                .child(hint_text(&hint, width - 23., c.muted, w)))
            .when(d.pending && d.show_progress, |n| n.child(label("미리보기 갱신 중...", 11., 460., c.muted)))
    }

    pub(crate) fn rename_view(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.files;
        let title = if d.sources.len() > 1 { "여러 파일 이름 바꾸기" } else { "이름 바꾸기" };
        let width = (size(12.) * 83.).max(1070.).min(self.width * 0.95);
        let stacked = self.width <= 880.;
        let scroll = &self.keys.scroll;
        let metrics = |s: &ScrollHandle| (s.bounds().size.height, s.max_offset().y, s.offset().y);
        let measured = metrics(scroll);
        let check = scroll.clone();
        let entity = cx.entity_id();
        let gutter = if measured.1 > px(0.) { 10. } else { 0. };
        let inner = width - 38. - gutter;
        let results = inner - if stacked { 0. } else { rule_width() + 19. };
        let rules = if stacked { inner } else { rule_width() - 20. };
        let bar = || row().w_full().flex_none().px(px(18.)).py(px(10.)).gap(px(8.)).bg(rgb(surface(c))).border_color(rgb(c.line));
        let close_key = BarButton::Context(self.menu, "close", 0);
        let hover = self.bar_hover.amount(close_key);
        let close = center().size(px(control_height())).rounded(c.round(8.)).flex_none()
            .bg(rgb(mix(surface(c), c.hover, hover)))
            .child(icon("X", size(16.).clamp(15., 22.), mix(c.muted, c.ink, hover)));
        let head = bar().rounded_t(px(7.)).min_h(px(53.)).border_b_1()
            .child(caption(interface::tr(title), 15., 680., c.ink, w)).child(grow())
            .child(self.bar_button(click(close, "close", cx, Self::close_folder_dialog)
                .active(move |n| n.bg(rgb(c.tint))), close_key, cx));
        // Flex stretch would make the rule column as short as the viewport.
        // The scroll handle needs its full height to reveal the final controls.
        let body = div().flex().flex_row().items_start().when(stacked, |n| n.flex_col()).min_h_0().w_full()
            .gap(px(if stacked { 16. } else { 19. })).px(px(18.)).py(px(17.))
            .id("rename-body").track_scroll(scroll).overflow_y_scroll()
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
            .child(self.rename_rules(stacked, rules, w, cx)).child(self.rename_results(results, w, cx));
        let content = col().relative().w_full().min_h_0().pr(px(gutter))
            .on_children_prepainted(move |_, w, _| {
                if metrics(&check) != measured { w.on_next_frame(move |_, cx| cx.notify(entity)); }
            }).child(body).child(self.scroll_thumb(scroll, measured.0.into(), 87, cx));
        let action = || center().h(px(control_height())).px(px(10.)).rounded(c.round(8.)).flex_none().border_1();
        let cancel_key = BarButton::Context(self.menu, "name-cancel", 0);
        let cancel = action().border_color(rgb(c.line)).bg(rgb(mix(c.card, c.hover, self.bar_hover.amount(cancel_key))))
            .child(caption(interface::tr("취소"), 12., 580., c.ink, w));
        let mut footer = bar().rounded_b(px(7.)).border_t_1().child(grow())
            .child(self.bar_button(click(cancel, "name-cancel", cx, Self::close_folder_dialog)
                .active(move |n| n.bg(rgb(c.tint))), cancel_key, cx));
        let enabled = !d.pending && d.error.is_none() && d.ready() > 0 && (self.lib.shared.is_some() || !d.drafts.is_empty());
        let apply_key = BarButton::Context(self.menu, "name-apply", 0);
        let (bg, ink) = if enabled {
            (mix(c.accent, c.ink, 0.14 * self.bar_hover.amount(apply_key)), c.button)
        } else { (mix(surface(c), c.accent, 0.5), mix(surface(c), c.button, 0.5)) };
        let apply = action().min_w(px(80.)).border_color(rgb(bg)).bg(rgb(bg))
            .child(caption(interface::tr("확인"), 12., 580., ink, w));
        if enabled {
            footer = footer.child(self.bar_button(click(apply, "name-apply", cx, Self::change_names), apply_key, cx));
        } else { footer = footer.child(apply); }
        col().w(px(width)).max_h(px(self.height - 38.)).bg(rgb(c.card)).border_1().border_color(rgb(c.line))
            .rounded(px(8.)).shadow(c.floating_shadow()).occlude().overflow_hidden()
            .child(head).child(content).child(footer)
    }
}
