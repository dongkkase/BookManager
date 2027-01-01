use super::*;
use crate::shell::BarButton;

impl Device {
    fn zoom_levels(&self) -> Vec<u16> {
        let mut options = vec![0, 25, 50, 75, 100, 125, 150, 200];
        if let Some(value) = self.zoom.map(|z| z.round() as u16)
            && let Err(i) = options.binary_search(&value) {
            options.insert(i, value);
        }
        options
    }

    pub(in crate::work::tools::writer) fn view_options(&self, pick: Choice) -> usize {
        if pick == Choice::Device { SIZES.len() } else { self.zoom_levels().len() }
    }

    pub(in crate::work::tools::writer) fn view_selected(&self, pick: Choice) -> Option<usize> {
        if pick == Choice::Device { Some(self.preset) }
        else { self.zoom_levels().binary_search(&(self.zoom.unwrap_or_default().round() as u16)).ok() }
    }

    pub(in crate::work::tools::writer) fn view_label(&self, pick: Choice, i: usize) -> String {
        if pick == Choice::Device {
            let (name, preset) = SIZES[i];
            if i == 0 { return interface::tr(name).to_owned(); }
            let [width, height] = if i == self.preset { self.size } else { preset };
            format!("{} · {width} × {height}", interface::tr(name))
        } else if i == 0 {
            let fit = interface::tr("창에 맞춤");
            if self.zoom.is_none() { format!("{fit} · {:.0}%", self.camera().scale * 100.) } else { fit.to_owned() }
        } else { format!("{}%", self.zoom_levels()[i]) }
    }
}

impl Desk {
    pub(in crate::work::tools::writer) fn apply_view_option(&mut self, pick: Choice, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let d = &mut self.studio_mut().device;
        d.entry = None;
        if pick == Choice::Device {
            self.device_size(i, false, w, cx);
        } else {
            d.scale((i != 0).then(|| d.zoom_levels()[i] as f32), None);
            cx.notify();
        }
    }

