use super::*;

use panel::Layout;

const PRESETS: [(&str, &str); 3] = [
    ("균형", "JPEG 품질 82, 최대 긴 변 2048 px. 표지는 제외하며 폰트·ZIP 압축을 켭니다. 고정 레이아웃은 공통 설정에서 원본 이미지 크기를 유지합니다."),
    ("용량 우선", "JPEG 품질 72, 최대 긴 변 1600 px. 표지는 제외하며 폰트·ZIP 압축을 켭니다. 고정 레이아웃은 공통 설정에서 원본 이미지 크기를 유지합니다."),
    ("이미지 원본 유지", "이미지 변환을 끄고 폰트·ZIP 압축을 켭니다. 이미지 품질과 크기는 변경하지 않습니다."),
];

impl Editor {
    pub(super) fn preset(&mut self,i:usize,w:&mut Window,cx:&mut Context<Desk>) {
        if let Some(book)=self.selected_mut() {
            book.settings.preset(i);
            self.sync(w,cx);
            self.changed(cx);
        }
    }

    pub(super) fn mode(&mut self,manual:bool,cx:&App) {
        if let Some(book)=self.selected_mut() {
            book.settings.general.manual=manual;
            self.changed(cx);
        }
    }

    pub(super) fn option(&mut self,i:usize,w:&mut Window,cx:&mut Context<Desk>) {
        let Some(book)=self.selected_mut() else {return;};
        let g=&mut book.settings.general;
        match i {
            0=>g.images = !g.images,
            1 if g.images=>g.cover_excluded = !g.cover_excluded,
            2=>g.fonts = !g.fonts,
            3=>g.repack = !g.repack,
            4..=6 if book.estimate.candidates[i-4]>0=>g.remove[i-4] = !g.remove[i-4],
            _=>return,
        }
        self.sync(w,cx);
        self.changed(cx);
    }
}

fn number_input(field: &Entity<TextInput>, value: u32, quality: bool, w: &mut Window, cx: &mut Context<Desk>) -> Option<u32> {
    let input = field.read(cx);
    if input.marked_range.is_some() { return None; }
    if field.focus_handle(cx).is_focused(w) {
        let next = input.content.trim().parse::<u32>().ok()?;
        let valid = if quality { (40..=100).contains(&next) } else { next == 0 || (256..=8192).contains(&next) };
        return (valid && next != value).then_some(next);
    }
    if input.content != value.to_string() {
        field.update(cx, |v, cx| v.set(&value.to_string(), w, cx));
    }
    None
}

impl Editor {
    // Only the visible resource page owns inputs. An incomplete number is
    // local to the field and reverts to its last accepted value on blur.
    pub(super) fn sync_numbers(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        let Some(item) = self.selected() else { return; };
        let Some(data) = item.data.clone() else { return; };
        let g = item.settings.general;
        let mut changed = false;
        if let Some(d) = number_input(&self.dimension, g.dimension, false, w, cx)
            && g.images && (!data.fixed || g.manual) {
            self.selected_mut().unwrap().settings.general.dimension = d;
            changed = true;
        }
        let start = (self.page * PAGE).min(self.resources.len());
        let visible = &self.resources[start..(start + PAGE).min(self.resources.len())];
        self.overrides.retain(|i, _| g.manual && visible.contains(i));
        if g.manual {
            for &i in visible {
                let resource = &data.resources[i];
                if resource.kind != Kind::Image || !resource.reason.is_empty() || resource.encrypted { continue; }
                let action = self.selected().unwrap().settings.action(resource, data.fixed);
                if action.remove || !action.convert {
                    self.overrides.remove(&i);
                    continue;
                }
                let fields = self.overrides.entry(i).or_insert_with(|| std::array::from_fn(|_| {
                    let field = cx.new(|cx| TextInput::new("", cx).centered());
                    cx.observe(&field, |_, _, cx| cx.notify()).detach();
                    field
                }));
                let q = number_input(&fields[0], action.quality as u32, true, w, cx);
                let d = number_input(&fields[1], action.dimension, false, w, cx);
                if q.is_some() || d.is_some() {
                    let settings = &mut self.books[self.active.unwrap()].settings;
                    let edit = settings.resources.entry(resource.name.clone()).or_default();
                    if let Some(q) = q { edit.quality = Some(q as u8); }
                    if let Some(d) = d { edit.dimension = Some(d); }
                    changed = true;
                }
            }
        }
        if changed { self.changed(cx); }
    }
}

