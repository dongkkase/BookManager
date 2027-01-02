use super::*;
use super::review::{section_heading, size_text, text_button};
use crate::work::sharing::panel::{action_height, button_height, hint, sharing_face};

impl Desk {
    fn transfer_status(&self, job: &Progress, index: usize, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.share.direct;
        let name = d.devices.iter().find(|dev| dev.id == job.device)
            .map_or_else(|| interface::tr("받을 기기"), |v| v.name.as_str());
        let mut origin = interface::tr(if job.mobile { "모바일에서 선택한 다운로드" } else { "PC에서 보내기" }).to_owned();
        let in_list = index < d.jobs.len();
        if in_list && !job.destination.is_empty() { origin.push_str(&format!(" · {}", job.destination)); }
        let color = match job.state.as_str() {
            "completed" => c.good,
            "failed" => c.danger,
            _ => c.ink,
        };
        let body = sharing_face(13., 400., c.ink);
        let small = sharing_face(12., 400., c.muted);
        let step = leading(body.size, 1.6);
        let row_height = leading(small.size, 1.6);
        let cancel = (!job.done()).then(|| {
            sharing_face(13., if in_list { 600. } else { 400. }, c.ink).shape(interface::tr("취소"), w)
        });
        // A finished job has no action column. Leave the button's padding,
        // border and grid gap out of the space available to its text.
        let available = (width - cancel.as_ref().map_or(0., |line| f32::from(line.width) + 32.)).max(1.);
        let name = name.trim();
        let text = format!("{} · {}", name, interface::readive(job.status()));
        let mut heading = col().w_full().flex_none();
        // The name and status wrap together. Only the name is bold.
        let mut remaining = name;
        for line in body.normal_lines(&text, px(available), None, w) {
            let (prefix, status) = if let Some(rest) = remaining.strip_prefix(line.text.as_ref()) {
                remaining = rest.trim_start();
                (line.text.as_ref(), "")
            } else {
                let prefix = std::mem::take(&mut remaining);
                (prefix, line.text.strip_prefix(prefix).unwrap_or_default())
            };
            let mut part = row().w_full().h(px(step));
            if !prefix.is_empty() {
                part = part.child(shaped_caption(sharing_face(13., 700., color).shape(prefix, w), step));
            }
            if !status.is_empty() {
                part = part.child(shaped_caption(body.shape(status, w), step));
            }
            heading = heading.child(part);
        }
        let count = interface::readive_progress(job.total, job.saved);
        let paragraph = |text: &str, face: Lettering, step| {
            let lines = face.normal_lines(text, px(available), None, w);
            shaped_paragraph(lines, available, step)
        };
        let mut detail = col().flex_1().min_w_0()
            .when(in_list && matches!(&d.resume_row, Some(ResumeRow::Transfer(id)) if id == &job.id),
                |n| n.track_focus(&d.row_anchor))
            .child(heading).child(paragraph(&origin, small, row_height));
        if !job.title.is_empty() {
            let text = small.ellipsis(job.title.clone(), row_height).w_full().id(("readive-job-title", index));
            detail = detail.child(style::title_hint(text, job.title.clone(), c));
        }
        detail = detail.child(paragraph(&format!("{} · {}", count, size_text(job.size)), body, step));
        if job.failed > 0 {
            detail = detail.child(paragraph(&interface::translated!("{}개 항목 실패", number(job.failed)), body, step));
        }
        let mut item = row().w_full().gap(px(10.)).child(detail);
        if let Some(caption) = cancel {
            let height = if in_list { button_height() } else { (step + 14.).max(32.) };
            let line = if in_list { leading(body.size, 1.25) } else { step };
            let cancel = outline(c).h(px(height)).child(shaped_caption(caption, line));
            item = if !d.busy && d.devices.iter().any(|device| device.id == job.device) {
                let target = job.clone();
                item.child(self.sharing_button(cancel, ("cancel-delivery", index), if in_list { Hover::Service } else { Hover::Outline }, cx,
                    move |s, w, cx| s.cancel_delivery(target.clone(), w, cx)))
            } else { item.child(cancel.opacity(0.5)) };
        }
        let fraction = job.saved.min(job.total) as f32 / job.total.max(1) as f32;
        col().gap(px(10.)).w_full().flex_none()
            .py(px(12.)).border_t_1().border_color(rgb(c.line))
            .child(item)
            .child(div().w_full().h(px(7.)).rounded_full().bg(rgb(c.line))
                .child(div().h_full().rounded_full().bg(rgb(c.accent)).w(relative(fraction))))
    }

