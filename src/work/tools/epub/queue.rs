use super::*;

impl Editor {
    pub(super) fn reset_covers(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.covers.cancelled.store(true,Ordering::Release);
        for pic in self.covers.pictures.drain().filter_map(|(_,p)|p) {cx.drop_image(pic,Some(w));}
        self.covers=Covers::default();
    }
}

impl Desk {
    pub(in crate::work::tools) fn epub_tool_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.work.tab!=Tab::Tools || self.work.tools.current!=Tool::Epub || self.work_busy() {return;}
        let t=&mut self.work.tools.epub;
        let top=(-f32::from(t.scroll.0.borrow().base_handle.offset().y)/ROW) as usize;
        let n=if t.count()>100 {50} else {t.count()};
        let first=if n==50 {top.saturating_sub(16)} else {0};
        let range=t.visible.iter().skip(first).take(n).copied().collect::<Vec<_>>();
        t.covers.pictures.retain(|index,image|{
            if range.contains(index) {return true;}
            if let Some(old)=image.take() {cx.drop_image(old,Some(w));}
            false
        });
        for &i in &range {
            if t.covers.loading.len()>=2 {break;}
            let Some(book)=t.books[i].data.clone() else {continue;};
            if t.covers.pictures.contains_key(&i) || !t.covers.loading.insert(i) {continue;}
            let cancel=t.covers.cancelled.clone();
            cx.spawn(async move|view,cx|{
                let flag=cancel.clone();
                let picture=cx.background_spawn(async move {
                    if flag.load(Ordering::Acquire) {return None;}
                    art::decode_cover(book.cover()?,false)
                }).await;
                let _=view.update(cx,|s,cx|{
                    let t=&mut s.work.tools.epub;
                    if !Arc::ptr_eq(&t.covers.cancelled,&cancel) {return;}
                    t.covers.loading.remove(&i);
                    t.covers.pictures.insert(i,picture);
                    cx.notify();
                });
            }).detach();
        }
    }

    fn epub_book_row(&self,i:usize,cards:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=&self.work.tools.epub;
        let b=&t.books[i];
        let selected=t.active==Some(i);
        let compare=t.compare && !cards;
        let ink=if b.data.is_none() {c.gold} else if selected {c.accent} else {c.ink};
        let path=b.path.to_string_lossy().nfc().collect::<String>();
        let covers=!cards || self.width>=920. || t.count()<4;
        let h=if cards {64.} else {ROW};
        let mut node=row().h(px(h-4.)).rounded(px(7.)).gap(px(5.)).px(px(4.)).min_w_0().w_full()
            .when(selected,|r|r.bg(rgb(c.tint))).when(cards,|r|r.border_1().border_color(rgb(if selected {c.accent}else{c.line})))
            .child(button(check(usize::from(b.checked),1,c),("compact-check",i),c,cx,move|s,w,cx|{
                s.work.tools.epub.toggle(i,w.modifiers().shift,cx);
                s.focus.focus(w,cx);
            }));
        if covers {
            let mut cover=center().w(px(33.)).h(px(45.)).rounded(px(4.)).overflow_hidden().flex_none().bg(rgb(c.soft));
            if let Some(Some(image))=t.covers.pictures.get(&i) {
                cover=cover.child(img(image.clone()).object_fit(ObjectFit::Contain).size_full());
            } else {cover=cover.child(icon("BookOpen",16.,c.muted));}
            node=node.child(cover);
        }
        let saved=b.estimate.likely;
        let size=b.size();
        let mut title=col().flex_1().min_w_0().overflow_hidden().gap(px(3.))
            .child(line(b.name.clone(),12.5,620.,ink).w_full());
        let sub=if compare {path.clone()} else if !b.error.is_empty() {crate::interface::tr("확인 필요").into()}
            else {format!("{} → {}",bytes(size),bytes(size-saved))};
        title=title.child(line(sub,11.5,530.,if b.review() {c.gold} else {c.muted}).w_full());
        node=node.child(title);
        if compare {
            for (j,v) in [bytes(size),bytes(size-saved),bytes(saved),percent(size,saved)].into_iter().enumerate() {
                node=node.child(label(if b.data.is_some() {v} else {"—".into()},12.,570.,if j>=2 {c.good} else {c.muted})
                    .text_right().w(px(86.)).flex_none());
            }
            node=node.child(button(toggle(selected,"설정",c),("compact-config",i),c,cx,move|s,w,cx|{
                s.work.tools.epub.activate(i,w,cx);
                s.work.tools.epub.compare=false;
                s.focus.focus(w,cx);
            }));
        } else if b.review() {node=node.child(icon("CircleHelp",14.,c.gold));}
        if !cards || self.width>1050. {
            node=node.child(button(square("X",c).size(px(21.)),("compact-minus",i),c,cx,move|s,w,cx|{
                s.work.tools.epub.exclude(Some(i),w,cx);
            }));
        }
        let cell=button(node,("compact-book",i),c,cx,move|s,w,cx|{
            s.work.tools.epub.activate(i,w,cx);
            s.focus.focus(w,cx);
        }).tooltip(move|_,cx|cx.new(|_|Tip(path.clone(),c)).into());
        center().when(cards,|r|r.flex_1()).when(!cards,|r|r.w_full().border_b_1().border_color(rgb(c.line)))
            .h(px(h)).min_w_0().child(cell)
    }

    pub(super) fn epub_books(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=&self.work.tools.epub;
        let cards=t.count()<=4;
        let title=row().w_full().gap(px(6.)).flex_none().h(px(28.)).child(icon("ListTree",15.,c.muted))
            .child(label("작업 목록",13.,660.,c.ink)).child(label(number(t.count()),12.5,640.,c.accent));
        if cards {
            let mut books=row().w_full().gap(px(8.)).min_w_0();
            for i in 0..t.count() {books=books.child(self.epub_book_row(i,true,cx));}
            return card(c).w_full().gap(px(5.)).px(px(12.)).py(px(7.))
                .child(title.child(line("책을 선택하면 설정을 확인할 수 있습니다.",12.,510.,c.muted).flex_1())
                    .child(self.epub_backup(cx)).child(label(crate::interface::translated!("{}권 체크",number(t.checked)),12.,600.,c.accent)))
                .child(books);
        }
        let mut pane=card(c).h_full().min_h_0().p(px(10.)).gap(px(7.)).overflow_hidden()
            .when(t.compare,|v|v.w_full()).when(!t.compare,|v|v.w(px(self.tool_width().max(267.))))
            .child(title.child(grow()).child(button(toggle(t.compare,if t.compare {"설정 열기"} else {"용량 비교"},c),
                "compact-compare",c,cx,|s,w,cx|{s.work.tools.epub.compare = !s.work.tools.epub.compare;s.focus.focus(w,cx);})));
        let f=&t.filters;
        let header=row().w_full().flex_none().gap(px(4.))
            .child(button(toggle(f.condition!=0,dialogs::CHOICES[3][f.condition],c),
                "compact-filter",c,cx,|s,w,cx|s.epub_choices(3,w,cx)))
            .child(button(toggle(f.sort!=0,dialogs::CHOICES[4][f.sort],c),
                "compact-sort",c,cx,|s,w,cx|s.epub_choices(4,w,cx)))
            .child(grow()).child(button(square("RotateCcw",c),"compact-clear-query",c,cx,|s,w,cx|{
                let t=&mut s.work.tools.epub;
                t.filters.condition=0;
                t.filters.sort=0;
                t.filters.books.update(cx,|v,cx|v.set("",w,cx));
                t.filter(cx);
            }));
        let checked=t.visible.iter().filter(|&&i|t.books[i].checked).count();
        let mut all=row().w_full().flex_none().min_h(px(30.)).gap(px(5.))
            .child(button(check(checked,t.visible.len(),c),"compact-visible",c,cx,|s,_,cx|s.work.tools.epub.check_all(true,false,cx)))
            .child(label(crate::interface::translated!("{} / {}권",number(checked),number(t.visible.len())),11.5,600.,c.muted)).child(grow())
            .child(button(toggle(false,"결과만 체크",c),"compact-match",c,cx,|s,_,cx|s.work.tools.epub.check_all(true,true,cx)));
        if t.compare {
            for title in ["원본 용량","예상 용량","예상 절감","절감률"] {
                all=all.child(label(title,12.,590.,c.muted).text_right().w(px(86.)).flex_none());
            }
            all=all.child(div().w(px(72.)).flex_none());
        }
        pane=pane.child(outline(c).w_full().h(px(33.)).child(icon("Search",14.,c.muted)).child(f.books.clone()))
            .child(header).child(all).child(hairline(c.line));
        let rows=uniform_list("compact-queue",t.visible.len(),cx.processor(|s,range:std::ops::Range<usize>,_,cx|{
            let t=&s.work.tools.epub;
            range.filter_map(|n|t.visible.get(n).map(|&i|s.epub_book_row(i,false,cx))).collect::<Vec<_>>()
        })).track_scroll(&t.scroll).size_full();
        pane=pane.child(div().flex_1().min_h_0().child(rows));
        if t.checked>checked || t.active.is_some_and(|i|!t.visible.contains(&i)) {
            pane=pane.child(text(crate::interface::translated!("목록 밖에 체크한 책 {}권{}",number(t.checked-checked),
                if t.active.is_some_and(|i|!t.visible.contains(&i)) {format!(" {}",crate::interface::tr("· 선택한 책 숨김"))} else {String::new()}),c));
        }
        pane
    }
}
