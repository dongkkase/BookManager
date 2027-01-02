use super::*;

// GPUI snaps each padding, gap and size to the device grid before layout.
// Round shared edges once so the accumulated error doesn't change how many
// tracks are visible or how far Page Down moves.
fn snap(value: f32, scale: f32) -> f32 {
    (value * scale - 0.5).ceil() / scale
}

impl Panel {
    fn toolbar(&self, width: f32, fullscreen: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut bar = row().w_full().flex_none().h(px(55.)).px(px((width*0.02).clamp(10., 30.))).gap(px(3.))
            .border_b_1().border_color(rgb(c.line)).child(icon("ReaderHeadphones", 17., c.accent))
            .child(label("오디오북", 15., 700., c.ink).ml(px(7.))).child(grow());
        for (id, image, title, action) in [
            ("playlist", "ReaderList", "재생목록", Action::Sheet(Sheet::List)),
            ("bookmarks", "ReaderBookmark", "북마크", Action::Sheet(Sheet::Bookmarks)),
            ("info", "ReaderCircleInfo", audio_text("파일 정보"), Action::Sheet(Sheet::Info)),
            ("fullscreen", "ReaderDesktop", "전체 화면", Action::Full),
            ("settings", "ReaderGear", "재생 설정", Action::Sheet(Sheet::Settings)),
        ] {
            let active = matches!(action, Action::Sheet(sheet) if self.sheet == sheet) || (id == "fullscreen" && fullscreen);
            let fg = if active { c.accent } else { c.ink };
            let node = center().flex_none().h(px(34.)).min_w(px(34.)).rounded(c.round(8.)).gap(px(7.))
                .border_1().border_color(rgba(0))
                .when(id == "settings", |n| n.px(px(12.)).ml(px(7.)).border_color(rgb(c.line)))
                .when(active, |n| n.bg(rgb(c.tint)).border_color(rgb(mix(c.card, c.accent, 0.26))))
                .child(icon(image, 16., fg)).when(id == "settings", |n| n.child(label(title, 13., 600., fg)));
            bar = bar.child(title_hint(self.button(cx, id, action, node), title, c));
        }
        bar
    }

    fn transport(&self, small: bool, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let s = &self.now.status;
        let side = if small { 42. } else { 52. };
        let mut buttons = center().gap(px((width*0.011).clamp(6., 22.))).flex_none();
        for (id, image, title, action) in [
            ("prev", "ReaderBackwardStep", crate::interface::tr("이전 트랙").into(), Action::Adjacent(-1)),
            ("back", "ReaderRotateLeft", crate::interface::translated!("{}초 되감기", s.prefs.back), Action::Send(Command::Skip(false))),
            ("toggle", if s.playing { "ReaderPause" } else { "ReaderPlay" },
                crate::interface::tr(if s.playing { "일시정지" } else { "재생" }).into(), Action::Send(Command::Toggle)),
            ("ahead", "ReaderRotateRight", crate::interface::translated!("{}초 앞으로", s.prefs.forward), Action::Send(Command::Skip(true))),
            ("next", "ReaderForwardStep", crate::interface::tr("다음 트랙").into(), Action::Adjacent(1)),
        ] {
            let main = id == "toggle";
            let disabled = self.now.busy || matches!(action, Action::Adjacent(n) if self.now.playlist.adjacent(n).is_none());
            let ink = if main { c.button } else if disabled { c.disabled } else { c.ink };
            let mut node = center().flex_none().gap(px(7.)).h(px(40.)).min_w(px(36.)).rounded(c.round(8.))
                .when(main, |n| n.size(px(side)).rounded_full().bg(rgb(c.accent)))
                .child(icon(image, if main { 22. } else { 18. }, ink));
            if let Action::Send(Command::Skip(forward)) = action {
                let skip = if forward { s.prefs.forward } else { s.prefs.back };
                node = node.px(px(9.)).child(label(skip.to_string(), 13., 600., ink));
            }
            buttons = if disabled { buttons.child(node.opacity(0.64)) } else {
                buttons.child(title_hint(self.button(cx, id, action, node), title, c))
            };
        }
        let volume = row().gap(px(6.)).flex_none()
            .child(title_hint(self.button(cx, "mute", Action::Send(Command::Mute), center().size(px(34.)).rounded(c.round(8.))
                .child(icon(if s.muted || self.value(true) == 0. { "ReaderVolumeXmark" } else { "ReaderVolumeHigh" }, 16., c.muted))), if s.muted { "음소거 해제" } else { "음소거" }, c))
            .child(div().w(px((width*0.06).clamp(68., 120.))).child(self.slider("volume", true, w, cx)))
            .child(label(format!("{:.0}%", self.value(true)*100.), 12., 400., c.muted).min_w(px(39.6)).text_right());
        let rate = self.select(Choice::Speed, w, cx);
        let row = row().w_full().justify_between();
        if width > 1250. {
            row.child(div().flex_1().child(rate)).child(buttons).child(div().flex_1().flex().justify_end().child(volume))
        } else {
            col().w_full().gap(px(12.)).child(buttons).child(row.child(rate).child(volume))
        }
    }
}

