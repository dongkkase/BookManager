use super::*;

impl Desk {
    pub(super) fn track_action(&mut self, action: Action, cx: &mut Context<Self>) {
        let silent = self.automated;
        let t = self.studio_mut();
        if t.dialog != Dialog::Media { return; }
        let m = &mut t.media;
        if m.track.is_none() {
            let Some(bytes) = t.session.as_ref().and_then(|s| s.work.book.resources.get(&m.asset)).cloned() else { return; };
            let audio = match AudioSample::load(bytes, silent) {
                Ok(sound) => sound,
                Err(e) => { m.warning = e.to_string(); return; }
            };
            m.warning.clear();
            m.serial += 1;
            let serial = m.serial;
            let changes = audio.changes.clone();
            audio.control(Action::Volume(f32::from(m.volume) / 100.));
            audio.control(Action::Repeat(m.repeat));
            m.track = Some(audio);
            cx.spawn(async move |desk, cx| {
                while changes.recv().await.is_ok() {
                    let keep = desk.update(cx, |d, cx| {
                        let visible = d.menu == Menu::Writer && d.studio().dialog == Dialog::Media;
                        let form = &mut d.studio_mut().media;
                        if form.serial != serial { return false; }
                        if !visible { form.stop(); return false; }
                        let Some(track) = &form.track else { return false; };
                        form.sample = track.read();
                        if let Some(error) = form.sample.error.take() {
                            form.warning = error;
                            form.stop();
                        }
                        cx.notify();
                        form.track.is_some()
                    }).unwrap_or(false);
                    if !keep { break; }
                }
            }).detach();
        }
        if let Some(track) = &m.track { track.control(action); }
    }

    pub(in crate::work::tools::writer) fn slide_track(&mut self, j: usize, fraction: f32, cx: &mut Context<Self>) {
        if self.menu != Menu::Writer || self.studio().dialog != Dialog::Media { return; }
        let m = &mut self.studio_mut().media;
        let value = fraction.clamp(0., 1.);
        if j == 8 {
            m.volume = (value * 100.).round() as u8;
            if let Some(track) = &m.track { track.control(Action::Volume(f32::from(m.volume) / 100.)); }
        } else if j == 9 && let Some(track) = &m.track {
            track.control(Action::Seek(f64::from(value)));
        }
        cx.notify();
    }

    pub(super) fn track_slider_key(&mut self, key: &str, w: &Window, cx: &mut Context<Self>) -> bool {
        let m = &self.studio().media;
        let Some(index) = m.sliders.iter().position(|h| h.is_focused(w)) else { return false; };
        let (value, step) = if index == 0 { (f32::from(m.volume) / 100., 0.01) }
            else { (m.progress(), 5. / m.sample.length.as_secs_f32().max(1.)) };
        let next = match key {
            "left" | "down" => value - step,
            "right" | "up" => value + step,
            "home" => 0.,
            "end" => 1.,
            "pageup" => value + 0.10,
            "pagedown" => value - 0.10,
            _ => return false,
        };
        self.slide_track(index + 8, next, cx);
        true
    }

    pub(super) fn track_player(&self, enabled: bool, cx: &Context<Self>) -> Div {
        let m = &self.studio().media;
        let c = self.c;
        let mut panel = row().w_full().h(px(54.)).rounded_full().gap(px(8.)).px(px(13.)).bg(rgb(c.soft));
        let toggle = center().size(px(32.)).rounded_full()
            .child(icon(if m.sample.playing { "Pause" } else { "Play" }, 15., c.ink));
        if enabled {
            let action = button(toggle, "audio-listen", c, cx, |d, _, cx| d.track_action(Action::Toggle, cx));
            panel = panel.child(explain(action, interface::tr("연결 오디오 들어보기").to_owned(), c));
        } else { panel = panel.child(toggle.opacity(0.44)); }
        let clock = |time: Duration| crate::audio::clock(time.as_secs_f64());
        let pos = clock(m.sample.position);
        let text = if m.sample.length.is_zero() { pos } else { format!("{} / {}", pos, clock(m.sample.length)) };
        panel = panel.child(label(text, 12., 480., c.ink));
        if m.sample.length.is_zero() {
            panel.child(div().flex_1().h(px(4.)).bg(rgb(c.edge)).rounded_full())
        } else {
            panel.child(self.inspector_range(9, "", m.progress(), None, cx))
        }
    }
}

impl Form {
    fn progress(&self) -> f32 {
        if self.sample.length.is_zero() { return 0.; }
        (self.sample.position.as_secs_f32() / self.sample.length.as_secs_f32()).clamp(0., 1.)
    }
}
