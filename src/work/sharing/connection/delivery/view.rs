use super::*;
use super::review::{entry_height, section_heading, size_text};
use crate::work::sharing::panel::{action_height, button_height, hint};

impl Desk {
    fn transfer_status(&self, job: &Progress, index: usize, cx: &Context<Self>) -> Div {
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
        let heading = row().w_full().min_h(px(interface::size(20.8))).gap(px(4.)).child(line(name.to_owned(), 13., 650., color).min_w_0())
            .child(label(format!("· {}", interface::readive(job.status())), 13., 460., c.ink).flex_none());
        let count = interface::readive_progress(job.total, job.saved);
        let mut detail = col().flex_1().min_w_0().child(heading)
            .child(line(origin, 12., 440., c.muted).line_height(px(interface::size(19.2))));
        if !job.title.is_empty() {
            let text = line(job.title.clone(), 12., 440., c.muted).line_height(px(interface::size(19.2)))
                .id(("readive-job-title", index));
            detail = detail.child(explain(text, job.title.clone(), c));
        }
        detail = detail.child(label(format!("{} · {}", count, size_text(job.size)), 13., 450., c.ink)
            .line_height(px(interface::size(20.8))));
        if job.failed > 0 {
            detail = detail.child(label(interface::translated!("{}개 항목 실패", number(job.failed)), 12., 500., c.danger));
        }
        let mut item = row().w_full().gap(px(10.)).child(detail);
        if !job.done() {
            let height = if in_list { button_height() } else { interface::size(28.).max(32.) };
            let cancel = outline(c).h(px(height)).px(px(10.)).child(label("취소", 13., 600., c.ink));
            item = if d.running() && !d.busy {
                let target = job.clone();
                item.child(button(cancel, ("cancel-delivery", index), c, cx,
                    move |s, _, cx| s.cancel_delivery(target.clone(), cx)))
            } else { item.child(cancel.opacity(0.45)) };
        }
        let fraction = job.saved.min(job.total) as f32 / job.total.max(1) as f32;
        col().gap(px(10.)).w_full().flex_none()
            .py(px(12.)).border_t_1().border_color(rgb(c.line))
            .child(item)
            .child(div().w_full().h(px(7.)).rounded_full().bg(rgb(c.line))
                .child(div().h_full().rounded_full().bg(rgb(c.accent)).w(relative(fraction))))
    }