impl Panel {
    fn cover(&self, width: f32, scale: f32) -> Div {
        let cover = self.now.details.artwork.as_ref().map(|a| a.picture(width * scale)).or(self.placeholder.as_ref());
        let frame = center().w(px(width)).h(px(width * 1.5)).flex_none();
        let Some(cover) = cover else { return frame.child(icon("BookOpen", width * 0.56, self.c.accent)); };
        let size = cover.size(0);
        let (x,y): (u32,u32) = (size.width.into(), size.height.into());
        let height = (width * y as f32 / x.max(1) as f32).min(width * 1.5);
        let mut shadows = shadow(0x08142a24, 12., 14.);
        shadows.extend(shadow(0x08142a1a, 2., 2.5));
        frame.child(div().w_full().h(px(height)).rounded(px(6.)).shadow(shadows).overflow_hidden()
            .child(img(cover.clone()).rounded(px(6.)).size_full().object_fit(ObjectFit::Contain)))
    }

    fn stage(&self, width: f32, height: f32, gap: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let s = &self.now.status;
        let info = &self.now.details;
        let small = height <= 700. || width <= 820.;
        let inset = if small { 16. } else { (width*0.06).clamp(22., 100.) };
        let padding = if small { 16. } else { (height*0.04).clamp(24., 52.) };
        let cover_width = if small { (width*0.22).min(170.) } else { (width*0.24).min(height*0.27).clamp(160., 300.) };
        let scale = w.scale_factor();
        let gaps = snap(2. * gap, scale);
        let above = snap(gap + padding, scale) - snap(gap, scale);
        let cover_height = 1.5 * cover_width;
        let below = snap(2. * (gap + padding) + cover_height, scale) - gaps - above - snap(cover_height, scale);
        let available = height - 55. - gaps - snap(gap, scale) - 160.;
        let title = (width * 0.032).clamp(20., 48.);
        let caption = |text: String, face: Lettering, height: f32| {
            div().min_w_0().h(px(height)).overflow_hidden()
                .child(canvas(move |bounds, w, _| face.wrap_lines(&text, bounds.size.width, Some(1), w),
                    |bounds, lines, w, cx| {
                        if let Some(line) = lines.first() {
                            let _ = line.paint(bounds.origin, bounds.size.height, TextAlign::Left, None, w, cx);
                        }
                    }).size_full())
        };
        let mut identity = col().w_full().min_w_0().flex_none()
            .child(row().gap(px(7.)).child(icon("ReaderHeadphones", 14., c.muted))
                .child(caption(info.artist.clone(), Lettering { size: 14., weight: 600., spacing: -0.195 / 14., ink: c.muted }, 20.).flex_1()))
            .child(caption(info.title.clone(), Lettering { size: title, weight: 850., spacing: -0.055, ink: c.ink },
                title * 1.25).my(px(9.)))
            .child(caption(track::name(self.now.playlist.path()), Lettering { size: 13., weight: 400., spacing: -0.015, ink: c.muted }, 19.));
        if let Some(err) = &self.now.error {
            identity = identity.child(line(err.clone(), 13., 500., c.danger));
        } else if self.now.busy {
            identity = identity.child(line("오디오북을 불러오는 중입니다.", 13., 500., c.muted));
        }
        let shown = self.drag.filter(|d| !d.volume).map_or(s.position, |d| d.value);
        let mut player = col().w_full().flex_none().py(px(if small { 4. } else { (height*0.026).min(28.) }))
            .child(self.slider("position", false, w, cx))
            .child(row().justify_between().child(label(clock(shown), 12., 550., c.muted))
                .child(label(clock(s.duration), 12., 550., c.muted)))
            .child(self.transport(small, width, w, cx).mt(px(12.)));
        if s.sleep != Sleep::Off {
            let text = s.sleep.remaining(Instant::now()).map_or_else(||crate::interface::tr("현재 트랙 끝").to_owned(),
                |n| crate::interface::translated!("{} 후 재생이 멈춥니다.", clock(n as f64)));
            player = player.child(center().mt(px(8.)).gap(px(6.)).child(icon("ReaderClock", 13., c.accent))
                .child(label(text, 13., 400., c.accent)));
        }
        let right = col().flex_1().min_w_0().min_h(px(1.5 * cover_width)).justify_end().gap(px(14.))
            .child(identity).child(player);
        // The grid reserves 160px for the playlist before allocating the
        // stage. Keep its inner rows at their natural height on short windows.
        col().relative().w_full().flex_none().max_h(px(available)).overflow_hidden().rounded(c.card_radius()).border_1().border_color(rgb(c.line))
            .bg(linear_gradient(120., linear_color_stop(rgb(c.soft), 0.), linear_color_stop(rgb(mix(c.card,c.accent,0.05)), 1.)))
            .when_some(info.artwork.as_ref(), |node, art| node.child(self.backdrop.view(art, c.card_radius())))
            .px(px(inset)).pt(px(above)).pb(px(below))
            .child(row().flex_none().w_full().gap(px(if small { 20. } else { (width*0.055).min(92.) }))
                .child(self.cover(cover_width, w.scale_factor())).child(right))
    }

