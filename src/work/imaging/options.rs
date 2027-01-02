use super::*;
use pointer::Anchor;
use recipe::{BORDERS, FILTERS};

pub(super) struct Pane<'a, 'b> {
    pub editor: &'a Editor,
    pub desk: &'a Desk,
    pub c: Colors,
    pub cx: &'a Context<'b, Desk>,
    pub width: f32,
    pub compact: bool,
}

impl Pane<'_, '_> {
    pub fn control(&self, node: Div, key: Control, enabled: bool) -> Div {
        use self::Action::*;
        let c = self.c;
        let v = self.editor;
        let wrap = div().min_w_0().flex_none();
        let id = v.nav.stops.borrow().len();
        let hover = shell::BarButton::Context(Menu::ImageEditor, PAGES[v.page as usize].1, id);
        let amount = if enabled && !v.editing { self.desk.bar_hover.amount(hover) } else { 0. };
        let node = match key {
            Control::Dismiss => node.bg(rgb(mix(c.card, c.hover, amount)))
                .child(icon("X", 17., mix(c.muted, c.ink, amount))),
            Control::Apply => node.bg(rgb(mix(c.accent, c.ink, 0.14 * amount))),
            Control::Button(Filter(_) | Border(_) | RemoveAt(_) | Palette | Color(_)) => node,
            _ => {
                let pressed = match key {
                    Control::Button(Ratio(i)) => v.ratio == i,
                    Control::Button(Select(i)) => v.selected == Some(i),
                    Control::Button(Blur(value)) => v.template.blur == value,
                    Control::Button(Ellipse(value)) => v.template.ellipse == value,
                    Control::Button(Adjust(value)) => v.adjustments == value,
                    Control::Button(Compare) => v.original,
                    _ => false,
                };
                node.border_color(rgb(if pressed { c.accent } else { c.line }))
                    .bg(rgb(if pressed { c.tint } else { mix(c.card, c.tint, amount) }))
            }
        };
        if !enabled || v.editing { return wrap.child(node.opacity(0.43)); }
        let button = v.nav.track(key, node, c);
        let button = click(button, ("image-command", id), self.cx, move |s, w, cx| s.activate_picture(key, false, w, cx));
        let button = self.desk.bar_button(button, hover, self.cx);
        wrap.child(if key == Control::Dismiss { style::title_hint(button, "닫기 (Esc)", c) } else { button })
    }

    pub fn action(&self, title: impl interface::Caption, glyph: Option<&'static str>) -> Div {
        let c = self.c;
        center().gap(px(5.)).rounded(px(6.)).border_1().h(px(Self::action_height()))
            .children(glyph.map(|name| match name {
                "ArrowUpDown" => icon("ArrowLeftRight", 14., c.ink)
                    .with_transformation(Transformation::rotate(radians(std::f32::consts::FRAC_PI_2))),
                "Eye" | "RotateCcw" => icon(name, 15., c.ink),
                _ => icon(name, 14., c.ink),
            })).child(line(title, 11., 400., c.ink))
    }

    pub(super) fn action_height() -> f32 {
        ((interface::size(11.) * 1.44).round() + 14.).max(32.)
    }

    fn text(&self, text: &'static str) -> Div {
        label(text, 11., 400., self.c.muted).line_height(px(interface::size(11.) * 1.7))
            .w_full().whitespace_normal().flex_none()
    }

    fn field(&self, i: usize, name: &str, width: f32) -> Div {
        let c = self.c;
        let focus = self.editor.nav.focus == Some(Control::Field(i));
        let node = col().gap(px(7.)).w(px(width)).flex_none()
            .child(line(name.to_owned(), 12., 550., c.muted))
            .child(row().h(px(if self.compact { 34. } else { 38. }))
                .w_full().relative().px(px(11.)).border_1().border_color(rgb(if focus { c.accent } else { c.edge }))
                .rounded(px(7.)).bg(rgb(c.card)).child(self.editor.fields[i].clone())
                .when(focus, |n| n.child(div().absolute().inset(px(-5.)).rounded(px(11.)).border_2().border_color(rgb(c.accent)))));
        let input = self.editor.nav.track(Control::Field(i), node, c).id(("image-field", i)).cursor_text()
            .on_mouse_down(MouseButton::Left, self.cx.listener(move |s, _, w, cx| s.focus_picture(Control::Field(i), false, w, cx)));
        div().flex_none().w(px(width)).child(input)
    }

    fn numbers(&self, crop: bool) -> Div {
        let labels = if crop { ["가로 위치 (%)", "세로 위치 (%)", "자르기 너비 (%)", "자르기 높이 (%)"] }
            else { ["영역 가로 위치 (%)", "영역 세로 위치 (%)", "영역 너비 (%)", "영역 높이 (%)"] };
        let w = (self.width - 8.) / 2.;
        let mut numbers = col().w_full().gap(px(8.)).flex_none();
        for i in [0, 2] {
            numbers = numbers.child(row().gap(px(8.)).w_full().child(self.field(3 + i, labels[i], w))
                .child(self.field(4 + i, labels[i + 1], w)));
        }
        numbers
    }

