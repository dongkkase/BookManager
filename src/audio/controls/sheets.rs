use super::*;

const HEADER: f32 = 59.;
pub(super) const TRACK_HEIGHT: f32 = 44.;
const MARK_TOP: f32 = 65.; // 12px panel margin, add button and its two margins.
const MARK_ROW: f32 = 55.;

impl Panel {
    pub(super) fn playlist(&self, dialog: bool, w: &Window, cx: &Context<Self>) -> AnyElement {
        let c = self.c;
        let list = &self.now.playlist;
        if !list.ready || list.failed || list.queue.is_empty() {
            let message = if !list.ready { "오디오북을 불러오는 중입니다." }
                else if list.failed { "재생목록을 불러오지 못했습니다." } else { "같은 폴더에 다른 오디오 파일이 없습니다." };
            return center().flex_1().child(label(message, 13., 400., c.muted)).into_any_element();
        }
        let handle = if dialog { &self.list } else { &self.queue };
        let scroll = handle.0.borrow().base_handle.clone();
        let has_focus = !is_passive() && Controls::focus_visible(&self.queue_focus, w);
        let rows = uniform_list(if dialog { "playlist-dialog" } else { "playlist-main" }, list.queue.len(), cx.processor(
            move |s, range: std::ops::Range<usize>, _, cx| {
                // GPUI builds virtual rows after the viewer's font scope has ended.
                let _fonts = crate::interface::window_fonts();
                let list = &s.now.playlist;
                range.filter_map(|i| {
                    let path = list.queue.get(i)?;
                    let here = i == list.index;
                    let fg = if here { c.accent } else { c.ink };
                    let weight = if here { 600. } else { 400. };
                    let title = path.file_stem().unwrap_or_default().to_string_lossy().nfc().collect::<String>();
                    let value = if here && s.now.status.duration > 0. { clock(s.now.status.duration) }
                        else { crate::publication::extension(path).to_ascii_uppercase() };
                    let node = row().w_full().h(px(TRACK_HEIGHT)).gap(px(12.)).px(px(16.)).rounded(c.round(8.))
                        .when(here, |n| n.bg(rgb(c.tint)))
                        .child(center().min_w(px(35.)).flex_none()
                            .when(here, |n| n.child(icon("ReaderVolumeHigh", 14., fg)))
                            .when(!here, |n| n.child(label(format!("{:02}", i + 1), 13., weight, fg))))
                        .child(line(title, 13., weight, fg).flex_1())
                        .when(here, |n| n.child(label("현재 재생 중", 13., weight, fg)))
                        .child(label(value, 12., weight, c.muted).min_w(px(60.)).text_right())
                        .when(has_focus && s.cursor == i, |n| n.child(crate::style::visible_ring(c.accent, 8., 0.)))
                        .id(("track", i))
                        .when(!here && !s.now.busy, |n| n.cursor_pointer().hover(move |n| n.bg(rgb(c.soft))))
                        .on_click(cx.listener(move |p, _, w, cx| {
                            p.queue_focus.focus(w, cx);
                            p.cursor = i;
                            if !p.now.busy && !here { p.act(Action::Open(i), w, cx); }
                            cx.stop_propagation();
                            cx.notify();
                        }));
                    Some(title_hint(node, track::name(path), c))
                }).collect::<Vec<_>>()
            }
        )).smooth_scroll(handle).w_full().flex_1().min_h_0();
        let host = col().w_full().flex_1().min_h_0().rounded(c.round(8.)).overflow_hidden()
            .when(!is_passive(), |n| n.track_focus(&self.queue_focus))
            .when(scroll.max_offset().y > px(0.), |n| n.pr(px(10.))).child(rows);
        let list = self.with_bar(host, &scroll, if dialog { "list-thumb" } else { "queue-thumb" }, cx);
        col().relative().w_full().flex_1().min_h_0().child(list)
            .when(has_focus, |n| n.child(crate::style::visible_ring(c.accent, 12., 4.)))
            .into_any_element()
    }

    pub(super) fn reveal_mark(&self, index: usize) {
        let viewport = self.settings.bounds();
        let top = px(MARK_TOP + index as f32 * MARK_ROW);
        let y = top + self.settings.offset().y;
        if y < px(0.) || y + px(MARK_ROW) > viewport.size.height {
            let center = top + (px(MARK_ROW) - viewport.size.height) / 2.;
            self.settings.set_offset(point(px(0.), -center.clamp(px(0.), self.settings.max_offset().y)));
        }
    }

