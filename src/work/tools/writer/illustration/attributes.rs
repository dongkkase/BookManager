use super::*;

const NO_IMAGE: &str = "편집할 이미지를 선택해 주세요.";

// Sidebar fields save immediately. These two dialogs edit a separate draft
// until Apply and keep the original selection for a single undo operation.
pub(in crate::work::tools::writer) struct Attributes {
    target: Option<Selected>,
    alt: Entity<TextInput>,
    height: f32,
    decorative: bool,
    check: FocusHandle,
    width: Entity<TextInput>,
    pub(in crate::work::tools::writer) slider: FocusHandle,
    pub(in crate::work::tools::writer) pixels: bool,
    last_valid: f64,
    error: bool,
}

impl Attributes {
    #[cfg(feature = "visual-checks")]
    pub(in crate::work::tools::writer) fn report(&self, w: &Window, cx: &App) -> serde_json::Value {
        json!({
            "altFocus": self.alt.focus_handle(cx).is_focused(w), "altChars": self.alt.read(cx).content.chars().count(),
            "checkFocus": self.check.is_focused(w), "decorative": self.decorative,
            "widthFocus": self.width.focus_handle(cx).is_focused(w), "width": self.value(cx),
            "sliderFocus": self.slider.is_focused(w), "pixels": self.pixels,
        })
    }

    pub(super) fn new(cx: &mut Context<Desk>) -> Self {
        let alt = cx.new(|cx| {
            let mut field = TextInput::new("", cx);
            field.max_length = Some(2000);
            field
        });
        let width = cx.new(TextInput::decimal);
        cx.observe(&width, |s, _, cx| {
            if s.menu != Menu::Writer || s.studio().dialog != Dialog::ImageSize { return; }
            let draft = &mut s.studio_mut().illustration.attributes;
            if let Some(value) = draft.value(cx) { draft.last_valid = value; }
            cx.notify();
        }).detach();
        Self {
            target: None, alt, height: 0., decorative: false, check: cx.focus_handle().tab_stop(true),
            width, slider: cx.focus_handle().tab_stop(true), pixels: false, last_valid: 100., error: false,
        }
    }

    pub(in crate::work::tools::writer) fn clear(&mut self) {
        self.target = None;
        self.error = false;
    }

    pub(in crate::work::tools::writer) fn focus(&self, dialog: Dialog, w: &mut Window, cx: &mut App) {
        if dialog == Dialog::ImageSize { self.width.focus_handle(cx).focus(w, cx); }
        else if self.decorative { self.check.focus(w, cx); }
        else { self.alt.focus_handle(cx).focus(w, cx); }
    }

    pub(in crate::work::tools::writer) fn resize(&mut self, height: f32, cx: &mut Context<Desk>) {
        self.height = height;
        self.alt.update(cx, |v, cx| v.textarea(height - 2., interface::size(13.) * 1.55, cx));
    }

    fn max_width(&self) -> f64 { if self.pixels { 8192. } else { 100. } }

    fn value(&self, cx: &App) -> Option<f64> {
        self.width.read(cx).content.trim().parse::<f64>().ok().filter(|n| (1.0..=self.max_width()).contains(n))
    }

    fn set_width(&self, width: f64, w: &mut Window, cx: &mut App) -> bool {
        let value = width.clamp(1., self.max_width());
        if self.value(cx) == Some(value) { return false; }
        self.width.update(cx, |v, cx| v.set_step(&value.to_string(), w, cx));
        true
    }

    pub(in crate::work::tools::writer) fn convert(&mut self, pixels: bool, paper: f64, w: &mut Window, cx: &mut App) {
        if pixels == self.pixels { return; }
        let width = illustration::convert_width(self.value(cx).unwrap_or(self.last_valid), self.pixels, pixels, paper);
        self.pixels = pixels;
        self.last_valid = width;
        self.set_width(width, w, cx);
    }

    fn step(&self, up: bool, w: &mut Window, cx: &mut App) -> bool {
        let value = self.width.read(cx).content.parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or_default();
        self.set_width(value + if up { 1. } else { -1. }, w, cx)
    }
}

