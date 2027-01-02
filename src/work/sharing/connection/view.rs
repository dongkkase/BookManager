use super::*;
use super::super::panel::{action_height, button_height, description, hint, input_caption, sharing_face};

fn network_error(text: &str, width: f32, c: Colors, w: &Window) -> Div {
    let face = sharing_face(13., 400., c.danger);
    let lines = face.normal_lines(interface::tr(text), px(width), None, w);
    let height = lines.iter().map(|line| shaped_height(line, w)).fold(face.size, f32::max);
    shaped_paragraph(lines, width, height).mb(px(10.))
}

fn device_heading(text: &str, c: Colors, w: &Window) -> Div {
    let face = Lettering { spacing: -0.03, ..Lettering::workspace(15., 700., c.ink) };
    let title = face.shape(interface::tr(text), w);
    let height = shaped_height(&title, w);
    shaped_caption(title, height)
}

impl Desk {
    fn direct_qr(&self, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.share.direct;
        let active = d.running();
        let allowed = !d.busy && (active || (d.base.is_some() && d.address(cx).is_some() && d.port(cx).is_some()));
        let title = if d.busy { "처리 중" } else if active { "연동 끄기" } else { "연동 켜기" };
        let action = center().flex_none().h(px(action_height())).px(px(if active { 13. } else { 14. })).rounded(c.round(9.))
            .border_1().border_color(rgb(if active || !allowed { c.line } else { c.accent }))
            .bg(rgb(if !allowed { c.soft } else if active { c.card } else { c.accent }))
            .text_color(rgb(if !allowed { c.disabled } else if active { c.ink } else { c.button }))
            .font(interface::ui_font(600.)).text_size(px(interface::size(13.))).child(interface::tr(title).to_owned())
            .when(!allowed, |n| n.opacity(0.5));
        let head = row().w_full().gap(px(10.)).flex_none().child(label("QR로 기기 등록", 18., 700., c.ink).min_w_0().whitespace_normal()).child(grow());
        let head = if allowed {
            head.child(self.sharing_button(action, "toggle-readive",
                if active { Hover::Stop } else { Hover::Primary }, cx, Self::toggle_direct))
        } else { head.child(action) };
        let size = (self.width * 0.2).clamp(152., 256.);
        let mut square = center().relative().size(px(size)).flex_none().border_1().border_color(rgb(c.line)).rounded(px(9.));
        if let Some((qr, _)) = &d.qr && !d.status_failed {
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
                .when(d.base.is_some() && !d.status_failed, |n| n.child(hint(instruction, c).text_center()))
                .child(hint("기기마다 처음 한 번만 등록하면 됩니다. QR은 연동을 켤 때 새로 만들어집니다.", c).text_center()));
        self.sharing_card().child(head).child(pair).child(div().flex_1()).child(self.direct_network(width, w, cx))
            .when_some(d.error.as_deref().or(d.status_failed.then_some(STATUS_FAILED)), |n, error| n.child(network_error(error, width, c, w)))
    }

