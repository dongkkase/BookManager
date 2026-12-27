use super::*;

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

    fn device_toolbar(&self, cx: &Context<Self>) -> Div {
        let d = &self.studio().device;
        let c = self.c;
        let height = interface::row_height(30.);
        let chooser = |pick: Choice, width: f32, id, hint| {
            let menu = Menu::ToolChoice(ToolChoice::Writer(pick));
            let current = d.view_selected(pick).unwrap_or_default();
            let control = row().flex_none().w(px(width)).min_h(px(height)).rounded(px(6.))
                .bg(rgb(c.soft)).border_1().border_color(rgb(if self.menu == menu { c.accent } else { c.line }))
                .px(px(7.)).gap(px(6.)).child(line(d.view_label(pick, current), 11., 480., c.ink).flex_1())
                .child(icon("ChevronDown", 13., c.ink));
            explain(button(control, id, c, cx, move |s, w, cx| s.pop(menu, w, cx)), hint, c)
        };
        let fields = |i: usize, name: &'static str| {
            let input = center().w(px(70.)).h(px(height)).border_1().rounded(px(6.)).bg(rgb(c.soft))
                .border_color(rgb(if d.typing == Some(i) { c.accent } else { c.line }))
                .text_size(px(interface::size(11.))).child(d.fields[i].clone());
            let text = format!("{} · 240–3840 px", interface::tr(name));
            explain(input.id(("preview-size", i)), text, c)
        };
        let rotate = center().size(px(29.)).rounded(px(6.)).child(icon("ToolRotateRight", 15., c.ink));
        let mut theme = row().gap(px(2.)).rounded(px(6.)).border_1().border_color(rgb(c.line)).p(px(2.));
        for dark in [false, true] {
            let active = dark == d.dark;
            let dot = div().size(px(11.)).flex_none().rounded_full().border_1().border_color(rgb(0x88928c))
                .bg(rgb(if dark { 0x202124 } else { 0xffffff }));
            let option = center().flex_none().gap(px(6.)).h(px(height - 6.)).px(px(8.)).rounded(px(4.))
                .when(active, |n| n.bg(rgb(c.tint)).border_1().border_color(rgb(c.accent)))
                .child(dot).child(label(if dark { "다크" } else { "라이트" }, 11., 480., if active { c.ink } else { c.muted }));
            theme = theme.child(explain(button(option, ("proof-theme", usize::from(dark)), c, cx, move |s, _, cx| {
                s.studio_mut().device.dark = dark;
                cx.notify();
            }), "미리보기의 읽기 테마를 전환합니다. 라이트는 원래 책 서식을 표시하며 저장·내보내기에는 영향을 주지 않습니다.", c));
        }
        row().w_full().flex_none().flex_wrap().justify_center().gap_x(px(12.)).gap_y(px(8.))
            .py(px(8.)).px(px(12.)).bg(rgb(c.card)).border_b_1().border_color(rgb(c.line))
            .child(row().gap(px(7.)).child(label("화면", 11., 470., c.muted))
                .child(chooser(Choice::Device, 200., "proof-sizes", "미리보기 기기")))
            .child(row().gap(px(7.)).child(fields(0, "미리보기 너비")).child(label("×", 11., 420., c.muted))
                .child(fields(1, "미리보기 높이")).child(label("px", 11., 480., c.muted)))
            .child(explain(button(rotate, "proof-rotate", c, cx, |s, w, cx| s.device_size(0, true, w, cx)), "가로·세로 전환", c))
            .child(chooser(Choice::PreviewZoom, 134., "proof-zoom", "설정한 화면 크기와 줄바꿈을 유지하며 표시 배율만 조절합니다. Ctrl/⌘+휠로도 확대·축소할 수 있습니다."))
            .child(theme)
    }

    fn proof_stage(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let d=&self.studio().device;
        let cell=d.bounds.clone();
        let id=cx.entity_id();
        let mut stage=div().relative().flex_1().min_h_0().min_w_0().overflow_hidden()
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
        let paper=if d.dark {0x1e2127} else {0xffffff};
        let mut surface=div().absolute().left(px(left)).top(px(top)).w(px(width)).h(px(height))
            .overflow_hidden().bg(rgb(paper)).shadow(shadow(0x00000033, 3., 20.));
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
        stage=stage.child(surface);
        for i in 0..2 {
            if camera.overflow[i]<=0. {continue;}
            let length=camera.space[i]*camera.space[i]/camera.size[i];
            let offset=(camera.space[i]-length)*d.position.pan[i]/camera.overflow[i];
            let thumb=div().absolute().bg(rgba(0x627179b0)).rounded_full();
            stage=stage.child(if i==0 {thumb.bottom_0().left(px(offset)).w(px(length)).h(px(5.))}
                else {thumb.right_0().top(px(offset)).h(px(length)).w(px(5.))});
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
        let node = center().h(px(interface::row_height(55.))).w_full().gap(px(12.)).px(px(12.))
            .border_1().border_color(rgb(c.line)).bg(rgb(c.card)).rounded(px(6.))
            .child(icon(if forward { "ChevronDown" } else { "ChevronUp" }, 14., c.muted))
            .child(col().min_w_0().gap(px(5.)).child(line(title, 12., 530., c.muted))
                .child(line(hint, 10., 460., c.muted).opacity(0.83)));
        let cell = div().flex_1().min_w_0();
        if other.is_none() { return cell.child(node.opacity(0.4)); }
        let action = button(node, ("proof-turn", usize::from(forward)), c, cx, move |s, w, cx| s.device_move(forward, w, cx))
            .hover(move |n| n.border_color(rgb(c.accent)).bg(rgb(c.tint)));
        cell.child(explain(action, hint, c))
    }

    pub(in crate::work::tools::writer) fn device_area(&self, s: &Session, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.studio().device;
        let [width, height] = d.size;
        let caption = format!("{width} × {height} px · {:.0}%", d.camera().scale * 100.);
        let note = center().h(px(interface::row_height(24.))).w_full().pt(px(7.)).flex_none().gap(px(16.))
            .child(label(caption, 11., 450., c.muted))
            .child(if let Some(error) = d.sound.error() { line(error, 11., 450., c.danger) }
                else { line("독서 앱 설정에 따라 글꼴과 줄바꿈이 달라질 수 있습니다.", 11., 450., c.muted) });
        let stage = col().min_h_0().flex_1().w_full().p(px(18.)).bg(rgb(c.soft))
            .on_scroll(cx.listener(Self::device_scroll))
            .child(col().w_full().flex_1().min_h_0().p(px(12.)).child(self.proof_stage(cx)))
            .child(note)
            .child(row().w_full().flex_none().gap(px(12.)).mt(px(12.))
                .child(self.preview_boundary(s, false, cx)).child(self.preview_boundary(s, true, cx)));
        col().flex_1().min_h_0().w_full().child(self.device_toolbar(cx)).child(stage)
    }
}
