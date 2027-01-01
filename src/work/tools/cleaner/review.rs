use super::*;

// The review buttons use the browser's button font and the app's scaled minimum height.
pub(super) fn tab_text(text: String, ink: u32) -> Div {
    div().text_size(px(40. / 3.)).line_height(px(50. / 3.)).font(interface::ui_font(400.))
        .text_color(rgb(ink)).child(text)
}

impl Session {
    pub(super) fn sync_samples(&self, w: &mut Window, cx: &mut Context<Desk>) {
        if self.quote { return; }
        let Some(item) = self.changes.get(self.active_index()) else { return; };
        let after = if item.after.is_empty() {
            interface::tr(if item.kind == txt::Kind::BlankLine { "삭제됨" } else { "(공백 없이 붙임)" })
        } else { &item.after };
        for (field, text) in self.samples.iter().zip([item.before.as_str(), after]) {
            field.update(cx, |input, cx| {
                input.textarea(interface::size(68.) - 14., interface::size(11.) * 1.4, cx);
                if input.content.as_ref() != text {
                    input.set(text, w, cx);
                    input.move_to(0, w, cx);
                }
            });
        }
    }

    fn paired_fraction(&self,from:usize,fraction:f64,cx:&App) -> f64 {
        let mut next=fraction;
        if !self.manual && !self.changes.is_empty() && fraction>0. && fraction<1. {
            let text=self.docs[from].read(cx).text();
            let other=self.docs[1-from].read(cx).text();
            let at=text.char_to_byte((text.len_chars() as f64*fraction).round() as usize);
            let mut prev=(0,0);
            let mut end=(text.len_bytes(),other.len_bytes());
            for change in &self.changes {
                let (a,b)=if from==0 {(&change.source,&change.result)} else {(&change.result,&change.source)};
                if a.start>at {end=(a.start,b.start);break;}
                if a.end>=at {prev=(a.start,b.start);end=(a.end,b.end);break;}
                prev=(a.end,b.end);
            }
            let ratio=at.saturating_sub(prev.0) as f64/end.0.saturating_sub(prev.0).max(1) as f64;
            let mapped=prev.1+(end.1.saturating_sub(prev.1) as f64*ratio) as usize;
            next=other.byte_to_char(mapped.min(other.len_bytes())) as f64/other.len_chars().max(1) as f64;
        }
        next
    }

    fn scroll(&self, from: usize, fraction: f64, cx: &mut Context<Desk>) {
        let next = self.paired_fraction(from, fraction, cx);
        self.docs[1-from].update(cx,|m,cx|m.scroll_to(next,cx));
    }

    fn center_pair(&self, from: usize, at: usize, cx: &mut Context<Desk>) {
        let text = self.docs[from].read(cx).text();
        let fraction = text.byte_to_char(at.min(text.len_bytes())) as f64 / text.len_chars().max(1) as f64;
        let next = self.paired_fraction(from, fraction, cx);
        let other = self.docs[1 - from].read(cx).text();
        let offset = other.char_to_byte((other.len_chars() as f64 * next).round() as usize);
        self.docs[1 - from].update(cx, |m, cx| m.center_text(offset, cx));
    }
}

impl Desk {
    pub(super) fn txt_event(&mut self,i:usize,event:&Signal,cx:&mut Context<Self>) {
        let t=self.txt_mut();
        let Some(session)=&mut t.session else {return;};
        match event {
            Signal::Scroll(f)=>{session.scroll(i,*f,cx);return;}
            Signal::Edited(e)=>{
                session.manual=true;
                for change in &mut session.changes {
                    let r=&mut change.result;
                    if r.end<e.at {continue;}
                    let start=e.map(r.start,false);
                    *r=start..e.map(r.end,true).max(start);
                }
                session.review=txt::Review::default();
                session.cursor[1] = 0;
                stop(&mut t.review);
                t.inspect = !session.docs[1].read(cx).composing();
            }
            Signal::Revision(_)|Signal::History(_)|Signal::Quick(_)|Signal::Paste(..)|Signal::Resize(..)|Signal::Element(..)|Signal::Scale(..)=>return,
            Signal::Committed=>t.inspect=true,
            Signal::Limit=>self.message("결과가 너무 길어 반영하지 못했습니다. 저장 한도는 256 MiB입니다.",cx),
        }
        cx.notify();
    }