    fn direct_network(&self, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.share.direct;
        let active = d.server.is_some();
        let locked = active || d.busy || d.base.is_none();
        let ip = d.fields[0].read(cx).content.to_string();
        let address = d.address(cx);
        let value = if !d.manual && let Some(ref address) = address { format!("{} · {}", address.name, ip) }
            else if d.choices.is_empty() { interface::tr("사용 가능한 LAN 또는 Tailscale 주소가 없습니다").into() }
            else { interface::tr("IP 직접 입력").into() };
        let item = |caption| row().w_full().gap(px(12.)).py(px(13.)).border_t_1().border_color(rgb(c.line))
            .child(caption).child(grow());
        // The address uses 16ch and the port 7em. Both inherit the normal
        // line height of the network field, including the localized font.
        let digit = Lettering { spacing: 0., ..sharing_face(13., 400., c.ink) }.shape("0", w);
        let height = interface::size(28.).max(shaped_height(&digit, w) + 12.);
        let entry = |i: usize, width: Pixels| {
            let field = row().min_w_0().w(width).max_w(relative(0.72)).h(px(height))
                .px(px(10.)).rounded(c.round(8.)).border_1().border_color(rgb(c.line))
                .text_size(px(interface::size(13.))).font(interface::ui_font(400.)).text_color(rgb(c.ink));
            if locked { field.bg(rgb(c.panel)).child(line(d.fields[i].read(cx).content.clone(), 13., 450., c.muted)) }
            else {
                let field = TextInput::padded(&d.fields[i], field.relative()
                    .when(self.work.share.focus == Some(5 + i), |n| n.child(visible_ring(c.accent, f32::from(c.round(8.)) + 4., 5.))));
                if i == 1 { self.port_field(field, &d.fields[i], 6, cx) } else { field }
            }
        };
        let enabled = !locked && !d.choices.is_empty();
        let pick = self.sharing_address_picker(value, true, enabled, w, cx);
        let address_label = self.address_caption(label("IP 주소", 13., 580., c.ink), enabled, cx);
        let mut body = col().w_full().child(item(address_label).child(pick));
        if d.manual && !active {
            let manual = input_caption(label("IP 직접 입력", 13., 580., c.ink), 5, &d.fields[0], !locked, cx);
            body = body.child(item(manual).child(entry(0, digit.width * 16.)));
        }
        if !locked && address.is_none() {
            let error = if d.choices.is_empty() { "사용 가능한 LAN 또는 Tailscale 주소가 없습니다" }
                else { "이 PC에 할당된 LAN 또는 Tailscale IPv4 주소를 입력하세요." };
            body = body.child(network_error(error, width, c, w));
        }
        let port = col().min_w_0().flex_1().gap(px(5.)).child(label("포트", 13., 600., c.ink))
            .when(active, |n| n.child(hint("연동을 끈 뒤 변경할 수 있습니다.", c).line_height(px(leading(interface::size(12.), 1.5)))));
        body = body.child(row().w_full().gap(px(12.)).py(px(13.)).border_t_1().border_color(rgb(c.line))
            .child(input_caption(port, 6, &d.fields[1], !locked, cx)).child(entry(1, px(interface::size(13.) * 7.))));
        if !active && d.port(cx).is_none() {
            body = body.child(network_error("포트 번호는 1024부터 65535 사이여야 합니다.", width, c, w));
        }
        if active && !d.status_failed {
            let summary = center().w_full().gap(px(7.)).min_h(px(action_height()))
                .border_1().border_color(rgb(c.line)).rounded(c.round(8.))
                .child(icon("ShieldCheck", 16., c.muted)).child(label("IP와 포트로 기기 등록", 13., 600., c.ink));
            body = body.child(click(summary, "direct-tip", cx, |s, _, _| {
                let state = &mut s.work.share.direct;
                state.help = !state.help;
            }).hover(move |n| n.bg(rgb(c.hover))));
            if d.help {
                let text = interface::translated!("카메라를 사용할 수 없으면 리디브에 IP {}와 포트 {}를 입력하세요. 두 화면의 확인 코드가 같을 때 PC에서 승인하세요.",
                    ip, d.fields[1].read(cx).content);
                let face = sharing_face(12., 400., c.muted);
                let lines = face.wrap_lines(&text, px(width), None, w);
                let note = Paragraph::from_lines(&text, face, leading(face.size, 1.65), lines);
                body = body.child(self.selectable_paragraph(Passage::ReadiveInstructions, 0, note, cx).mt(px(17.)));
            }
        }
        body
    }

