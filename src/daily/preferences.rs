use super::*;

#[derive(Clone,Copy)]
enum Group { Libraries, Genres, Formats }

impl Group {
    fn items(self,draft:&mut Preferences)->&mut Vec<String> {
        match self {
            Self::Libraries=>&mut draft.libraries,
            Self::Genres=>&mut draft.genres,
            Self::Formats=>&mut draft.formats,
        }
    }

    fn toggle(self,draft:&mut Preferences,key:&str) {
        let values=self.items(draft);
        if let Some(i)=values.iter().position(|s|s==key) { values.remove(i); }
        else { values.push(key.to_owned()); }
    }
}

fn chip_option(text:&str,selected:bool,c:Colors)->Div {
    let color=if selected {c.accent} else {c.ink};
    row().flex_none().max_w(px(250.)).h(px(31.)).px(px(10.)).gap(px(5.)).rounded(px(7.))
        .bg(rgb(if selected { c.tint } else { c.panel })).border_1().border_color(rgb(if selected {c.accent}else{c.line}))
        .when(selected,|d|d.child(icon("Check",13.,color)))
        .child(line(text.to_owned(),12.,if selected {680.} else {500.},color))
}

fn heading(text:&'static str,desc:&'static str,group:Group,all:bool,c:Colors,cx:&Context<Desk>)->Div {
    row().w_full().flex_none().gap(px(8.)).child(col().flex_1().gap(px(4.))
        .child(label(text,14.,700.,c.ink)).child(label(desc,11.,500.,c.muted)))
        .child(button(chip_option("전체",all,c),("daily-all",group as usize),c,cx,move|s,_,_| {
            if !s.daily.loading() { group.items(&mut s.daily.draft).clear(); }
        }))
}

fn choices()->Div { row().flex_wrap().w_full().flex_none().gap(px(6.)) }

impl Desk {
    pub fn open_preferences(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.pending || self.saving_catalog || self.daily.loading() {return;}
        self.daily.draft=self.daily.saved.preferences.clone();
        self.daily.query.update(cx,|f,cx|f.reset(w,cx));
        self.daily.error=None;
        self.pop(Menu::Recommendations,w,cx);
    }

    pub(super) fn exclude_current(&mut self,series:bool) {
        let Some(&id)=self.lib.suggestions.get(self.suggestion) else {return};
        if self.daily.loading() {return;}
        if series {
            let title=self.lib.field(id,metadata::Field::Series);
            if !title.trim().is_empty() {
                self.daily.draft.exclude_series(state::normalized(title),volume::clean(title).into_owned());
            }
        } else if let Some(path)=self.lib.path(id) {
            self.daily.draft.exclude_book(path.to_string_lossy().into_owned(),self.lib.books[id].title.clone());
        }
    }

