use super::*;

#[derive(Clone,Copy,PartialEq,Eq)]
pub(crate) enum Slider { Quality, Threads }

impl Slider {
    fn action(self)->PrefAction {
        match self {Self::Quality=>PrefAction::Quality,Self::Threads=>PrefAction::Threads}
    }

    fn value(self,p:&Panel)->usize {
        let a=&p.draft.archive;
        match self {Self::Quality=>a.quality as usize,Self::Threads=>a.max_threads}
    }

    pub(super) fn limit(self)->usize {
        match self {Self::Quality=>100,Self::Threads=>values::core_limit(values::cores())}
    }
}

fn at_point(x:f32,left:f32,width:f32,limit:usize)->usize {
    let t=((x-left)/width.max(1.)).clamp(0.,1.);
    1+(t*limit.saturating_sub(1) as f32).round() as usize
}

fn paint_slider(area: Bounds<Pixels>, fraction: f32, c: Colors, hover: bool, down: bool, w: &mut Window) {
    let state = if down { 2 } else if hover { 1 } else { 0 };
    let accent = control_accent(c, hover, down);
    let (background, rim, filled_rim) = if c.dark {
        let rim = [0x858585, 0xacacac, 0x6e6e6e][state];
        (0x3b3b3b, rim, rim)
    } else {
        let bg = [0xefefef, 0xe5e5e5, 0xf5f5f5][state];
        let edge = [0x757575, 0x4d4d4d, 0x8d8d8d][state];
        (bg, mix(bg, edge, 0.5), mix(u32::from(accent.to_rgb()) >> 8, edge, 0.5))
    };
    let radius = px(7.5);
    let center = area.center();
    let x = radius + (area.size.width - radius * 2.).max(px(0.)) * fraction;
    let rail = Bounds::new(point(area.left(), center.y - px(4.)), size(area.size.width, px(8.)));
    let filled = Bounds::new(rail.origin, size(x, rail.size.height));
    w.paint_quad(fill(rail, rgb(background)).corner_radii(px(4.)).border_widths(px(1.)).border_color(rgb(rim)));
    w.paint_quad(fill(filled, accent).corner_radii(px(4.).min(x * 0.5)).border_widths(px(1.)).border_color(rgb(filled_rim)));
}

impl Desk {
    pub(crate) fn slide_preference(&mut self,slider:Slider,x:f32,w:&mut Window,cx:&mut Context<Self>) {
        let p=&mut self.prefs;
        if self.menu!=Menu::Preferences || p.page!=1 || !p.ready || p.loading || p.selected.is_some() || p.confirm_reset.is_some() {return;}
        let Some(track)=p.form.tracks[slider as usize].get() else {return;};
        let value=at_point(x,track.left().into(),track.size.width.into(),slider.limit());
        let delta=value as i32-slider.value(p) as i32;
        // A pointer click on the already keyboard-focused range retains
        // :focus-visible. Clicking a new range only highlights the field.
        if !matches!(p.focus, Focus::Body(i) if p.form.at(i) == Some(slider.action())) {
            p.keyboard_nav = false;
        }
        self.preference_action(slider.action(),delta,w,cx);
        cx.notify();
    }

