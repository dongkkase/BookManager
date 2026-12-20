use super::*;
use crate::{settings::Motion,style::outline};

fn star(lit: u8, hover: bool, flash: Option<Instant>, c:Colors) -> Div {
    let mut base = center().relative().size(px(58.)).flex_none();
    let t = flash.map_or(1., |start|(start.elapsed().as_secs_f32()/0.38).min(1.));
    let scale = 1. + if hover {0.065} else {0.} + 0.12 * (t * std::f32::consts::PI).sin();
    if t < 1. {
        for i in 0..8 {
            let a = i as f32*std::f32::consts::FRAC_PI_4;
            let radius = 16. + 17.*t.sqrt();
            base = base.child(dot(3.*(1.-t),0xffbf38).absolute().left(px(28.+a.cos()*radius)).top(px(28.+a.sin()*radius)));
        }
    }
    base.child(canvas(|_,_,_|(), move |bounds,_,w,_|{
        if t < 1. { w.request_animation_frame(); }
        let points = [(24.,3.),(30.2,16.4),(45.,18.2),(34.2,28.4),(37.,43.),(24.,35.8),
            (11.,43.),(13.8,28.4),(3.,18.2),(17.8,16.4)];
        let build = || {
            let mut builder = PathBuilder::fill();
            for (i,(x,y)) in points.iter().enumerate() {
                let p = bounds.center()+point(px((*x-24.)*scale),px((*y-24.)*scale));
                if i == 0 {builder.move_to(p);} else {builder.line_to(p);}
            }
            builder.close();
            builder.build()
        };
        if let Ok(path) = build() {w.paint_path(path,rgb(mix(c.card,c.muted,0.24)));}
        if lit != 0 && let Ok(path) = build() {
            let mut clip = bounds;
            if lit == 1 {clip.size.width /= 2.;}
            w.with_content_mask(Some(ContentMask {bounds:clip}),|w|{
                w.paint_path(path, linear_gradient(177.,linear_color_stop(rgb(0xffdf69),0.12),
                    linear_color_stop(rgb(0xea9213),0.95)));
            });
        }
    }).absolute().size_full())
}

impl Desk {
    pub fn rating_dialog(&self, id:usize, cx:&Context<Self>) -> Div {
        let c = self.c;
        let draft = &self.rating;
        let score = draft.score;
        let shown = if draft.hover == 0 {score} else {draft.hover};
        let saving = self.saving_catalog;
        let book = &self.lib.books[id];
        let series = [Field::Series,Field::Album].into_iter().map(|field|self.lib.field(id,field))
            .find(|s|!s.is_empty()).unwrap_or("시리즈 없음");
        let mut stars = center().h(px(64.)).flex_none().gap(px(4.));
        let reduced = cx.global::<Motion>().reduced(cx);
        for idx in 0u8..5 {
            let left = idx * 2 + 1;
            let lit = shown.saturating_sub(idx*2).min(2);
            let hovering = draft.hover == left || draft.hover == left+1;
            let flash = draft.flash.filter(|_| !reduced && (score == left || score == left+1));
            let mut cell = star(lit,hovering && !reduced,flash,c);
            for score in left..=left+1 {
                cell = cell.child(div().id(("rate-book",score as usize)).flex_1().h_full()
                    .when(!saving, |n|n.cursor_pointer()
                        .on_hover(cx.listener(move |s,hover:&bool,_,cx|{
                            if *hover {s.rating.hover=score;} else if s.rating.hover == score {s.rating.hover=0;}
                            cx.notify();
                        }))
                        .on_click(cx.listener(move |s,_,_,cx|{
                            cx.stop_propagation();
                            s.select_rating(score);
                            cx.notify();
                        }))));
            }
            stars = stars.child(cell);
        }
        let title = ["평점 없음","매우나쁨","나쁨","보통","좋음","매우좋음"][score.div_ceil(2) as usize];
        let mut body = col().p(px(15.)).flex_none().items_center().w_full().gap(px(10.))
            .child(row().w_full().gap(px(18.)).child(self.book_cover(id,54.,76.,5.))
                .child(col().min_w_0().flex_1().gap(px(6.))
                    .child(line(series.to_owned(),12.,540.,c.muted)).child(line(book.title.clone(),17.,700.,c.ink))))
            .child(hairline(c.line).my(px(4.)))
            .child(label("어떻게 평가하시겠습니까?",18.,700.,c.ink))
            .child(stars)
            .child(center().gap(px(12.)).child(label(title,16.,690.,if score == 0 {c.muted} else {c.gold}))
                .when(score>0,|n|n.child(label(format!("{score} / 10"),14.,600.,c.muted))));
        let wants_file = draft.edit_file;
        let backup = draft.backup;
        if self.lib.path(id).is_some_and(|p|publication::can_rate(&p))
            && (self.lib.shared.is_some() || self.lib.snapshot.is_none()) {
            let item = |name:&'static str,enabled|row().gap(px(6.)).h(px(27.)).rounded(px(6.)).px(px(5.))
                .child(center().size(px(15.)).rounded(px(4.)).border_1().border_color(rgb(if enabled { c.accent } else {c.edge}))
                    .when(enabled,|n|n.bg(rgb(c.accent)).child(icon("Check",12.,0xffffff))))
                .child(label(name,12.,550.,c.muted));
            body = body.child(center().gap(px(8.))
                .child(button(item("원본 파일에도 저장",wants_file),"rating-file",c,cx,|s,_,_| {
                    if !s.saving_catalog { s.rating.edit_file = !s.rating.edit_file; }
                })).when(wants_file,|n|n.child(button(item("원본 백업",backup),"rating-backup",c,cx,|s,_,_|{
                    if !s.saving_catalog {s.rating.backup = !s.rating.backup;}
                }))));
        }
        let waiting = draft.waiting();
        let retry = draft.source.is_none() && draft.error.is_some();
        let hint = if waiting { "원본 확인 중…" }
            else if wants_file { "파일에 기록할 수 없으면 DB에만 저장합니다." }
            else if self.lib.shared.is_some() { "두 앱이 함께 쓰는 서재 DB에만 저장합니다." }
            else { "이 앱의 서재 DB에만 저장합니다." };
        let enabled = !saving && !waiting && (score>0 || retry);
        let action = if saving {"저장 중…"} else if retry {"다시 확인"} else {"평가하기"};
        body.child(div().text_size(px(12.)).line_height(px(18.)).text_color(rgb(if draft.error.is_some() {0xdf5947} else {c.muted}))
                .child(draft.error.clone().unwrap_or_else(||hint.to_owned())))
            .child(row().gap(px(8.)).w_full()
                .child(button(outline(c).h(px(40.)).px(px(19.)).child(label("취소",13.,600.,c.muted)),
                    "rating-cancel",c,cx,|s,w,cx|if !s.saving_catalog {s.menu=Menu::None; s.focus.focus(w,cx);}))
                .child(center().h(px(40.)).flex_1().rounded(px(8.)).bg(rgb(c.accent)).child(label(action,14.,670.,0xffffff))
                    .id("rating-save").when(!enabled, |n|n.opacity(0.42)).when(enabled,|n|n.cursor_pointer()
                        .hover(move |e|e.bg(rgb(mix(c.accent,0,0.08))))
                        .on_click(cx.listener(move |s,_,w,cx|s.save_rating(id,w,cx))))))
    }
}