    pub fn recommendation_preferences(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let d=&self.daily;
        let draft=&d.draft;
        let pending=d.loading();
        let width=(self.width-36.).min(650.);
        let height=(self.height-40.).min(850.);
        let header=row().w_full().flex_none().p(px(19.)).child(col().gap(px(4.))
            .child(label("오늘의 추천",11.,670.,c.accent)).child(label("추천 취향 조절",20.,750.,c.ink)))
            .child(grow()).child(button(square("X",c),"close-daily",c,cx,Self::close_daily));
        let mut body=col().id("preference-body").flex_1().min_h_0().overflow_y_scroll().px(px(21.)).py(px(14.)).gap(px(13.))
            .child(label("읽지 않은 첫 권과 단독권 중에서 원하는 책을 찾아보세요. 변경한 조건은 적용한 뒤부터 사용합니다.",12.,500.,c.muted))
            .child(heading("라이브러리","여러 항목을 고를 수 있습니다. 선택하지 않으면 전체에서 추천합니다.",
                Group::Libraries,draft.libraries.is_empty(),c,cx));
        let mut roots=choices();
        let mut labels=HashSet::new();
        for (i,&root) in self.lib.roots.iter().enumerate() {
            let folder=&self.lib.folders[root];
            let path=folder.path.to_string_lossy().into_owned();
            let key=state::path_key(&path);
            labels.insert(key.clone());
            let active=draft.libraries.iter().find(|v|state::path_key(v)==key);
            let path=active.cloned().unwrap_or(path);
            let title=format!("{}  {}",folder.name,number(folder.count));
            roots=roots.child(button(chip_option(&title,active.is_some(),c),("daily-library",i),c,cx,
                move|s,_,_| if !pending {Group::Libraries.toggle(&mut s.daily.draft,&path)}));
        }
        for (i,path) in draft.libraries.iter().filter(|p|!labels.contains(&state::path_key(p))).cloned().enumerate() {
            roots=roots.child(button(chip_option(&crate::interface::translated!("연결 해제 · {}", path),true,c),("daily-offline",i),c,cx,
                move|s,_,_|if !pending {Group::Libraries.toggle(&mut s.daily.draft,&path)}));
        }
        body=body.child(roots).child(hairline(c.line))
            .child(heading("장르","여러 장르를 선택하면 하나만 일치해도 포함됩니다.",Group::Genres,draft.genres.is_empty(),c,cx))
            .child(row().h(px(32.)).w_full().flex_none().rounded(px(7.)).px(px(10.)).gap(px(8.)).border_1()
                .border_color(rgb(c.edge)).child(icon("Search",14.,c.muted)).child(d.query.clone()));
        let query=state::normalized(&d.query.read(cx).content);
        let mut genres=choices().id("daily-genres").max_h(px(142.)).overflow_y_scroll();
        let mut found=0;
        for (i,(key,name,count)) in d.options.genres.iter().enumerate() {
            if !key.contains(&query) { continue; }
            found+=1;
            let key=key.clone();
            genres=genres.child(button(chip_option(&format!("{name}  {}",number(*count)),draft.genres.contains(&key),c),
                ("daily-genre",i),c,cx,move|s,_,_|if !pending {Group::Genres.toggle(&mut s.daily.draft,&key)}));
        }
        for (i,key) in draft.genres.iter().filter(|k| k.contains(&query) && !d.options.genres.iter().any(|v|v.0==**k)).cloned().enumerate() {
            found+=1;
            genres=genres.child(button(chip_option(&format!("{key}  0"),true,c),("daily-empty-genre",i),c,cx,
                move|s,_,_|if !pending {Group::Genres.toggle(&mut s.daily.draft,&key)}));
        }
        if found==0 {
            genres=genres.child(label(if query.is_empty() {"장르가 등록된 책이 없습니다."} else {"일치하는 장르가 없습니다."},
                12.,500.,c.muted));
        }
        body=body.child(genres).child(hairline(c.line))
            .child(heading("도서 형식","선택하지 않으면 모든 형식을 포함합니다.",Group::Formats,draft.formats.is_empty(),c,cx));
        let mut formats=choices();
        for (i,key) in state::TYPES.into_iter().enumerate() {
            let text=format!("{}  {}",state::LABELS[i],number(d.options.formats[i]));
            formats=formats.child(button(chip_option(&text,draft.formats.iter().any(|s|s==key),c),("daily-format",i),c,cx,
                move|s,_,_|if !pending {Group::Formats.toggle(&mut s.daily.draft,key)}));
        }
        body=body.child(formats).child(hairline(c.line))
            .child(col().gap(px(4.)).flex_none().child(label("추천에서 제외",14.,700.,c.ink))
                .child(label("제외한 책과 시리즈는 적용한 뒤부터 새 추천과 오늘의 추천에서 건너뜁니다.",11.,500.,c.muted)));
        if let Some(&id)=self.lib.suggestions.get(self.suggestion) && let Some(path)=self.lib.path(id) {
            let key=state::path_key(&path.to_string_lossy());
            let series=state::normalized(self.lib.field(id,metadata::Field::Series));
            let book=draft.excluded_books.iter().any(|v|v.key==key);
            let group=draft.excluded_series.iter().any(|v|v.key==series);
            body=body.child(row().w_full().flex_none().p(px(10.)).rounded(px(8.)).bg(rgb(c.panel)).gap(px(6.))
                .child(line(self.lib.books[id].title.clone(),13.,640.,c.ink).flex_1())
                .child(button(chip_option(if book {"책 제외됨"} else {"이 책 제외"},book,c),"exclude-book",c,cx,
                    |s,_,_|s.exclude_current(false)))
                .when(!series.is_empty(),|n|n.child(button(chip_option(if group {"시리즈 제외됨"}else{"이 시리즈 제외"},group,c),
                    "exclude-series",c,cx,|s,_,_|s.exclude_current(true)))));
        }
        if draft.excluded_books.is_empty() && draft.excluded_series.is_empty() {
            body=body.child(label("제외한 책이나 시리즈가 없습니다.",12.,500.,c.muted));
        }
        for (kind,entries) in [("제외한 책",&draft.excluded_books),("제외한 시리즈",&draft.excluded_series)] {
            for (i,item) in entries.iter().enumerate() {
                body=body.child(row().w_full().flex_none().gap(px(8.)).child(label(kind,11.,620.,c.muted))
                    .child(col().flex_1().min_w_0().child(line(item.title.clone(),12.,600.,c.ink))
                        .when(!item.path.is_empty(),|n|n.child(line(item.path.clone(),10.,500.,c.muted))))
                    .child(button(chip_option("복원",false,c),(kind,i),c,cx,move|s,_,_|{
                        if pending {return;}
                        let list=if kind=="제외한 책" { &mut s.daily.draft.excluded_books } else { &mut s.daily.draft.excluded_series };
                        if i<list.len() {list.remove(i);}
                    })));
            }
        }
        let footer=row().w_full().flex_none().p(px(15.)).gap(px(8.))
            .child(button(chip("RotateCcw","초기화",c),"daily-reset",c,cx,move|s,w,cx|{
                if !pending {s.daily.draft=Preferences::default();s.daily.query.update(cx,|f,cx|f.reset(w,cx));}
            })).child(grow())
            .child(button(chip_option("취소",false,c),"cancel-daily",c,cx,Self::close_daily))
            .child(click(center().h(px(33.)).px(px(19.)).rounded(px(7.)).bg(rgb(c.accent))
                .child(label(if pending {"적용 중…"}else{"적용"},13.,660.,0xffffff)),"apply-daily",cx,|s,w,cx|{
                    if !s.daily.loading() {s.start_daily(Request::Apply,w,cx);}
                }));
        center().absolute().size_full().occlude().child(div().absolute().size_full().bg(rgba(0x09152466))
            .on_mouse_down(MouseButton::Left,cx.listener(|s,_,w,cx|s.close_daily(w,cx))))
            .child(card(c).w(px(width)).h(px(height)).occlude().overflow_hidden().shadow(shadow(0x09152644,20.,66.))
                .child(header).child(hairline(c.line)).child(body).child(hairline(c.line))
                .when_some(d.error.clone(),|n,e|n.child(line(e,12.,560.,c.accent).px(px(15.)).pt(px(8.))))
                .child(footer))
    }
}
