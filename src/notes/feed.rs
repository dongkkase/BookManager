use crate::*;
use super::{COLORS,NAMES,day,index::{Filter,PAGE}};

fn flag(title: &str, active: bool, c: Colors) -> Div {
    center().flex_none().rounded(px(7.)).h(px(30.)).px(px(9.)).gap(px(5.))
        .when(active,|v| v.bg(rgb(c.tint)))
        .child(label(interface::tr(title).to_owned(),12.,if active {650.} else {550.},if active {c.accent} else {c.muted}))
}

fn field(input: &Entity<TextInput>, c: Colors) -> Div {
    row().flex_1().min_w_0().h(px(33.)).bg(rgb(c.card)).px(px(10.)).gap(px(7.)).rounded(px(8.))
        .border_1().border_color(rgb(c.edge)).child(icon("Search",15.,c.muted)).child(input.clone())
}

fn swatch(marker: usize, c: Colors) -> Div {
    if let Some(color) = COLORS.get(marker) {
        dot(13.,*color).border_1().border_color(rgb(mix(*color,c.muted,0.21)))
    } else {
        let strike = marker==super::STRIKE;
        center().size(px(16.)).child(label(if strike {"S"} else {"U"},13.,620.,c.muted)
            .when(strike,|node| node.line_through()).when(!strike,|node| node.underline()))
    }
}

impl Desk {
    pub fn note_feed(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        self.notebook.refresh(&self.lib);
        let c = self.c;
        let width = self.width-self.left();
        let wide = width>=847.;
        let pad = if width>=1024. { 24. } else { 14. };
        let end = self.notebook.limit.min(self.notebook.catalog.indices.len());
        let mut books = self.notebook.catalog.indices[..end].iter().map(|&ix|self.lib.notes[ix].0)
            .take(32).collect::<HashSet<_>>();
        if self.menu==Menu::NoteBooks {
            let query = self.notebook.book_query.read(cx).content.clone();
            books.extend(self.notebook.matching_books(&self.lib,&query).into_iter()
                .take(self.notebook.more_books).map(|b|b.0));
        }
        for id in books { self.request_cover(id,w,cx); }
        self.visible = 0..end.min(self.browser.entries.len());
        let n = &self.notebook;
        let results = &n.catalog.indices;
        let toolbar = self.note_toolbar(width,cx);
        let mut cards = col().w_full().flex_none().gap(px(11.));
        if !wide { cards=cards.child(self.note_filters(true,cx)); }
        if self.annotation_warning() {
            cards = cards.child(row().w_full().gap(px(8.)).flex_none().p(px(12.)).bg(rgb(c.tint)).rounded(px(9.))
                .child(icon("Info",16.,c.accent)).child(line("일부 도서의 주석을 읽지 못했습니다.",13.,580.,c.ink))
                .child(grow()).child(button(flag("다시 읽기",false,c),"notes-refresh",c,cx,Self::rescan)));
        }
        if results.is_empty() {
            let empty = self.lib.notes.is_empty();
            cards = cards.child(center().flex_col().gap(px(12.)).h(px(252.)).w_full()
                .child(icon("TextQuote",31.,c.edge))
                .child(label(if empty { "기억하고 싶은 문장을 모아보세요" } else { "조건에 맞는 주석이 없습니다" },17.,700.,c.ink))
                .child(line(if empty { "문장을 선택해 하이라이트·밑줄·취소선을 남기세요." }
                    else { "검색어나 색상·도서·기간 필터를 바꿔 보세요." },13.,530.,c.muted))
                .when(!empty,|node| node.child(button(outline(c).child(label("초기화",12.,630.,c.accent)),
                    "clear-notes-empty",c,cx,Self::reset_note_filters))));
        }
        let mut previous = None;
        let mut groups = Vec::new();
        for &index in results.iter().take(end) {
            let (id,note) = &self.lib.notes[index];
            let group = if n.filter.by_book { id.to_string() } else { day(note.time()) };
            if previous.as_ref()!=Some(&group) {
                groups.push(Vec::new());
                previous = Some(group);
            }
            groups.last_mut().unwrap().push(index);
        }
        for indices in groups {
            let (id,note) = &self.lib.notes[indices[0]];
            let book = &self.lib.books[*id];
            let mut heading = row().w_full().flex_none().gap(px(9.)).mt(px(4.)).mb(px(1.));
            if n.filter.by_book {
                heading = heading.child(self.book_cover(*id,31.,45.,4.)).child(col().flex_1().min_w_0()
                    .child(line(book.title.clone(),16.,690.,c.ink)).child(line(book.credit(),12.,530.,c.muted)));
            } else {
                heading = heading.child(label(day(note.time()).replace('-',". "),15.,680.,c.ink));
            }
            cards = cards.child(heading.child(label(crate::interface::translated!("{}개",number(indices.len())),12.,580.,c.muted)));
            for ix in indices { cards=cards.child(self.passage_card(ix,cx)); }
        }
        if results.len()>end {
            cards=cards.child(button(outline(c).w_full().h(px(39.)).child(label(
                crate::interface::translated!("주석 더 보기   {} / {}",number(end),number(results.len())),13.,630.,c.accent)),
                "more-notes",c,cx,|s,_,_|s.notebook.limit+=PAGE));
        }
        let feed = col().id("passage-cards").flex_1().min_w_0().h_full().overflow_y_scroll().px(px(pad)).pt(px(12.))
            .pb(px(32.)).track_scroll(&n.scroll).child(cards)
            .on_scroll(cx.listener(|s,_,_,cx| {
                let scroll=&s.notebook.scroll;
                if s.notebook.limit<s.notebook.catalog.indices.len() && scroll.max_offset().y+scroll.offset().y<px(232.) {
                    s.notebook.limit+=PAGE;
                    cx.notify();
                }
            }));
        let mut area = row().items_start().w_full().flex_1().min_h_0().child(feed);
        if wide {
            area = area.child(col().id("passage-filters").w(px(323.)).pr(px(pad)).pt(px(18.)).pb(px(25.))
                .overflow_y_scroll().h_full().child(self.note_filters(false,cx)));
        }
        col().flex_1().h_full().min_w_0().bg(rgb(c.soft)).child(toolbar).child(area)
    }

