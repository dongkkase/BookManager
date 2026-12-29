use super::*;

pub(super) fn hint(s:&str,c:Colors)->Div {
    label(crate::interface::tr(s).to_owned(),12.,420.,c.muted).line_height(px(interface::size(20.))).whitespace_normal().min_w_0()
}

impl Desk {
    pub(super) fn sharing_card(&self) -> Div {
        let c = self.c;
        col().min_w_0().px(px((self.width * 0.018).clamp(16., 24.))).py(px((self.width * 0.016).clamp(14., 20.)))
            .bg(c.surface(c.card)).border_1().border_color(rgb(c.line)).rounded(px(15.))
    }

    pub(super) fn sharing_header(&self, direct: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let (title, intro) = if direct {
            ("리디브 연동", "등록 기기에서 라이브러리와 하위 폴더를 탐색할 수 있습니다.")
        } else {
            ("공유 서버", "같은 네트워크에서 공유할 서버의 주소와 실행 상태를 확인하세요.")
        };
        let head = row().w_full().gap(px(10.))
            .child(col().flex_1().gap(px(7.)).child(c.heading(title, 25., 750.).line_height(px(interface::size(34.))))
                .child(hint(intro, c)));
        let switch = center().h(px(interface::row_height(36.))).gap(px(7.)).rounded(px(9.)).border_1();
        if direct {
            head.child(button(switch.px(px(13.)).border_color(rgb(c.line)).bg(rgb(c.card))
                .child(icon("Server", 16., c.ink)).child(label("공유 서버", 13., 600., c.ink)),
                "sharing-switch", c, cx, |s, w, cx| {
                    let m = &mut s.work.share;
                    m.direct.open = false;
                    m.direct.dismiss();
                    m.scroll.set_offset(Point::default());
                    s.focus.focus(w, cx);
                }))
        } else {
            head.child(click(switch.px(px(14.)).border_color(rgb(c.accent)).bg(rgb(c.accent))
                .child(icon("Smartphone", 16., c.button)).child(label("리디브 연동", 13., 600., c.button)),
                "sharing-switch", cx, Self::show_direct).hover(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.12))))
                .active(|n| n.opacity(0.82)))
        }
    }

    pub(super) fn port_field(&self, field: Div, input: &Entity<TextInput>, index: usize, cx: &Context<Self>) -> Div {
        let c = self.c;
        let focus = input.focus_handle(cx);
        let mut arrows = col().w(px(14.)).flex_none().rounded(px(2.)).bg(rgb(c.soft));
        for (i, name) in ["ChevronUp", "ChevronDown"].into_iter().enumerate() {
            let focus = focus.clone();
            arrows = arrows.child(center().h(px(9.)).w_full().child(icon(name, 9., c.ink))
                .id(("service-port-step", index * 2 + i)).cursor_pointer().hover(move |n| n.bg(rgb(c.hover)))
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                    w.prevent_default();
                    focus.focus(w, cx);
                    s.service_port_step(i == 0, w, cx);
                    cx.stop_propagation();
                    cx.notify();
                })));
        }
        field.group("service-port").gap(px(2.)).child(arrows
            .when(self.work.share.focus != Some(index), |n| n.opacity(0.))
            .id(("service-port-arrows", index)).group_hover("service-port", |n| n.opacity(1.)))
    }

    fn service_field(&self,i:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let m=&self.work.share;
        let box_=row().flex_1().h(px(interface::row_height(29.))).px(px(9.)).gap(px(5.)).rounded(c.round(7.)).border_1().border_color(rgb(c.line))
            .bg(rgb(if m.disabled(i) { c.panel } else { c.card })).text_color(rgb(c.ink))
            .text_size(px(interface::size(13.))).font_family("BM Reader 400")
            .relative().when(m.focus == Some(i), |n| n.child(keyboard_ring(c, f32::from(c.round(8.)) + 4., 4.)));
        let mut field=if m.disabled(i) {
            let text = match i {
                0..=2 => m.draft.ports[i].to_string(),
                3 => m.draft.username.clone(),
                _ => "•".repeat(m.draft.password.chars().count()),
            };
            box_.child(line(text,13.,520.,c.muted).flex_1())
        } else {
            box_.child(div().flex_1().min_w_0().child(m.fields[i].clone()))
        };
        if i < 3 && !m.disabled(i) { field = self.port_field(field, &m.fields[i], i, cx); }
        if i==4 && !m.disabled(i) {
            let title = if m.visible { "비밀번호 숨기기" } else { "비밀번호 보기" };
            let eye = center().size(px(34.)).rounded(c.round(7.))
                .child(icon(if m.visible { "Eye" } else { "EyeOff" }, 14., c.muted));
            field = field.pr(px(0.)).child(explain(button(eye, "show-password", c, cx,
                |s, _, cx| s.work.share.mask(!s.work.share.visible, cx)), title, c));
        }
        field
    }

    fn protocol_card(&self,kind:Protocol,cx:&Context<Self>)->Div {
        let c=self.c;
        let m=&self.work.share;
        let index=kind as usize;
        let title=kind.title();
        let running=m.started[index].as_ref();
        let active=running.is_some();
        let waiting=m.busy==Some(kind) || m.launch==Some(kind);
        let url = m.urls[index].read(cx).content.to_string();
        let (image, heading, body) = match kind {
            Protocol::Opds => ("BookOpen", "OPDS 공유 서버 (Readive, Panels 지원)",
                "라이브러리와 함께 최근 읽음, 최근 추가됨, 최근 업데이트됨, 읽고 싶은 책, 컬렉션을 탐색할 수 있습니다. 읽기 목록에는 공유 라이브러리 안의 항목만 표시됩니다."),
            Protocol::Web => ("Monitor", "Web 공유 서버 (브라우저 접속)",
                "브라우저에서 라이브러리를 탐색하고 검색/다운로드할 수 있습니다."),
            Protocol::Dav => ("Server", "WebDAV 공유 서버 (Readive, ComicGlass 지원)", "※ 앱에서 접속 시 사용할 계정을 설정하세요."),
        };
        let status = if waiting { "처리 중" } else if active { "실행 중" } else { "중지됨" };
        let tone = if active { c.accent } else { c.muted };
        let badge = row().flex_none().h(px(22.)).px(px(9.)).gap(px(5.)).rounded_full()
            .bg(rgb(if active { c.tint } else { c.soft })).child(dot(5., tone)).child(label(status, 11., 580., tone));
        let copy = center().w(px(38.)).h(px(34.)).rounded(c.round(7.)).child(icon("Copy", 16., c.muted));
        let copy = if !m.enabled() || m.fields[index].read(cx).content.is_empty() {
            copy.opacity(0.5).into_any_element()
        } else { explain(button(copy, ("copy-link", index), c, cx, move |s, _, cx| {
            if !s.work.share.enabled() { return; }
            cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
            let ok = cx.read_from_clipboard().and_then(|v| v.text()).as_deref() == Some(url.as_str());
            if ok {
                s.work.share.note(crate::interface::translated!("{} 주소를 복사했습니다.", title), false);
                s.message("주소를 복사했습니다.", cx);
            } else { s.work.share.fail("클립보드에 주소를 복사하지 못했습니다."); }
        }), "URL 복사", c).into_any_element() };
        let mut panel = col().w_full().flex_none().gap(px(12.)).py(px((self.width * 0.016).clamp(14., 20.)))
            .child(row().w_full().items_start().gap(px(12.))
                .child(col().flex_1().gap(px(7.)).child(row().gap(px(10.)).child(icon(image, 19., c.accent))
                    .child(label(heading, 16., 670., c.ink).line_height(px(interface::size(24.))).whitespace_normal())).child(hint(body, c)))
                .child(badge))
            .child(row().relative().h(px(interface::row_height(39.))).w_full().rounded(c.round(8.)).pl(px(13.)).pr(px(3.)).bg(rgb(c.soft))
                .child(div().flex_1().min_w_0().font_family(if cfg!(target_os = "macos") { "Menlo" } else { "Consolas" })
                    .text_size(px(interface::size(13.))).text_color(rgb(c.ink)).font_weight(FontWeight(400.))
                    .relative().when(m.focus == Some(7 + index), |n| n.child(keyboard_ring(c, f32::from(c.round(8.)), 4.)))
                    .child(m.urls[index].clone()))
                .child(copy));
        if kind == Protocol::Dav {
            panel = panel.child(col().gap(px(8.)).pt(px(2.)).pb(px(2.)).child(label("WebDAV 계정", 13., 600., c.ink))
                .child(row().w_full().gap(px(14.))
                    .child(col().flex_1().gap(px(6.)).child(label("아이디:", 12., 500., c.muted))
                        .child(row().w_full().child(self.service_field(3, cx))))
                    .child(col().flex_1().gap(px(6.)).child(label("비밀번호:", 12., 500., c.muted))
                        .child(row().w_full().child(self.service_field(4, cx))))));
        }
        let caption = if waiting { interface::tr("처리 중").to_owned() }
            else if active { interface::translated!("{} 서버 끄기", title) }
            else { interface::translated!("{} 서버 켜기", title) };
        let control = outline(c).h(px(interface::row_height(36.))).px(px(14.)).rounded(c.round(9.))
            .when(!active, |n| n.bg(rgb(c.accent)).border_color(rgb(c.accent)))
            .child(label(caption, 13., 600., if active { c.ink } else { c.button }));
        let action=if m.enabled() {
            click(control,("toggle-service",index),cx,move |s,w,cx|s.toggle_service(kind,w,cx))
                .hover(move |n| if active { n.bg(rgb(c.soft)).border_color(rgb(c.danger)) }
                    else { n.bg(rgb(mix(c.accent, c.ink, 0.12))) })
                .active(|n| n.opacity(0.82)).into_any_element()
        } else {control.opacity(0.5).into_any_element()};
        panel.child(row().w_full().gap(px(11.)).child(label("포트",13.,610.,c.ink))
            .child(row().w(px(interface::size(97.5))).flex_none().child(self.service_field(index,cx))).child(grow()).child(action))
    }

    fn network_box(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let m=&self.work.share;
        let change=m.enabled() && m.count()==0;
        let ip=m.draft.address;
        let name=m.devices.iter().find(|d|d.ip==ip).map(|d|format!("{} · {ip}",d.name)).unwrap_or_else(||ip.to_string());
        let details = center().size(px(26.)).rounded(c.round(7.))
            .when(m.help, |n| n.bg(rgb(c.tint))).child(icon("Info", 16., if m.help { c.accent } else { c.muted }));
        let help = explain(button(details, "network-help", c, cx, |s, _, _| {
            s.work.share.help = !s.work.share.help;
        }), "네트워크 설정 안내", c);
        let select = self.sharing_address_picker(name, false, change, cx);
        let address = row().w_full().mt(px(4.)).justify_between().gap(px(10.)).child(label("서버 주소", 13., 600., c.ink));
        let panel = self.sharing_card().rounded(c.card_radius()).w_full().gap(px(14.)).flex_none()
            .child(row().w_full().gap(px(7.)).child(label("네트워크 및 보안", 15., 680., c.ink)).child(grow()).child(help))
            .child(address.child(select));
        let slider = m.https.render(c, m.draft.tls);
        let caption = col().flex_1().gap(px(5.))
            .child(label("HTTPS 사용", 13., 600., c.ink).line_height(px(interface::size(19.))))
            .child(hint("서버를 모두 끈 뒤 변경할 수 있습니다.", c));
        let item = row().w_full().gap(px(10.));
        let option = if change {
            let flip = |s: &mut Desk, _: &mut Window, cx: &mut Context<Desk>| {
                if s.work.share.count() == 0 && s.work.share.enabled() {
                    s.work.share.draft.tls = !s.work.share.draft.tls;
                    s.save_services(cx);
                }
                cx.notify();
            };
            item.child(caption.id("https-label").cursor_pointer().on_click(cx.listener(move |s, _, w, cx| flip(s, w, cx))))
                .child(click(slider, "https", cx, flip).active(|n| n.opacity(0.83)))
        } else { item.child(caption).child(slider.opacity(0.5)) };
        panel.child(hairline(c.line)).child(option)
            .when(m.help, |n| n.child(col().w_full().gap(px(9.)).p(px(12.)).rounded(c.round(7.)).bg(rgb(c.soft))
                .child(hint("서버 주소는 연결 링크에 사용됩니다.", c))
                .child(hint("자체 서명 인증서를 사용합니다. 접속 환경이나 클라이언트 앱에서 인증서를 신뢰하지 않으면 모든 공유 서버를 끄고 HTTPS를 해제한 뒤 HTTP 주소로 접속하세요. 특히 OPDS 앱은 HTTP 접속이 필요할 수 있습니다.", c))
                .child(hint("각 서버의 포트는 1024~65535 범위에서 수정할 수 있습니다. 실행 중인 서버의 포트를 변경하려면 먼저 서버를 끄세요.", c))))
    }

    pub(in crate::work) fn sharing_view(&self,w:&Window,cx:&Context<Self>)->Div {
        let c=self.c;
        let m=&self.work.share;
        if m.direct.open {return self.direct_view(w, cx);}
        let padding=(self.width*0.03).clamp(22.,50.);
        let gap=(self.width*0.016).clamp(14.,20.);
        let compact=self.width<=980.;
        let mut services=self.sharing_card().rounded(c.card_radius()).py(px(0.)).when(!compact,|n|n.flex_1()).when(compact,|n|n.w_full());
        for (i,kind) in Protocol::ALL.into_iter().enumerate() {
            if i>0 {services=services.child(hairline(c.line));}
            services=services.child(self.protocol_card(kind,cx));
        }
        let side=col().gap(px(gap)).flex_none().when(!compact,|n|n.w(px((((self.width-10.).min(1500.)-padding*2.-gap)/2.7).max(312.))))
            .when(compact,|n|n.w_full()).child(self.network_box(cx)).child(self.service_logs(cx));
        let mut inner=col().w(px((self.width-10.).min(1500.))).flex_none().p(px(padding)).gap(px(gap))
            .child(self.sharing_header(false, cx));
        if let Some(message)=&m.error {
            inner=inner.child(row().w_full().gap(px(9.)).p(px(10.)).rounded(px(7.)).bg(rgb(mix(c.card,0xd25048,0.09)))
                .child(icon("AlertCircle",16.,0xd25048)).child(line(message.clone(),13.,590.,c.ink).flex_1())
                .child(button(chip("RefreshCw","다시 확인",c),"check-services",c,cx,Self::load_services)));
        }
        let areas=if compact {col().w_full().flex_none()}else{row().w_full().items_stretch().flex_none()};
        inner=inner.child(areas.gap(px(gap)).child(services).child(side));
        col().relative().size_full().bg(rgb(c.bg))
            .child(self.scroll_region(col().items_center().size_full().pr(px(10.)).id("sharing").overflow_y_scroll().child(inner), &m.scroll, 58, cx))
            .children(self.service_address_options(w, cx))
    }

    pub(crate) fn sharing_confirm(&self, cx: &Context<Self>) -> Option<Div> {
        let c = self.c;
        let m = &self.work.share;
        if let Some(kind) = m.confirm {
            let help=if kind==Protocol::Dav {"계정으로 접속한 기기에서 서재 파일을 읽을 수 있습니다."}
                else {"이 주소에 연결할 수 있는 기기에서 로그인 없이 도서를 읽고 다운로드할 수 있습니다."};
            let note=if m.draft.tls {"자체 서명 인증서를 사용합니다."}else{"HTTP로 전송되며 연결이 암호화되지 않습니다."};
            let dialog=card(c).p(px(23.)).gap(px(15.)).w(px(462.))
                .child(label(crate::interface::translated!("{} 서버를 시작할까요?",kind.title()),18.,680.,c.ink))
                .child(label(kind.url(m.draft.address,m.draft.ports[kind as usize],m.draft.tls),14.,620.,c.accent))
                .child(hint(&format!("{} {}",crate::interface::tr(help),crate::interface::tr(note)),c)).child(row().justify_end().gap(px(9.))
                    .child(button(outline(c).child(label("취소",13.,630.,c.ink)),"cancel-service",c,cx,|s,_,_|s.work.share.confirm=None))
                    .child(button(outline(c).child(label("시작",13.,650.,c.accent)),"start-service",c,cx,
                        move |s,w,cx|s.toggle_service(kind,w,cx))));
            return Some(center().absolute().inset_0().occlude().child(style::backdrop(c.scrim(), 4.))
                .child(m.gate.wrap(dialog.rounded(px(24.)))));
        }
        None
    }
}
