use super::*;
use options::Pane;
use pointer::Target;

fn ellipse(color: u32, offset: f32) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, _, window, _| {
        let w = f32::from(bounds.size.width) * 0.5 + offset;
        let h = f32::from(bounds.size.height) * 0.5 + offset;
        let mut line = PathBuilder::stroke(px(1.));
        for i in 0..96 {
            let (dy, dx) = (std::f32::consts::TAU * i as f32 / 96.).sin_cos();
            let p = bounds.center() + point(px(dx * w), px(dy * h));
            if i == 0 { line.move_to(p); } else { line.line_to(p); }
        }
        line.close();
        if let Ok(path) = line.build() { window.paint_path(path, rgb(color)); }
    }).absolute().size_full().left_0().top_0()
}

impl Pane<'_, '_> {
    fn crop_handle(&self, hit: Div, target: Target, cursor: CursorStyle, width: f32, height: f32) -> Div {
        // The handle extends into the padding when the initial crop is full.
        // Listen on its whole hit area, including the half outside the image.
        let anchor = self.editor.stage.clone();
        hit.cursor(cursor).on_mouse_down(MouseButton::Left, self.cx.listener(move |s, e: &MouseDownEvent, w, cx| {
            s.image_press(&anchor, e.position, target, w, cx);
        })).child(div().w(px(width)).h(px(height)).rounded_full()
            .bg(rgb(0xffffff)).border_1().border_color(rgb(0x202628)))
    }