    pub(super) fn reset_note_filters(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.notebook.filter=Filter::default();
        self.notebook.chart_offset=0;
        self.notebook.search.update(cx,|field,cx|field.reset(w,cx));
        self.notebook.change();
        self.focus.focus(w,cx);
    }

    fn note_toolbar(&self, width: f32, cx: &Context<Self>) -> Div {
        let n = &self.notebook;
        let c = self.c;
        let mut first = row().h(px(39.)).w_full().gap(px(9.)).flex_none()
            .child(button(square("ChevronLeft",c),"back-notes",c,cx,|s,w,cx| {
                if s.browser.back.is_empty() {s.go(Route::Dashboard,w,cx)} else {s.history(false,w,cx)}
            }))
            .child(label("주석",20.,740.,c.ink))
            .child(label(crate::interface::translated!("{}개",number(n.catalog.indices.len())),13.,620.,c.accent))
            .child(field(&n.search,c).on_mouse_down(MouseButton::Left,cx.listener(|s,_,w,cx| {
                if s.menu==Menu::None && !s.lib.searches.is_empty() {s.start_search(w,cx);}
            })))
            .child(button(square("History",c),"note-history",c,cx,Self::start_search));
        if self.lib.local && profile::annotation_source().is_some() {
            first=first.child(button(flag("가져오기",false,c),"import-notes",c,cx,Self::preview_annotations));
        }
        first=first.child(button(flag("내보내기",false,c),"export-notes",c,cx,|s,w,cx|s.pop(Menu::NoteExport,w,cx)))
            .child(button(flag("일반 목록",false,c),"notes-grid",c,cx,|s,w,cx| {
                let query=s.notebook.filter.query.clone();
                s.notebook.feed=false;
                s.apply_search(query,w,cx);
            }));
        let group = n.filter.by_book;
        let mut bar = row().w_full().h(px(35.)).gap(px(4.));
        for (i,title) in ["날짜별","도서별"].into_iter().enumerate() {
            bar=bar.child(button(flag(title,group==(i==1),c),("note-group",i),c,cx,move |s,_,_| {
                s.notebook.filter.by_book = i==1;
                s.notebook.change();
            }));
        }
        bar=bar.child(rule(c.line,15.).mx(px(7.)))
            .child(button(flag(if n.filter.oldest {"오래된순"} else {"최신순"},false,c)
                .child(icon(if n.filter.oldest {"ChevronUp"}else{"ChevronDown"},13.,c.muted)),
                "order-notes",c,cx,|s,_,_| {
                    s.notebook.filter.oldest = !s.notebook.filter.oldest;
                    s.notebook.change();
                }))
            .child(button(flag("간결하게 보기",n.compact,c),"compact-notes",c,cx,|s,_,_|{
                s.notebook.compact = !s.notebook.compact;
                s.notebook.expanded.clear();
            })).child(grow());
        if let Some(month) = &n.filter.month {
            bar=bar.child(button(flag(&month.replace('-',". "),true,c).child(icon("X",12.,c.accent)),
                "all-note-months",c,cx,|s,_,_| {
                    s.notebook.filter.month=None;
                    s.notebook.change();
                }));
        }
        bar=bar.child(button(flag("초기화",false,c),"clear-notes",c,cx,Self::reset_note_filters));
        col().w_full().flex_none().bg(rgb(c.card)).px(px(if width>900. { 19. } else { 10. })).py(px(8.)).gap(px(6.))
            .border_b_1().border_color(rgb(c.line)).child(first).child(bar)
    }

