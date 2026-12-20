//! First visit to a shared catalog. Keep the same three steps and previews
//! as the original dashboard. A disconnected library has its own recovery UI.
use super::*;

fn detail(text:&'static str,size:f32,c:Colors)->Div {
    label(text,size,490.,c.muted).whitespace_normal()
}

fn illustration(compact:bool)->Div {
    static ART:std::sync::OnceLock<Option<art::Picture>>=std::sync::OnceLock::new();
    let picture=ART.get_or_init(||{
        let data=include_bytes!("../../assets/onboarding.svg");
        let bitmap=leaf::epub::svg_pixels(data,560,500,false)?;
        Some(art::texture(image::RgbaImage::from_raw(560,500,bitmap)?))
    });
    center().flex_none().w(px(if compact{210.}else{280.})).h(px(250.))
        .when_some(picture.clone(),|n,art|n.child(img(art).size_full().object_fit(ObjectFit::Contain)))
}

impl Desk {
    pub(super) fn welcome(&self,w:&Window,cx:&Context<Self>)->Div {
        let c=self.c;
        let width=(self.width-self.left()-57.).clamp(286.,1180.);
        let stack=width<=650.;
        let compact=width<=850.;
        let gap=if compact{16.}else{24.};
        let pad=if stack{24.}else if compact{28.}else{40.};
        let gold=if c.dark{0xe2c58e}else{0x785a2b};
        let glow=div().absolute().size_full().rounded(px(11.)).shadow(shadow(0xc9ad7d80,3.,18.));
        let highlight=if !self.automated && self.menu==Menu::None && w.is_window_active() && !cx.global::<settings::Motion>().reduced(cx) {
            glow.with_animation("setup-pulse",Animation::new(Duration::from_millis(3800)).repeat().with_max_fps(24.),
                |n,t|n.opacity(0.485-0.365*(t*std::f32::consts::TAU).cos())).into_any_element()
        }else{glow.opacity(0.45).into_any_element()};
        let setup=click(row().relative().rounded(px(11.)).border_1().border_color(rgb(mix(c.edge,c.gold,0.54)))
            .bg(rgb(mix(c.card,c.gold,0.13))).child(highlight)
            .child(row().px(px(20.)).py(px(13.)).gap(px(10.)).child(icon("FolderOpen",16.,gold))
                .child(label("라이브러리 설정",14.,695.,gold)).child(icon("ChevronRight",12.,gold))),
            "welcome-action",cx,Self::library_setup).hover(move|n|n.bg(rgb(mix(c.card,c.gold,0.2))));
        let intro=col().min_w_0().flex_1().items_start().justify_center()
            .child(label("BookManager 시작하기",12.,660.,gold))
            .child(label("책이 있는 폴더부터 연결해 보세요",if stack{28.}else{(width*0.03).clamp(24.,34.)},780.,c.ink)
                .whitespace_normal().max_w(px(520.)).mt(px(11.)))
            .child(detail("책이 있는 폴더를 라이브러리에 추가하면 도서와 읽기 기록을 이곳에서 살펴볼 수 있습니다.",14.,c)
                .max_w(px(460.)).line_height(px(interface::size(25.))).mt(px(11.)).mb(px(23.)))
            .child(setup)
            .child(detail("원본 파일은 옮기지 않고, 폴더 위치만 등록합니다.",12.,c).mt(px(13.)));
        let group=||if stack{col().gap(px(17.))}else{row().items_start().gap(px(gap))};
        let item=||row().items_start().min_w_0().when(!stack,|n|n.flex_1()).when(stack,|n|n.w_full());
        let mut steps=group().w_full().py(px(24.)).border_t_1().border_color(rgb(c.line));
        for (i,(name,hint)) in [
            ("폴더 선택","책을 보관한 폴더를 추가하세요."),("설정 적용","저장하면 폴더의 책을 찾아옵니다."),
            ("독서 시작","대시보드에서 읽을 책을 만나세요."),
        ].into_iter().enumerate(){
            let number=center().size(px(32.)).rounded_full().border_1().flex_none()
                .border_color(rgb(if i==0{mix(c.edge,c.gold,0.45)}else{c.line}))
                .when(i==0,|n|n.bg(rgb(mix(c.card,c.gold,0.12))))
                .child(label(format!("0{}",i+1),12.,670.,if i==0{gold}else{c.muted}));
            steps=steps.child(item().gap(px(if compact{8.}else{12.})).child(number)
                .child(col().min_w_0().flex_1().gap(px(4.)).child(label(name,14.,670.,c.ink).whitespace_normal()).child(detail(hint,12.,c))));
        }
        let mut features=group().w_full();
        for (glyph,name,hint) in [
            ("Shuffle","오늘의 추천","읽지 않은 첫 권이나 단독권을 매일 최대 8권씩 만나보세요."),
            ("BookOpen","이어서 읽기","읽던 책을 다시 찾고, 마지막 읽은 곳부터 이어가세요."),
            ("CalendarDays","나의 독서 기록","독서 달력과 읽은 시간으로 쌓여가는 일상을 살펴보세요."),
        ]{
            features=features.child(item().gap(px(14.))
                .child(center().flex_none().size(px(38.)).rounded(px(11.)).bg(rgb(mix(c.card,c.gold,0.13))).child(icon(glyph,18.,gold)))
                .child(col().min_w_0().flex_1().gap(px(4.)).child(label(name,14.,665.,c.ink).whitespace_normal()).child(detail(hint,13.,c))));
        }
        let card=card(c).w_full().px(px(pad)).pt(px(pad+2.)).gap(px(32.))
            .bg(linear_gradient(48.,linear_color_stop(rgb(c.card),0.4),linear_color_stop(rgb(mix(c.card,c.gold,0.08)),1.)))
            .child(row().w_full().gap(px(24.)).child(intro).when(!stack,|n|n.child(illustration(compact))))
            .child(steps);
        let body=col().w(px(width)).py(px(34.)).flex_none().gap(px(23.)).child(card)
            .child(label("책장이 준비되면 이곳에서",14.,670.,c.muted).mt(px(9.)).whitespace_normal())
            .child(features)
            .child(row().w_full().flex_wrap().gap(px(10.)).mt(px(10.))
                .child(button(chip("BookOpen","책 열기",c),"first-book",c,cx,Self::pick_book))
                .child(button(chip("LayoutDashboard","예제 서재 둘러보기",c),"first-demo",c,cx,|s,w,cx|s.load(Vec::new(),w,cx))));
        col().relative().h_full().flex_1().min_w_0()
            .child(col().id("onboarding").size_full().items_center().pr(px(11.)).overflow_y_scroll()
                .track_scroll(&self.home_scroll).on_scroll(cx.listener(|_,_,_,cx|cx.notify())).child(body))
            .child(self.scroll_thumb(&self.home_scroll,self.height-91.-if self.audio.is_some(){64.}else{0.},0,cx))
    }
}