impl Desk {
    pub(crate) fn epub_quality_slide(&mut self, x: f32, left: f32, width: f32, cx: &mut Context<Self>) {
        let t = &mut self.work.tools.epub;
        let Some(item) = t.selected_mut() else { return; };
        let g = &mut item.settings.general;
        let value = 40 + (((x - left) / width).clamp(0., 1.) * 60.).round() as u8;
        if g.images && value != g.quality {
            g.quality = value;
            t.changed(cx);
            cx.notify();
        }
    }

    fn epub_quality(&self, item: &Book, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let t = &self.work.tools.epub;
        let value = item.settings.general.quality;
        let fraction = (value - 40) as f32 / 60.;
        let bounds = t.quality_bounds.clone();
        let target = bounds.clone();
        let active = item.settings.general.images;
        let ink = if active { c.ink } else { c.muted };
        let line = row().w_full().gap(px(8.)).min_h(px(control_height().max(34.)))
            .child(label("JPEG 품질", 12., 400., ink));
        // Chromium keeps the thumb inside the range input's 12px padding and 1px border.
        const INSET: f32 = 20.5;
        let track = center().flex_1().min_w(px(60.)).h(px(34.)).rounded(px(4.))
            .when(active && t.quality_ring, |n| n.shadow(vec![
                style::outline_ring(c.accent, 4.), style::outline_ring(c.card, 2.),
            ]))
            .child(canvas(move |area, _, _| target.set(Some(area)), move |area, _, w, _| {
                let width = area.size.width;
                let x = px(INSET) + (width - px(INSET * 2.)).max(px(0.)) * fraction;
                let start = point(area.left(), area.center().y - px(4.));
                let rail = Bounds::new(start, size(width, px(8.)));
                let thumb = Bounds::new(point(start.x + x - px(7.5), area.center().y - px(7.5)), size(px(15.), px(15.)));
                let rim = mix(c.card, c.ink, if active { 0.34 } else { 0.15 });
                let color = if active { c.accent } else { mix(c.card, c.ink, 0.22) };
                w.paint_quad(fill(rail, rgb(mix(c.card, c.ink, 0.07))).corner_radii(px(4.))
                    .border_widths(px(1.)).border_color(rgb(rim)));
                w.paint_quad(fill(Bounds::new(start, size(x, px(8.))), rgb(color)).corner_radii(px(4.)));
                w.paint_quad(fill(thumb, rgb(color)).corner_radii(px(7.5)));
            }).size_full());
        let track = if active {
            track.track_focus(&t.quality).id("epub-quality").cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                    if let Some(area) = bounds.get() {
                        let left = f32::from(area.origin.x) + INSET;
                        let width = (f32::from(area.size.width) - 2. * INSET).max(1.);
                        s.work.tools.epub.quality.focus(w, cx);
                        s.drag = Some(Drag::EpubQuality(left, width));
                        s.epub_quality_slide(f32::from(e.position.x), left, width, cx);
                    }
                    cx.stop_propagation();
                }))
        } else { track.id("epub-quality-off") };
        let focus = t.quality.clone();
        let line = line.child(track)
            .child(label(format!("{value}%"), 12., interface::list_weight(650.), if active { c.accent } else { c.muted })
                .w(px(interface::size(12.) * 3.5)).text_right()).id("epub-quality-label")
            .when(active, |n| n.on_click(move |_, w, cx| focus.focus(w, cx)));
        explain(line, "품질을 낮추면 용량이 줄어들 수 있지만 이미지 선명도도 낮아질 수 있습니다.", c)
    }

    pub(super) fn epub_reset(&self, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        explain(button(square("RotateCcw", c), "epub-tab-reset", c, cx, |s, w, cx| {
            let t = &mut s.work.tools.epub;
            if let Some(item) = t.selected_mut() { item.settings = Settings::default(); }
            t.sync(w, cx);
            t.changed(cx);
        }), "이 책의 설정을 기본값으로 되돌리고 자료별 설정을 지웁니다.", c)
    }

    fn epub_modes(&self, item: &Book, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut controls = row().items_stretch().min_h(px(style::header_hit().max(28.))).w_full().flex_none().rounded(px(7.))
            .border_1().border_color(rgb(c.line)).overflow_hidden();
        for (i, (title, hint)) in [("공통 설정", "아래 공통 설정을 선택한 EPUB의 자료에 적용합니다. 자료별 설정은 적용하지 않습니다."),
            ("자료별 설정", "공통 설정을 기본으로, 자료별 최적화 여부와 이미지 품질·크기, 미사용 자료 삭제 여부를 조절합니다.")].into_iter().enumerate() {
            let selected = item.settings.general.manual == (i == 1);
            let ink = if selected { c.accent } else { c.muted };
            let radio = center().size(px(13.)).flex_none().rounded_full().border_1().border_color(rgb(ink))
                .when(selected, |n| n.child(div().size(px(7.)).rounded_full().bg(rgb(ink))));
            let mode = center().flex_1().min_w_0().py(px(4.)).px(px(5.)).gap(px(5.)).when(i == 1, |n| n.border_l_1().border_color(rgb(c.line)))
                .when(selected, |n| n.bg(rgb(c.tint))).child(radio).child(label(title, 12., 580., ink).min_w_0().text_center().whitespace_normal());
            controls = controls.child(explain(button(mode, ("epub-set-mode", i), c, cx,
                move |s, _, cx| s.work.tools.epub.mode(i == 1, cx)), hint, c));
        }
        controls
    }

    fn epub_presets(&self, item: &Book, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut controls = row().gap(px(6.)).w_full().flex_none().flex_wrap();
        for (i, &(title, hint)) in PRESETS.iter().enumerate() {
            let mut preset = Settings::default();
            preset.general.manual = item.settings.general.manual;
            preset.preset(i);
            let selected = preset == item.settings;
            let ink = if selected { c.accent } else { c.ink };
            let n = control(c).flex_grow(1.).flex_shrink_0().px(px(7.)).max_w_full()
                .when(i == 2, |n| n.child(icon("ImageOutline", 14., ink)))
                .when(selected, |n| n.border_color(rgb(c.tint)))
                .child(label(title, 12., 580., ink));
            let hint = format!("{} {}", interface::tr(hint), interface::tr("빠른 설정은 자료별 설정과 삭제 선택을 초기화합니다."));
            controls = controls.child(explain(self.epub_button(n, "epub-set-preset", Some(i), selected, cx,
                move |s, w, cx| s.work.tools.epub.preset(i, w, cx)), hint, c));
        }
        controls
    }

    fn epub_option(&self, item: &Book, index: usize, cx: &Context<Self>) -> Div {
        let c = self.c;
        let g = item.settings.general;
        let (title, checked, hint) = match index {
            0 => ("이미지 최적화", g.images, if g.images { "JPEG는 품질과 크기, PNG는 크기를 조절합니다. 비율·PNG 투명도를 유지하며 확대하지 않습니다." } else { "이미지 품질과 크기를 변경하지 않습니다. 미사용 이미지 삭제는 별도 설정입니다." }),
            1 => ("표지 이미지 제외", g.cover_excluded, "표지 이미지의 품질과 크기를 변경하지 않습니다."),
            2 => ("폰트 무손실 압축 (WOFF)", g.fonts, if g.fonts { "EPUB 3의 지원 가능한 TTF/OTF를 글자 삭제 없이 WOFF로 압축합니다. 난독화·암호화되거나 지원하지 않는 폰트는 변환하지 않습니다." } else { "WOFF로 변환하지 않습니다. 미사용 폰트 삭제는 별도 설정입니다." }),
            3 => ("ZIP 재압축", g.repack, if g.repack { "내용을 바꾸지 않고 EPUB 내부 파일을 다시 압축합니다. 더 작아질 때만 적용합니다." } else { "별도 ZIP 재압축을 하지 않습니다. 이미지·폰트 변환은 각 설정에 따라 적용합니다." }),
            i => (["미사용 이미지 삭제", "미사용 폰트 삭제", "미사용 음원 삭제"][i-4], g.remove[i-4], "참조가 없는 자료만 최적화 실행 시 삭제합니다. 표지·암호화 자료와 사용 여부가 불확실한 자료는 유지합니다."),
        };
        let enabled = (index != 1 || g.images) && (index < 4 || item.estimate.candidates[index - 4] != 0);
        let n = row().group("checkbox-label").min_w_0().gap(px(7.)).rounded(px(4.)).min_h(px(30.))
            .child(style::native_checkbox(interface::size(15.), checked, c).when(!enabled, |n| n.opacity(0.4)))
            .child(label(epub_label(title), 12., 540., if enabled { c.ink } else { c.muted }).min_w_0().whitespace_normal())
            .when(matches!(index, 0 | 2 | 3), |n| n.child(icon("CircleHelp", 12., c.muted)));
        if !enabled { return row().child(n); }
        row().child(explain(button(n, ("epub-set-option", index), c, cx,
            move |s, w, cx| s.work.tools.epub.option(index, w, cx)), hint, c))
    }

    pub(super) fn epub_number(&self, input: &Entity<TextInput>, resource: bool, quality: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let focused = self.work.tools.epub.number_focus == Some(input.entity_id());
        let size = interface::size(if resource { 11. } else { 12. });
        let id = input.entity_id();
        let spinner = self.number_stepper(input, style::leading(size, 1.45), focused, cx, move |s, up, w, cx| {
            let Some((target, _)) = s.work.tools.epub.focused_number(w, cx) else { return false; };
            if target.entity_id() != id || s.work_busy() { return false; }
            Self::step_epub_number(&target, quality, up, w, cx);
            true
        });
        field(c).group("number-input").flex_none().gap_0().bg(rgb(c.card))
            .px(px(if resource { 3. } else { 5. })).w(px(if resource { 59. } else { 82. }))
            .text_size(px(size))
            .when(resource, |n| n.h(px(interface::size(28.))).rounded(px(6.)))
            .when(focused, |n| n.shadow(vec![style::outline_ring(c.accent, 4.), style::outline_ring(c.card, 2.)]))
            .child(input.clone()).child(spinner)
    }

    fn epub_image_options(&self, item: &Book, data: &Analysis, cx: &Context<Self>) -> Div {
        let c = self.c;
        let g = item.settings.general;
        let fixed = data.fixed && !g.manual;
        let input = if g.images && !fixed {
            self.epub_number(&self.work.tools.epub.dimension, false, false, cx)
        } else {
            field(c).w(px(82.)).flex_none().justify_center().bg(rgb(c.panel))
                .child(label(if fixed { 0 } else { g.dimension }.to_string(), 12., 440., c.muted))
        };
        let dimension = row().min_h(px(control_height())).flex_wrap().justify_between().gap(px(8.))
            .child(label("이미지 최대 긴 변", 12., 400., c.ink))
            .child(row().gap(px(8.)).child(label("0 = 원본", 11., 400., c.muted)).child(input).child(label("px", 12., 400., c.ink)));
        let dimension = if g.images && !fixed {
            TextInput::label(&self.work.tools.epub.dimension, dimension, cx)
        } else { dimension.id("epub-long") };
        let hint = if fixed { "고정 레이아웃에서는 공통 설정이 원본 이미지 크기를 유지합니다." } else { "긴 변의 최대 크기: 256~8192 px. 0은 원본 크기를 유지합니다." };
        let image = col().gap(px(4.)).pl(px(22.)).pt(px(4.)).pb(px(2.)).child(self.epub_quality(item, cx))
            .child(explain(dimension, hint, c)).child(self.epub_option(item, 1, cx));
        col().flex_none().child(self.epub_option(item, 0, cx)).child(image.when(!g.images, |n| n.opacity(0.52)))
    }

    fn epub_removal(&self, item: &Book, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut options = col().gap(px(3.)).pt(px(7.)).mt(px(7.)).border_t_1().border_color(rgb(c.line));
        for i in [1, 0, 2] {
            let count = item.estimate.candidates[i];
            let mut summary = col().min_w_0().items_end().line_height(px(interface::size(11.) * 1.5));
            if count > 0 {
                let size = item.estimate.candidate_bytes[i];
                let chosen = item.estimate.remove[i];
                let available = interface::translated!("삭제 가능 {}개 · {}", number(count), bytes(size));
                let plan = interface::translated!("삭제 예정 {}개 · {}", number(chosen), bytes(item.estimate.bytes[i]));
                summary = summary.child(line(available, 11., 410., c.muted))
                    .child(line(plan, 11., 540., if chosen > 0 { c.danger } else { c.muted }));
            } else { summary = summary.child(line("삭제 후보 없음", 11., 420., c.muted)); }
            options = options.child(row().gap_x(px(6.)).gap_y(px(2.)).flex_wrap().justify_between()
                .child(self.epub_option(item, 4 + i, cx)).child(summary.flex_grow(1.)));
        }
        options.when(item.settings.general.manual, |n| n.child(
            label("자료별 삭제 설정이 종류별 삭제 선택보다 우선합니다.", 11., 400., c.muted).whitespace_normal().mt(px(5.))))
    }

    pub(super) fn epub_settings(&self, l: Layout, item: &Book, data: &Analysis, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.epub;
        let c = self.c;
        let mut area = layout::surface(c).min_w_0().overflow_hidden()
            .when(l.stacked, |n| n.flex_none().w_full())
            .when(l.tabs, |n| n.flex_1().min_h_0().rounded_t(px(0.)).border_t_0());
        if !l.tabs {
            area = area.child(row().px(px(l.inset)).gap(px(8.)).h(px(l.header())).flex_none()
                .border_b_1().border_color(rgb(c.line)).child(icon("SlidersHorizontal", 16., c.muted))
                .child(line("최적화 설정", 14., interface::list_weight(670.), c.ink)).child(grow()).child(self.epub_reset(cx)));
        }
        let split = (l.stacked || l.tabs) && l.left >= 700.;
        let gap = px(if l.short { 6. } else { 7. });
        let buttons = if split { row().items_start().gap(gap)
            .child(div().flex_1().child(self.epub_modes(item, cx)))
            .child(div().flex_1().child(self.epub_presets(item, cx))) }
            else { col().gap(gap).child(self.epub_modes(item, cx)).child(self.epub_presets(item, cx)) };
        let modified = !item.settings.resources.is_empty() || item.settings.general.remove.contains(&true);
        let ink = if modified { c.gold } else { c.muted };
        let text = row().gap(px(5.)).flex_none().items_start().child(icon("Info", 13., ink))
            .child(label("빠른 설정은 자료별 설정과 삭제 선택을 초기화합니다.", 11., 420., ink).flex_1().min_w_0().whitespace_normal());
        let image = self.epub_image_options(item, data, cx);
        let other = col().child(self.epub_option(item, 2, cx)).child(self.epub_option(item, 3, cx)).child(self.epub_removal(item, cx));
        let options = if split { row().gap(px(24.)).child(image.flex_1().min_w_0()).child(other.flex_1().min_w_0()) }
            else { col().child(image).child(other) };
        let content = col().gap(gap).px(px(l.inset)).py(px(11.)).child(buttons.flex_none()).child(text).child(options.flex_none());
        area = if l.stacked { area.child(content) } else {
            area.child(self.scroll_region(content.when(t.settings.max_offset().y > px(0.), |n| n.pr(px(l.inset + 10.))).id("epub-settings").size_full().overflow_y_scroll(), &t.settings, 41, cx))
        };
        let apply = control(c).w_full().child(icon("Copy", 14., c.muted)).child(line("체크한 파일에 설정 적용", 12., 570., c.ink));
        let copy = if t.checked > usize::from(item.checked) {
            explain(self.epub_button(apply, "compact-copy", None, false, cx, |s, _, cx| {
                s.work.tools.epub.copy(cx);
                s.message("체크한 파일에 공통 설정을 적용했습니다.", cx);
            }), "공통 설정만 복사합니다. 자료별 설정은 각 책에 유지합니다.", c)
        } else {
            explain(apply.opacity(0.48).id("epub-copy-off"), "설정을 적용할 다른 책을 체크하세요.", c)
        };
        area.child(row().px(px(l.inset)).py(px(10.)).flex_none().border_t_1().border_color(rgb(c.line)).child(copy))
    }
}