    pub(in crate::work::sharing::connection) fn transfers_box(&self, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.share.direct;
        let ready = d.running() && !d.status_failed && !d.busy && !d.devices.is_empty();
        let color = if ready { c.button } else { c.disabled };
        let send = center().w_full().h(px(action_height())).gap(px(7.)).rounded(px(9.))
            .border_1().border_color(rgb(if ready { c.accent } else { c.line })).bg(rgb(if ready { c.accent } else { c.soft }))
            .child(icon("Send", 15., color)).child(shaped_caption(
                sharing_face(13., 600., color).shape(interface::tr("리디브로 전송"), w), leading(interface::size(13.), 1.25)));
        let mut group = col().w_full().flex_none().gap(px(10.));
        if ready {
            group = group.child(self.sharing_button(send, "send-picker", Hover::Primary, cx, Self::choose_delivery));
        } else { group = group.child(send.opacity(0.5)); }
        if d.base.is_none() || d.status_failed { return group; }
        let header = center().gap(px(7.)).min_h(px(26.)).mb(px(-4.)).w_full()
            .child(icon("History", 15., c.accent)).child(label("전송 작업", 13., 600., c.accent));
        group = group.child(click(header, "send-history", cx, |s, _, _| {
            let panel = &mut s.work.share.direct;
            panel.history_open = !panel.history_open;
        }).hover(|n| n.underline()));
        if !d.history_open { return group; }
        if d.jobs.is_empty() { return group.child(hint("전송 작업이 없습니다.", c)); }
        let scroll = &d.history_scroll;
        let measured = (scroll.bounds(), scroll.max_offset());
        let gutter = if measured.1.y > px(0.) { 10. } else { 0. };
        let mut jobs = col().w_full().max_h(px(300.)).min_h_0().id("readive-jobs").overflow_y_scroll()
            .smooth_scroll(scroll).on_scroll(cx.listener(|_, _, _, cx| cx.notify()));
        for (i, job) in d.jobs.iter().enumerate() {
            jobs = jobs.child(self.transfer_status(job, i, width - gutter, w, cx));
        }
        let check = scroll.clone();
        let owner = cx.entity_id();
        group.child(col().relative().w_full().flex_none().pr(px(gutter))
            .on_children_prepainted(move |_, w, _| {
                if measured != (check.bounds(), check.max_offset()) { w.on_next_frame(move |_, cx| cx.notify(owner)); }
            })
            .child(jobs).child(self.scroll_thumb(scroll, f32::from(measured.0.size.height), 64, cx)))
    }

    pub(super) fn delivery_wait(&self, text: &'static str, cx: &Context<Self>) -> Div {
        let c = self.c;
        let spinner = icon("ToolSpinner", interface::size(14.), c.ink);
        let status = row().gap(px(8.)).py(px(12.)).w_full().flex_none();
        let status = if self.automated || cx.global::<crate::settings::Motion>().reduced(cx) {
            status.child(spinner)
        } else {
            status.child(spinner.with_animation(text,
                gpui::Animation::new(Duration::from_millis(800)).repeat().with_max_fps(30.),
                |node, t| node.with_transformation(gpui::Transformation::rotate(gpui::radians(t * std::f32::consts::TAU)))))
        };
        status.child(transfer_hint(text, c).text_color(rgb(c.ink)).flex_1())
    }

