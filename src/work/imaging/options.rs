use super::*;
use pointer::Anchor;
use recipe::{BORDERS, FILTERS};

pub(super) struct Pane<'a, 'b> {
    pub editor: &'a Editor,
    pub c: Colors,
    pub cx: &'a Context<'b, Desk>,
    pub width: f32,
    pub compact: bool,
}

impl Pane<'_, '_> {
    pub fn control(&self, node: Div, key: Control, enabled: bool) -> Div {
        let c = self.c;
        let wrap = div().min_w_0().flex_none();
        if !enabled || self.editor.editing { return wrap.child(node.opacity(0.43)); }
        let id = self.editor.nav.stops.borrow().len();
        let button = self.editor.nav.track(key, node, c);
        let button = click(button, ("image-command", id), self.cx, move |s, w, cx| s.activate_picture(key, false, w, cx));
        if key == Control::Apply {
            return wrap.child(button.hover(move |v| v.bg(rgb(mix(c.accent, c.ink, 0.12))))
                .active(move |v| v.bg(rgb(mix(c.accent, c.ink, 0.22)))));
        }
        wrap.child(button.hover(move |v| v.bg(rgb(c.hover)).border_color(rgb(c.accent)))
            .active(move |v| v.bg(rgb(c.tint))))
    }

    pub fn action(&self, title: impl interface::Caption, glyph: Option<&'static str>, selected: bool) -> Div {
        let c = self.c;
        center().gap(px(5.)).rounded(px(5.)).border_1().border_color(rgb(if selected { c.accent } else { c.line }))
            .bg(rgb(if selected { c.tint } else { c.card })).h(px(interface::row_height(32.)))
            .children(glyph.map(|name| match name {
                "ArrowUpDown" => icon("ArrowLeftRight", 14., c.ink)
                    .with_transformation(Transformation::rotate(radians(std::f32::consts::FRAC_PI_2))),
                "Eye" | "RotateCcw" => icon(name, 15., c.ink),
                _ => icon(name, 14., c.ink),
            })).child(line(title, 11., 440., c.ink))
    }

    fn text(&self, text: &'static str) -> Div {
        label(text, 11., 430., self.c.muted).line_height(px(interface::size(11.) * 1.7))
            .w_full().whitespace_normal().flex_none()
    }

    fn field(&self, i: usize, name: &str, width: f32) -> Div {
        let c = self.c;
        let focus = self.editor.nav.focus == Some(Control::Field(i));
        let node = col().gap(px(7.)).w(px(width)).flex_none()
            .child(line(name.to_owned(), 12., 550., c.muted))
            .child(row().h(px(interface::row_height(if self.compact { 34. } else { 38. })))
                .w_full().relative().px(px(11.)).border_1().border_color(rgb(c.edge))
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

    fn pair(&self, labels: [(&str, Action); 2], second: bool) -> Div {
        let mut group = row().gap(px(5.)).w_full().flex_none();
        let width = px((self.width - 5.) / 2.);
        for (i, (text, action)) in labels.into_iter().enumerate() {
            let button = self.action(text.to_owned(), None, second == (i == 1)).w(width);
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
        let track = div().w_full().h(px(32.)).relative().cursor_pointer()
            .child(canvas(move |bounds, _, _| cell.set(Some(bounds)), |_, _, _, _| {}).absolute().size_full())
            .child(div().absolute().top(px(12.)).w_full().h(px(8.)).rounded_full().bg(rgb(c.hover))
                .border_1().border_color(rgb(c.edge)))
            .child(div().absolute().top(px(12.)).w(relative(ratio)).h(px(8.)).rounded_full().bg(rgb(c.accent)))
            .child(div().absolute().top(px(8.)).left(relative(ratio)).ml(px(-15. * ratio)).size(px(15.))
                .rounded_full().bg(rgb(c.accent)))
            .on_mouse_down(MouseButton::Left, self.cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                s.image_press(&anchor, e.position, Some((i, min, max)), w, cx);
            }));
        let line = row().w_full().child(label(name.to_owned(), 12., 500., c.ink)).child(grow())
            .child(label(value.to_string(), 12., 500., c.muted));
        self.editor.nav.track(Control::Slider(i), col().w_full().flex_none().gap(px(10.)).child(line).child(track), c)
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
                .child(label(text, 11., 430., c.ink).line_height(px(interface::size(19.))).whitespace_normal().w_full());
            grid = grid.child(self.control(button, Control::Button(action), true));
        }
        grid
    }

