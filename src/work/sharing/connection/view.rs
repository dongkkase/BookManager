use super::*;
use super::super::panel::hint;

fn muted_box(c:Colors)->Div {
    row().h(px(36.)).px(px(11.)).gap(px(8.)).min_w_0().rounded(px(7.)).bg(rgb(c.panel))
        .border_1().border_color(rgb(c.edge)).text_color(rgb(c.ink)).text_size(px(13.)).font_family("BM Reader 500")
}

impl Desk {
    fn direct_qr(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let d=&self.work.share.direct;
        let active=d.running();
        let allowed=!d.busy && (active || (d.base.is_some() && d.address(cx).is_some() && d.port(cx).is_some()));
        let button_text=if d.busy {"처리 중"}else if active {"연동 끄기"}else{"연동 켜기"};
        let action=outline(c).h(px(34.)).px(px(16.))
            .bg(rgb(if active {c.card}else{c.accent})).child(label(button_text,13.,650.,if active {0xd05045}else{0xffffff}));
        let head=row().w_full().gap(px(8.)).child(icon("QrCode",18.,c.accent))
            .child(label("QR로 기기 등록",16.,700.,c.ink)).child(grow());
        let head=if allowed {
            head.child(click(action,"toggle-readive",cx,Self::toggle_direct).hover(|s|s.opacity(0.84)))
        }else{head.child(action.opacity(0.45))};
        let scale=if self.width<1100. {2.}else{3.};
        let size=d.qr.as_ref().map_or(226.,|(_,modules)|modules*scale+8.);
        let mut square=center().relative().size(px(size)).flex_none().border_1().border_color(rgb(c.line)).rounded(px(12.));
        if let Some((qr,_))=&d.qr {
            square=square.bg(rgb(0xffffff)).child(img(qr.clone()).size(px(size-8.)).object_fit(ObjectFit::Contain));
            if d.server.as_ref().is_some_and(|v|v.logo) {
                square=square.child(center().absolute().size(px(size*0.15)).rounded(px(3.)).flex_col().bg(rgb(0xffffff))
                    .child(icon("BookOpen",size*0.085,0x000000)).child(label("Readive",8.,740.,0x000000).line_height(px(9.))));
            }
        } else {square=square.bg(rgb(c.soft)).child(icon("QrCode",64.,c.muted));}
        let mut info=col().flex_1().gap(px(10.)).min_w_0()
            .child(row().gap(px(7.)).child(dot(4.,if active {c.good}else{c.muted}))
                .child(label(if active {"연동 중"}else{"연동 꺼짐"},13.,660.,if active {c.good}else{c.muted})));
        if let Some(server)=d.server.as_ref() {
            info=info.child(line(server.url.clone(),12.,570.,c.ink));
        }
        info=info.child(hint(if active {"리디브 앱의 북매니저 연결 화면에서 QR을 스캔하세요."}
            else {"연동을 켜면 기기 등록용 QR이 표시됩니다."},c))
            .child(hint("기기마다 처음 한 번만 등록하면 됩니다. QR은 연동을 켤 때 새로 만들어집니다.",c));
        let pair=if self.width<640. || (self.width>=950. && self.width<1020.) {col().items_center()}else{row()};
        card(c).p(px(20.)).gap(px(16.)).flex_none()
            .child(head).child(pair.w_full().gap(px(19.)).child(square).child(info))
            .child(hairline(c.line)).child(self.direct_network(cx))
    }