    fn player(&self, width: f32, height: f32, w: &Window, cx: &Context<Self>) -> Div {
        let gap = (height * 0.025).clamp(12., 28.);
        let outer = snap(gap, w.scale_factor());
        let between = snap(2. * gap, w.scale_factor()) - outer;
        let inset = (width*0.03).max((width-1220.)/2.);
        let c = self.c;
        let list = &self.now.playlist;
        let tracks = col().flex_grow(1.).flex_shrink_0().min_h(px(160.)).rounded(c.card_radius()).border_1().border_color(rgb(c.line))
            .bg(rgb(c.bg)).overflow_hidden().px(px(14.)).pb(px(10.)).shadow(c.card_shadow())
            .child(row().w_full().flex_none().pt(px(16.)).pb(px(10.)).px(px(10.)).justify_between()
                .child(label("재생목록", 16., 700., c.ink).line_height(px(24.)))
                .when(list.ready && !list.queue.is_empty(), |n| n.child(label(
                    crate::interface::translated!("트랙 {}/{}", list.index+1, list.queue.len()), 13., 400., c.muted))))
            .child(self.playlist(false, w, cx));
        let content = col().size_full().id("audio-page").overflow_y_scroll().smooth_scroll(&self.page)
            .on_scroll(cx.listener(|_,_,_,cx| cx.notify()))
            .child(self.toolbar(width, w.is_fullscreen(), cx))
            .child(col().flex_grow(1.).flex_shrink_0().w_full().py(px(outer)).px(px(inset)).gap(px(between))
                .child(self.stage(width, height, gap, w, cx)).child(tracks));
        self.with_bar(col().size_full().child(content), &self.page, "page-thumb", cx)
    }

    pub(in crate::audio) fn body(&self, width: f32, height: f32, w: &Window, cx: &Context<Self>) -> Div {
        if self.now.reading_details {
            let gap = (height * 0.025).clamp(12., 28.);
            let reduced = cx.global::<settings::Motion>().reduced(cx);
            let loader = col().size_full().items_center().justify_center().pb(px(gap)).gap(px(gap))
                .bg(rgb(self.c.bg))
                .when(reduced, |n| n.child(icon("ReaderHeadphones", 36., self.c.muted)))
                .when(!reduced, |n| n.child(div().size(px(106.)).child(crate::custom_media::loading::Indicator("audio-loading"))))
                .child(label("오디오북을 불러오는 중입니다.", 13., 400., self.c.muted).line_height(px(19.)));
            #[cfg(feature = "visual-checks")]
            let loader = loader.on_children_prepainted(probe::measure_loading);
            return loader;
        }
        let background = || self.player(width, height, w, cx);
        let dialog = self.sheet != Sheet::None;
        col().relative().size_full().bg(rgb(self.c.bg)).text_color(rgb(self.c.ink))
            .child(if dialog { passive(background) } else { background() })
            .when(dialog, |n| n.child(self.dialog(height, w, cx)))
    }
}
