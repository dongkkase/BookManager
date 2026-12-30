use super::*;
use crate::{shell::BarButton, style::title_hint};

fn fraction(x: Pixels, bounds: Bounds<Pixels>) -> f32 {
    (f32::from(x - bounds.left()) / f32::from(bounds.size.width).max(1.)).clamp(0., 1.)
}

impl Desk {
    pub(crate) fn preview_mini(&mut self, id: u64, bounds: Bounds<Pixels>, x: Pixels) {
        self.drag = Some(crate::Drag::Mini(id, bounds, fraction(x, bounds)));
    }

    pub(crate) fn commit_mini(&self, id: u64, bounds: Bounds<Pixels>, x: Pixels) {
        if let Some(a) = self.audio.as_ref().filter(|a| a.now.id == id && a.mini && !a.now.busy) {
            let duration = a.now.status.duration;
            if duration > 0. {
                let _ = a.now.commands.try_send(Command::Seek((f64::from(fraction(x, bounds)) * duration * 10.).round() / 10.));
            }
        }
    }

    pub(crate) fn mini_key(&self, key: &str) -> bool {
        let Some(audio) = self.audio.as_ref().filter(|a| a.mini && !a.now.busy) else { return false; };
        let status = &audio.now.status;
        if let Some(next) = controls::range(key, status.position, status.duration, 0.1) {
            let _ = audio.now.commands.try_send(Command::Seek(next));
            return true;
        }
        matches!(key, "enter" | "space")
    }

    pub fn audio_bar(&self, w: &Window, cx: &Context<Self>) -> Div {
        let now = &self.audio.as_ref().unwrap().now;
        let c = self.c;
        let s = &now.status;
        let id = now.id;
        let details = &now.details;
        let compact = self.width <= 1260.;
        let cover = details.artwork.as_ref().map(|a| a.picture(64.).clone()).or_else(||self.placeholders.picture(false));
        let art = center().flex_none().size(px(37.)).bg(rgb(c.soft)).rounded(px(5.)).overflow_hidden()
            .border_1().border_color(rgb(c.line))
            .when_some(cover, |n, cover| n.child(img(cover).rounded(px(4.)).size_full().object_fit(ObjectFit::Cover)));
        let area = std::rc::Rc::new(std::cell::Cell::new(None));
        let measure = area.clone();
        let shown = match self.drag {
            Some(crate::Drag::Mini(track, _, p)) if track == id => (f64::from(p) * s.duration * 10.).round() / 10.,
            _ => s.position,
        };
        let ratio = (shown / s.duration.max(0.001)).clamp(0., 1.) as f32;
        let timeline = row().flex_1().h(px(12.)).min_w(px(28.))
            .on_children_prepainted(move |b,_,_| measure.set(b.first().map(|r| Bounds::new(
                r.origin + point(px(4.5), px(0.)), size(r.size.width - px(9.), r.size.height),
            ))))
            .child(row().w_full().h(px(3.)).bg(rgb(c.edge)).rounded(px(2.)).relative()
                .child(div().h_full().w(relative(ratio)).bg(rgb(c.accent)).rounded(px(2.)))
                .child(div().absolute().left(relative(ratio)).ml(px(-9. * ratio)).size(px(9.)).rounded_full()
                    .bg(rgb(c.accent)).border_1().border_color(rgb(c.card)).shadow(shadow(0x0000006b,1.,2.))));
        let timeline = if s.duration > 0. && !now.busy {
            crate::keyboard::focusable(timeline, "mini-seek", cx).cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(move |desk, e: &MouseDownEvent, _, cx| {
                    if let Some(bounds) = area.get() {
                        desk.preview_mini(id, bounds, e.position.x);
                        cx.notify();
                    }
                    cx.stop_propagation();
                })).into_any_element()
        } else { timeline.opacity(0.48).into_any_element() };
        let amount = |i| self.bar_hover.amount(BarButton::Mini(i));
        let circle = |bg, edge| center().size(px(26.)).flex_none().rounded_full().bg(rgb(bg)).border_1().border_color(rgb(edge));
        let scale = interface::scale();
        let play = click(circle(mix(c.accent, c.ink, 0.14 * amount(0)), c.accent)
            .child(icon(if s.playing { "ReaderPause" } else { "ReaderPlay" }, 13. * scale, c.button)),
            "mini-play", cx, move |d,_,_| {
                if let Some(a) = d.audio.as_ref().filter(|a| a.now.id == id && !a.now.busy) {
                    let _ = a.now.commands.try_send(Command::Toggle);
                }
            });
        let restore = click(circle(mix(c.bg, c.tint, amount(1)), mix(c.line, c.accent, amount(1)))
            .child(icon("ReaderDesktop", 12. * scale, c.ink)), "mini-restore", cx, move |d,w,cx| {
            if d.audio.as_ref().is_some_and(|a| a.now.id == id && a.mini) && let Err(e) = d.show_audio_window(w, cx) {
                d.message(e.to_string(), cx);
            }
        });
        let close = click(circle(mix(c.bg, c.soft, amount(2)), mix(c.line, c.danger, amount(2))).group("mini-close")
            .child(icon("ReaderXmark", 13. * scale, c.ink).group_hover("mini-close", move |n| n.text_color(rgb(c.danger)))), "mini-close", cx, move |d,w,cx| {
            if d.audio.as_ref().is_some_and(|a| a.now.id == id) { d.stop_audio(w, cx); }
        });
        let artist = details.artist.as_str();
        let known = !artist.is_empty() && artist != "아티스트 정보 없음";
        let title = if known { format!("{} · {artist}", details.title) } else { details.title.clone() };
        let book = Lettering::workspace(11., 850., c.ink);
        let author = Lettering::workspace(10., 650., c.muted);
        let identity = row().w_full().min_w_0().gap(px(5.))
            .child(book.ellipsis(details.title.clone(), leading(book.size, 1.15)).flex_1())
            .when(known, |n| n.child(author.ellipsis(details.artist.clone(), leading(author.size, 1.15)).w(relative(0.38))));
        let timer = Lettering::workspace(9., 400., c.muted);
        let elapsed = format!("{} / {}", clock(shown), clock(s.duration));
        let time = shaped_caption(timer.monospace(&elapsed, w), timer.size);
        row().flex_none().w(px(if compact { 320. } else { 340. })).h(px(45.))
            .gap(px(if compact { 5. } else { 7. })).px(px(if compact { 4. } else { 5. }))
            .rounded(px(7.)).border_1().border_color(rgb(c.line)).bg(rgb(c.card)).shadow(c.card_shadow())
            .child(art)
            .child(col().flex_1().min_w_0().gap(px(2.))
                .child(title_hint(identity.id("mini-title"), title, c))
                .child(row().w_full().gap(px(5.)).child(timeline).child(time)))
            .child(row().flex_none().gap(px(3.))
                .child(title_hint(self.bar_button(play, BarButton::Mini(0), cx), if s.playing { "일시정지" } else { "재생" }, c))
                .child(title_hint(self.bar_button(restore, BarButton::Mini(1), cx), "전체 플레이어로 돌아가기", c))
                .child(title_hint(self.bar_button(close, BarButton::Mini(2), cx), "재생 중지 및 미니 플레이어 닫기", c)))
    }
}