impl Desk {
    pub(in crate::work::tools::writer) fn open_image_attributes(&mut self, alt: bool, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.studio_mut();
        let Some(s) = &t.session else { return; };
        let row = s.flow.row(t.body.read(cx).range().start);
        if row.node.kind != "image" { self.message(NO_IMAGE, cx); return; }
        let draft = &mut t.illustration.attributes;
        draft.target = Some(Selected {
            owner: s.work.id.clone(), chapter: s.current().id.clone(), path: row.path.clone(), node: row.node.clone(),
        });
        draft.error = false;
        let dialog = if alt {
            draft.decorative = row.node.attrs["decorative"] == true;
            draft.resize(4. * interface::size(13.) * 1.55 + 2., cx);
            draft.alt.update(cx, |v, cx| v.set(row.node.attr("alt"), w, cx));
            Dialog::ImageAlt
        } else {
            draft.pixels = row.node.attr("widthUnit") == "px";
            draft.last_valid = row.node.attrs["width"].as_f64().unwrap_or(100.);
            draft.width.update(cx, |v, cx| v.set(&draft.last_valid.to_string(), w, cx));
            Dialog::ImageSize
        };
        self.writer_prompt(dialog, w, cx);
    }

    pub(in crate::work::tools::writer) fn image_attributes_valid(&self, cx: &App) -> bool {
        let t = self.studio();
        t.dialog != Dialog::ImageSize || t.illustration.attributes.value(cx).is_some()
    }

    pub(in crate::work::tools::writer) fn apply_image_attributes(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.studio();
        let draft = &t.illustration.attributes;
        let current = t.session.as_ref().zip(draft.target.as_ref()).is_some_and(|(s, target)| {
            target.matches(s) && s.flow.row(t.body.read(cx).range().start).path == target.path
        });
        if !current {
            self.studio_mut().illustration.attributes.error = true;
            cx.notify();
            return;
        }
        let change = if t.dialog == Dialog::ImageAlt {
            let field = draft.alt.read(cx);
            if field.marked_range.is_some() { return; }
            Change::Description { alt: field.content.to_string(), decorative: draft.decorative }
        } else {
            if draft.width.read(cx).marked_range.is_some() { return; }
            let Some(width) = draft.value(cx) else { return; };
            Change::Width(width, draft.pixels)
        };
        self.image_setting(change, w, cx);
        if self.menu != Menu::Writer { self.studio_mut().illustration.attributes.clear(); }
    }

    pub(in crate::work::tools::writer) fn slide_image_width(&self, fraction: f32, w: &mut Window, cx: &mut Context<Self>) {
        if self.menu != Menu::Writer || self.studio().dialog != Dialog::ImageSize { return; }
        let draft = &self.studio().illustration.attributes;
        draft.set_width((1. + f64::from(fraction) * (draft.max_width() - 1.)).round(), w, cx);
    }