    fn direct_network(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let d=&self.work.share.direct;
        let active=d.server.is_some();
        let locked=active || d.busy || d.base.is_none() || d.choices.is_empty();
        let ip=d.fields[0].read(cx).content.to_string();
        let edit=|i:usize|muted_box(c).child(div().min_w_0().flex_1().child(d.fields[i].clone()));
        let selected=if active {ip.clone()}else if d.choices.is_empty() {crate::interface::tr("사용 가능한 네트워크 없음").into()}
            else if d.manual {crate::interface::tr("IP 직접 입력").into()}
            else {d.address(cx).map_or_else(||crate::interface::tr("네트워크 선택").into(),|n|format!("{}   ·   {}",n.ip,n.name))};
        let control=muted_box(c).w_full().child(line(selected,13.,560.,if locked {c.muted}else{c.ink}).flex_1())
            .child(icon(if d.list {"ChevronUp"}else{"ChevronDown"},14.,c.muted));
        let mut ips=col().flex_1().min_w_0().gap(px(7.)).child(label("IP 주소",12.,640.,c.muted));
        ips=if locked {ips.child(control)}else{ips.child(button(control,"direct-menu",c,cx,|s,_,_|{
            let d=&mut s.work.share.direct;d.list= !d.list;
        }))};
        let mut port=col().w(px(106.)).gap(px(7.)).flex_none().child(label("포트",12.,640.,c.muted));
        port=if locked {port.child(muted_box(c).child(label(d.fields[1].read(cx).content.to_string(),13.,560.,c.muted)))}
            else{port.child(edit(1))};
        let mut panel=col().w_full().gap(px(11.)).child(row().w_full().items_start().gap(px(12.)).child(ips).child(port));
        if d.list && !locked {
            let mut list=col().rounded(px(8.)).p(px(4.)).bg(rgb(c.soft)).gap(px(2.));
            for (index,entry) in d.choices.iter().enumerate() {
                let ip=entry.ip.to_string();
                list=list.child(button(row().w_full().h(px(32.)).px(px(8.)).rounded(px(6.))
                    .child(line(format!("{ip}   ·   {}",entry.name),13.,550.,c.ink)),("direct-ip",index),c,cx,move|s,w,cx|{
                        let d=&mut s.work.share.direct;
                        d.list=false;
                        d.manual=false;
                        d.set(0,&ip,w,cx);
                    }));
            }
            panel=panel.child(list.child(button(row().h(px(32.)).px(px(8.)).rounded(px(6.))
                .child(label("IP 직접 입력",13.,570.,c.accent)),"direct-ip-manual",c,cx,|s,w,cx|{
                    let d=&mut s.work.share.direct;
                    d.list=false;
                    d.manual=true;
                    d.fields[0].focus_handle(cx).focus(w,cx);
                })));
        }
        if d.manual && !locked {panel=panel.child(edit(0));}
        if !active && !d.busy && d.base.is_some() {
            if d.choices.is_empty() {
                panel=panel.child(hint("사용 가능한 LAN 또는 Tailscale 주소가 없습니다.",c));
            } else if d.address(cx).is_none() {
                panel=panel.child(hint("이 PC에 할당된 LAN 또는 Tailscale IPv4 주소를 입력하세요.",c));
            }
            if d.port(cx).is_none() {panel=panel.child(hint("1024부터 65535까지의 포트를 입력하세요.",c));}
        }
        panel=panel.child(button(row().gap(px(7.)).h(px(30.)).rounded(px(6.)).child(icon("ShieldCheck",16.,c.accent))
            .child(label("IP와 포트로 기기 등록",13.,630.,c.ink)).child(icon(if d.help {"ChevronUp"}else{"ChevronDown"},14.,c.muted)),
            "direct-tip",c,cx,|s,_,_|{let d=&mut s.work.share.direct;d.help= !d.help;}));
        if d.help {
            let body=if active {crate::interface::translated!("리디브에 IP {}와 포트 {}를 입력하세요. 두 화면의 확인 코드가 같을 때 PC에서 승인하세요.", ip,d.fields[1].read(cx).content)}
                else{crate::interface::tr("연동을 켠 다음 리디브에 이 PC의 IP와 포트를 입력하세요. 등록 요청이 오면 확인 코드가 표시됩니다.").into()};
            panel=panel.child(hint(&body,c));
        }
        panel
    }

    fn direct_devices(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let d=&self.work.share.direct;
        let mut group=card(c).p(px(18.)).gap(px(12.)).flex_none()
            .child(row().w_full().gap(px(8.)).child(icon("Smartphone",17.,c.accent)).child(label("등록된 기기",15.,680.,c.ink))
                .child(label(crate::interface::translated!("{}대",d.devices.len()),12.,580.,c.muted))).child(hairline(c.line));
        if d.devices.is_empty() && d.base.is_some() {
            group=group.child(hint("아직 등록된 기기가 없습니다. QR로 연결할 기기를 등록해 주세요.",c));
        }
        for (i,entry) in d.devices.iter().enumerate() {
            let device=entry.clone();
            let date=chrono::DateTime::parse_from_rfc3339(&entry.last_seen).ok()
                .map(|v|v.with_timezone(&chrono::Local).format("%Y.%m.%d %H:%M").to_string()).unwrap_or_else(||"–".into());
            let name=device.name.to_lowercase();
            let tablet=["ipad","tablet","태블릿"].iter().any(|key|name.contains(key));
            group=group.child(row().w_full().gap(px(10.)).child(icon(if tablet {"Tablet"}else{"Smartphone"},18.,c.muted))
                .child(col().flex_1().min_w_0().gap(px(4.)).child(line(entry.name.clone(),13.,650.,c.ink))
                    .child(line(crate::interface::translated!("마지막 연결 {}", date),11.5,530.,c.muted)))
                .child(button(outline(c).child(label("등록 해제",12.,610.,0xd05045)),("unpair",i),c,cx,move|s,_,_|{
                    let d=&mut s.work.share.direct;
                    if !d.busy {d.confirm=Some(device.clone());}
                })));
        }
        group
    }