    fn selection(&self, area: Area, (width, height): (f32, f32), mask: Option<usize>) -> Div {
        let v = self.editor;
        let active = mask.is_none() || mask == v.selected;
        let selected = mask.is_some() && active;
        let color = if selected { 0xa8d9ba } else { 0xffffff };
        let (x, y, w, h) = (area.x * width, area.y * height, area.w * width, area.h * height);
        let mut rect = div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h)).cursor_move();
        if mask.is_some_and(|i| v.recipe.masks[i].ellipse) {
            if selected { rect = rect.child(ellipse(0x2d5e40, 0.5)); }
            rect = rect.child(ellipse(color, -0.5));
        } else {
            if selected {
                rect = rect.child(div().absolute().inset(px(-1.)).border_1().border_color(rgb(0x2d5e40)));
            }
            rect = rect.child(div().absolute().inset_0().border_1().border_color(rgb(color)));
        }
        if mask.is_none() {
            for value in [0.33, 0.66] {
                rect = rect.child(div().absolute().left(relative(value)).top_0().w(px(1.)).h_full().bg(rgba(0xffffff70)))
                    .child(div().absolute().top(relative(value)).left_0().h(px(1.)).w_full().bg(rgba(0xffffff70)));
            }
        }
        // Leave a separate hit area between corners even for a thin crop
        // or a very narrow image shown at fit-to-window scale.
        let (rx, ry) = ((w * 0.28).min(9.), (h * 0.28).min(9.));
        if mask.is_none() {
            for right in [false, true] {
                let hit = center().absolute().left(px(if right { w } else { 0. } - rx)).top(px(ry))
                    .w(px(2. * rx)).h(px(h - 2. * ry));
                rect = rect.child(self.crop_handle(hit, Target::Width { right }, CursorStyle::ResizeLeftRight,
                    7f32.min(2. * rx), (h - 2. * ry - 2.).clamp(1., 20.)));
            }
            for bottom in [false, true] {
                let hit = center().absolute().top(px(if bottom { h } else { 0. } - ry)).left(px(rx))
                    .h(px(2. * ry)).w(px(w - 2. * rx));
                rect = rect.child(self.crop_handle(hit, Target::Height { bottom }, CursorStyle::ResizeUpDown,
                    (w - 2. * rx - 2.).clamp(1., 20.), 7f32.min(2. * ry)));
            }
        }
        if active {
            for (right, bottom) in [(false, false), (true, false), (false, true), (true, true)] {
                let cursor = if right == bottom { CursorStyle::ResizeUpLeftDownRight } else { CursorStyle::ResizeUpRightDownLeft };
                let (x, y) = (if right { w } else { 0. }, if bottom { h } else { 0. });
                if mask.is_none() {
                    let hit = center().absolute().left(px(x - rx)).top(px(y - ry)).w(px(2. * rx)).h(px(2. * ry));
                    let diameter = 10f32.min(2. * rx).min(2. * ry);
                    rect = rect.child(self.crop_handle(hit, Target::Corner { right, bottom }, cursor, diameter, diameter));
                } else {
                    rect = rect.child(div().absolute().left(px(x - 5.)).top(px(y - 5.)).size(px(10.))
                        .rounded_full().cursor(cursor).bg(rgb(0xffffff)).border_1().border_color(rgb(0x202628)));
                }
            }
        }
        if let Some(i) = mask {
            let x = center().size(px(19.)).rounded(px(3.)).bg(rgb(0xffffff)).child(icon("X", 13., 0x171b1d));
            rect = rect.child(div().absolute().top(px(-18.)).right_0()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(self.control(x, Control::Button(Action::RemoveAt(i)), true)));
        }
        rect
    }

    fn stage(&self, (width, height): (f32, f32)) -> Div {
        let v = self.editor;
        let (x, y) = v.dimensions();
        let scale = ((width - 32.) / x as f32).min((height - 32.) / y as f32).min(1.);
        let (w, h) = ((x as f32 * scale).round().max(1.), (y as f32 * scale).round().max(1.));
        let mut picture = div().relative().flex_none().w(px(w)).h(px(h));
        if let Some(image) = &v.image {
            picture = picture.child(img(image.clone()).absolute().size_full().object_fit(ObjectFit::Contain));
        }
        let hitbox = v.stage.clone();
        picture = picture.child(canvas(move |bounds, _, _| hitbox.set(Some(bounds)), |_, _, _, _| {}).absolute().size_full());
        if !v.original && matches!(v.page, Page::Crop | Page::Masks) && v.image.is_some() && !v.editing {
            let anchor = v.stage.clone();
            picture = picture
                .cursor_crosshair().on_mouse_down(MouseButton::Left, self.cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                    s.image_press(&anchor, e.position, Target::Canvas, w, cx);
                }));
            let r = v.recipe.crop;
            if v.page == Page::Crop {
                let (x, y, cw, ch) = (r.x * w, r.y * h, r.w * w, r.h * h);
                // Shade the padding too. The stage clips the four strips at its rounded edge.
                for (left, top, sw, sh) in [
                    (-width, y - height, width * 3., height), (-width, y + ch, width * 3., height),
                    (x - width, y, width, ch), (x + cw, y, width, ch),
                ] {
                    picture = picture.child(div().absolute().left(px(left)).top(px(top)).w(px(sw)).h(px(sh)).bg(rgba(0x00000088)));
                }
                picture = picture.child(self.selection(r, (w, h), None));
            } else {
                for (i, mask) in v.recipe.masks.iter().enumerate() {
                    picture = picture.child(self.selection(mask.area.projected(r), (w, h), Some(i)));
                }
            }
        }
        center().w_full().min_h_0().flex_1().overflow_hidden().rounded(px(5.)).bg(rgb(0x161b1e)).child(picture)
    }

    fn preview(&self, width: f32, height: f32) -> Div {
        let v = self.editor;
        let c = self.c;
        let (w, h) = v.recipe.size;
        let compare = self.action("원본 보기", Some("Eye")).px(px(11.));
        let header = row().w_full().flex_none().mb(px(10.)).gap(px(8.))
            .child(self.control(compare, Control::Button(Action::Compare), true)).child(grow())
            .child(line(format!("{} · {w} × {h} px", interface::tr("결과 크기")), 11., 450., c.muted));
        let status = if v.invalid { "이미지 크기는 한 변 8,192px, 전체 3,200만 화소 이하여야 합니다." }
            else if !v.message.is_empty() { &v.message }
            else if v.image.is_none() { "이미지를 준비하는 중…" }
            else if v.waiting() { "미리보기 갱신 중…" }
            else { "" };
        let bar = interface::row_height(24.);
        let color = if v.invalid || !v.message.is_empty() { c.danger } else { c.muted };
        col().flex_1().h_full().min_w_0().child(header)
            .child(self.stage((width, height - Pane::action_height() - 10. - bar)))
            .child(div().h(px(bar)).pt(px(7.)).flex_none().child(line(status.to_owned(), 11., 440., color)))
    }
    fn footer(&self, padding: f32, height: f32) -> Div {
        let c = self.c;
        let v = self.editor;
        let title = v.apply_hint();
        let mut bar = row().w_full().flex_none().h(px(height)).gap(px(8.)).px(px(padding)).border_t_1().border_color(rgb(c.line))
            .child(label(title, 11., 400., c.muted).whitespace_normal().line_height(px(interface::size(11.) * 1.5)).flex_1().min_w_0());
        for (name, glyph, key) in [
            ("모두 재설정", Some("RotateCcw"), Control::Button(Action::Reset)),
            ("취소", None, Control::Cancel), ("적용", Some("Check"), Control::Apply),
        ] {
            let primary = key == Control::Apply;
            let ink = if primary { c.button } else { c.ink };
            let button = center().gap(px(6.)).px(px(13.)).h(px(footer_button_height())).rounded(px(9.))
                .border_1().border_color(rgb(if primary { c.accent } else { c.line }))
                .when(primary, |n| n.bg(rgb(c.accent)))
                .children(glyph.map(|name| icon(name, 15., ink)))
                .child(label(name, 13., if primary { 650. } else { 400. }, ink));
            bar = bar.child(self.control(button, key, !primary || (v.image.is_some() && !v.invalid)));
        }
        bar
    }
}