    fn crop(&self, body: Div) -> Div {
        let mut ratios = row().w_full().flex_wrap().flex_none().gap(px(6.));
        for (i, name) in ["원본", "자유", "1:1", "4:3", "3:2", "16:8", "2:3", "3:4"].into_iter().enumerate() {
            let node = self.action(name, None, self.editor.ratio == i)
                .w(px(((self.width - 18.) / 4.).floor())).h(px(interface::row_height(34.)));
            ratios = ratios.child(self.control(node, Control::Button(Action::Ratio(i)), true));
        }
        let mut transforms = row().w_full().gap(px(6.)).flex_wrap().flex_none();
        for (name, glyph, transform) in [
            ("90° 회전", "RotateCw", Transform::Turn),
            ("좌우 반전", "ArrowLeftRight", Transform::Horizontal),
            ("상하 반전", "ArrowUpDown", Transform::Vertical),
        ] {
            let node = self.action(name, Some(glyph), false).px(px(6.));
            transforms = transforms.child(self.control(node, Control::Button(Action::Transform(transform)), true));
        }
        body.child(ratios).child(transforms)
            .child(self.text("사진 위를 드래그하거나 모서리를 움직여 자를 영역을 지정하세요."))
            .child(self.numbers(true)).child(self.control(self.action("재설정", Some("RotateCcw"), false).w_full(),
                Control::Button(Action::Full), true))
    }

    fn masks(&self, body: Div) -> Div {
        use self::Action::*;
        let v = self.editor;
        let masks = &v.recipe.masks;
        let mut body = body
            .child(self.pair([("모자이크", Blur(false)), ("블러", Blur(true))], v.template.blur))
            .child(self.pair([("원형", Ellipse(true)), ("사각형", Ellipse(false))], !v.template.ellipse))
            .child(self.slider(7, "강도"))
            .child(self.text("사진 위를 드래그해 영역을 추가하세요. 영역을 선택하면 모양·방식·강도를 바꿀 수 있습니다."))
            .child(self.control(self.action("중앙에 영역 추가", Some("Plus"), false).w_full(), Control::Button(Add), true));
        let mut entries = col().gap(px(5.)).w_full().flex_none();
        for (i, mask) in masks.iter().enumerate() {
            let text = format!("{} {} · {} · {}", interface::tr("영역"), i + 1, interface::tr(if mask.blur { "블러" } else { "모자이크" }), mask.strength);
            let entry = self.action(text, None, Some(i) == v.selected).w_full();
            entries = entries.child(self.control(entry, Control::Button(Select(i)), true));
        }
        body = body.child(entries);
        body = if v.selected.is_some() { body.child(self.numbers(false)) } else { body.child(div()) };
        body.child(self.control(self.action("선택 영역 삭제", Some("Trash2Outline"), false).w_full(), Control::Button(Remove), v.selected.is_some()))
            .child(self.control(self.action("전체 삭제", None, false).w_full(), Control::Button(ClearMasks), !masks.is_empty()))
    }

    fn colors(&self) -> Div {
        let v = self.editor;
        let c = self.c;
        let button = center().w_full().h(px(interface::row_height(if self.compact { 34. } else { 38. })))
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
        let heading = |name| label(name, 13., 660., c.ink).flex_none();
        match v.page {
            Page::Crop => self.crop(body.child(heading("자르기"))),
            Page::Size => {
                let (w, h) = v.recipe.source;
                let check = row().gap(px(8.)).w_full().rounded(px(4.))
                    .child(crate::work::panel::archive_check(usize::from(v.locked), 1, c))
                    .child(line("가로·세로 비율 유지", 12., 480., c.ink));
                let limit = if v.output.png_only { "최대 8,192px · 3,200만 화소 · 20MB" } else { "최대 8,192px · 3,200만 화소 · 16MiB" };
                body.child(heading("크기 조절"))
                    .child(line(format!("{} · {w} × {h} px", interface::tr("원본 크기")), 11., 460., c.muted))
                    .child(self.field(0, "너비 (px)", self.width))
                    .child(self.field(1, "높이 (px)", self.width))
                    .child(self.control(check, Control::Button(Action::Lock), true)).child(self.text(limit))
            }
            Page::Effects => {
                body = body.child(self.pair([("필터", Action::Adjust(false)), ("보정", Action::Adjust(true))], v.adjustments));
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
