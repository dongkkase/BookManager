use super::*;
use super::super::panel::hint;

impl Desk {
    fn direct_qr(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.share.direct;
        let active = d.running();
        let allowed = !d.busy && (active || (d.base.is_some() && d.address(cx).is_some() && d.port(cx).is_some()));
        let title = if d.busy { "처리 중" } else if active { "연동 끄기" } else { "연동 켜기" };
        let action = center().h(px(interface::row_height(36.))).px(px(14.)).rounded(px(9.))
            .border_1().border_color(rgb(if active { c.line } else { c.accent }))
            .bg(rgb(if active { c.card } else { c.accent }))
            .child(label(title, 13., 600., if active { c.ink } else { c.button }));
        let head = row().w_full().gap(px(10.)).child(label("QR로 기기 등록", 17., 690., c.ink)).child(grow());
        let head = if allowed {
            head.child(click(action, "toggle-readive", cx, Self::toggle_direct)
                .hover(move |n| if active { n.border_color(rgb(c.danger)).bg(rgb(mix(c.card, c.danger, 0.08))) }
                    else { n.bg(rgb(mix(c.accent, c.ink, 0.12))) }).active(|n| n.opacity(0.76)))
        } else { head.child(action.opacity(0.45)) };
        let size = (self.width * 0.2).clamp(152., 256.);
        let mut square = center().relative().size(px(size)).flex_none().border_1().border_color(rgb(c.line)).rounded(px(9.));
        if let Some((qr, _)) = &d.qr {
            square = square.bg(rgb(0xffffff)).child(img(qr.clone()).size(px(size - 14.)).object_fit(ObjectFit::Contain));
            if d.server.as_ref().is_some_and(|v| v.logo) {
                square = square.child(center().absolute().size(px(size * 0.15)).rounded(px(3.)).flex_col().bg(rgb(0xffffff))
                    .child(icon("BookOpen", size * 0.08, 0x000000))
                    .child(label("Readive", 8., 740., 0x000000).line_height(px(9.))));
            }
        } else {
            square = square.bg(rgb(c.panel)).child(icon("QrCode", 64., mix(c.muted, c.card, 0.20)));
        }
        let instruction = if active { "리디브 앱의 북매니저 연결 화면에서 QR을 스캔하세요." }
            else { "연동을 켜면 기기 등록용 QR이 표시됩니다." };
        let pair = col().w_full().items_center().mt(px(25.)).mb(px(20.)).gap(px(16.)).child(square)
            .child(col().w_full().gap(px(4.)).px(px(12.)).items_center()
                .when(d.base.is_some(), |n| n.child(hint(instruction, c).text_center()))
                .child(hint("기기마다 처음 한 번만 등록하면 됩니다. QR은 연동을 켤 때 새로 만들어집니다.", c).text_center()));
        self.sharing_card().child(head).child(pair).child(div().flex_1()).child(self.direct_network(cx))
            .when_some(d.error.clone(), |n, error| n.child(hint(&error, c).text_color(rgb(c.danger))))
    }

