use super::*;

pub(super) fn hint(s: &str, c: Colors) -> Div {
    label(interface::tr(s).to_owned(), 12., 400., c.muted)
        .line_height(px(leading(interface::size(12.), 1.65))).whitespace_normal().min_w_0()
}

// Smaller labels inherit the workspace's letter spacing in pixels.
pub(super) fn sharing_face(size: f32, weight: f32, ink: u32) -> Lettering {
    let mut face = Lettering::workspace(size, weight, ink);
    face.spacing = -0.015 * interface::size(13.) / face.size;
    face
}

pub(super) fn description(text: &str, width: f32, ratio: f32, c: Colors, w: &Window) -> Div {
    let face = sharing_face(12., 400., c.muted);
    let lines = face.wrap_lines(interface::tr(text), px(width.max(1.)), None, w);
    shaped_paragraph(lines, width, leading(face.size, ratio))
}

// The workspace has independent minimum heights for inputs and buttons.
// Text and the two borders can make an input taller than its minimum.
pub(super) fn input_height(padding: f32) -> f32 {
    interface::size(28.).max((interface::size(13.) * 1.3).round() + 2. * (padding + 1.))
}

pub(super) fn button_height() -> f32 {
    interface::size(28.).max(34.)
}

pub(super) fn action_height() -> f32 {
    interface::size(28.).max(36.)
}

pub(super) fn input_caption(caption: Div, index: usize, field: &Entity<TextInput>, enabled: bool,
    cx: &Context<Desk>) -> AnyElement {
    if !enabled { return caption.into_any_element(); }
    let focus = field.focus_handle(cx);
    caption.id(("service-label", index)).on_click(move |_, w, cx| {
        focus.focus(w, cx);
        cx.stop_propagation();
    }).into_any_element()
}