fn footer_button_height() -> f32 {
    (interface::size(13.) * 1.4 + 14.).max(36.)
}

impl Editor {
    fn apply_hint(&self) -> &'static str {
        if matches!(self.return_to, Menu::AuthorEdit(_)) { "편집을 적용한 뒤 이 사진 사용을 눌러 저장하세요." }
        else if self.output.png_only { "원본을 유지하고 편집한 이미지를 새 자료로 추가합니다." }
        else { "편집 결과를 새 표지에 반영합니다. 책에 적용하려면 표지 저장을 누르세요. 최대 16MiB까지 사용할 수 있습니다." }
    }
}

struct Layout {
    width: f32, height: f32, compact: bool, padding: f32, available: f32,
    head: f32, tabs_h: f32, footer: f32, remaining: f32, field_w: f32,
}

impl Desk {
    fn picture_layout(&self, editor: &Editor, w: &Window) -> Layout {
        let compact = self.height <= 650. || self.width <= 700.;
        let (width, height) = ((self.width - 32.).min(1120.), (self.height - 32.).min(820.));
        let padding = if compact { 14. } else { 22. };
        let available = width - 2. * padding - 2.;
        let edge = if compact { 21. } else { 33. };
        let head = edge + (interface::size(18.) * 1.4).max(32.);
        let tabs_h = (interface::size(11.) * 1.45 + 12.).max(32.);
        let mut content = footer_button_height();
        if available < interface::size(920.) {
            let buttons = [("모두 재설정", 400.), ("취소", 400.), ("적용", 650.)]
                .into_iter().map(|(name, weight)| caption_width(w, name, 13., weight)).sum::<f32>();
            let space = (available - buttons - 3. * (28. + 8.) - 2. * 21.).max(180.);
            let lines = Lettering::workspace(11., 400., self.c.muted)
                .wrap_lines(interface::tr(editor.apply_hint()), px(space), None, w);
            content = content.max(lines.len() as f32 * interface::size(11.) * 1.5 + 12.);
        }
        let footer = (if compact { 21. } else { 29. }) + content;
        let remaining = height - 2. - head - footer - tabs_h - 12. - padding * 2.;
        let field_w = if width < 729. { 175. } else { 247. };
        Layout { width, height, compact, head, padding, available, tabs_h, footer, remaining, field_w }
    }