    fn direct_devices(&self, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.share.direct;
        let mut group = self.sharing_card().w_full().gap(px(10.)).flex_none()
            .child(device_heading("등록된 기기", c, w));
        if d.status_failed { return group.child(self.transfers_box(width, w, cx)); }
        if d.devices.is_empty() && d.base.is_some() {
            group = group.child(description("아직 등록된 기기가 없습니다. QR로 연결할 기기를 등록해 주세요.", width, 1.65, c, w));
        }
        for (i, entry) in d.devices.iter().enumerate() {
            let confirming = d.confirm.as_ref().is_some_and(|pending| pending.id == entry.id);
            let date = interface::system_timestamp(&entry.last_seen);
            let name = entry.name.to_lowercase();
            let tablet = ["ipad", "tablet", "태블릿"].iter().any(|key| name.contains(key));
            let status = sharing_face(11., 600., c.accent).shape(interface::tr("등록됨"), w);
            let unlink_label = interface::readive("등록 해제");
            let unlink_face = sharing_face(13., 600., c.accent);
            let unlink_width = f32::from(unlink_face.shape(unlink_label, w).width);
            // The badge has a 5px dot, 5px gap and 9px horizontal padding.
            let actions_width = f32::from(status.width) + 28. + unlink_width + 4. + 2. * 12.;
            let reserved = if confirming || actions_width + 140. > width { 0. } else { actions_width };
            let body_width = (width - reserved).max(1.);
            let name_width = (body_width - 23.).max(1.);
            let face = sharing_face(13., 600., c.ink);
            let lines = face.normal_lines(&entry.name, px(name_width), None, w);
            let height = lines.first().map_or(face.size, |line| shaped_height(line, w));
            let title = row().w_full().gap(px(7.)).child(icon(if tablet { "Tablet" } else { "Smartphone" }, 16., c.muted))
                .child(shaped_paragraph(lines, name_width, height).flex_1().min_w_0());
            let details = col().gap(px(4.)).flex_1().flex_basis(px(140.)).min_w_0().child(title)
                .when(matches!(&d.resume_row, Some(ResumeRow::Device(id)) if id == &entry.id),
                    |n| n.track_focus(&d.row_anchor))
                .when_some(date, |n, value| {
                    let face = sharing_face(12., 400., c.muted);
                    let lines = face.normal_lines(&interface::translated!("최근 연결 {}", value), px(body_width), None, w);
                    n.child(shaped_paragraph(lines, body_width, leading(face.size, 1.5)))
                });
            let mut device = row().w_full().py(px(13.)).gap(px(12.)).flex_wrap()
                .when(i > 0, |n| n.border_t_1().border_color(rgb(c.line)).mt(px(-10.))).child(details);
            if confirming {
                let text = format!("{} {}", interface::tr("이 기기의 등록을 해제할까요? 다시 사용하려면 QR로 등록해야 합니다."),
                    interface::tr("이 기기의 전송과 요청도 함께 종료됩니다."));
                let note = sharing_face(12., 400., c.ink);
                let note_width = (width - 24.).max(1.);
                let lines = note.normal_lines(&text, px(note_width), None, w);
                let caption = |text: &str, color| {
                    let face = sharing_face(13., 600., color);
                    shaped_caption(face.shape(text, w), leading(face.size, 1.25))
                };
                let mut actions = row().w_full().justify_end().gap(px(8.))
                    .child(self.sharing_button(outline(c).h(px(button_height())).child(caption(interface::tr("취소"), c.ink)), "unpair-cancel", Hover::Service, cx,
                        |s, w, cx| s.work.share.direct.unpair_controls(None, w, cx)));
                let confirm = outline(c).h(px(button_height())).bg(rgb(mix(c.card, c.danger, 0.1)))
                    .child(caption(unlink_label, c.danger));
                actions = if d.busy { actions.child(confirm.opacity(0.5)) }
                    else { actions.child(self.sharing_button(confirm, "unpair-ok", Hover::Revoke, cx, Self::revoke_direct)) };
                device = device.child(col().w_full().p(px(12.)).rounded(c.round(8.)).bg(rgb(c.soft)).gap(px(8.))
                    .child(shaped_paragraph(lines, note_width, leading(note.size, 1.6))).child(actions));
            } else {
                let height = shaped_height(&status, w);
                device = device.child(row().flex_none().py(px(3.)).px(px(9.)).gap(px(5.)).rounded_full()
                    .bg(rgb(c.tint)).child(dot(5., c.accent)).child(shaped_caption(status, height)));
                let unlink = center().h(px(button_height())).px(px(2.)).rounded(c.round(8.))
                    .font(interface::ui_font(600.)).text_size(px(unlink_face.size))
                    .text_color(rgb(c.accent)).child(unlink_label);
                if d.busy { device = device.child(unlink.opacity(0.45)); }
                else {
                    let selected = entry.clone();
                    device = device.child(self.sharing_button(unlink, ("unpair", i), Hover::Unlink, cx, move |s, w, cx| {
                        s.work.share.direct.unpair_controls(Some(selected.clone()), w, cx);
                    }));
                }
            }
            group = group.child(device);
        }
        group.child(self.transfers_box(width, w, cx))
    }