    pub(super) fn destination_entry(&self, t: &Dialog, index: usize, width: f32, w: &Window, cx: &Context<Self>) -> (Div, f32) {
        let c = self.c;
        let v = &t.destination.entries[index];
        let folder = v.kind == "directory";
        let icon_size = 14. * interface::scale();
        let amount = (!folder).then(|| {
            let size = v.size.map_or_else(|| interface::readive("파일").into(), size_text);
            sharing_face(12., 400., c.muted).shape(&size, w)
        });
        let end = amount.as_ref().map_or(icon_size, |line| f32::from(line.width));
        let available = width - 20. - 2. * 9. - icon_size - end;
        let color = if folder { c.ink } else { c.muted };
        let (label, lines) = self.transfer_label((Passage::TransferDestinations, index),
            &v.name, available, color, w, cx);
        let divider = index + 1 < t.destination.entries.len();
        let height = (lines.max(icon_size) + if divider { 17. } else { 16. }).max(36.);
        let node = row().relative().w_full().gap(px(9.)).h(px(height)).px(px(10.))
            .when(divider, |n| n.border_b_1().border_color(rgb(c.line)))
            .child(icon(if folder { "ToolFolder" } else { "ToolFile" }, icon_size, color))
            .child(label);
        if let Some(amount) = amount {
            let step = shaped_height(&amount, w);
            return (node.child(shaped_caption(amount, step)), height);
        }
        let node = node.child(icon("ToolAngleRight", icon_size, c.ink)).child(t.highlight(true, index, c));
        if !t.selectable(true, index) { return (node.opacity(0.5), height); }
        let id = ("dest-open", index);
        let node = self.sharing_hover(node.id(id).cursor_pointer(), id, Hover::Row, cx);
        let item = node.on_click(cx.listener(move |s, _, w, cx| {
            s.focus.focus(w, cx);
            s.browse_device("open", Some(index));
            cx.stop_propagation();
            cx.notify();
        }));
        (div().child(item), height)
    }

    fn destinations_box(&self, t: &Dialog, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let dest = &t.destination;
        let mut area = col().min_w_0().w_full().p(px(14.)).child(section_heading("ToolFolderOpen", "저장 위치 선택", c));
        let d = &self.work.share.direct;
        let Some(device) = t.device.as_ref().filter(|_| !d.status_failed && d.running()) else {
            return area.child(center().flex_col().w_full().min_h(px(132.)).gap(px(12.))
                .child(icon("ToolFolderOpen", interface::size(26.), c.muted))
                .child(transfer_hint("기기를 연결하면 저장 위치가 표시됩니다.", c).text_center())
                .child(transfer_hint("(리디브앱을 실행해주세요)", c).text_center()));
        };
        let locked = t.sending || dest.request.is_some();
        let action = |image, title, id: &'static str, op: &'static str, disabled| {
            let base = center().w(px(30.)).h(px((interface::size(14.) + 12.).max(30.))).rounded(c.round(8.))
                .border_1().border_color(rgb(c.line)).bg(rgb(c.card)).child(icon(image, interface::size(14.), c.ink));
            if disabled { base.opacity(0.5).into_any_element() }
            else { style::title_hint(self.sharing_button(base, id, Hover::Outline, cx, move |s, _, _| s.browse_device(op, None)), title, c).into_any_element() }
        };
        let path = if dest.trail.is_empty() { device.name.clone() } else { dest.path() };
        area = area.child(row().w_full().gap(px(8.)).mt(px(2.)).flex_none()
            .child(action("ChevronUp", interface::readive("상위 폴더"), "dest-up", "up", locked || dest.trail.len() < 2))
            .child(self.selectable(text_style(12., 400., c.ink).min_w_0().flex_1().whitespace_normal(),
                Passage::TransferPaths, 0, path, cx))
            .child(action("ToolRotateRight", "새로고침", "dest-refresh", "refresh", locked)));
        if dest.request.is_some() { area = area.child(self.delivery_wait("보관함을 불러오는 중…", cx)); }
        if dest.failed {
            area = area.child(label(interface::tr("저장 위치를 불러오지 못했습니다. 같은 LAN에서 리디브를 열고 새로고침하세요."), 13., 400., c.danger)
                .line_height(px(leading(interface::size(13.), 1.6))).whitespace_normal());
        } else if dest.entries.is_empty() && dest.request.is_none() {
            area = area.child(col().w_full().my(px(10.)).py(px(16.)).px(px(10.)).border_1().rounded(px(4.))
                .border_color(rgb(c.line)).child(transfer_hint("빈 폴더입니다. 이 위치에 저장할 수 있습니다.", c)));
        }
        if !dest.entries.is_empty() {
            area = area.child(self.transfer_list(t, true, dest.entries.len(), w, cx).my(px(10.)));
        }
        if dest.more.is_some() {
            let more = text_button(interface::readive("더 보기"), c);
            let bar = row().w_full().flex_none();
            area = area.child(if dest.failed || locked { bar.child(more.opacity(0.5)) }
                else { bar.child(self.sharing_button(more, "dest-more", Hover::Transparent, cx,
                    |s, _, _| s.browse_device("more", None))) });
        }
        area
    }