    pub(in crate::work::tools::writer) fn image_attributes_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let t = self.studio();
        if !matches!(t.dialog, Dialog::ImageAlt | Dialog::ImageSize) { return false; }
        let draft = &t.illustration.attributes;
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        if t.dialog == Dialog::ImageAlt && draft.alt.focus_handle(cx).is_focused(w) {
            if draft.alt.read(cx).marked_range.is_some() { return true; }
            if mods.control || mods.platform { return false; }
            match key {
                "enter" => draft.alt.update(cx, |v, cx| v.newline(w, cx)),
                "up" | "down" => draft.alt.update(cx, |v, cx| v.vertical(key == "down", mods.shift, w, cx)),
                _ => return false,
            }
        } else if t.dialog == Dialog::ImageSize && !mods.modified() {
            if draft.slider.is_focused(w) {
                let width = draft.value(cx).unwrap_or(draft.last_valid).round();
                let step = ((draft.max_width() - 1.) / 10.).round();
                let next = match key {
                    "up" | "right" => width + 1.,
                    "down" | "left" => width - 1.,
                    "pageup" => width + step,
                    "pagedown" => width - step,
                    "home" => 1.,
                    "end" => draft.max_width(),
                    _ => return false,
                };
                draft.set_width(next, w, cx);
            } else if draft.width.focus_handle(cx).is_focused(w) {
                if draft.width.read(cx).marked_range.is_some() { return true; }
                match key {
                    "up" | "down" => { draft.step(key == "up", w, cx); }
                    "enter" => { if !e.is_held { self.apply_image_attributes(w, cx); } }
                    _ => return false,
                }
            } else { return false; }
        } else { return false; }
        cx.stop_propagation();
        cx.notify();
        true
    }

    pub(in crate::work::tools::writer) fn image_attributes_dialog(&self, w: &Window, cx: &Context<Self>) -> Div {
        let t = self.studio();
        let draft = &t.illustration.attributes;
        let c = self.c;
        let caption = |name| label(name, 12., 550., c.muted).line_height(px((interface::size(12.) * 1.44).round()));
        let hint = |name, ink| label(name, 11., 400., ink).w_full().whitespace_normal().line_height(px(interface::size(11.) * 1.7));
        let frame = || row().px(px(11.)).rounded(px(7.)).border_1().border_color(rgb(c.edge))
            .bg(rgb(c.card)).text_size(px(interface::size(13.)));
        let mut body = col().w_full().gap(px(13.)).p(px(self.writer_insets().0));
        if t.dialog == Dialog::ImageAlt {
            let height = draft.height;
            let field = frame().relative().w_full().h(px(height));
            let field = if draft.decorative {
                field.bg(rgb(c.soft)).child(div().w_full().h_full().overflow_hidden()
                    .child(label(draft.alt.read(cx).content.clone(), 13., 400., c.muted)
                        .w_full().whitespace_normal().line_height(px(interface::size(13.) * 1.55))))
            } else {
                field.child(draft.alt.clone())
                    .when(draft.alt.focus_handle(cx).is_focused(w), |n| n.shadow(style::choice_ring(c, false, true)))
                    .child(crate::controls::textarea_grip(c, move |y| crate::Drag::WriterNote(y, height), cx))
            };
            let caption = caption("대체 텍스트");
            let caption = if draft.decorative { caption.id("decorative-alt-label") }
                else { TextInput::label(&draft.alt, caption, cx) };
            let toggle = row().group("checkbox-label").gap(px(7.)).w_full().rounded(px(4.))
                .child(style::native_checkbox(interface::size(15.).max(15.), draft.decorative, c))
                .child(label("장식 이미지", 11., 400., c.ink).line_height(px(inspector::inspector_step())));
            let toggle = keyboard::click_with_focus(toggle, "image-attribute-decor".into(), Some(&draft.check), cx, |s, _, cx| {
                let draft = &mut s.studio_mut().illustration.attributes;
                draft.decorative = !draft.decorative;
                cx.notify();
            });
            keyboard::checked(draft.decorative);
            body = body.child(col().w_full().gap(px(7.)).child(caption).child(field)).child(toggle);
        } else {
            let value = draft.value(cx);
            let fraction = ((value.unwrap_or(draft.last_valid).round() - 1.) / (draft.max_width() - 1.)) as f32;
            let focused = draft.width.focus_handle(cx).is_focused(w);
            let spin = self.number_stepper(&draft.width, style::leading(interface::size(13.), 1.4), focused, cx, |s, up, w, cx| {
                if s.menu != Menu::Writer || s.studio().dialog != Dialog::ImageSize { return false; }
                s.studio().illustration.attributes.step(up, w, cx)
            });
            let number = frame().w(px(85.)).flex_none().h(px(self.writer_insets().2.max(interface::size(13.) * 1.4 + 2.)))
                .group("number-input").when(focused, |n| n.shadow(style::choice_ring(c, false, true)))
                .when(value.is_none(), |n| n.border_color(rgb(c.danger)))
                .child(draft.width.clone()).child(spin);
            let controls = row().w_full().gap(px(12.))
                .child(self.inspector_range(IMAGE_SIZE_SLIDER, "", fraction, None, cx))
                .child(number).child(div().w(px(65.)).flex_none().child(self.writer_select(false, true, cx)));
            let mut group = col().w_full().gap(px(7.)).child(caption("이미지 표시 너비")).child(controls);
            if value.is_none() {
                let message = if draft.pixels { "이미지 너비를 1~8192px 사이로 입력해 주세요." }
                    else { "이미지 너비를 1~100% 사이로 입력해 주세요." };
                group = group.child(hint(message, c.danger));
            }
            body = body.child(group).child(hint("%는 본문 너비에 대한 비율, px는 고정 너비입니다. 높이는 비율에 맞춰 조절하며 본문보다 큰 이미지는 줄여 표시합니다.", c.muted));
        }
        if draft.error { body = body.child(hint(NO_IMAGE, c.danger)); }
        body
    }
}