    pub(in crate::work::sharing::connection) fn transfers_box(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.share.direct;
        let ready = d.running() && !d.busy && !d.devices.is_empty();
        let color = if ready { c.button } else { c.disabled };
        let send = center().w_full().h(px(action_height())).gap(px(7.)).rounded(px(9.))
            .border_1().border_color(rgb(if ready { c.accent } else { c.line })).bg(rgb(if ready { c.accent } else { c.soft }))
            .child(icon("Send", 15., color)).child(label("리디브로 전송", 13., 600., color));
        let mut group = col().w_full().flex_none().gap(px(10.));
        if ready {
            group = group.child(click(send, "send-picker", cx, Self::choose_delivery)
                .hover(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.14)))).active(|n| n.opacity(0.85)));
        } else { group = group.child(send.opacity(0.5)); }
        if d.base.is_none() { return group; }
        let header = center().gap(px(7.)).min_h(px(26.)).mb(px(-4.)).w_full()
            .child(icon("History", 15., c.accent)).child(label("전송 작업", 13., 600., c.accent));
        group = group.child(click(header, "send-history", cx, |s, _, _| {
            let panel = &mut s.work.share.direct;
            panel.history_open = !panel.history_open;
        }).hover(|n| n.underline()));
        if !d.history_open { return group; }
        if d.jobs.is_empty() { return group.child(hint("전송 작업이 없습니다.", c)); }
        let scroll = &d.history_scroll;
        let mut jobs = col().w_full().max_h(px(300.)).min_h_0().id("readive-jobs").overflow_y_scroll()
            .track_scroll(scroll).on_scroll(cx.listener(|_, _, _, cx| cx.notify()));
        for (i, job) in d.jobs.iter().enumerate() {
            jobs = jobs.child(self.transfer_status(job, i, cx));
        }
        let measured = (scroll.bounds(), scroll.max_offset());
        let check = scroll.clone();
        let owner = cx.entity_id();
        group.child(col().relative().w_full().flex_none()
            .on_children_prepainted(move |_, w, _| {
                if measured != (check.bounds(), check.max_offset()) { w.on_next_frame(move |_, cx| cx.notify(owner)); }
            })
            .child(jobs).child(self.scroll_thumb(scroll, f32::from(measured.0.size.height), 64, cx)))
    }

    pub(super) fn delivery_wait(&self, text: &'static str, cx: &Context<Self>) -> Div {
        let c = self.c;
        let spinner = icon("ToolSpinner", interface::size(14.), c.muted);
        let status = row().gap(px(8.)).py(px(12.)).w_full().flex_none();
        let status = if self.automated || cx.global::<crate::settings::Motion>().reduced(cx) {
            status.child(spinner)
        } else {
            status.child(spinner.with_animation(text,
                gpui::Animation::new(Duration::from_millis(800)).repeat().with_max_fps(30.),
                |node, t| node.with_transformation(gpui::Transformation::rotate(gpui::radians(t * std::f32::consts::TAU)))))
        };
        status.child(hint(text, c).flex_1())
    }

    pub(super) fn destination_entry(&self, index: usize, cx: &Context<Self>) -> Div {
        let c = self.c;
        let Some(t) = &self.work.share.direct.shipment else { return div(); };
        let Some(v) = t.destination.entries.get(index) else { return div(); };
        let folder = v.kind == "directory";
        let node = row().relative().w_full().gap(px(9.)).h(px(entry_height(true))).px(px(10.))
            .when(index + 1 < t.destination.entries.len(), |n| n.border_b_1().border_color(rgb(c.line)))
            .child(icon(if folder { "ToolFolder" } else { "ToolFile" }, interface::size(14.), if folder { c.ink } else { c.muted }))
            .child(line(v.name.clone(), 12., 460., if folder { c.ink } else { c.muted }).flex_1().min_w_0());
        if !folder {
            return node.child(label(v.size.map_or_else(|| interface::tr("파일").into(), size_text), 12., 450., c.muted));
        }
        let node = node.child(icon("ToolAngleRight", interface::size(12.), c.ink)).child(t.highlight(true, index, c));
        if !t.selectable(true, index) { return node.opacity(0.55); }
        div().child(explain(node.id(("dest-open", index)).cursor_pointer()
            .hover(move |n| n.bg(rgb(c.soft))).active(move |n| n.bg(rgb(c.tint)))
            .on_click(cx.listener(move |s, _, _, cx| {
                s.browse_device("open", Some(index));
                cx.stop_propagation();
                cx.notify();
            })), v.name.clone(), c))
    }

    fn destinations_box(&self, t: &Dialog, cx: &Context<Self>) -> Div {
        let c = self.c;
        let dest = &t.destination;
        let mut area = col().min_w_0().w_full().p(px(14.)).child(section_heading("ToolFolderOpen", "저장 위치 선택", c));
        let Some(device) = t.device.as_ref().filter(|_| self.work.share.direct.running()) else {
            return area.child(center().flex_col().w_full().min_h(px(132.)).gap(px(12.))
                .child(icon("ToolFolderOpen", interface::size(26.), c.muted))
                .child(hint("기기를 연결하면 저장 위치가 표시됩니다.", c).text_center())
                .child(hint("(리디브앱을 실행해주세요)", c).text_center()));
        };
        let locked = t.sending || dest.request.is_some();
        let action = |image, title, id: &'static str, op: &'static str, disabled| {
            let base = center().w(px(30.)).h(px((interface::size(14.) + 12.).max(30.))).rounded(c.round(8.))
                .border_1().border_color(rgb(c.line)).bg(rgb(c.card)).child(icon(image, interface::size(14.), c.ink));
            if disabled { base.opacity(0.45).into_any_element() }
            else { explain(button(base, id, c, cx, move |s, _, _| s.browse_device(op, None)), title, c).into_any_element() }
        };
        let path = if dest.trail.is_empty() { device.name.clone() } else { dest.path() };
        area = area.child(row().w_full().gap(px(8.)).mt(px(2.)).flex_none()
            .child(action("ChevronUp", interface::readive("상위 폴더"), "dest-up", "up", locked || dest.trail.len() < 2))
            .child(self.selectable(text_style(12., 400., c.ink).min_w_0().flex_1().whitespace_normal(),
                Passage::TransferPaths, 0, path, cx))
            .child(action("ToolRotateRight", "새로고침", "dest-refresh", "refresh", locked)));
        if dest.request.is_some() { area = area.child(self.delivery_wait("보관함을 불러오는 중…", cx)); }
        if dest.failed {
            area = area.child(hint("저장 위치를 불러오지 못했습니다. 같은 LAN에서 리디브를 열고 새로고침하세요.", c).text_color(rgb(c.danger)).mt(px(10.)));
        } else if dest.entries.is_empty() && dest.request.is_none() {
            area = area.child(col().w_full().my(px(10.)).py(px(16.)).px(px(10.)).border_1().rounded(px(4.))
                .border_color(rgb(c.line)).child(hint("빈 폴더입니다. 이 위치에 저장할 수 있습니다.", c)));
        }
        if !dest.entries.is_empty() {
            area = area.child(self.transfer_list(t, true, dest.entries.len(), cx).my(px(10.)));
        }
        if !dest.failed && dest.more.is_some() && !locked {
            let more = row().h(px(interface::row_height(26.))).px(px(6.)).child(label("더 보기", 12., 520., c.accent));
            area = area.child(button(more, "dest-more", c, cx, |s, _, _| s.browse_device("more", None)));
        }
        area
    }

    fn transfer_result(&self, t: &Dialog, id: &str, cx: &Context<Self>) -> Div {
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
        let mut body = col().w_full().flex_none().pb(px(4.)).child(hint(sub, c))
            .child(col().w_full().items_center().gap(px(12.)).px(px(12.)).pt(px(30.)).pb(px(24.)).text_center()
                .child(center().h(px(interface::size(30.))).child(icon(image, interface::size(28.), tone)))
                .child(label(title, 16., 600., c.ink))
                .when(state == "queued", |n| n.child(hint("리디브 앱을 열고 수신 요청을 확인하면 다운로드가 시작됩니다.", c))))
            .child(row().w_full().gap(px(8.)).mb(px(18.)).child(icon("ToolFolderOpen", interface::size(14.), c.muted))
                .child(self.selectable(text_style(13., 400., c.muted).flex_1().min_w_0().whitespace_normal(),
                    Passage::TransferPaths, 0, format!("{} · {}", target, t.destination.path()), cx)));
        if let Some(job) = job {
            body = body.child(col().w_full().rounded(px(12.)).py(px(14.)).px(px(16.)).gap(px(10.))
                .border_1().border_color(rgb(c.line)).bg(rgb(c.panel))
                .child(label("전송 작업", 13., 600., c.ink)).child(self.transfer_status(job, d.jobs.len(), cx)));
        }
        body
    }

    fn transfer_form(&self, t: &Dialog, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let narrow = self.width <= 700.;
        let area = if narrow { col() } else { row().items_stretch() };
        let left = self.destinations_box(t, cx).when(!narrow, |n| n.w(relative(0.45)).flex_none());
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
            .h(px(((interface::size(13.) * 1.44).round() + 14.).max(32.))).rounded(c.round(7.)).px(px(11.)).border_1()
            .border_color(rgb(if primary { c.accent } else { c.line })).bg(rgb(if primary { c.accent } else { c.card }))
            .child(label(text, 13., 530., if primary { c.button } else { c.ink }));
        let bar = row().gap(px(8.)).flex_none().justify_end();
        let close = action("닫기", false);
        let mut buttons = if t.sending { bar.child(close.opacity(0.5)) }
            else { bar.child(button(close, "send-done", c, cx, Self::dismiss_delivery)) };
        let tiny = self.width <= 700.;
        let footer = if tiny { col().items_end() } else { row() };
        let mut footer = footer.w_full().flex_none().px(px(20.)).py(px(14.)).gap(px(12.))
            .bg(rgb(c.bg)).rounded_b((c.card_radius() - px(1.)).max(px(0.))).border_t_1().border_color(rgb(c.line)).justify_end();
        if t.job.is_none() {
            let reason = t.block(self.work.share.direct.running());
            footer = footer.child(hint(reason.unwrap_or("준비되었습니다. 전송을 시작하세요."), c)
                .when(tiny, |n| n.w_full()).when(!tiny, |n| n.flex_1()));
            let start = action(if t.sending { "전송 준비 중…" } else { "전송 시작" }, true);
            buttons = if reason.is_none() {
                buttons.child(click(start, "send-start", cx, Self::enqueue_delivery)
                    .hover(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.14)))).active(|n| n.opacity(0.82)))
            } else { buttons.child(start.opacity(0.48)) };
        }
        footer.child(buttons)
    }

    pub(crate) fn delivery_view(&self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let t = self.work.share.direct.shipment.as_ref()?;
        let c = self.c;
        let close = center().w(px(30.)).h(px((interface::size(14.) + 12.).max(30.))).rounded(c.round(6.)).child(icon("ToolXmark", interface::size(14.), c.ink));
        let top = row().w_full().flex_none().gap(px(9.)).py(px(14.)).px(px(20.)).bg(rgb(c.bg))
            .rounded_t((c.card_radius() - px(1.)).max(px(0.))).border_b_1().border_color(rgb(c.line)).child(icon("ToolTowerBroadcast", interface::size(14.), c.accent))
            .child(label("리디브로 전송", 14., 650., c.ink)).child(grow());
        let top = if t.sending { top.child(close.opacity(0.5)) }
            else { top.child(explain(keyboard::click_with_focus(close, "send-close".into(), Some(&t.close_focus), cx,
                Self::dismiss_delivery).hover(move |n| n.bg(rgb(c.soft))).active(move |n| n.bg(rgb(c.tint))), "닫기", c)) };
        let content = if let Some(id) = &t.job { self.transfer_result(t, id, cx) }
            else { self.transfer_form(t, w, cx) };
        let scroll = &t.body;
        let body = col().w_full().min_h_0().py(px(16.)).pl(px(18.))
            .pr(px(if scroll.max_offset().y > px(0.) { 28. } else { 18. }))
            .id("delivery-body").overflow_y_scroll().track_scroll(scroll)
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify())).child(content)
            .when_some(t.error.as_ref(), |n, msg| n.child(hint(msg, c).py(px(12.)).text_color(rgb(c.danger))));
        let measured = (scroll.bounds(), scroll.max_offset());
        let check = scroll.clone();
        let owner = cx.entity_id();
        let viewport = col().relative().w_full().min_h_0()
            .on_children_prepainted(move |_, w, _| {
                if measured != (check.bounds(), check.max_offset()) { w.on_next_frame(move |_, cx| cx.notify(owner)); }
            }).child(body).child(self.scroll_thumb(scroll, f32::from(measured.0.size.height), 60, cx));
        let width = if t.job.is_some() { 680. } else { 940. };
        let card = col().relative().w(px((self.width - 40.).min(width))).max_h(px(self.height - 40.)).min_h_0()
            .bg(rgb(c.card)).rounded(c.card_radius()).shadow(c.floating_shadow()).overflow_hidden()
            .border_1().border_color(rgb(c.line)).child(top).child(viewport).child(self.transfer_footer(t, cx));
        Some(center().absolute().inset_0().size_full().occlude().child(style::backdrop(c.scrim(), 6.))
            .child(col().relative().max_h_full().min_h_0().child(self.work.share.gate.wrap(card))
                .when(self.work.share.gate.root().is_focused(w), |n| n.child(keyboard_ring(c, f32::from(c.card_radius()) + 2., 2.))))
            .children(self.peer_options(t, cx)))
    }
}