    fn transfer_result(&self, t: &Dialog, id: &str, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.share.direct;
        let job = d.jobs.iter().find(|job| job.id == id);
        let state = job.map_or("queued", |item| item.state.as_str());
        let (title, image) = match state {
            "completed" => ("전송을 완료했습니다", "ToolCircleCheck"),
            "cancelled" => ("전송이 취소되었습니다", "ToolCircleInfo"),
            "failed" => ("전송을 완료하지 못했습니다", "ToolCircleInfo"),
            "receiving" | "accepted" => ("파일을 전송하고 있습니다", "ToolTowerBroadcast"),
            _ => ("리디브에서 수신을 확인해 주세요", "ToolTowerBroadcast"),
        };
        let sub = if job.is_some_and(|v| v.done()) { "리디브에서 전송 결과를 확인해 주세요." }
            else { "이 창을 닫아도 전송은 계속됩니다." };
        let target = t.device.as_ref().map(|v| v.name.clone()).unwrap_or_default();
        let tone = if state == "failed" { c.danger } else { c.accent };
        let title = sharing_face(16., 600., c.ink).shape(interface::tr(title), w);
        let title_height = shaped_height(&title, w);
        // The inline icon sits 0.125em below the surrounding text baseline.
        let font = sharing_face(13., 400., c.ink);
        let icon_size = 28. * interface::scale();
        let icon_height = icon_size + (f32::from(font.shape(" ", w).descent.round()) - font.size * 0.125).max(0.);
        let mut body = col().w_full().flex_none().pb(px(4.)).child(transfer_hint(sub, c))
            .child(col().w_full().items_center().gap(px(12.)).px(px(12.)).pt(px(30.)).pb(px(24.)).text_center()
                .child(center().h(px(icon_height)).child(icon(image, icon_size, tone)))
                .child(shaped_caption(title, title_height))
                .when(state == "queued", |n| n.child(transfer_hint("리디브 앱을 열고 수신 요청을 확인하면 다운로드가 시작됩니다.", c))))
            .child(row().w_full().gap(px(8.)).mb(px(18.)).child(icon("ToolFolderOpen", interface::size(14.), c.muted))
                .child(self.selectable(text_style(13., 400., c.muted).flex_1().min_w_0().whitespace_normal(),
                    Passage::TransferPaths, 0, format!("{} · {}", target, t.destination.selected_name()), cx)));
        if let Some(job) = job {
            body = body.child(col().w_full().rounded(px(12.)).py(px(14.)).px(px(16.)).gap(px(10.))
                .border_1().border_color(rgb(c.line)).bg(rgb(c.panel))
                .child(label("전송 작업", 13., 600., c.ink)).child(self.transfer_status(job, d.jobs.len(), width - 34., w, cx)));
        }
        body
    }

    fn transfer_form(&self, t: &Dialog, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let narrow = self.width <= 700.;
        let area = if narrow { col() } else { row().items_stretch() };
        let left = self.destinations_box(t, w, cx).when(!narrow, |n| n.w(relative(0.45)).flex_none());
        let right = self.review_box(t, w, cx).rounded_r(px(11.)).border_color(rgb(c.line))
            .when(narrow, |n| n.border_t_1()).when(!narrow, |n| n.flex_1().border_l_1());
        let content = area.w_full().mt(px(16.)).flex_none().border_1().border_color(rgb(c.line)).rounded(px(12.))
            .bg(rgb(c.panel)).overflow_hidden().child(left).child(right);
        col().w_full().flex_none().child(self.peer_picker(t, cx)).child(content)
            .when(t.plan.is_some(), |n| n.child(self.transfer_confirmation(t, cx)))
    }

