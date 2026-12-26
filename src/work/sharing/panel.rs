use super::*;

pub(super) fn hint(s:&str,c:Colors)->Div {
    label(crate::interface::tr(s).to_owned(),12.5,520.,c.muted).whitespace_normal().min_w_0()
}

impl Desk {
    fn service_field(&self,i:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let m=&self.work.share;
        let box_=row().flex_1().h(px(36.)).px(px(11.)).gap(px(5.)).rounded(px(7.)).border_1().border_color(rgb(c.edge))
            .bg(rgb(c.panel)).text_color(rgb(c.ink)).text_size(px(13.)).font_family("BM Reader 500");
        let mut field=if m.disabled(i) {
            let text=if i==4 {"•".repeat(m.draft.password.chars().count())}else{m.fields[i].read(cx).content.to_string()};
            box_.child(line(text,13.,520.,c.muted).flex_1())
        } else {
            box_.child(div().flex_1().min_w_0().child(m.fields[i].clone()))
        };
        if i==4 && !m.disabled(i) {
            field=field.child(button(square(if m.visible {"EyeOff"}else{"Eye"},c).size(px(24.)),"show-password",c,cx,
                |d,_,cx|d.work.share.mask(!d.work.share.visible,cx)));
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
        let url=running.map_or_else(||kind.url(m.draft.address,m.draft.ports[index],m.draft.tls),|s|s.url.clone());
        let (image,body)=match kind {
            Protocol::Opds=>("BookOpen","전자책 앱에서 라이브러리와 독서 목록을 탐색합니다."),
            Protocol::Web=>("Monitor","브라우저에서 도서를 검색하고 읽거나 내려받습니다."),
            Protocol::Dav=>("Server","WebDAV 지원 앱에서 계정으로 접속해 파일을 읽습니다."),
        };
        let status=if waiting {"처리 중"}else if active {"실행 중"}else{"중지됨"};
        let tone=if active {c.good}else{c.muted};
        let mut panel=col().w_full().flex_none().gap(px(12.))
            .child(row().w_full().gap(px(9.))
                .child(center().size(px(36.)).flex_none().rounded(px(9.)).bg(rgb(c.tint)).child(icon(image,19.,c.accent)))
                .child(col().flex_1().gap(px(3.)).child(label(title,16.,690.,c.ink)).child(hint(body,c)))
                .child(row().flex_none().gap(px(6.)).child(dot(3.,tone)).child(label(status,12.,610.,tone))))
            .child(row().w_full().gap(px(8.)).child(row().h(px(36.)).flex_1().rounded(px(7.)).px(px(11.))
                .bg(rgb(c.soft)).child(line(url.clone(),13.,560.,c.ink)))
                .child(button(outline(c).h(px(36.)).child(icon("Copy",14.,c.muted)).child(label("복사",12.,630.,c.ink)),
                    ("copy-link",index),c,cx,move|d,_,cx|{
                        if !d.work.share.enabled() {return;}
                        cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
                        let ok=cx.read_from_clipboard().and_then(|v|v.text()).as_deref()==Some(url.as_str());
                        if ok {
                            d.work.share.note(crate::interface::translated!("{} 주소를 복사했습니다.", title),false);
                            d.message("주소를 복사했습니다.",cx);
                        } else {d.work.share.fail("클립보드에 주소를 복사하지 못했습니다.");}
                    })));
        if kind==Protocol::Dav {
            panel=panel.child(row().w_full().gap(px(14.))
                .child(col().flex_1().gap(px(6.)).child(label("아이디",12.,620.,c.muted))
                    .child(row().w_full().child(self.service_field(3,cx))))
                .child(col().flex_1().gap(px(6.)).child(label("비밀번호",12.,620.,c.muted))
                    .child(row().w_full().child(self.service_field(4,cx)))));
        }
        let start=crate::interface::tr(if active {"중지"}else{"시작"});
        let fg=if active {c.ink}else{c.button};
        let control=outline(c).h(px(36.)).min_w(px(112.)).when(!active,|n|n.bg(rgb(c.accent)).border_color(rgb(c.accent)))
            .child(icon(if active {"Square"}else{"Play"},13.,fg))
            .child(label(if waiting {crate::interface::tr("처리 중").to_owned()}else{format!("{title} {start}")},12.,660.,fg));
        let action=if m.enabled() {
            click(control,("toggle-service",index),cx,move |s,w,cx|s.toggle_service(kind,w,cx))
                .hover(move|n|n.bg(rgb(if active {c.hover}else{mix(c.accent,c.ink,0.12)}))).into_any_element()
        } else {control.opacity(0.5).into_any_element()};
        panel.child(row().w_full().gap(px(11.)).child(label("포트",13.,610.,c.ink))
            .child(row().w(px(106.)).flex_none().child(self.service_field(index,cx))).child(grow()).child(action))
    }

    fn network_box(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let m=&self.work.share;
        let change=m.enabled() && m.count()==0;
        let ip=m.draft.address;
        let name=m.devices.iter().find(|d|d.ip==ip).map(|d|format!("{} · {ip}",d.name)).unwrap_or_else(||ip.to_string());
        let mut panel=card(c).w_full().gap(px(13.)).p(px(18.)).child(row().w_full().gap(px(7.))
            .child(icon("ShieldCheck",17.,c.accent)).child(label("네트워크 및 보안",15.,690.,c.ink))
            .child(grow()).child(button(square("CircleHelp",c),"network-help",c,cx,|d,_,_|d.work.share.help= !d.work.share.help)));
        if m.help {
            panel=panel.child(hint("선택한 주소에서만 연결을 받습니다. 다른 기기는 같은 네트워크에서 연결하세요. 자체 서명 인증서는 접속 기기에서 별도 확인이 필요합니다.",c));
        }
        let select=outline(c).w_full().h(px(37.)).child(line(name,12.5,540.,c.ink).flex_1()).child(icon("ChevronDown",14.,c.muted));
        panel=panel.child(label("서버 주소",12.,620.,c.muted));
        if change {
            panel=panel.child(button(select,"network-list",c,cx,|d,_,_|d.work.share.addresses= !d.work.share.addresses));
            if m.addresses {
                let mut list=col().gap(px(2.)).w_full().p(px(4.)).rounded(px(9.)).bg(rgb(c.soft));
                for (i,device) in m.devices.iter().enumerate() {
                    let addr=device.ip;
                    let node=row().h(px(32.)).px(px(8.)).gap(px(7.)).rounded(px(6.))
                        .child(line(format!("{} · {addr}",device.name),12.,570.,if ip==addr {c.accent}else{c.ink}).flex_1())
                        .when(ip==addr,|n|n.child(icon("Check",13.,c.accent)));
                    list=list.child(button(node,("net",i),c,cx,move|s,_,cx|{
                        if s.work.share.count()==0 && s.work.share.enabled() {
                            s.work.share.draft.address=addr;
                            s.work.share.addresses=false;
                            s.save_services(cx);
                        }
                    }));
                }
                panel=panel.child(list);
            }
        } else {panel=panel.child(select.opacity(0.65));}
        let tls=m.draft.tls;
        let slider=row().w(px(38.)).h(px(22.)).rounded_full().px(px(3.)).bg(rgb(if tls {c.accent}else{c.edge}))
            .when(tls,|n|n.justify_end()).child(div().size(px(16.)).bg(rgb(0xffffff)).rounded_full());
        let slider=if change {
            click(slider,"https",cx,|s,_,cx|{
                if s.work.share.count()==0 && s.work.share.enabled() {
                    s.work.share.draft.tls= !s.work.share.draft.tls;
                    s.save_services(cx);
                }
            }).into_any_element()
        }else{slider.opacity(0.6).into_any_element()};
        panel.child(hairline(c.line)).child(row().w_full().gap(px(8.))
            .child(col().flex_1().gap(px(4.)).child(label("HTTPS 사용",13.,660.,c.ink))
                .child(hint("서버를 모두 끈 뒤 변경할 수 있습니다.",c))).child(slider))
            .when(tls,|n|n.child(hint("자체 서명 인증서를 사용합니다.",c)))
    }

    pub(super) fn service_logs(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let m=&self.work.share;
        let mut body=col().w_full().flex_1().gap(px(6.)).id("service-log").track_scroll(&m.lines).overflow_y_scroll();
        if m.logs.is_empty() {body=body.child(center().flex_1().child(hint("표시할 로그가 없습니다.",c)));}
        for (time,message,error) in &m.logs {
            body=body.child(row().w_full().items_start().gap(px(9.)).flex_none()
                .child(label(time.clone(),11.,540.,c.muted).flex_none())
                .child(label(message.clone(),12.,530.,if *error {0xd05045}else{c.ink}).whitespace_normal().flex_1()));
        }
        card(c).w_full().p(px(18.)).h(px(278.)).gap(px(11.))
            .child(row().w_full().gap(px(8.)).child(label("서버 로그",15.,680.,c.ink))
                .child(label(crate::interface::translated!("{}건",m.logs.len()),12.,570.,c.muted)).child(grow())
                .child(button(square("Trash2",c),"clear-logs",c,cx,|s,_,_|s.work.share.clear_logs())))
            .child(hairline(c.line)).child(body)
    }

    pub(in crate::work) fn sharing_view(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let m=&self.work.share;
        if m.direct.open {return self.direct_view(cx);}
        let padding=(self.width*0.03).clamp(22.,50.);
        let gap=(self.width*0.016).clamp(14.,20.);
        let compact=self.width<900.;
        let mut services=card(c).p(px(gap)).gap(px(gap)).when(!compact,|n|n.flex_1()).when(compact,|n|n.w_full());
        for (i,kind) in Protocol::ALL.into_iter().enumerate() {
            if i>0 {services=services.child(hairline(c.line));}
            services=services.child(self.protocol_card(kind,cx));
        }
        let side=col().gap(px(gap)).flex_none().when(!compact,|n|n.w(px(((self.width.min(1500.)-padding*2.-gap)/2.7).max(312.))))
            .when(compact,|n|n.w_full()).child(self.network_box(cx)).child(self.service_logs(cx));
        let mut inner=col().w_full().max_w(px(1500.)).flex_none().p(px(padding)).gap(px(gap))
            .child(row().w_full().gap(px(12.))
                .child(col().flex_1().gap(px(5.)).child(label("공유 서버",25.,740.,c.ink))
                    .child(hint("같은 네트워크에서 공유할 서버의 주소와 실행 상태를 확인하세요.",c)))
                .when(m.waiting(),|n|n.child(hint("처리 중",c)))
                .child(button(chip("Smartphone","리디브 연동",c),"open-readive",c,cx,Self::show_direct))
                .child(button(square("RefreshCw",c),"refresh-services",c,cx,Self::load_services)));
        if let Some(message)=&m.error {
            inner=inner.child(row().w_full().gap(px(9.)).p(px(10.)).rounded(px(7.)).bg(rgb(mix(c.card,0xd25048,0.09)))
                .child(icon("AlertCircle",16.,0xd25048)).child(line(message.clone(),13.,590.,c.ink).flex_1())
                .child(button(chip("RefreshCw","다시 확인",c),"check-services",c,cx,Self::load_services)));
        }
        let areas=if compact {col().w_full().flex_none()}else{row().w_full().items_start().flex_none()};
        inner=inner.child(areas.gap(px(gap)).child(services).child(side));
        let mut root=col().relative().size_full().bg(rgb(c.bg))
            .child(col().items_center().size_full().id("sharing").track_scroll(&m.scroll).overflow_y_scroll().child(inner));
        if let Some(kind)=m.confirm {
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
            root=root.child(center().absolute().inset_0().bg(rgba(0x13223a60)).occlude().child(dialog));
        }
        root
    }
}