    fn direct_libraries(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.share.direct;
        let mut group = self.sharing_card().w_full().gap(px(10.)).flex_1()
            .child(device_heading("모바일 탐색 라이브러리", c, w));
        if d.base.is_none() { return group; }
        if self.lib.registrations.is_empty() {
            return group.child(hint("설정에서 라이브러리 폴더를 등록하면 연결한 기기에서 바로 탐색할 수 있습니다.", c));
        }
        let mut list = col().w_full().min_w_0().id("readive-libraries").overflow_y_scroll();
        let height = 50.;
        for (i, reg) in self.lib.registrations.iter().enumerate() {
            let item = row().w_full().flex_none().h(px(height)).gap(px(8.))
                .when(i != 0, |n| n.border_t_1().border_color(rgb(c.line)))
                .child(icon("Folder", 16., c.muted))
                .child(line(reg.title(), 13., 530., c.ink).flex_1().min_w_0())
                .when_some(self.lib.scan_states.get(i), |n, status| {
                    n.child(label(interface::translated!("{}권", number(status.indexed)), 12., 400., c.muted))
                });
            list = list.child(style::title_hint(item.id(("readive-library", i)), reg.path.to_string_lossy().into_owned(), c));
        }
        let extent = (height * self.lib.registrations.len() as f32).min((self.height * 0.34).clamp(200., 400.));
        group = group.child(col().h(px(extent)).flex_none().child(self.scroll_region(list.h_full(), &d.libraries, 59, cx)));
        group
    }

    pub(in crate::work::sharing) fn direct_view(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let m = &self.work.share;
        let d = &m.direct;
        let padding = (self.width * 0.03).clamp(22., 50.);
        let gap = (self.width * 0.016).clamp(14., 20.);
        let gutter = if d.scroll.max_offset().y > px(0.) { 10. } else { 0. };
        let width = (self.width - gutter).min(1500.);
        let columns = width - padding * 2.;
        let compact = columns <= 750.;
        let card = if compact { columns } else { (columns - gap) / 2. };
        let content = (card - ((self.width * 0.018).clamp(16., 24.) + 1.) * 2.).max(1.);
        let layout = if compact { col().w_full() } else { row().w_full().items_stretch() };
        let details = col().when(compact, |n| n.w_full().flex_none()).when(!compact, |n| n.flex_1().min_w_0())
            .child(self.direct_qr(content, w, cx).w_full().when(!compact, |n| n.flex_1()).when(compact, |n| n.flex_none()));
        let devices = col().gap(px(gap)).when(compact, |n| n.w_full().flex_none())
            .when(!compact, |n| n.flex_1().min_w_0())
            .child(self.direct_devices(content, w, cx))
            .when(!d.status_failed && d.base.is_some(), |n| n.child(self.direct_libraries(w, cx).when(compact, |n| n.flex_none())));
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
            .child(self.service_logs(columns, w, cx));
        let body = col().items_center().size_full().pr(px(gutter)).id("direct").overflow_y_scroll().child(inner);
        col().relative().size_full().bg(rgb(c.bg)).child(self.scroll_region(body, &d.scroll, 58, cx))
            .children(self.service_address_options(w, cx))
    }

    pub(crate) fn direct_prompt(&self,cx:&Context<Self>)->Option<Div> {
        if self.work.share.direct.approval.is_some() {
            return Some(div().absolute().inset_0().occlude());
        }
        let p=self.work.share.direct.prompt.clone()?;
        let second=p.clone();
        let c=self.c;
        let dialog=card(c).w(px(470_f32.max(interface::size(406.)))).max_w_full().p(px(24.)).gap(px(16.)).shadow(shadow(0x00000024,9.,32.))
            .child(row().gap(px(7.)).child(icon("ShieldCheck",18.,c.accent)).child(label("리디브 기기 등록",14.,660.,c.accent)))
            .child(label("리디브 화면과 확인 코드가 같습니까?",18.,700.,c.ink).whitespace_normal())
            .child(line(crate::interface::translated!("요청 기기: {}",p.name),14.,560.,c.ink))
            .child(center().min_h(px(62.)).p(px(8.)).rounded(px(8.)).bg(rgb(c.tint)).child(label(interface::translated!("확인 코드: {}", p.code), 20., 710., c.accent).text_center().whitespace_normal()))
            .child(hint(APPROVAL_HELP,c))
            .child(row().justify_end().gap(px(9.))
                .child(button(outline(c).child(label("거절",13.,640.,c.ink)),"direct-deny",c,cx,move|s,_,cx|s.decide_direct(&p,false,cx)))
                .child(button(chip("CircleCheck","코드가 같습니다 · 승인",c),"direct-allow",c,cx,move|s,_,cx|s.decide_direct(&second,true,cx))));
        Some(center().absolute().inset_0().occlude().child(style::backdrop(c.scrim(), 4.))
            .child(self.work.share.gate.wrap(dialog.rounded(px(24.)))))
    }
}