    fn transfer_footer(&self, t: &Dialog, cx: &Context<Self>) -> Div {
        let c = self.c;
        let action = |text, primary| center().min_w(px(if primary { 116. } else { 76. }))
            .h(px(((interface::size(13.) * 1.44).round() + 14.).max(32.))).rounded(c.round(8.)).px(px(10.)).border_1()
            .border_color(rgb(if primary { c.accent } else { c.line })).bg(rgb(if primary { c.accent } else { c.card }))
            .child(label(text, 13., 400., if primary { c.button } else { c.ink }));
        let bar = row().gap(px(8.)).flex_none().justify_end();
        let close = action("닫기", false);
        let mut buttons = if t.sending { bar.child(close.opacity(0.5)) }
            else { bar.child(self.sharing_button(close, "send-done", Hover::Outline, cx, Self::dismiss_delivery)) };
        let tiny = self.width <= 700.;
        let footer = if tiny { col().items_end() } else { row() };
        let mut footer = footer.w_full().flex_none().px(px(20.)).py(px(14.)).gap(px(12.))
            .bg(rgb(c.bg)).rounded_b((c.card_radius() - px(1.)).max(px(0.))).border_t_1().border_color(rgb(c.line)).justify_end();
        if t.job.is_none() {
            let reason = t.block(&self.work.share.direct);
            footer = footer.child(transfer_hint(reason.unwrap_or("준비되었습니다. 전송을 시작하세요."), c)
                .when(tiny, |n| n.w_full()).when(!tiny, |n| n.flex_1()));
            let start = action(if t.sending { "전송 준비 중…" } else { "전송 시작" }, true);
            buttons = if reason.is_none() {
                buttons.child(self.sharing_button(start, "send-start", Hover::Primary, cx, Self::enqueue_delivery))
            } else { buttons.child(start.opacity(0.5)) };
        }
        footer.child(buttons)
    }

    pub(crate) fn delivery_view(&self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let d = &self.work.share.direct;
        let t = d.shipment.as_ref()?;
        let c = self.c;
        let close = center().w(px(30.)).h(px((interface::size(14.) + 12.).max(30.))).rounded(c.round(8.))
            .border_1().border_color(rgba(0)).child(icon("ToolXmark", interface::size(14.), c.ink));
        let top = row().w_full().flex_none().gap(px(9.)).py(px(14.)).px(px(20.)).bg(rgb(c.bg))
            .rounded_t((c.card_radius() - px(1.)).max(px(0.))).border_b_1().border_color(rgb(c.line)).child(icon("ToolTowerBroadcast", interface::size(14.), c.accent))
            .child(label("리디브로 전송", 14., 700., c.ink)).child(grow());
        let top = if t.sending { top.child(close.opacity(0.5)) } else {
            let close = keyboard::click_with_focus(close, "send-close".into(), Some(&t.close_focus), cx, Self::dismiss_delivery);
            top.child(style::title_hint(self.sharing_hover(close, "send-close", Hover::Transparent, cx), "닫기", c))
        };
        let width = (self.width - 40.).min(if t.job.is_some() { 680. } else { 940. });
        let scroll = &t.body;
        let right = if scroll.max_offset().y > px(0.) { 28. } else { 18. };
        let content = if let Some(id) = &t.job { self.transfer_result(t, id, width - 20. - right, w, cx) }
            else { self.transfer_form(t, w, cx) };
        let body = col().w_full().min_h_0().py(px(16.)).pl(px(18.)).pr(px(right))
            .id("delivery-body").overflow_y_scroll().smooth_scroll(scroll)
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify())).child(content)
            .when_some(t.error.as_deref().or(d.status_failed.then_some(STATUS_FAILED)), |n, msg|
                n.child(transfer_hint(msg, c).py(px(12.)).flex_none().text_color(rgb(c.danger))));
        let measured = (scroll.bounds(), scroll.max_offset());
        let check = scroll.clone();
        let owner = cx.entity_id();
        let viewport = col().relative().w_full().min_h_0()
            .on_children_prepainted(move |_, w, _| {
                if measured != (check.bounds(), check.max_offset()) { w.on_next_frame(move |_, cx| cx.notify(owner)); }
            }).child(body).child(self.scroll_thumb(scroll, f32::from(measured.0.size.height), 60, cx));
        let card = col().relative().w(px(width)).max_h(px(self.height - 40.)).min_h_0()
            .bg(rgb(c.card)).rounded(c.card_radius()).shadow(c.floating_shadow()).overflow_hidden()
            .border_1().border_color(rgb(c.line)).child(top).child(viewport).child(self.transfer_footer(t, cx));
        Some(center().absolute().inset_0().size_full().occlude().child(style::backdrop(c.scrim(), 6.))
            .child(col().relative().max_h_full().min_h_0().child(self.work.share.gate.wrap(card))
                .when(self.keys.focus_visible(self.work.share.gate.root(), w), |n| {
                    let radius = f32::from(c.card_radius());
                    n.child(visible_ring(c.accent, if radius > 0. { radius + 4. } else { 0. }, 4.))
                })))
    }
}