    fn direct_network(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.share.direct;
        let active = d.server.is_some();
        let locked = active || d.busy || d.base.is_none();
        let ip = d.fields[0].read(cx).content.to_string();
        let address = d.address(cx);
        let value = if !d.manual && let Some(ref address) = address { format!("{} · {}", address.name, ip) }
            else if d.choices.is_empty() { interface::tr("사용 가능한 LAN 또는 Tailscale 주소가 없습니다").into() }
            else { interface::tr("IP 직접 입력").into() };
        let item = |title| row().w_full().gap(px(12.)).py(px(13.)).border_t_1().border_color(rgb(c.line))
            .child(label(title, 13., 580., c.ink)).child(grow());
        let entry = |i: usize, width| {
            let field = row().min_w_0().w(px(interface::size(width))).h(px(interface::row_height(31.)))
                .px(px(10.)).rounded(c.round(7.)).border_1().border_color(rgb(c.line))
                .text_size(px(interface::size(13.))).font_family("BM Reader 400").text_color(rgb(c.ink));
            if locked { field.bg(rgb(c.panel)).child(line(d.fields[i].read(cx).content.clone(), 13., 450., c.muted)) }
            else { field.relative().when(self.work.share.focus == Some(5 + i), |n| n.child(keyboard_ring(c, 9., 4.)))
                .child(div().min_w_0().flex_1().child(d.fields[i].clone())) }
        };
        let pick = row().w(px(interface::size(208.))).min_w_0().h(px(interface::row_height(34.))).px(px(10.))
            .gap(px(7.)).rounded(c.round(7.)).border_1().border_color(rgb(c.line)).bg(rgb(c.card))
            .child(line(value, 13., 430., c.ink).flex_1().min_w_0()).child(icon("ChevronDown", 13., c.muted));
        let address_row = item("IP 주소");
        let mut body = col().w_full().child(if locked || d.choices.is_empty() { address_row.child(pick.opacity(0.58)) }
            else { address_row.child(self.sharing_address_picker(pick, true, cx)) });
        if d.manual && !active { body = body.child(item("IP 직접 입력").child(entry(0, 208.))); }
        if !locked && address.is_none() {
            let error = if d.choices.is_empty() { "사용 가능한 LAN 또는 Tailscale 주소가 없습니다" }
                else { "이 PC에 할당된 LAN 또는 Tailscale IPv4 주소를 입력하세요." };
            body = body.child(hint(error, c).text_color(rgb(c.danger)));
        }
        let port = col().min_w_0().flex_1().gap(px(5.)).child(label("포트", 13., 600., c.ink))
            .when(active, |n| n.child(hint("연동을 끈 뒤 변경할 수 있습니다.", c)));
        body = body.child(row().w_full().gap(px(12.)).py(px(13.)).border_t_1().border_color(rgb(c.line))
            .child(port).child(entry(1, 91.)));
        if !active && d.port(cx).is_none() {
            body = body.child(hint("1024부터 65535까지의 포트를 입력하세요.", c).text_color(rgb(c.danger)));
        }
        if active {
            let summary = center().w_full().gap(px(7.)).min_h(px(interface::row_height(36.)))
                .border_1().border_color(rgb(c.line)).rounded(c.round(7.))
                .child(icon("ShieldCheck", 16., c.muted)).child(label("IP와 포트로 기기 등록", 13., 600., c.ink));
            body = body.child(button(summary, "direct-tip", c, cx, |s, _, _| {
                let state = &mut s.work.share.direct;
                state.help = !state.help;
            }));
            if d.help {
                let text = interface::translated!("카메라를 사용할 수 없으면 리디브에 IP {}와 포트 {}를 입력하세요. 두 화면의 확인 코드가 같을 때 PC에서 승인하세요.",
                    ip, d.fields[1].read(cx).content);
                body = body.child(hint(&text, c).mt(px(7.)));
            }
        }
        body
    }

    fn direct_devices(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.share.direct;
        let mut group = self.sharing_card().w_full().gap(px(10.)).flex_none()
            .child(label("등록된 기기", 15., 680., c.ink).line_height(px(interface::size(20.))));
        if d.devices.is_empty() && d.base.is_some() {
            group = group.child(hint("아직 등록된 기기가 없습니다. QR로 연결할 기기를 등록해 주세요.", c));
        }
        for (i, entry) in d.devices.iter().enumerate() {
            let date = chrono::DateTime::parse_from_rfc3339(&entry.last_seen).ok()
                .map(|v| crate::shelves::format_date(v.timestamp(), true));
            let name = entry.name.to_lowercase();
            let tablet = ["ipad", "tablet", "태블릿"].iter().any(|key| name.contains(key));
            let title = row().w_full().gap(px(7.)).child(icon(if tablet { "Tablet" } else { "Smartphone" }, 16., c.muted))
                .child(line(entry.name.clone(), 13., 600., c.ink).flex_1().min_w_0());
            let details = col().gap(px(4.)).flex_1().min_w(px(126.)).child(title)
                .when_some(date, |n, value| n.child(hint(&interface::translated!("최근 연결 {}", value), c)));
            let mut device = row().w_full().py(px(13.)).gap(px(12.)).flex_wrap()
                .when(i > 0, |n| n.border_t_1().border_color(rgb(c.line)).mt(px(-10.))).child(details);
            let unlink = center().h(px(interface::row_height(34.))).px(px(2.)).rounded(c.round(7.));
            if d.confirm.as_ref().is_some_and(|pending| pending.id == entry.id) {
                let text = format!("{} {}", interface::tr("이 기기의 등록을 해제할까요? 다시 사용하려면 QR로 등록해야 합니다."),
                    interface::tr("이 기기의 전송과 요청도 함께 종료됩니다."));
                let mut actions = row().w_full().justify_end().gap(px(8.))
                    .child(button(outline(c).child(label("취소", 12., 560., c.ink)), "unpair-cancel", c, cx,
                        |s, _, _| s.work.share.direct.confirm = None));
                let confirm = unlink.px(px(10.)).bg(rgb(mix(c.card, c.danger, 0.1))).child(label("등록 해제", 13., 600., c.danger));
                if !d.busy { actions = actions.child(button(confirm, "unpair-ok", c, cx, Self::revoke_direct)); }
                device = device.child(col().w_full().p(px(12.)).rounded(c.round(7.)).bg(rgb(c.soft)).gap(px(8.))
                    .child(hint(&text, c).text_color(rgb(c.ink))).child(actions));
            } else {
                let badge = row().rounded_full().h(px(22.)).px(px(8.)).gap(px(5.)).bg(rgb(c.tint))
                    .child(dot(4., c.accent)).child(label("등록됨", 11., 600., c.accent));
                device = device.child(badge);
                let unlink = unlink.child(label("등록 해제", 13., 580., c.accent));
                if d.busy { device = device.child(unlink.opacity(0.45)); }
                else {
                    let selected = entry.clone();
                    device = device.child(click(unlink, ("unpair", i), cx, move |s, _, _| {
                        s.work.share.direct.confirm = Some(selected.clone());
                    }).hover(move |n| n.bg(rgb(mix(c.card, c.danger, 0.10)))).active(|n| n.opacity(0.76)));
                }
            }
            group = group.child(device);
        }
        group.child(self.transfers_box(cx))
    }