pub(super) fn state_badge(text: impl interface::Caption, ink: u32, bg: u32) -> Div {
    row().flex_none().py(px(3.)).px(px(9.)).gap(px(5.)).rounded_full()
        .bg(rgb(bg)).child(dot(5., ink)).child(label(text, 11., 600., ink))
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
            .child(col().flex_1().gap(px(7.)).child(c.heading(title, 25., 750.).line_height(px(leading(interface::size(25.), 1.36))))
                .child(hint(intro, c)));
        let switch = center().h(px(action_height())).gap(px(7.)).rounded(px(9.)).border_1();
        if direct {
            head.child(self.sharing_button(switch.px(px(13.)).border_color(rgb(c.line)).bg(rgb(c.card))
                .child(icon("Server", 16., c.ink)).child(label("공유 서버", 13., 600., c.ink)),
                "sharing-switch", Hover::Service, cx, |s, w, cx| {
                    let m = &mut s.work.share;
                    m.direct.open = false;
                    m.direct.dismiss();
                    m.scroll.set_offset(Point::default());
                    s.focus.focus(w, cx);
                }))
        } else {
            head.child(self.sharing_button(switch.px(px(14.)).border_color(rgb(c.accent)).bg(rgb(c.accent))
                .child(icon("Smartphone", 16., c.button)).child(label("리디브 연동", 13., 600., c.button)),
                "sharing-switch", Hover::Primary, cx, Self::show_direct))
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
        let box_=row().flex_1().h(px(input_height(5.))).px(px(10.)).gap(px(5.)).rounded(c.round(8.)).border_1().border_color(rgb(c.line))
            .bg(rgb(if m.disabled(i) { c.panel } else { c.card })).text_color(rgb(c.ink))
            .text_size(px(interface::size(13.))).font(interface::ui_font(400.))
            .relative().when(m.focus == Some(i), |n| n.child(visible_ring(c.accent, f32::from(c.round(8.)) + 4., 5.)));
        let mut field=if m.disabled(i) {
            let text = match i {
                0..=2 => m.draft.ports[i].to_string(),
                3 => m.draft.username.clone(),
                _ => "•".repeat(m.draft.password.chars().count()),
            };
            box_.child(line(text,13.,520.,c.muted).flex_1().min_w_0())
        } else {
            TextInput::padded(&m.fields[i], box_)
        };
        if i < 3 && !m.disabled(i) { field = self.port_field(field, &m.fields[i], i, cx); }
        if i == 4 {
            let disabled = m.disabled(i);
            let eye = center().w(px(34.)).h(px(button_height())).flex_none()
                .absolute().right(px(-1.)).top(px(-1.)).rounded(c.round(8.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .when(!disabled, |n| n.child(canvas(|_, _, _| (), move |bounds, _, w, _| {
                    if w.last_input_was_keyboard() && bounds.contains(&w.mouse_position()) {
                        w.paint_quad(fill(bounds, rgb(c.soft)).corner_radii(c.round(8.))
                            .border_widths(px(1.)).border_color(rgb(c.edge)));
                    }
                }).absolute().inset_0()))
                .child(icon(if m.visible { "SolidEye" } else { "ReaderEyeSlash" }, 14., c.muted));
            field = field.pr(px(38.));
            field = if disabled { field.child(eye.opacity(0.5)) } else {
                let toggle = self.sharing_button(eye.border_1().border_color(rgba(0)), "show-password", Hover::Icon, cx,
                    |s, _, cx| s.work.share.mask(!s.work.share.visible, cx));
                field.child(toggle)
            };
        }
        field
    }

    fn protocol_card(&self, kind: Protocol, width: f32, w: &Window, cx: &Context<Self>) -> Div {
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
        // Horizontal badge padding, dot, label gap and header gap.
        let available = width - 18. - 5. - 5. - 10. - plain_width(w, interface::tr(status), 11., 600.);
        let field_label = |i: usize, caption| input_caption(caption, i, &m.fields[i], !m.disabled(i), cx);
        let badge = state_badge(status, tone, if active { c.tint } else { c.soft });
        let copy = center().w(px(38.)).h(px(interface::size(28.).max(34.))).rounded(c.round(8.))
            .child(icon("Copy", 16., c.muted));
        let copy = if !m.enabled() || m.fields[index].read(cx).content.is_empty() {
            copy.opacity(0.5).into_any_element()
        } else { style::title_hint(self.sharing_button(copy.border_1().border_color(rgba(0)), ("copy-link", index), Hover::Icon, cx, move |s, _, cx| {
            if !s.work.share.enabled() { return; }
            cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
            let ok = cx.read_from_clipboard().and_then(|v| v.text()).as_deref() == Some(url.as_str());
            if ok {
                s.work.share.note(crate::interface::translated!("{} 주소를 복사했습니다.", title), false);
                s.message("주소를 복사했습니다.", cx);
            } else { s.work.share.fail("클립보드에 주소를 복사하지 못했습니다."); }
        }), "URL 복사", c).into_any_element() };
        let mut panel = col().w_full().flex_none().gap(px(12.)).py(px((self.width * 0.016).clamp(14., 20.)))
            .child(row().w_full().items_start().gap(px(10.))
                .child(col().flex_1().min_w_0().gap(px(7.)).child(row().gap(px(10.)).child(icon(image, 19., c.accent))
                    .child(label(heading, 16., 700., c.ink).min_w_0()
                        .line_height(px((interface::size(16.) * 1.44).ceil())).whitespace_normal()))
                    .child(description(body, available, 1.65, c, w)))
                .child(badge))
            .child(row().relative().h(px(input_height(10.))).w_full().rounded(c.round(8.)).pr(px(3.)).bg(rgb(c.soft))
            .child(TextInput::padded(&m.urls[index], row().flex_1().min_w_0().h_full().px(px(13.)).font_family(if cfg!(target_os = "macos") { "Menlo" } else { "Consolas" })
                    .text_size(px(interface::size(13.))).text_color(rgb(c.ink)).font_weight(FontWeight(400.))
                .relative().when(m.focus == Some(7 + index), |n| n.child(visible_ring(c.accent, f32::from(c.round(8.)) + 4., 4.)))))
                .child(copy));
        if kind == Protocol::Dav {
            panel = panel.child(col().gap(px(8.)).pt(px(2.)).pb(px(2.)).child(label("WebDAV 계정", 13., 600., c.ink))
                .child(row().w_full().gap(px(14.))
                    .child(col().flex_1().gap(px(6.)).child(field_label(3, label("아이디:", 12., 500., c.muted)))
                        .child(row().w_full().child(self.service_field(3, cx))))
                    .child(col().flex_1().gap(px(6.)).child(field_label(4, label("비밀번호:", 12., 500., c.muted)))
                        .child(row().w_full().child(self.service_field(4, cx))))));
        }
        let caption = if waiting { interface::tr("처리 중").to_owned() }
            else if active { interface::translated!("{} 서버 끄기", title) }
            else { interface::translated!("{} 서버 켜기", title) };
        let control = outline(c).h(px(action_height())).px(px(if active { 13. } else { 14. })).rounded(c.round(9.))
            .when(!active, |n| n.bg(rgb(c.accent)).border_color(rgba(0)))
            .font(interface::ui_font(600.)).text_size(px(interface::size(13.)))
            .text_color(rgb(if active { c.ink } else { c.button })).child(caption);
        let action=if m.enabled() {
            self.sharing_button(control, ("toggle-service", index), if active { Hover::Stop } else { Hover::Primary },
                cx, move |s, w, cx| s.toggle_service(kind, w, cx)).into_any_element()
        } else {control.opacity(0.5).into_any_element()};
        panel.child(row().w_full().gap(px(10.)).child(field_label(index, label("포트", 13., 400., c.ink)))
            .child(row().w(px(interface::size(13.) * 7.5)).flex_none().child(self.service_field(index,cx))).child(grow()).child(action))
    }

    fn network_box(&self, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c=self.c;
        let m=&self.work.share;
        let change=m.enabled() && m.count()==0;
        let ip=m.draft.address;
        let name=m.devices.iter().find(|d|d.ip==ip).map(|d|format!("{} · {ip}",d.name)).unwrap_or_else(||ip.to_string());
        let details = center().size(px(26.)).rounded(c.round(8.))
            .when(m.help, |n| n.bg(rgb(c.tint))).child(icon("Info", 16., if m.help { c.accent } else { c.muted }));
        let help = explain(self.sharing_button(details, "network-help", if m.help { Hover::HelpOpen } else { Hover::Icon }, cx, |s, _, _| {
            s.work.share.help = !s.work.share.help;
        }), "네트워크 설정 안내", c);
        let select = self.sharing_address_picker(name, false, change, w, cx);
        let address = row().w_full().mt(px(4.)).justify_between().flex_wrap().gap(px(10.))
            .child(self.address_caption(label("서버 주소", 13., 600., c.ink).flex_none(), change, cx));
        let panel = self.sharing_card().rounded(c.card_radius()).w_full().gap(px(14.)).flex_none()
            .child(row().w_full().gap(px(7.)).child(label("네트워크 및 보안", 15., 700., c.ink)).child(grow()).child(help))
            .child(address.child(select));
        let slider = m.https.render(c, m.draft.tls);
        let caption = col().flex_1().gap(px(5.))
            .child(label("HTTPS 사용", 13., 600., c.ink))
            .child(description("서버를 모두 끈 뒤 변경할 수 있습니다.", width - 50., 1.65, c, w));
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
                .child(click(slider, "https", cx, flip))
        } else { item.child(caption).child(slider.opacity(0.5)) };
        let note = |s| description(s, width - 24., 1.55, c, w);
        panel.child(hairline(c.line)).child(option)
            .when(m.help, |n| n.child(col().w_full().gap(px(9.)).p(px(12.)).rounded(c.round(7.)).bg(rgb(c.soft))
                .child(note("서버 주소는 연결 링크에 사용됩니다."))
                .child(note("자체 서명 인증서를 사용합니다. 접속 환경이나 클라이언트 앱에서 인증서를 신뢰하지 않으면 모든 공유 서버를 끄고 HTTPS를 해제한 뒤 HTTP 주소로 접속하세요. 특히 OPDS 앱은 HTTP 접속이 필요할 수 있습니다."))
                .child(note("각 서버의 포트는 1024~65535 범위에서 수정할 수 있습니다. 실행 중인 서버의 포트를 변경하려면 먼저 서버를 끄세요."))))
    }

    pub(in crate::work) fn sharing_view(&self,w:&Window,cx:&Context<Self>)->Div {
        let c=self.c;
        let m=&self.work.share;
        if m.direct.open {return self.direct_view(w, cx);}
        let padding=(self.width*0.03).clamp(22.,50.);
        let gap=(self.width*0.016).clamp(14.,20.);
        let compact=self.width<=980.;
        let gutter = if m.scroll.max_offset().y > px(0.) { 10. } else { 0. };
        let inner_width = (self.width - gutter).min(1500.);
        let columns = inner_width - padding * 2.;
        let inset = ((self.width * 0.018).clamp(16., 24.) + 1.) * 2.;
        let sidebar = if compact { columns } else { ((columns - gap) / 2.7).max(312.) };
        let main = if compact { columns } else { columns - gap - sidebar };
        let mut services=self.sharing_card().rounded(c.card_radius()).py(px(0.)).when(!compact,|n|n.flex_1()).when(compact,|n|n.w_full());
        for (i,kind) in Protocol::ALL.into_iter().enumerate() {
            if i>0 {services=services.child(hairline(c.line));}
            services=services.child(self.protocol_card(kind, main - inset, w, cx));
        }
        let side = col().gap(px(gap)).flex_none().w(px(sidebar))
            .child(self.network_box(sidebar - inset, w, cx)).child(self.service_logs(sidebar, w, cx));
        let mut inner=col().w(px(inner_width)).flex_none().p(px(padding)).gap(px(gap))
            .child(self.sharing_header(false, cx));
        if let Some(message)=&m.error {
            inner=inner.child(row().w_full().gap(px(9.)).p(px(10.)).rounded(px(7.)).bg(rgb(mix(c.card,0xd25048,0.09)))
                .child(icon("AlertCircle",16.,0xd25048)).child(line(message.clone(),13.,590.,c.ink).flex_1())
                .child(button(chip("RefreshCw","다시 확인",c),"check-services",c,cx,Self::load_services)));
        }
        let areas=if compact {col().w_full().flex_none()}else{row().w_full().items_stretch().flex_none()};
        inner=inner.child(areas.gap(px(gap)).child(services).child(side));
        col().relative().size_full().bg(rgb(c.bg))
            .child(self.scroll_region(col().items_center().size_full().pr(px(gutter)).id("sharing").overflow_y_scroll().child(inner), &m.scroll, 58, cx))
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