    fn passage_card(&self, ix: usize, cx: &Context<Self>) -> Div {
        let c=self.c;
        let n=&self.notebook;
        let (id,note)=&self.lib.notes[ix];
        let book=&self.lib.books[*id];
        let marker=note.marker();
        let color=if note.bookmark {c.accent} else {COLORS.get(marker).copied().unwrap_or(c.accent)};
        let mut tile=card(c).w_full().rounded(px(12.)).px(px(17.)).py(px(14.)).gap(px(10.));
        if !n.filter.by_book {
            tile=tile.child(row().w_full().gap(px(9.)).child(self.book_cover(*id,27.,40.,3.))
                .child(col().min_w_0().flex_1().child(line(book.title.clone(),14.,670.,c.ink)).child(line(book.credit(),12.,520.,c.muted)))
                .when(!note.bookmark,|v| v.child(swatch(marker,c)))
                .child(label(note.kind(),12.,590.,c.muted)));
        }
        let expanded=n.expanded.contains(&ix);
        let long=note.text.chars().count()>75 || note.text.lines().count()>3;
        let text=div().flex_1().min_w_0().text_size(px(15.)).line_height(px(25.)).child(note.text.clone())
            .when(n.compact && !expanded,|v|v.line_clamp(3))
            .when(note.style()==1,|v|v.underline().text_decoration_color(rgb(color)))
            .when(note.style()==2,|v|v.line_through().text_decoration_color(rgb(color)));
        tile=tile.child(row().items_stretch().gap(px(12.)).w_full().child(div().w(px(4.)).rounded_full().bg(rgb(color))).child(text));
        if long && n.compact {
            tile=tile.child(row().child(button(label(if expanded {"접기"}else{"펼치기"},12.,650.,c.accent),
                ("note-expand",ix),c,cx,move |s,_,_| {
                    if !s.notebook.expanded.remove(&ix) {s.notebook.expanded.insert(ix);}
                })));
        }
        let mut actions=row().h(px(28.)).w_full().gap(px(4.))
            .child(line(crate::interface::translated!("{} · {}쪽",day(note.time()),note.page),12.,530.,c.muted))
            .child(grow()).child(button(flag("문장 복사",false,c),("note-copy",ix),c,cx,move |s,w,cx|s.copy_note(ix,w,cx)))
            .child(button(flag("도서 열기",true,c),("note-read",ix),c,cx,move |s,w,cx|s.read_note(ix,w,cx)));
        if self.lib.local {
            actions=actions.child(button(square("Trash2",c),("note-trash",ix),c,cx,move |s,w,cx| s.ask_delete_note(ix,w,cx)));
        }
        tile.child(actions)
    }