    fn direct_libraries(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.share.direct;
        let mut group = self.sharing_card().w_full().gap(px(10.)).flex_1()
            .child(label("모바일 탐색 라이브러리", 15., 680., c.ink).line_height(px(interface::size(20.))));
        if d.base.is_none() { return group; }
        if self.lib.registrations.is_empty() {
            return group.child(hint("설정에서 라이브러리 폴더를 등록하면 연결한 기기에서 바로 탐색할 수 있습니다.", c));
        }
        let mut list = col().w_full().min_w_0().id("readive-libraries").overflow_y_scroll();
        let height = interface::row_height(50.);
        for (i, reg) in self.lib.registrations.iter().enumerate() {
            let item = row().w_full().flex_none().h(px(height)).gap(px(8.))
                .when(i != 0, |n| n.border_t_1().border_color(rgb(c.line)))
                .child(icon("Folder", 16., c.muted))
                .child(line(reg.title(), 13., 530., c.ink).flex_1().min_w_0())
                .when_some(self.lib.scan_states.get(i), |n, status| {
                    n.child(label(interface::translated!("{}권", number(status.indexed)), 12., 500., c.muted))
                });
            list = list.child(explain(item.id(("readive-library", i)), reg.path.to_string_lossy().into_owned(), c));
        }
        let extent = (height * self.lib.registrations.len() as f32).min((self.height * 0.34).clamp(200., 400.));
        group = group.child(col().h(px(extent)).flex_none().child(self.scroll_region(list.h_full(), &d.libraries, 59, cx)));
        group
    }

    pub(in crate::work::sharing) fn direct_view(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let m = &self.work.share;
        let d = &m.direct;
        let padding = (self.width * 0.03).clamp(22., 50.);
        let gap = (self.width * 0.016).clamp(14., 20.);
        let width = (self.width - 10.).min(1500.);
        let compact = width - padding * 2. <= 750.;
        let layout = if compact { col().w_full() } else { row().w_full().items_stretch() };
        let details = col().when(compact, |n| n.w_full().flex_none()).when(!compact, |n| n.flex_1().min_w_0())
            .child(self.direct_qr(cx).w_full().when(!compact, |n| n.flex_1()).when(compact, |n| n.flex_none()));
        let devices = col().gap(px(gap)).when(compact, |n| n.w_full().flex_none())
            .when(!compact, |n| n.flex_1().min_w_0())
            .child(self.direct_devices(cx))
            .child(self.direct_libraries(cx).when(compact, |n| n.flex_none()));
        let layout = layout.relative().flex_none().gap(px(gap)).child(details).child(devices)
            .when_some(d.attention.filter(|_| !d.busy && !d.running() && d.base.is_some()), |n, start| {
                n.child(canvas(|_, _, _| (), move |bounds, _, w, cx| {
                    let elapsed = start.elapsed().as_secs_f32();
                    if elapsed >= 3.6 || cx.global::<settings::Motion>().reduced(cx) { return; }
                    let phase = 1. - (elapsed.rem_euclid(1.2) / 0.6 - 1.).abs();
                    let amount = style::bezier(phase, [0.42, 0., 0.58, 1.]);
                    w.paint_quad(gpui::outline(bounds, rgba(c.accent << 8 | (amount * 255.) as u32), gpui::BorderStyle::default())
                        .border_widths(px(1.)).corner_radii(px(15.)));
                    w.paint_quad(gpui::outline(bounds.inset(px(1.)), rgba(0x60a5fa00 | (amount * 102.) as u32), gpui::BorderStyle::default())
                        .border_widths(px(1.)).corner_radii(px(14.)));
                    w.request_animation_frame();
                }).absolute().inset_0().size_full())
            });
        let inner = col().w(px(width)).flex_none().p(px(padding)).gap(px(gap))
            .child(self.sharing_header(true, cx))
            .child(layout)
            .child(self.service_logs(cx));
        let body = col().items_center().size_full().pr(px(10.)).id("direct").overflow_y_scroll().child(inner);
        col().relative().size_full().bg(rgb(c.bg)).child(self.scroll_region(body, &d.scroll, 58, cx))
            .children(self.service_address_options(cx))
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
        Some(center().absolute().inset_0().occlude().child(style::backdrop(c.scrim(), 4.))
            .child(self.work.share.gate.wrap(dialog.rounded(px(24.)))))
    }
}
