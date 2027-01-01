use super::*;
use crate::{interface, keyboard, settings::Motion};

impl Desk {
    pub(crate) fn rating_window(&mut self, id: usize, w: &mut Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let panel = self.controls(keyboard::Area::Options, |s| s.rating_dialog(id, w, cx));
        let backdrop = div().absolute().inset_0().occlude().child(crate::style::backdrop(c.scrim(), 5.))
            .on_mouse_down(MouseButton::Left, cx.listener(|s,_,w,cx| {
                if !s.saving_catalog {
                    s.menu = Menu::None;
                    s.restore_control(true, w, cx);
                    cx.notify();
                }
                cx.stop_propagation();
            }));
        center().absolute().inset_0().size_full().child(backdrop).child(self.keys.wrap_dialog(panel))
    }

    fn rating_dialog(&mut self, id: usize, w: &mut Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let draft = &self.rating;
        let score = draft.score;
        let saving = self.saving_catalog;
        let width = (self.width - 48.).min(440.);
        let book = &self.lib.books[id];
        let caption = self.cover_cache.shelf_caption(id);
        let title = caption.map_or(book.title.as_str(), |item| &item.title);
        let filename = title.is_empty().then(|| book.name());
        let title = filename.as_deref().unwrap_or(title);
        let series = caption.map(|item| item.series_or(&book.title)).filter(|s| !s.is_empty())
            .or_else(|| [Field::Series, Field::Album].into_iter().map(|field| self.lib.field(id, field)).find(|s| !s.is_empty()))
            .unwrap_or_else(|| interface::tr("시리즈 정보 없음"));
        let artwork = book.cover.and_then(|i| self.art.covers.get(i)).or_else(|| {
            if self.cover_cache.rendered_page(id) { return None; }
            self.pictures.get(&id)?.as_ref()
        });
        let cover = if let Some(image) = artwork {
            cover_photo(self.thumbnails.fit(image.clone(), 64., 90., false), 64., 90., 5.)
        } else { self.file_art(64., 90., false).flex_none() };
        let question = Lettering::workspace(18., 700., c.ink);
        let series_face = Lettering::workspace(12., 500., c.muted);
        let title_face = Lettering::workspace(16., 600., c.ink);
        let points = Lettering::workspace(13., 500., c.muted);
        let line = |face: Lettering| (face.size * 1.44).round();
        let score_height = line(points).max(20.);
        let submit_height = leading(interface::size(14.), 1.25);
        let room = self.height - 50.;
        // Account for the scrollbar before focusing the radio. Wrapping the
        // title again after focus can move the entire star row off screen.
        let mut gutter = 0.;
        let (text_width, side, series, title, lines) = loop {
            let inner = width - 66. - gutter;
            let text_width = (inner - 82.).max(1.);
            let side = ((inner - 32.) / 5.).max(12.);
            let series = series_face.normal_lines(series, px(text_width), None, w);
            let title = title_face.normal_lines(title, px(text_width), None, w);
            let lines = question.normal_lines(interface::tr("어떻게 평가하시겠습니까?"), px(inner), None, w);
            let book_height = (series.len() as f32 * line(series_face) + 8. + title.len() as f32 * line(title_face)).max(90.);
            let header = book_height + 25. + 50. + lines.len() as f32 * line(question);
            let footer = 22. + 24. + 6. + score_height + 20. + 24. + submit_height;
            let overflow = 64. + header + side + footer > room
                || draft.error.is_some() && self.keys.scroll.max_offset().y > px(0.);
            if !overflow || gutter > 0. { break (text_width, side, series, title, lines); }
            gutter = 10.;
        };
        let header = row().gap(px(18.)).w_full().flex_none().pb(px(24.)).border_b_1().border_color(rgb(c.line))
            .child(cover).child(col().flex_1().gap(px(8.))
                .child(shaped_paragraph(series, text_width, line(series_face)))
                .child(shaped_paragraph(title, text_width, line(title_face))));
        let cross = Lettering::workspace(24., 400., c.ink);
        let close = || center().absolute().right(px(10.)).top(px(8.))
            .child(shaped_caption(cross.shape("×", w), leading(cross.size, 1.25)));
        let mut panel = col().relative().w_full().p(px(32.)).flex_none().items_center()
            .when_else(saving, |n| n.child(close().opacity(0.45)), |n| n.child(
                click(close(), "rating-close", cx, |s,w,cx| {
                    s.menu = Menu::None;
                    s.restore_control(true, w, cx);
                })))
            .child(header)
            .child(col().items_center().flex_none().w_full().mt(px(26.)).mb(px(24.))
                .children(lines.into_iter().map(|text| shaped_caption(text, line(question)))));
        let mut stars = row().id("rating-stars").w_full().h(px(side)).gap(px(8.)).flex_none()
            .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
            .on_hover(cx.listener(|s, over: &bool, _, cx| {
                // Gaps between the stars belong to the same radio group.
                if !over && s.rating.hover != 0 { s.rating.hover = 0; cx.notify(); }
            }));
        let state = StarState {
            reduced: cx.global::<Motion>().reduced(cx),
            preview: if draft.hover == 0 { score } else { draft.hover },
            score, hover: draft.hover, pressed: draft.pressed, flash: draft.flash,
        };
        if state.reduced {
            self.rating.flash = None;
            self.rating.label_reveal = None;
        }
        for i in 0u8..5 {
            let mut star = self.rating.stars[i as usize].star(side, i, &state, w);
            for value in (2 * i + 1)..=(2 * i + 2) {
                // Listen for entry on the label, independently of the input.
                // A pressed GPUI button can lose hover while the pointer is
                // still inside it, then re-enter on release after selection.
                let half = div().id(("rating-half", value as usize)).relative().flex_1().h_full()
                    .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
                    .when(!saving, |n| n.on_hover(cx.listener(move |s, over: &bool, _, cx| {
                        if *over { s.rating.hover = value; cx.notify(); }
                    })));
                let input = div().size_full();
                let input = if !saving && value == score.max(1) {
                    keyboard::focusable(input, "rating-value", cx)
                } else { input.id(("rate-book", value as usize)) };
                let hit = input.when(!saving, |n| n.cursor_pointer()
                    .on_mouse_down(MouseButton::Left, cx.listener(move |s,_,_,cx| {
                        s.rating.pressed = value;
                        cx.notify();
                    }))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(move |s,_,_,cx| {
                        if s.rating.pressed == value { s.rating.pressed = 0; cx.notify(); }
                    }))
                    .on_click(cx.listener(move |s,_,w,cx| {
                        s.select_rating(value);
                        s.focus_popup_option("rating-value", w, cx);
                        cx.stop_propagation();
                        cx.notify();
                    })));
                star = star.child(half.child(hit));
            }
            stars = stars.child(star);
        }
        let label_text = ["평점 없음","매우나쁨","나쁨","보통","좋음","매우좋음"][score.div_ceil(2) as usize];
        let reveal = self.rating.label_reveal.map_or(1., |start| bezier(start.elapsed().as_secs_f32() / 0.22, [0., 0., 0.58, 1.]));
        if reveal < 1. { w.request_animation_frame(); }
        let description = if score > 0 { Lettering::workspace(16., 600., c.gold) } else { Lettering::workspace(16., 500., c.muted) };
        // The description uses a fixed 24px line box, even at large UI sizes.
        panel = panel.child(stars)
            .child(shaped_caption(description.shape(interface::tr(label_text), w), 24.)
                .mt(px(22.)).relative().top(px((1. - reveal) * 4.)).opacity(0.3 + 0.7 * reveal))
            .child(center().flex_none().mt(px(6.)).h(px(score_height)).mb(px(20.))
                .when(score > 0, |n| n.child(shaped_caption(points.shape(&format!("{score} / 10"), w), (points.size * 1.44).round()))));
        let draft = &self.rating;
        if let Some(error) = &draft.error {
            panel = panel.child(text_style(12., 500., c.danger).whitespace_normal().mb(px(16.)).child(error.clone()));
        }
        let retry = draft.source.is_none() && draft.error.is_some();
        let title = if saving { "저장 중…" } else if retry { "다시 확인" } else { "평가하기" };
        let disabled = saving || draft.waiting() || (score == 0 && !retry);
        let tint = |color| if disabled { mix(c.card, color, 0.45) } else { color };
        let submit = Lettering::workspace(14., 700., tint(0x2b210e));
        let save = center().w_full().flex_none().py(px(12.)).rounded(px(9.)).bg(rgb(tint(0xf6bf43)))
            .child(shaped_caption(submit.shape(interface::tr(title), w), submit_height));
        panel = if disabled {
            panel.child(save)
        } else {
            panel.child(click(save, "rating-save", cx, move |s,w,cx| s.save_rating(id, w, cx)))
        };
        let form = col().id("rating-scroll").max_h(px(room)).w_full().pr(px(gutter)).overflow_y_scroll().child(panel);
        col().w(px(width)).bg(rgb(c.card)).shadow(c.floating_shadow()).rounded(px(18.))
            .border_1().border_color(rgb(c.line)).occlude().overflow_hidden()
            .child(self.scroll_region(form, &self.keys.scroll, 77, cx).flex().flex_col().flex_initial())
    }
}