    fn processing_slider(&self,slider:Slider,cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let c=self.c;
        let limit=slider.limit();
        let value=slider.value(p).clamp(1,limit);
        let (title,output)=match slider {
            Slider::Quality=>("이미지 압축 품질 (Quality)",if value==100 {interface::tr("100% (무손실)").to_owned()}else{format!("{value}%")}),
            Slider::Threads=>("다중 스레드 (Threads)",format!("{value}{}", ["개", " cores", "コア"][interface::current()])),
        };
        let fraction=(value-1) as f32/(limit-1).max(1) as f32;
        let track=p.form.tracks[slider as usize].clone();
        let pressed = matches!(self.drag, Some(Drag::PreferenceSlider(active)) if active == slider);
        let bar = canvas(move |area, w, _| {
            // The thumb travels between the two inset centers, but the rail
            // fills the complete input, including both end caps.
            let mut travel = area;
            travel.origin.x += px(7.5);
            travel.size.width = (travel.size.width - px(15.)).max(px(0.));
            track.set(Some(travel));
            w.insert_hitbox(area, HitboxBehavior::Normal)
        }, move |area, hit, w, _| paint_slider(area, fraction, c, hit.is_hovered(w), pressed, w));
        let focused=p.keyboard_nav && matches!(p.focus,Focus::Body(i) if p.form.at(i)==Some(slider.action()));
        // The thumb has its own hover and press states, even when the rail moves it.
        let thumb = div().absolute().top(px(0.5)).left(relative(fraction)).ml(px(-15. * fraction))
            .size(px(15.)).rounded_full().bg(control_accent(c, false, false))
            .id(("prefs-slider-thumb", slider as usize))
            .hover(move |node| node.bg(control_accent(c, true, false)))
            .active(move |node| node.bg(control_accent(c, false, true)));
        let hit=center().relative().flex_1().h(px(16.)).child(bar.size_full()).child(thumb)
            .when(focused, |n| n.child(canvas(|_, _, _| (), move |area, _, w, _| {
                paint_focus(w, area, c.accent, 2., 9.);
            }).absolute().inset(px(-5.))))
            .id(("prefs-slider",slider as usize)).cursor_pointer()
            .on_hover(cx.listener(|_, _, _, cx| cx.notify()))
            .on_mouse_down(MouseButton::Left,cx.listener(move|s,event:&MouseDownEvent,w,cx|{
                let Some(track) = s.prefs.form.tracks[slider as usize].get() else { return; };
                let center = track.left() + track.size.width * fraction;
                // Only the initial press on the thumb keeps the current value.
                // A subsequent pointer move maps directly to the rail.
                let x = if (event.position.x - center).abs() <= px(7.5) { center } else { event.position.x };
                s.drag = Some(Drag::PreferenceSlider(slider));
                s.slide_preference(slider, x.into(), w, cx);
                cx.stop_propagation();
            }));
        let space=self.width.min(1240.)-self.preference_sidebar()-self.preference_inset()*2.-52.;
        let stack=space<interface::size(375.);
        let control=row().gap(px(8.)).child(hit)
            .child(label(output,12.,500.,c.ink).text_right().flex_none().min_w(px(76.)));
        let field=if stack {col().py(px(6.)).gap(px(3.))}else{row().gap(px(18.))};
        let field=field.min_h(px((interface::size(28.) + 2.).max(40.))).pl(px(12.)).pr(px(10.))
            .child(label(format!("{} :",interface::tr(title)),12.,500.,c.ink).whitespace_normal()
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, _, cx| {
                    let p = &mut s.prefs;
                    if let Some(i) = p.form.slot(slider.action()) && p.focus != Focus::Body(i) {
                        p.keyboard_nav = false;
                        p.focus = Focus::Body(i);
                        cx.notify();
                    }
                    cx.stop_propagation();
                })))
            .child(if stack {control.w_full()}else{control.flex_1()});
        self.form_field(field,slider.action(),true)
    }

    pub(super) fn preference_processing(&self,cx:&Context<Self>)->Div {
        use PrefAction::*;
        let c=self.c;
        let p=&self.prefs;
        let v=&p.draft;
        let a=&v.archive;
        let files=self.form_group("파일 변환 및 보관")
            .child(self.form_select(List::Format,"변환 포맷",cx))
            .child(self.form_switch(Backup,a.backup,"원본 백업 (bak 폴더 생성)","",cx).mt(px(6.)))
            .child(self.form_switch(Flatten,a.flatten,"폴더 구조 평탄화 (하위 폴더 제거)",
                "압축 파일 내의 폴더를 모두 무시하고 이미지를 최상단으로 꺼냅니다.",cx).mt(px(6.)))
            .child(self.form_switch(Pass,v.pass_skip_meta,"스킵된 파일도 메타데이터 관리로 넘기기",
                "체크 시 내부 이름 변경 작업에서 스킵된(최적화 완료된) 파일도 메타데이터 탭으로 전달합니다. (주의: 너무 많은 파일이 한 번에 넘어가면 렉이 발생할 수 있습니다.)",cx).mt(px(6.)));
        let quality=col().flex_none()
            .child(form::copy("이미지 압축 및 WebP 변환 시 적용되는 품질 설정입니다. (추천: 80~85%)",c))
            .child(form::copy("• 100 미만 설정 시 손실 압축을 수행하며, 이미 최적화된 파일은 원본을 유지하여 화질 저하를 방지합니다.",c));
        let images=self.form_group("이미지 및 압축")
            .child(self.processing_slider(Slider::Quality,cx)).child(quality)
            .child(self.form_select(List::Compression,"재압축 강도",cx).mt(px(2.)))
            .child(form::copy("내부 파일명 변경에서 다시 압축할 때만 적용됩니다. 빠름은 속도 우선, 최대 압축은 용량 우선입니다.",c))
            .child(self.form_switch(Webp,a.webp,"이미지를 WebP로 일괄 변환",
                "용량이 줄어드는 이미지만 바꿉니다. 애니메이션과 고색심도 이미지는 제외합니다.",cx).mt(px(6.)));
        let notice=form::notice(interface::translated!(
            "동시에 처리할 작업 수입니다. 값을 높이면 CPU 사용량이 늘어납니다. 이 기기에서는 시스템 여유를 남기도록 최대 {}개까지 사용할 수 있습니다.",
            Slider::Threads.limit()),c);
        let acceleration=format!("{} {}",interface::tr("화면이 깜빡이거나 표시 오류가 있으면 꺼 보세요."),
            interface::tr(startup::graphics::caption(p.saved.hardware_acceleration,v.hardware_acceleration)));
        let performance=self.form_group("처리 성능")
            .child(self.processing_slider(Slider::Threads,cx)).child(notice)
            .child(self.form_switch(Acceleration,v.hardware_acceleration,"하드웨어 가속 사용",acceleration,cx).mt(px(6.)));
        let logs=self.form_group("작업 기록")
            .child(self.form_switch(Log,a.logging,"로그 파일 남기기",
                "압축 파일 구조 정리, 내부 파일명 변경, 메타데이터 관리의 변경 내역을 작업한 파일 폴더의 BookManager.operations.bmlog 하나에 계속 추가합니다. 텍스트 편집기로 열 수 있습니다.",cx))
            .child(self.form_switch(Detail,a.detailed,"디테일한 기록",
                "내부 파일명과 메타데이터 항목의 변경 전후 값을 자세히 기록합니다. 끄면 변경한 항목과 수치만 간단히 기록합니다.",cx).mt(px(6.)));
        self.form_page().child(files).child(images).child(performance).child(logs)
    }
}

#[cfg(test)]
mod tests {
    use super::at_point;

    #[test]
    fn sliders_clamp_both_edges_and_round_to_an_available_value() {
        assert_eq!(at_point(-10.,20.,200.,100),1);
        assert_eq!(at_point(20.,20.,200.,100),1);
        assert_eq!(at_point(120.,20.,200.,100),51);
        assert_eq!(at_point(220.,20.,200.,100),100);
        assert_eq!(at_point(250.,20.,200.,18),18);
        assert_eq!(at_point(120.,20.,200.,18),10);
        assert_eq!(at_point(30.,20.,0.,1),1);
    }
}