    fn marks(&self, height: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let marks = &self.now.status.marks;
        let add = center().w_full().h(px(34.)).flex_none().gap(px(7.)).rounded(c.round(8.)).bg(rgb(c.accent))
            .child(icon("ReaderPlus", 14., c.button)).child(label("현재 위치에 북마크 추가", 13., 600., c.button));
        let panel = col().w_full().flex_none().pt(px(7.)).gap(px(12.))
            .child(self.button(cx, "add-mark", Action::Send(Command::Mark), add));
        if marks.is_empty() {
            return panel.child(center().h(px(75.)).child(label("저장된 북마크가 없습니다.", 13., 400., c.muted)));
        }
        let focus = Controls::focus_visible(&self.queue_focus, w);
        // Only the heading sticks. Keep the add button in the same scroll
        // area as the marks, without laying out thousands of offscreen rows.
        let offset = f32::from(-self.settings.offset().y) - MARK_TOP;
        let first = ((offset / MARK_ROW) as usize).saturating_sub(1).min(marks.len());
        let end = (((offset + height) / MARK_ROW).ceil() as usize + 1).min(marks.len());
        let mut rows = col().w_full().flex_none().track_focus(&self.queue_focus)
            .h(px(marks.len() as f32 * MARK_ROW)).pt(px(first as f32 * MARK_ROW));
        for (i, &time) in marks.iter().enumerate().take(end).skip(first) {
            let button = |node: Div, delete: bool| {
                let id = i*2 + usize::from(delete);
                let node = node.h(px(34.)).rounded(c.round(8.)).cursor_pointer()
                    .when(focus && self.mark_focus == Some(id), |n| n.child(crate::style::visible_ring(c.accent, 11., 3.)))
                    .id(("mark-action", id));
                self.hover_button(node, ("mark-action", id).into(), None, cx)
                    .on_click(cx.listener(move |p, _, w, cx| {
                        p.mark_focus = Some(id);
                        p.queue_focus.focus(w, cx);
                        p.act(Action::Send(if delete { Command::Delete(time) } else { Command::Seek(time) }), w, cx);
                        cx.stop_propagation();
                    }))
            };
            let select = row().flex_1().px(px(9.)).justify_between()
                .child(label(crate::interface::translated!("북마크 {}", i+1), 13., 600., c.ink))
                .child(label(clock(time), 13., 600., c.muted));
            rows = rows.child(row().w_full().flex_none().h(px(MARK_ROW)).gap(px(16.)).border_b_1().border_color(rgb(c.line))
                .child(button(select, false)).child(title_hint(button(center().w(px(34.))
                    .child(icon("ReaderTrash", 13., c.danger)), true), audio_text("삭제"), c)));
        }
        panel.child(rows)
    }

    fn info(&self) -> Div {
        let c = self.c;
        let mut rows = col().w_full().flex_none();
        for (key, name) in [
            ("title", "제목"), ("writer", "아티스트"), ("album", "앨범"), ("album_artist", "앨범 아티스트"),
            ("composer", "작곡가"), ("genre", "장르"), ("publish_date", "연도"), ("track_number", "트랙"),
            ("disc_number", "디스크"), ("duration_seconds", "재생 시간"), ("bitrate", "비트레이트"),
            ("sample_rate", "샘플레이트"), ("codec", "코덱"), ("container", "컨테이너"), ("mime", "MIME"),
            ("file", "파일명"), ("size", "파일 크기"),
        ] {
            let value = self.now.details.value(key, self.now.playlist.path(), self.now.status.duration);
            rows = rows.child(row().w_full().min_h(px(40.)).flex_none().py(px(10.)).gap(px(16.))
                .border_b_1().border_color(rgb(c.line)).child(label(audio_text(name), 13., 400., c.muted).w(relative(0.32)).flex_none())
                .child(label(value, 13., 400., c.ink).whitespace_normal().flex_1().min_w_0()));
        }
        rows
    }