    pub(super) fn preview_limit(&self, w: &Window, editor: &Editor) -> u32 {
        let dimensions = editor.dimensions();
        let layout = self.picture_layout(editor, w);
        let width = layout.available - layout.field_w - 31. - 32.;
        let height = layout.remaining - Pane::action_height() - 10. - interface::row_height(24.) - 32.;
        let (x, y) = dimensions;
        let scale = (width / x as f32).min(height / y as f32).min(1.);
        (x.max(y) as f32 * scale * w.scale_factor()).round().clamp(1., 1000.) as u32
    }

    pub(crate) fn image_scroll(&self) -> ScrollHandle {
        self.work.imaging.as_ref().map_or_else(ScrollHandle::new, |v| v.scroll.clone())
    }

    fn image_tabs(&self, pane: &Pane, available: f32, height: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let v = pane.editor;
        let mut tabs = row().h(px(height)).w_full().flex_none().border_b_1().border_color(rgb(c.line));
        for (i, (page, name)) in PAGES.into_iter().enumerate() {
            let selected = v.page == page;
            let button = crate::shell::BarButton::ImageTab(i);
            let amount = self.bar_hover.amount(button);
            let color = mix(if selected { c.accent } else { c.muted }, c.ink, amount);
            let node = center().w(px((available / 5.).min(160.))).h(px(height)).rounded_t(px(6.))
                .bg(rgb(mix(c.card, c.hover, amount))).mb(px(-1.))
                .border_b(px(2.)).border_color(if selected { rgb(c.accent) } else { rgba(0) })
                .child(line(name, 11., 400., color));
            if v.editing { tabs = tabs.child(node.opacity(0.43)); continue; }
            let target = Control::Button(Action::Show(page));
            let node = click(v.nav.track(target, node, c), ("image-tab", i), cx, move |s, w, cx| {
                s.activate_picture(target, false, w, cx);
            });
            tabs = tabs.child(self.bar_button(node, button, cx));
        }
        tabs
    }

    pub(crate) fn image_dialog(&self, w: &Window, cx: &Context<Self>) -> Div {
        let Some(v) = &self.work.imaging else { return div(); };
        v.nav.stops.borrow_mut().clear();
        let c = self.c;
        let Layout { width, height, compact, head, padding, available, tabs_h, footer, remaining, field_w } = self.picture_layout(v, w);
        let gutter = if v.scroll.max_offset().y > px(0.) { 10. } else { 0. };
        let pane = Pane { desk: self, editor: v, c, cx, width: field_w - gutter, compact };
        let dismiss = center().size(px(32.)).rounded(px(7.));
        let header = row().w_full().flex_none().h(px(head)).px(px(padding)).border_b_1().border_color(rgb(c.line))
            .child(label("이미지 편집", 18., 680., c.ink)).child(grow()).child(pane.control(dismiss, Control::Dismiss, true));
        let tabs = self.image_tabs(&pane, available, tabs_h, cx);
        let options = div().id(("image-options", v.page as usize)).size_full().overflow_y_scroll()
            .py(px(7.)).pl(px(7.)).pr(px(14.)).child(pane.options());
        let panel = col().ml(px(-7.)).w(px(field_w + 22.)).h_full().flex_none().border_r_1().border_color(rgb(c.line))
            .child(self.scroll_region(options, &v.scroll, 52, cx).h_full());
        let body = col().w_full().flex_1().min_h_0().p(px(padding)).gap(px(12.)).child(tabs)
            .child(row().w_full().flex_1().min_h_0().items_stretch().gap(px(16.)).child(panel)
                .child(pane.preview(available - field_w - 31., remaining)));
        let shadows = crate::style::dialog_shadow();
        let dialog = col().w(px(width)).h(px(height)).rounded(px(16.)).bg(rgb(c.card))
            .border_1().border_color(rgb(c.line)).overflow_hidden().shadow(shadows)
            .child(header).child(body).child(pane.footer(padding, footer));
        center().absolute().size_full().top_0().left_0().occlude()
            .child(crate::style::backdrop(rgba(0), 3.)).child(dialog)
            .on_mouse_move(cx.listener(Self::image_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::image_release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::image_release))
    }
}