    fn device_toolbar(&self, w: &Window, cx: &Context<Self>) -> Div {
        let d = &self.studio().device;
        let c = self.c;
        let height = interface::size(28.).max(30.);
        let chooser = |pick: Choice, width: f32, id, hint| {
            let menu = Menu::ToolChoice(ToolChoice::Writer(pick));
            let current = d.view_selected(pick).unwrap_or_default();
            let control = row().flex_none().w(px(width)).min_h(px(height)).rounded(px(5.))
                .bg(rgb(c.soft)).border_1().border_color(rgb(c.line))
                .when(self.menu == menu, |n| n.child(style::visible_ring(c.accent, 9., 5.)))
                .pl(px(10.)).pr(px(3.)).gap(px(2.))
                .child(label(d.view_label(pick, current), 11., 400., c.ink).min_w_0().flex_1().overflow_hidden())
                .child(icon("ToolAngleDown", 12., c.ink));
            let control = click(control, id, cx, move |s, w, cx| s.pop(menu, w, cx));
            let control = self.tool_select_input(control, menu, cx);
            if pick == Choice::Device { control } else { style::title_hint(control, hint, c) }
        };
        let fields = |i: usize, name: &'static str| {
            let spinner = self.number_stepper(&d.fields[i], crate::style::leading(interface::size(11.), 1.45), d.typing == Some(i), cx, move |desk, up, w, cx| {
                desk.studio().device.step_dimension(i, up, w, cx);
                true
            });
            let input = center().track_focus(&d.committed[i]).group("number-input").w(px(70.)).h(px(height)).px(px(6.)).border_1().rounded(px(5.)).bg(rgb(c.soft))
                .border_color(rgb(c.line))
                .when(d.typing == Some(i), |n| n.child(style::visible_ring(c.accent, 9., 5.)))
                .text_size(px(interface::size(11.))).child(d.fields[i].clone()).child(spinner);
            let text = format!("{} · 240–3840 px", interface::tr(name));
            style::title_hint(input.id(("preview-size", i)), text, c)
        };
        let rotate_key = BarButton::ToolAction("proof-rotate", 0);
        let rotate = center().w(px(29.)).h(px(editor_icon_height())).flex_none().rounded(px(5.))
            .bg(rgb(mix(c.card, c.tint, self.bar_hover.amount(rotate_key))))
            .child(icon("ToolRotateRight", interface::size(14.), c.ink));
        let mut theme = row().gap(px(2.)).rounded(px(6.)).border_1().border_color(rgb(c.line)).p(px(2.));
        // The preview loader can also tick outside a render pass.
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        let dark_amount = d.theme_transition.borrow_mut().ease_out(d.dark, 300., reduced, w);
        for dark in [false, true] {
            let amount = if dark { dark_amount } else { 1. - dark_amount };
            let dot = div().size(px(11.)).flex_none().rounded_full().border_1().border_color(rgb(0x88928c))
                .bg(rgb(if dark { 0x202124 } else { 0xffffff }));
            let option = center().relative().flex_none().gap(px(6.)).h(px(height - 6.)).px(px(8.)).rounded(px(4.))
                .bg(rgb(mix(c.card, c.tint, amount)))
                .when(amount > 0., |n| n.child(div().absolute().inset_0().rounded(px(4.))
                    .border_1().border_color(rgba((c.accent << 8) | (amount * 255.).round() as u32))))
                .child(dot).child(label(if dark { "다크" } else { "라이트" }, 11., 400., mix(c.muted, c.ink, amount)));
            theme = theme.child(style::title_hint(click(option, ("proof-theme", usize::from(dark)), cx, move |s, _, cx| {
                s.studio_mut().device.dark = dark;
                cx.notify();
            }), "미리보기의 읽기 테마를 전환합니다. 라이트는 원래 책 서식을 표시하며 저장·내보내기에는 영향을 주지 않습니다.", c));
        }
        let theme = crate::keyboard::Controls::segment_outline(theme, "proof-theme", 4., 8., 0.);
        row().w_full().flex_none().flex_wrap().justify_center().gap_x(px(12.)).gap_y(px(8.))
            .py(px(8.)).px(px(12.)).bg(rgb(c.card)).border_b_1().border_color(rgb(c.line))
            .child(row().gap(px(7.)).child(self.tool_control_label(label("화면", 11., 400., c.muted), "proof-sizes", cx))
                .child(chooser(Choice::Device, 200., "proof-sizes", "")))
            .child(row().gap(px(7.)).child(fields(0, "미리보기 너비")).child(label("×", 11., 420., c.muted))
                .child(fields(1, "미리보기 높이")).child(label("px", 11., 400., c.muted)))
            .child(style::title_hint(self.bar_button(click(rotate, "proof-rotate", cx, |s, w, cx| s.device_size(0, true, w, cx)), rotate_key, cx), "가로·세로 전환", c))
            .child(chooser(Choice::PreviewZoom, 134., "proof-zoom", "설정한 화면 크기와 줄바꿈을 유지하며 표시 배율만 조절합니다. Ctrl/⌘+휠로도 확대·축소할 수 있습니다."))
            .child(theme)
    }

    pub(in crate::work::tools::writer) fn comparison_stage(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        col().min_w_0().flex_1().h_full().border_1().border_color(rgb(c.line)).bg(rgb(c.card))
            .rounded(px(8.)).overflow_hidden().track_focus(&self.studio().press.proof_focus)
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                s.studio().press.proof_focus.focus(w, cx);
            }))
            .on_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                if s.menu != Menu::None || !s.studio().press.proof_focus.is_focused(w) { return; }
                let key = &e.keystroke;
                if key.modifiers.alt || key.modifiers.platform || key.modifiers.control { return; }
                let d = &mut s.studio_mut().press.proof;
                let camera = d.camera();
                let page = f32::from(d.bounds.get().size.height) / camera.scale;
                let next = match key.key.as_str() {
                    "up" => d.position.top - 36. / camera.scale,
                    "down" => d.position.top + 36. / camera.scale,
                    "space" if key.modifiers.shift => d.position.top - page,
                    "pageup" => d.position.top - page,
                    "pagedown" | "space" => d.position.top + page,
                    "home" => 0.,
                    "end" => camera.limit,
                    _ => return,
                };
                d.position.top = next.clamp(0., camera.limit);
                cx.stop_propagation();
                cx.notify();
            }))
            .child(self.proof_stage(true, cx))
            .on_scroll(cx.listener(|s, e: &ScrollEvent, _, cx| {
                if s.menu != Menu::None { return; }
                let d = &mut s.studio_mut().press.proof;
                let before = d.position.top;
                let dy = f32::from(e.delta.pixel_delta(px(32.)).y);
                let camera = d.camera();
                d.position.top = (before - dy / camera.scale).clamp(0., camera.limit);
                if d.position.top != before {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
    }

    fn proof_stage(&self, inline: bool, cx: &Context<Self>) -> Div {
        let c=self.c;
        let d = if inline { &self.studio().press.proof } else { &self.studio().device };
        let cell=d.bounds.clone();
        let id=cx.entity_id();
        let mut stage=div().relative().flex_1().min_h_0().min_w_0()
            .child(canvas(move|bounds,_,cx|{
                if cell.replace(bounds)!=bounds {cx.notify(id);}
            },|_,_,_,_|{}).absolute().size_full());
        if let Some(error)=&d.error {
            return stage.child(center().size_full().child(label(error.clone(),13.,580.,0xc55b38)));
        }
        let Some(p)=&d.pages else {
            return stage.child(center().size_full().child(muted("본문 준비 중…",c)));
        };
        let camera=d.camera();
        let [left,top]=camera.origin(d.position);
        let [width,height]=camera.size;
        let padding = if inline { 0. } else { 12. };
        let paper=if d.dark {0x202124} else {0xffffff};
        let mut surface=div().absolute().left(px(left + padding)).top(px(top + padding)).w(px(width)).h(px(height))
            .overflow_hidden().bg(rgb(paper)).when(!inline, |n| {
                let mut layers = shadow(0x00000033, 3., 10.);
                layers.push(BoxShadow::new(px(0.), px(0.), rgb(c.edge).into()).spread_radius(px(1.)));
                n.shadow(layers)
            });
        for i in d.visible(p) {
            if let Some(image)=p.pictures.get(&i) {
                let dy=(p.offsets[i]-d.position.top)*camera.scale;
                let h=(p.offsets[i+1]-p.offsets[i])*camera.scale;
                surface=surface.child(div().absolute().top(px(dy)).left_0().w_full().h(px(h.ceil())).overflow_hidden()
                    .child(img(image.clone()).object_fit(ObjectFit::Fill).w(px(width)).h(px(height)).flex_none()));
            }
        }
        if camera.limit>0. {
            let thumb=(height*height/(height+camera.limit*camera.scale)).clamp(10_f32.min(height),height);
            let y=(height-thumb)*d.position.top/camera.limit;
            surface=surface.child(div().absolute().right(px(1.)).top(px(y)).h(px(thumb)).w(px(4.)).rounded_full().bg(rgba(0x86969aa0)));
        }
        // The canvas scrolls through its padding. Only the scrollbar gutters
        // and the viewport's outer edge clip the paper.
        stage = stage.child(div().absolute().left(px(-padding)).top(px(-padding))
            .w(px(camera.space[0] + 2. * padding)).h(px(camera.space[1] + 2. * padding))
            .overflow_hidden().child(surface));
        for i in 0..2 {
            let Some((offset, length)) = camera.thumb(i, d.position, padding) else { continue; };
            let thumb = div().absolute().bg(rgb(c.edge)).rounded_full();
            let inset = px(2. - padding);
            stage = stage.child(if i == 0 { thumb.bottom(inset).left(px(offset)).w(px(length)).h(px(6.)) }
                else { thumb.right(inset).top(px(offset)).h(px(length)).w(px(6.)) });
        }
        stage
    }

    fn preview_boundary(&self, s: &Session, forward: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let other = s.i.checked_add_signed(if forward { 1 } else { -1 }).and_then(|i| s.project().chapters.get(i));
        let mut title = interface::tr(if forward { "다음 장" } else { "이전 장" }).to_owned();
        if let Some(ch) = other { title.push_str(" · "); title.push_str(ch.name()); }
        let hint = if forward { "맨 아래에서 잠깐 멈춘 뒤 다시 아래로 스크롤하면 다음 장으로 이동합니다" }
            else { "맨 위에서 잠깐 멈춘 뒤 다시 위로 스크롤하면 이전 장으로 이동합니다" };
        let key = BarButton::ToolAction("proof-turn", usize::from(forward));
        let amount = if other.is_some() { self.bar_hover.amount(key) } else { 0. };
        let ink = mix(c.muted, c.ink, amount);
        let node = center().flex_1().w_full().max_w(px(760.)).gap(px(12.)).py(px(8.)).px(px(12.))
            .border_1().border_color(rgb(mix(c.line, c.accent, amount))).bg(rgb(mix(c.card, c.tint, amount))).rounded(px(6.))
            .child(icon(if forward { "ToolAngleDown" } else { "ToolAngleUp" }, interface::size(14.), ink))
            .child(col().min_w_0().gap(px(5.)).child(line(title, 12., 500., ink))
                .child(label(hint, 10., 400., ink).whitespace_normal()
                    .line_height(px((interface::size(10.) * 1.48).round())).opacity(0.8)));
        let cell = div().flex().flex_col().flex_1().min_w_0();
        let focus = self.studio().device.turn[usize::from(forward)].clone().tab_stop(other.is_some());
        if other.is_none() { return cell.child(node.opacity(0.4).track_focus(&focus)); }
        let action = keyboard::click_with_focus(node, ("proof-turn", usize::from(forward)).into(), Some(&focus), cx,
            move |s, w, cx| s.device_move(forward, w, cx));
        cell.child(self.bar_button(action, key, cx))
    }

    pub(in crate::work::tools::writer) fn device_area(&self, s: &Session, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.studio().device;
        let [width, height] = d.size;
        let caption = format!("{width} × {height} px · {:.0}%", d.camera().scale * 100.);
        let hint = if let Some(error) = d.sound.error() { label(error, 11., 400., c.danger) }
            else { label("독서 앱 설정에 따라 글꼴과 줄바꿈이 달라질 수 있습니다.", 11., 400., c.muted) };
        let note = center().w_full().pt(px(8.)).flex_none().flex_wrap().gap_x(px(16.)).gap_y(px(4.))
            .child(label(caption, 11., 400., c.muted).flex_none())
            .child(hint.min_w_0().whitespace_normal().text_center()
                .when(interface::current() == 2, |n| n.line_height(px((interface::size(11.) * 1.56).round()))));
        let stage = col().min_h_0().flex_1().w_full().p(px(18.)).bg(rgb(c.soft))
            .on_scroll(cx.listener(Self::device_scroll))
            .child(col().w_full().flex_1().min_h_0().p(px(12.)).overflow_hidden().id("chapter-preview")
                .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                    s.studio().device.frame.focus(w, cx);
                })).child(self.proof_stage(false, cx)))
            .child(note)
            .child(row().w_full().items_stretch().flex_none().gap(px(12.)).mt(px(12.))
                .child(self.preview_boundary(s, false, cx))
                // The reading frame is between the chapter actions in the editor's tab order.
                .child(div().absolute().size_0().track_focus(&d.frame))
                .child(self.preview_boundary(s, true, cx)));
        col().flex_1().min_h_0().w_full().child(self.device_toolbar(w, cx)).child(stage)
    }
}