    fn note_filters(&self, small: bool, cx: &Context<Self>) -> Div {
        let n=&self.notebook;
        let c=self.c;
        let catalog=&n.catalog;
        let mut panel=card(c).w_full().p(px(16.)).rounded(px(12.)).gap(px(12.));
        let peak=catalog.months.iter().map(|p|p.1).max().unwrap_or(0).max(1);
        let caption=match (&catalog.months.first(),&catalog.months.last()) {
            (Some(a),Some(b)) => format!("{} – {}",a.0.replace('-', "."),b.0.replace('-', ".")),
            _ => "최근 12개월".into(),
        };
        let title=row().gap(px(3.)).w_full()
            .child(button(square("ChevronLeft",c),"prev-notes-year",c,cx,|s,_,_| {
                s.notebook.chart_offset=(s.notebook.chart_offset+12).min(1200);
                s.notebook.filter.month=None; s.notebook.change();
            })).child(line(caption,13.,670.,c.ink))
            .when(n.chart_offset>0,|v|v.child(button(square("ChevronRight",c),"next-notes-year",c,cx,|s,_,_| {
                s.notebook.chart_offset=s.notebook.chart_offset.saturating_sub(12);
                s.notebook.filter.month=None; s.notebook.change();
            }))).child(grow()).child(label(crate::interface::translated!("{}개",number(catalog.before_month)),12.,620.,c.accent));
        let mut bars=row().w_full().items_end().gap(px(3.));
        for (i,(month,count)) in catalog.months.iter().enumerate() {
            let key=month.clone();
            let on=n.filter.month.as_ref()==Some(month);
            let height=(*count as f32/peak as f32 * if small { 34. } else { 66. }).max(2.);
            let accent=if on {c.accent} else {mix(c.card,c.accent,0.37)};
            let bar=col().flex_1().min_w_0().items_center().justify_end().gap(px(3.))
                .when(*count!=0,|v|v.child(line(count.to_string(),10.,600.,c.muted)))
                .child(div().h(px(height)).w_full().rounded(px(3.)).bg(rgb(accent)))
                .child(label(month[5..].trim_start_matches('0').to_owned(),10.,550.,if on {c.accent} else {c.muted}));
            bars=if *count>0 || on {
                bars.child(button(bar,("note-month",i),c,cx,move |s,_,_| {
                    s.notebook.filter.month=(!on).then(||key.clone()); s.notebook.change();
                }))
            } else { bars.child(bar) };
        }
        panel=panel.child(title).child(bars).child(hairline(c.line));
        let mut styles=row().flex_wrap().w_full().gap(px(4.));
        for (i,name) in ["모든 표시","하이라이트","밑줄","취소선","책갈피"].into_iter().enumerate() {
            let value=i.checked_sub(1);
            if value.is_some_and(|v|catalog.styles[v]==0) {continue;}
            styles=styles.child(button(flag(name,n.filter.style==value,c),("note-style",i),c,cx,move |s,_,_| {
                s.notebook.filter.style=value;
                if value==Some(3) {s.notebook.filter.color=None;}
                s.notebook.change();
            }));
        }
        let mut colors=row().flex_wrap().w_full().gap(px(5.))
            .child(button(flag("모든 색상",n.filter.color.is_none(),c),"note-ink-all",c,cx,|s,_,_| {
                s.notebook.filter.color=None; s.notebook.change();
            }));
        for (i,&count) in catalog.colors.iter().enumerate() {
            if count==0 {continue;}
            let on=n.filter.color==Some(i);
            let button_node=row().gap(px(5.)).h(px(30.)).px(px(7.)).rounded(px(7.)).when(on,|v|v.bg(rgb(c.tint)))
                .child(swatch(i,c)).child(label(NAMES[i],12.,570.,c.ink))
                .child(label(number(count),11.,580.,c.muted));
            colors=colors.child(button(button_node,("note-ink",i),c,cx,move |s,_,_|{
                s.notebook.filter.color=(!on).then_some(i);
                if s.notebook.filter.style==Some(3) {s.notebook.filter.style=None;}
                s.notebook.change();
            }));
        }
        let selected=n.filter.book.and_then(|id|self.lib.books.get(id));
        let caption=selected.map_or_else(||crate::interface::translated!("모든 도서 · {}권",number(catalog.books.len())),|b|b.title.clone());
        panel.child(styles).child(colors).child(hairline(c.line))
            .child(button(outline(c).w_full().h(px(36.)).child(line(caption,13.,610.,if selected.is_some() {c.accent} else {c.ink}))
                .child(grow()).child(icon("ChevronDown",13.,c.muted)),"book-filter",c,cx,Self::show_note_books))
    }

    pub fn annotated_books(&self, cx: &Context<Self>) -> Div {
        let c=self.c;
        let n=&self.notebook;
        let list=n.matching_books(&self.lib,&n.book_query.read(cx).content);
        let mut body=col().w_full().flex_none().p(px(8.)).gap(px(8.))
            .child(row().w_full().flex_none().h(px(35.)).child(field(&n.book_query,c)))
            .child(button(flag("모든 도서",n.filter.book.is_none(),c),"all-note-books",c,cx,|s,w,cx|s.choose_note_book(None,w,cx)));
        for &(id,count) in list.iter().take(n.more_books) {
            let book=&self.lib.books[id];
            let node=row().flex_none().w_full().h(px(52.)).px(px(7.)).gap(px(10.)).rounded(px(8.))
                .when(n.filter.book==Some(id),|v|v.bg(rgb(c.tint))).child(self.book_cover(id,28.,42.,3.))
                .child(col().flex_1().min_w_0().child(line(book.title.clone(),13.,660.,c.ink))
                    .child(line(book.credit(),12.,530.,c.muted)))
                .child(label(crate::interface::translated!("{}개",number(count)),12.,610.,c.accent));
            body=body.child(button(node,("note-book",id),c,cx,move |s,w,cx|s.choose_note_book(Some(id),w,cx)));
        }
        if list.is_empty() { body=body.child(label("검색한 도서가 없습니다.",12.,530.,c.muted)); }
        if list.len()>n.more_books {
            body=body.child(button(flag("도서 더 보기",true,c),"notes-more-books",c,cx,|s,_,_|s.notebook.more_books+=20));
        }
        body
    }
}