    pub(in crate::work::sharing) fn direct_view(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let d=&self.work.share.direct;
        let gap=(self.width*0.016).clamp(14.,20.);
        let compact=self.width<950.;
        let mut inner=col().w_full().max_w(px(1500.)).flex_none().p(px((self.width*0.03).clamp(22.,50.))).gap(px(gap))
            .child(row().w_full().gap(px(12.))
                .child(col().flex_1().gap(px(5.)).child(label("리디브 연동",25.,740.,c.ink))
                    .child(hint("이 PC에서 리디브 연결을 받을 네트워크와 포트를 선택하세요.",c)))
                .child(button(chip("Server","공유 서버",c),"direct-back",c,cx,|s,w,cx|{
                    let d=&mut s.work.share.direct;d.open=false;d.dismiss();s.focus.focus(w,cx);
                }))
                .child(button(square("RefreshCw",c),"direct-refresh",c,cx,Self::refresh_direct)));
        if let Some(message)=&d.error {
            inner=inner.child(row().w_full().gap(px(8.)).p(px(10.)).rounded(px(7.)).bg(rgb(mix(c.card,0xd25048,0.09)))
                .child(icon("AlertCircle",16.,0xd25048)).child(hint(message,c).flex_1()));
        }
        let side=col().gap(px(gap)).flex_none().when(!compact,|n|n.w(px((self.width.min(1500.)/2.75).max(335.))))
            .when(compact,|n|n.w_full()).child(self.direct_devices(cx)).child(self.service_logs(cx));
        let layout=if compact {col()}else{row().items_start()};
        let center_pane=col().gap(px(gap)).when(compact,|n|n.w_full()).when(!compact,|n|n.flex_1().min_w_0())
            .child(self.direct_qr(cx)).child(self.transfers_box(cx));
        inner=inner.child(layout.w_full().flex_none().gap(px(gap)).child(center_pane).child(side));
        let mut root=col().relative().size_full().bg(rgb(c.bg))
            .child(col().items_center().size_full().id("direct").track_scroll(&d.scroll).overflow_y_scroll().child(inner));
        if let Some(device)=&d.confirm {
            let dialog=card(c).w(px(430.)).max_w_full().p(px(23.)).gap(px(16.))
                .child(label("이 기기의 등록을 해제할까요?",18.,690.,c.ink))
                .child(line(device.name.clone(),14.,630.,c.accent))
                .child(hint("이 기기가 받는 중인 작업은 취소됩니다. 다시 사용하려면 기기를 등록해야 합니다.",c))
                .child(row().justify_end().gap(px(8.))
                    .child(button(outline(c).child(label("취소",13.,620.,c.ink)),"unpair-cancel",c,cx,|s,_,_|s.work.share.direct.confirm=None))
                    .child(button(outline(c).child(label("등록 해제",13.,650.,0xd05045)),"unpair-ok",c,cx,Self::revoke_direct)));
            root=root.child(center().absolute().inset_0().occlude().bg(rgba(0x13223a60)).child(dialog));
        }
        root
    }

    pub(crate) fn direct_prompt(&self,cx:&Context<Self>)->Option<Div> {
        let p=self.work.share.direct.prompt.clone()?;
        let second=p.clone();
        let c=self.c;
        let dialog=card(c).w(px(470.)).max_w_full().p(px(24.)).gap(px(16.)).shadow(shadow(0x00000024,9.,32.))
            .child(row().gap(px(7.)).child(icon("ShieldCheck",18.,c.accent)).child(label("리디브 기기 등록",14.,660.,c.accent)))
            .child(label("리디브 화면과 확인 코드가 같습니까?",18.,700.,c.ink).whitespace_normal())
            .child(line(crate::interface::translated!("요청 기기   {}",p.name),14.,560.,c.ink))
            .child(center().h(px(62.)).rounded(px(8.)).bg(rgb(c.tint)).child(label(p.code.clone(),23.,710.,c.accent)))
            .child(hint("리디브에 표시된 코드 16자리가 모두 같은 경우에만 승인하세요. 요청하지 않았거나 코드가 다르면 거절하세요.",c))
            .child(row().justify_end().gap(px(9.))
                .child(button(outline(c).child(label("거절",13.,640.,c.ink)),"direct-deny",c,cx,move|s,_,cx|s.decide_direct(&p,false,cx)))
                .child(button(chip("CircleCheck","코드가 같습니다 · 승인",c),"direct-allow",c,cx,move|s,_,cx|s.decide_direct(&second,true,cx))));
        Some(center().absolute().inset_0().occlude().bg(rgba(0x13223a70)).child(dialog))
    }
}