    fn pair(&self, labels: [(&str, Action); 2]) -> Div {
        let mut group = row().gap(px(5.)).w_full().flex_none();
        let width = px((self.width - 5.) / 2.);
        for (text, action) in labels {
            let button = self.action(text.to_owned(), None).w(width);
            group = group.child(self.control(button, Control::Button(action), true));
        }
        group
    }

    fn slider(&self, i: usize, name: &str) -> Div {
        let (value, min, max) = self.editor.slider(i);
        let c = self.c;
        let ratio = (value - min) as f32 / (max - min) as f32;
        let anchor = Anchor::default();
        let cell = anchor.clone();
        let pressed = self.editor.slider_pressed(i);
        let range = style::inset_slider(c, ratio, pressed, ("image-thumb", i), 12.,
            move |bounds| cell.set(Some(bounds)));
        let key = Control::Slider(i);
        let focused = self.editor.nav.focus == Some(key);
        let track = center().w_full().flex_none().h(px(34.)).rounded(px(4.)).border_1()
            .border_color(rgb(if focused { c.accent } else { c.line })).bg(rgb(c.card))
            .child(range.w_full()).cursor_default();
        let track = self.editor.nav.track(key, track, c).id(("image-range", i))
            .on_hover(self.cx.listener(|_, _, _, cx| cx.notify()))
            .on_mouse_down(MouseButton::Left, self.cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                s.image_press(&anchor, e.position, pointer::Target::Slider(i, min, max), w, cx);
            }));
        let line = row().w_full().child(label(name.to_owned(), 12., 400., c.ink)).child(grow())
            .child(label(value.to_string(), 12., 400., c.muted));
        col().w_full().flex_none().gap(px(10.)).child(line).child(track)
    }

    fn presets(&self, frame: bool) -> Div {
        let v = self.editor;
        let c = self.c;
        let mut grid = row().flex_none().items_start().w_full().flex_wrap().gap(px(10.));
        let width = ((self.width - 10.) / 2.).floor();
        for i in 0..if frame { BORDERS.len() } else { FILTERS.len() } {
            let (text, selected, action) = if frame { (BORDERS[i], v.recipe.border == i, Action::Border(i)) }
                else { (FILTERS[i].0, v.recipe.filter == i, Action::Filter(i)) };
            let art = v.samples.as_ref().map_or_else(|| div().w_full().h(px(64.)).bg(rgb(c.panel)), |s| s.sample(i, frame));
            let button = col().w(px(width)).flex_none().gap(px(5.)).p(px(4.)).border_1().rounded(px(5.))
                .border_color(if selected { rgb(c.accent) } else { rgba(0) })
                .when(selected, |n| n.bg(rgb(c.tint))).child(art)
                .child(label(text, 11., 400., c.ink).whitespace_normal().w_full().text_center());
            grid = grid.child(self.control(button, Control::Button(action), true));
        }
        grid
    }

    fn crop(&self, body: Div) -> Div {
        let columns = ((self.width + 6.) / (4. * interface::size(13.) + 6.)).floor().clamp(1., 4.);
        let ratio_width = (self.width - (columns - 1.) * 6.) / columns;
        let mut ratios = row().w_full().flex_wrap().flex_none().gap(px(6.));
        for (i, name) in ["원본", "자유", "1:1", "4:3", "3:2", "16:8", "2:3", "3:4"].into_iter().enumerate() {
            let node = self.action(name, None)
                .w(px(ratio_width)).h(px((interface::size(11.) * 1.44).round() + 18.));
            ratios = ratios.child(self.control(node, Control::Button(Action::Ratio(i)), true));
        }
        let mut transforms = row().w_full().gap(px(6.)).flex_wrap().flex_none();
        for (name, glyph, transform) in [
            ("90° 회전", "RotateCw", Transform::Turn),
            ("좌우 반전", "ArrowLeftRight", Transform::Horizontal),
            ("상하 반전", "ArrowUpDown", Transform::Vertical),
        ] {
            let node = self.action(name, Some(glyph)).px(px(10.));
            transforms = transforms.child(self.control(node, Control::Button(Action::Transform(transform)), true));
        }
        body.child(ratios).child(transforms)
            .child(self.text("드래그해 영역을 지정하세요. 모서리는 크기를, 각 변은 너비나 높이만 조절합니다."))
            .child(self.numbers(true)).child(self.control(self.action("재설정", Some("RotateCcw")).w_full(),
                Control::Button(Action::Full), true))
    }

    fn masks(&self, body: Div) -> Div {
        use self::Action::*;
        let v = self.editor;
        let masks = &v.recipe.masks;
        let mut body = body
            .child(self.pair([("모자이크", Blur(false)), ("블러", Blur(true))]))
            .child(self.pair([("원형", Ellipse(true)), ("사각형", Ellipse(false))]))
            .child(self.slider(7, "강도"))
            .child(self.text("사진 위를 드래그해 영역을 추가하세요. 영역을 선택하면 모양·방식·강도를 바꿀 수 있습니다."))
            .child(self.control(self.action("중앙에 영역 추가", Some("Plus")).w_full(), Control::Button(Add), true));
        let mut entries = col().gap(px(5.)).w_full().flex_none();
        for (i, mask) in masks.iter().enumerate() {
            let text = format!("{} {} · {} · {}", interface::tr("영역"), i + 1, interface::tr(if mask.blur { "블러" } else { "모자이크" }), mask.strength);
            let entry = self.action(text, None).w_full();
            entries = entries.child(self.control(entry, Control::Button(Select(i)), true));
        }
        body = body.child(entries);
        body = if v.selected.is_some() { body.child(self.numbers(false)) } else { body.child(div()) };
        body.child(self.control(self.action("선택 영역 삭제", Some("Trash2Outline")).w_full(), Control::Button(Remove), v.selected.is_some()))
            .child(self.control(self.action("전체 삭제", None).w_full(), Control::Button(ClearMasks), !masks.is_empty()))
    }

    fn colors(&self) -> Div {
        let v = self.editor;
        let c = self.c;
        let button = center().w_full().h(px(if self.compact { 34. } else { 38. }))
            .rounded(px(5.)).border_1().border_color(rgb(c.edge)).bg(rgb(c.card)).px(px(5.)).py(px(7.))
            .child(div().size_full().bg(rgb(v.recipe.color)).border_1().border_color(rgb(c.muted)));
        let mut body = col().w_full().flex_none().gap(px(7.)).child(label("테두리 색상", 11., 460., c.muted))
            .child(self.control(button, Control::Button(Action::Palette), true));
        if v.palette {
            let mut palette = row().w_full().flex_none().flex_wrap().gap(px(5.));
            let side = ((self.width - 35.) / 8.).floor();
            for color in [
                0xffffff, 0xe2e4e7, 0xc2c5cc, 0x979aa2, 0x6f747a, 0x45474c, 0x202328, 0x000000,
                0xe34945, 0xed874b, 0xf6c754, 0x81ad36, 0x249489, 0x2780d9, 0x674ab8, 0xdc569e,
            ] {
                let tile = div().size(px(side)).rounded(px(4.)).border_1()
                    .border_color(rgb(if v.recipe.color == color { c.accent } else { c.line }))
                    .p(px(2.)).child(div().size_full().rounded(px(2.)).bg(rgb(color)));
                palette = palette.child(self.control(tile, Control::Button(Action::Color(color)), true));
            }
            body = body.child(palette).child(self.field(2, "HEX", self.width));
        }
        body
    }

    pub fn options(&self) -> Div {
        let v = self.editor;
        let c = self.c;
        let mut body = col().w(px(self.width)).flex_none().gap(px(12.));
        let heading = |name| label(name, 13., 700., c.ink).flex_none();
        match v.page {
            Page::Crop => self.crop(body.child(heading("자르기"))),
            Page::Size => {
                let (w, h) = v.recipe.source;
                let key = Control::Button(Action::Lock);
                let box_node = center().flex_none().child(style::native_checkbox(interface::size(15.), v.locked, c));
                let check = row().gap(px(8.)).w_full().group("checkbox-label")
                    .child(v.nav.track(key, box_node, c))
                    .child(line("가로·세로 비율 유지", 11., 400., c.ink));
                let check = if v.editing { check.opacity(0.43).into_any_element() } else {
                    click(check, "image-lock", self.cx, move |s, w, cx| s.activate_picture(key, false, w, cx)).into_any_element()
                };
                let limit = if v.output.png_only { "최대 8,192px · 3,200만 화소 · 20MB" } else { "최대 8,192px · 3,200만 화소 · 16MiB" };
                body.child(heading("크기 조절"))
                    .child(line(format!("{} · {w} × {h} px", interface::tr("원본 크기")), 11., 400., c.muted)
                        .line_height(px(interface::size(11.) * 1.7)))
                    .child(self.field(0, "너비 (px)", self.width))
                    .child(self.field(1, "높이 (px)", self.width))
                    .child(check).child(self.text(limit))
            }
            Page::Effects => {
                body = body.child(self.pair([("필터", Action::Adjust(false)), ("보정", Action::Adjust(true))]));
                if !v.adjustments { return body.child(self.presets(false)); }
                for (i, name) in ["밝기", "대비", "채도", "색온도", "비네팅"].into_iter().enumerate() {
                    body = body.child(self.slider(i, name));
                }
                body
            }
            Page::Masks => self.masks(body),
            Page::Border => body.child(heading("테두리")).child(self.presets(true))
                .child(self.slider(5, "두께")).child(self.colors()).child(self.slider(6, "모서리 둥글기")),
        }
    }
}