    pub(super) fn inspect_txt(&mut self,cx:&mut Context<Self>) {
        let t=self.txt_mut();
        t.inspect=false;
        let Some(doc)=t.doc(1) else {return;};
        let d=doc.read(cx);
        if d.composing() {return;}
        let revision=d.revision();
        let text=d.text().clone();
        stop(&mut t.review);
        let flag=Arc::new(AtomicBool::new(false));
        t.review=Some(flag.clone());
        cx.spawn(async move|view,cx|{
            cx.background_executor().timer(Duration::from_millis(350)).await;
            if flag.load(Ordering::Acquire) {return;}
            let stop=flag.clone();
            let data=cx.background_spawn(async move {
                txt::inspect(&text.to_string(),&||stop.load(Ordering::Acquire))
            }).await;
            let _=view.update(cx,|s,cx|{
                if flag.load(Ordering::Acquire) {return;}
                let t=s.txt_mut();
                t.review=None;
                let Some(session)=&mut t.session else {return;};
                let d=session.docs[1].read(cx);
                if d.revision()!=revision || d.composing() {return;}
                match data {
                    Ok(review)=>{
                        session.review=review;
                        session.cursor[1] = 0;
                    }
                    Err(error)=>s.message(error.to_string(),cx),
                }
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn txt_review_tab(&mut self, quote: bool) {
        if let Some(session) = &mut self.txt_mut().session {
            session.quote = quote;
            self.cleaner_scroll(27).set_offset(point(px(0.), px(0.)));
        }
    }

    pub(super) fn txt_quote_caption(&self, session: &Session) -> String {
        let count = if self.txt().inspect || self.txt().review.is_some() {
            interface::tr("검사 중…").to_owned()
        } else { number(session.review.total) };
        interface::translated!("따옴표 확인 · {}", count)
    }

    pub(super) fn txt_row(&mut self, n: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = &mut self.txt_mut().session else { return; };
        if n >= session.items() { return; }
        session.cursor[usize::from(session.quote)] = n;
        if session.quote {
            let range = session.review.issues[n].range.clone();
            session.center_pair(1, range.start, cx);
            session.docs[1].focus_handle(cx).focus(w, cx);
            session.docs[1].update(cx, |m, cx| {
                m.highlight(Rc::default(), cx);
                m.show(range, false, w, cx);
            });
        } else {
            let change = &session.changes[n];
            let focus = usize::from(!session.manual);
            session.docs[focus].focus_handle(cx).focus(w, cx);
            session.docs[0].update(cx, |m, cx| m.show(change.source.clone(), false, w, cx));
            session.docs[1].update(cx, |m, cx| {
                if session.manual {
                    m.center_text(change.result.start, cx);
                } else {
                    m.show(change.result.clone(), false, w, cx);
                }
            });
        }
        cx.notify();
    }

    pub(super) fn txt_next_change(&mut self, forward: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = &self.txt().session else { return; };
        let index = s.active_index();
        if forward { self.txt_row(index + 1, w, cx); }
        else if index > 0 { self.txt_row(index - 1, w, cx); }
    }

    fn change_sample(&self, field: &Entity<TextInput>, title: &'static str, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let radius = c.round(6.).min(px(10.));
        let pane = style::text_style(11., 400., c.ink).font_family(if cfg!(windows) { "Consolas" } else { "Menlo" })
            .line_height(px(interface::size(11.) * 1.4)).whitespace_normal().w_full().px(px(8.)).py(px(6.))
            .rounded(radius).bg(rgb(c.panel)).border_1().border_color(rgb(c.edge));
        let input = TextInput::padded(field, pane).when(field.focus_handle(cx).is_focused(w), |n|
            n.child(style::visible_ring(c.accent, f32::from(radius) + 3., 3.)));
        col().flex_1().min_w_0().gap(px(3.))
            .child(TextInput::label(field, label(title, 11., 400., c.muted).w_full(), cx))
            .child(input)
    }

    pub(super) fn txt_review(&self, session: &Session, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let short = self.height <= 780.;
        let index = session.active_index();
        let count = session.items();
        let mut tabs = row().w_full().flex_none().gap(px(8.)).mb(px(if short { 0. } else { 8. }));
        for (i, title) in [interface::tr("변경 전·후").to_owned(), self.txt_quote_caption(session)].into_iter().enumerate() {
            let on = session.quote == (i == 1);
            let node = center().min_h(px(interface::size(24.))).px(px(8.)).py(px(4.))
                .rounded(c.round(6.).min(px(10.))).border_1().border_color(rgb(c.line))
                .when(on, |n| n.bg(rgb(c.soft))).child(tab_text(title, if on { c.ink } else { c.muted }));
            tabs = tabs.child(click(node, ("txt-review-tab", i), cx, move |s, _, _| s.txt_review_tab(i == 1)));
        }
        let mut summary = row().w_full().flex_none().gap(px(12.));
        if session.quote {
            summary = summary.child(label("의심 구간입니다. 위치로 이동해 직접 확인하고 수정하세요.", 11., 400., c.muted)
                .whitespace_normal().flex_1());
        } else {
            summary = summary.child(row().gap(px(12.)).flex_1().flex_wrap()
                .when(!short, |n| n.child(label("변경 전·후", 13., interface::list_weight(700.), c.ink)))
                .child(label(interface::translated!("변경 {}건", number(session.count)), 11., 400., c.muted))
                .when(session.count > count, |n| n.child(label(interface::translated!("앞의 {}건 표시", number(count)), 11., 400., c.muted)))
                .child(label(interface::translated!("보호된 줄 {}개", number(session.protected)), 11., 400., c.muted)));
        }
        let mut nav = row().flex_none().gap(px(6.));
        for (i, forward) in [false, true].into_iter().enumerate() {
            if forward {
                nav = nav.child(label(format!("{} / {}", if count == 0 { 0 } else { index + 1 }, count), 11., 400., c.muted));
            }
            let enabled = if forward { index + 1 < count } else { index > 0 };
            let node = center().min_w(px(28.)).min_h(px(26.)).px(px(7.)).py(px(4.)).rounded(px(6.)).border_1().border_color(rgb(c.line))
                .child(icon(if forward { "ContextChevronRight" } else { "ToolChevronLeft" }, 11. * interface::scale(), c.ink));
            nav = if enabled {
                let title = match (session.quote, forward) {
                    (false, false) => "이전 변경", (false, true) => "다음 변경",
                    (true, false) => "이전 따옴표 의심 구간", (true, true) => "다음 따옴표 의심 구간",
                };
                nav.child(explain(click(node, ("txt-review-nav", i), cx, move |s, w, cx| s.txt_next_change(forward, w, cx))
                    .hover(move |n| n.bg(rgb(c.tint))), title, c))
            } else { nav.child(node.opacity(0.42)) };
        }
        let mut content = col().w_full().flex_none().px(px(12.)).py(px(10.)).child(tabs).child(summary.child(nav));
        if session.quote {
            if let Some(item) = session.review.issues.get(index) {
                let text = match (item.expected, item.actual) {
                    (Some(expected), Some(actual)) => interface::translated!("짝 불일치 의심: {} 대신 {}", expected, actual),
                    (Some(expected), None) => interface::translated!("닫는 따옴표 {} 누락 의심", expected),
                    (None, Some(actual)) => interface::translated!("여는 따옴표 누락 의심: {}", actual),
                    _ => interface::tr(item.reason.title()).to_owned(),
                };
                let target = format!("{} · {} · {}", interface::line_number(item.line), text, interface::tr("위치로 이동"));
                content = content.child(row().mt(px(6.)).child(click(row().min_h(px(interface::size(24.))).child(tab_text(target, c.gold)),
                    "txt-review-go", cx, move |s, w, cx| s.txt_row(index, w, cx))))
                    .child(crate::style::scroll::Area(div().id("txt-quote-preview").max_h(px(48.)).overflow_y_scroll().mt(px(6.))
                        .border_1().border_color(rgb(c.line)).bg(rgb(c.panel)).rounded(px(6.))
                        .child(self.selectable(style::text_style(11., 400., c.ink)
                            .font_family(if cfg!(windows) { "Consolas" } else { "Menlo" })
                            .line_height(px((interface::size(11.) * 1.2).round())).whitespace_normal().px(px(8.)).py(px(6.)),
                            Passage::TextChange(index), 2, item.preview.clone(), cx))));
                if session.review.total > count {
                    content = content.child(label(interface::translated!("앞의 {}건 표시", number(count)), 11., 400., c.muted));
                }
            } else {
                let checking = self.txt().review.is_some() || self.txt().inspect;
                content = content.child(hint(if checking { "검사 중…" } else { "따옴표 오류 의심 구간이 없습니다." }, c).mt(px(12.)));
            }
        } else if let Some(item) = session.changes.get(index) {
            let title = match item.kind {
                txt::Kind::Indentation => interface::tr("문단 들여쓰기"),
                txt::Kind::BlankLine => ["빈 줄 삭제", "Removed blank line", "空行の削除"][interface::current()],
                _ => interface::tr(item.kind.title()),
            };
            let kind = format!("{} · {}", title, interface::line_number(item.line));
            content = content.child(label(kind, 11., 400., c.accent).mt(px(8.)).mb(px(5.)))
                .child(row().w_full().gap(px(8.)).child(self.change_sample(&session.samples[0], "수정할 문자열", w, cx))
                    .child(center().flex_none().w(px(24.)).pt(px(17.)).child(icon("ArrowRight", 14., c.muted)))
                    .child(self.change_sample(&session.samples[1], "수정될 문자열", w, cx)));
        } else {
            content = content.child(hint("선택한 규칙으로 바뀔 내용이 없습니다.", c).mt(px(12.)));
        }
        let (min, max) = if short { (127., self.height * 0.20) } else { (142., self.height * 0.28) };
        let scroll = self.cleaner_scroll(27);
        let body = col().id("txt-review").size_full().overflow_y_scroll()
            .when(scroll.max_offset().y > px(0.), |n| n.pr(px(10.))).child(content);
        col().w_full().min_h(px(min)).max_h(px(max.max(min))).flex_none()
            .rounded(c.round(8.).min(px(14.))).bg(rgb(c.card)).border_1().border_color(rgb(c.line))
            .overflow_hidden().child(self.scroll_region(body, scroll, 27, cx).flex_initial())
    }
}