    fn options(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let status = &self.now.status;
        let checked = status.prefs.continuous;
        let setting = || row().w_full().flex_none().min_h(px(52.)).py(px(10.)).gap(px(16.))
            .border_b_1().border_color(rgb(c.line)).justify_between();
        let field = |name, choice: Choice| setting().id(choice.name())
            .child(label(name, 13., 600., c.ink)).child(self.select(choice, w, cx))
            .on_click(cx.listener(move |s, _, w, cx| s.act(Action::Choose(choice), w, cx)));
        let check = center().size(px(15.)).flex_none().child(native_checkbox(15., checked, c));
        let mut timers = row().w_full().flex_none().gap(px(6.)).flex_wrap();
        for i in 0..state::MINUTES.len() + 2 {
            let (name, selected, action) = match i {
                0 => (crate::interface::tr("사용 안 함").into(), status.sleep == Sleep::Off, Action::Send(Command::Sleep(Sleep::Off))),
                1 => (crate::interface::tr("현재 트랙 끝").into(), status.sleep == Sleep::End, Action::Send(Command::Sleep(Sleep::End))),
                _ => {
                    let minutes = state::MINUTES[i-2];
                    (sleep_minutes(minutes),
                        matches!(status.sleep, Sleep::Timer(n, _) if minutes == n), Action::Timer(minutes))
                }
            };
            let item = center().flex_none().min_w(px(66.)).h(px(34.)).rounded(c.round(8.)).px(px(8.))
                .border_1().border_color(rgb(if selected { mix(c.card, c.accent, 0.26) } else { c.line }))
                .when(selected, |n| n.bg(rgb(c.tint)))
                .child(label(name, 13., 600., if selected { c.accent } else { c.ink }));
            timers = timers.child(self.button(cx, ("timer", i), action, item));
        }
        col().w_full().flex_none()
            .child(field("되감기 간격", Choice::Back))
            .child(field("앞으로 감기 간격", Choice::Forward))
            .child(setting().group("checkbox-label").child(label("트랙 종료 후 다음 트랙 자동 재생", 13., 600., c.ink))
                .child(tap(c, cx, "continuous", Action::Send(Command::Continuous), check))
                .id("continuous-label").on_click(cx.listener(|s, _, w, cx| {
                    s.controls.focus("continuous", w, cx);
                    s.act(Action::Send(Command::Continuous), w, cx);
                })))
            .child(field("재생 속도", Choice::Speed))
            .child(setting().id("volume-label")
                .on_click(cx.listener(|s, _, w, cx| s.controls.focus("settings-volume", w, cx)))
                .child(label(crate::interface::translated!("음량 · {}%", format_args!("{:.0}", self.value(true)*100.)), 13., 600., c.ink))
                .child(div().w(relative(0.42)).child(self.slider("settings-volume", true, w, cx))))
            .child(label("취침 타이머", 13., 600., c.ink).mt(px(20.)).mb(px(12.)))
            .child(timers)
    }

    pub(super) fn dialog(&self, height: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let (title, width) = match self.sheet {
            Sheet::Info => (audio_text("파일 정보"), 510.),
            Sheet::List => ("재생목록", 740.),
            Sheet::Bookmarks => ("북마크", 510.),
            _ => ("재생 설정", 510.),
        };
        let close = Action::Sheet(Sheet::None);
        let scrolling = self.sheet != Sheet::List && self.settings.max_offset().y > px(0.);
        let header = row().h(px(HEADER)).flex_none().when(scrolling, |n| n.mr(px(10.)))
            .when(self.sheet != Sheet::List, |n| n.on_scroll(cx.listener(|s, e: &ScrollEvent, _, cx| {
                let y = s.settings.offset().y + e.delta.pixel_delta(px(42.)).y;
                s.settings.set_offset(point(px(0.), y.clamp(-s.settings.max_offset().y, px(0.))));
                cx.stop_propagation();
                cx.notify();
            })))
            .border_b_1().border_color(rgb(c.line)).justify_between()
            .pl(px(22.)).pr(px(16.)).child(label(title, 16., 700., c.ink))
            .child(title_hint(self.button(cx, "close-sheet", close, center().size(px(34.)).rounded(c.round(8.))
                .child(icon("ReaderXmark", 16., c.ink))), "닫기", c));
        let outline = Controls::focus_visible(&self.dialog_focus, w);
        let edge = if outline { crate::style::native_focus_color(c.card, c.accent) } else { c.line };
        let mut sheet = col().rounded(c.card_radius()).overflow_hidden().max_w(relative(0.92))
            .w(px(width)).max_h(px(height*0.90)).border_1().border_color(rgb(edge)).bg(rgb(c.card))
            .shadow(c.floating_shadow()).track_focus(&self.dialog_focus).child(header);
        sheet = match self.sheet {
            Sheet::List => sheet.h(px(height*0.8)).child(col().flex_1().min_h_0().p(px(12.)).child(self.playlist(true, w, cx))),
            _ => {
                let body = match self.sheet {
                    Sheet::Bookmarks => self.marks(height * 0.90, w, cx),
                    Sheet::Info => self.info(),
                    _ => self.options(w, cx),
                };
                let content = col().w_full().min_h_0().flex_initial().pt(px(12.)).pb(px(20.)).px(px(22.))
                    .when(scrolling, |n| n.pr(px(32.)))
                    .id("audio-scroll").overflow_y_scroll().smooth_scroll(&self.settings)
                    .on_scroll(cx.listener(|_, _, _, cx| cx.notify())).child(body);
                self.with_pinned_bar(sheet.child(content), &self.settings, "settings-thumb", HEADER, cx)
            }
        };
        // The native dialog's ::backdrop computes to transparent with a 4px blur.
        center().absolute().inset_0().occlude().child(crate::style::backdrop(rgba(0), 4.))
            .child(div().absolute().inset_0().id("audio-backdrop")
                .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                    s.dialog_focus.focus(w, cx);
                    cx.stop_propagation();
                }))
                .on_click(cx.listener(move |s, _, w, cx| s.act(close, w, cx))))
            .child(sheet.occlude().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()))
    }
}
