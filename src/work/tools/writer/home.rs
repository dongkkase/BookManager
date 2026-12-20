use super::*;

pub(super) fn when(v:&str)->String {
    chrono::DateTime::parse_from_rfc3339(v).map(|t|t.with_timezone(&chrono::Local).format("%Y. %m. %d.  %H:%M").to_string())
        .unwrap_or_default()
}

fn cover(title:&str,big:bool,base:u32,ink:u32)->Div {
    let width=if big {137.} else {59.};
    let height=if big {186.} else {80.};
    let mut book=col().relative().w(px(width)).h(px(height)).flex_none().rounded(px(4.)).overflow_hidden()
        .bg(linear_gradient(151.,linear_color_stop(rgb(mix(base,0x111c2c,0.35)),0.),linear_color_stop(rgb(base),1.)))
        .shadow(shadow(0x0c19284c,5.,11.))
        .child(div().absolute().left(px(0.)).h_full().w(px(width*0.049)).bg(rgba(0x06122550)))
        .child(div().absolute().left(px(width*0.066)).h_full().w(px(1.)).bg(rgba(0xfffcf34a)))
        .child(div().absolute().left(px(width*0.085)).h_full().w(px(1.)).bg(rgba(0x09173348)));
    let inside=col().size_full().pl(px(width*0.16)).pr(px(width*0.1)).pt(px(height*0.14)).pb(px(height*0.1))
        .child(div().font_weight(FontWeight::BOLD).text_size(px(if big {17.} else {9.})).text_color(rgb(ink))
            .max_h(px(if big {70.} else {30.})).overflow_hidden().child(title.to_owned()))
        .child(grow()).child(div().w(relative(0.82)).h(px(1.)).bg(rgb(mix(base,ink,0.7))).mb(px(4.)))
        .child(div().w(relative(0.5)).h(px(1.)).bg(rgb(mix(base,ink,0.7))));
    if big {
        book=book.child(div().absolute().left(px(59.)).top(px(110.)).size(px(31.)).rounded_full().bg(rgb(0xeff2e2)));
    }
    book.child(inside)
}

impl Desk {
    fn continue_writer(&self,record:&Record,cx:&Context<Self>)->Div {
        let text=col().gap(px(10.)).flex_1()
            .child(label("최근 원고",12.,650.,0xc5dbf6))
            .child(line(record.title.clone(),25.,720.,0xfcfbf5).w_full())
            .child(line(crate::interface::translated!("{}   ·   {}장   ·   {}",if record.author.is_empty() {crate::interface::tr("저자 미지정")} else {&record.author},
                record.count,when(&record.updated_at)),13.,520.,0xc7d9eb).w_full())
            .child(row().mt(px(9.)).child(click(center().rounded(px(8.)).px(px(17.)).h(px(36.)).gap(px(8.)).bg(rgb(0xfcfbf5))
                .child(icon("BookOpen",16.,0x122d51)).child(label("이어서 편집",13.5,660.,0x122d51)),"writer-continue",cx,
                |s,w,cx|s.writer_resume(0,w,cx)).hover(|d|d.bg(rgb(0xd6e9ff)))));
        let art=div().w(px(163.)).h(px(200.)).flex_none().relative()
            .child(div().absolute().top(px(9.)).left(px(7.)).w(px(137.)).h(px(186.)).rounded(px(5.)).bg(rgb(0xcfc9ad)))
            .child(div().absolute().top(px(7.)).left(px(4.)).w(px(137.)).h(px(186.)).rounded(px(5.)).bg(rgb(0xebeae2)))
            .child(div().absolute().top(px(5.)).child(cover(&record.title,true,0x306693,0xfdfbef)));
        row().w_full().relative().gap(px(20.)).px(px(48.)).py(px(23.)).rounded(px(15.)).overflow_hidden()
            .bg(linear_gradient(115.,linear_color_stop(rgb(0x091833),0.),linear_color_stop(rgb(0x376692),1.)))
            .child(div().absolute().right(px(-60.)).bottom(px(-422.)).w(px(660.)).h(px(580.)).rounded_full()
                .bg(linear_gradient(190.,linear_color_stop(rgba(0xf4c29877),0.),linear_color_stop(rgba(0x40698a00),1.))))
            .child(text).child(art)
    }

    pub(super) fn writer_home(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=self.studio();
        let mut body=col().max_w(px(1390.)).p(px((self.width*0.031).clamp(16.,48.))).w_full().gap(px(18.))
            .child(row().w_full().gap(px(6.)).child(button(square("ArrowLeft",c),"writer-back",c,cx,Self::tool_back))
                .child(label("파일 도구",13.,540.,c.muted)))
            .child(col().gap(px(6.)).child(label("EPUB 제작",28.,720.,c.ink))
                .child(muted("새 책을 만들거나 최근 작업을 열어 원고와 책의 구성을 편집하세요.",c)));
        if let Some(first)=t.records.first() {body=body.child(self.continue_writer(first,cx));}
        let mut bar=row().gap(px(4.)).w_full().child(label("새 책 만들기",16.,680.,c.ink)).child(grow());
        for (i,lang) in ["한국어","English","日本語"].into_iter().enumerate() {
            bar=bar.child(button(toggle(t.locale==i,lang,c),("writer-language",i),c,cx,move|s,_,_|s.studio_mut().locale=i));
        }
        let mut templates=row().w_full().items_stretch().gap(px(10.));
        for (i,(template,title,subtitle,tint,ink)) in [
            ("blank","빈 책","첫 장부터 직접 작성",0x536886,0xffffff),
            ("essay","에세이","프롤로그와 에필로그",0x97756b,0xfff4de),
            ("guide","가이드북","소개와 단계별 안내",0x376a64,0xedf3dd),
        ].into_iter().enumerate() {
            let tile=col().flex_1().min_w_0().overflow_hidden().border_1().border_color(rgb(c.line)).rounded(px(9.))
                .child(center().w_full().h(px(102.)).bg(rgb(mix(tint,c.card,0.86))).child(cover(title,false,tint,ink)))
                .child(col().w_full().p(px(10.)).gap(px(4.)).child(line(title,13.5,650.,c.ink).w_full())
                    .child(line(subtitle,11.5,500.,c.muted).w_full()));
            templates=templates.child(button(tile,("writer-new",i),c,cx,move|s,w,cx|s.writer_new(template,w,cx)));
        }
        let create=card(c).flex_1().gap(px(14.)).p(px(18.)).child(bar).child(templates);
        let open=row().w_full().gap(px(10.)).p(px(11.)).border_1().border_color(rgb(c.line)).rounded(px(9.))
            .child(icon("FolderOpen",20.,c.accent))
            .child(col().flex_1().gap(px(4.)).child(label("프로젝트 열기",13.5,640.,c.ink)).child(muted(".bmepub 프로젝트를 불러옵니다.",c)))
            .child(icon("ChevronRight",14.,c.muted));
        let files=card(c).w(relative(0.34)).p(px(18.)).gap(px(14.)).child(label("파일에서 시작",16.,680.,c.ink))
            .child(button(open,"writer-open",c,cx,Self::pick_project))
            .child(button(toggle(false,"EPUB 불러와 편집",c).w_full(),"writer-epub-home",c,cx,|s,w,cx|s.choose_writer_file(true,w,cx)))
            .child(button(toggle(false,"TXT 원고 불러오기",c).w_full(),"writer-plain-home",c,cx,|s,w,cx|s.begin_writer_text(None,w,cx)));
        body=body.child(row().items_stretch().gap(px(15.)).w_full().child(create).child(files));
        let mut recent=card(c).w_full().p(px(17.)).gap(px(6.))
            .child(row().w_full().gap(px(8.)).child(label("작업 이어하기",16.,680.,c.ink))
                .child(label(number(t.records.len()),13.,630.,c.accent)).child(grow())
                .child(button(square("RefreshCw",c),"writer-update",c,cx,Self::refresh_manuscripts)));
        if t.missing>0 {recent=recent.child(muted(crate::interface::translated!("읽을 수 없는 복구 기록 {}개를 제외했습니다.",t.missing),c));}
        if t.records.is_empty() {recent=recent.child(center().h(px(66.)).child(muted("이어서 편집할 작업이 없습니다.",c)));}
        for (i,record) in t.records.iter().enumerate() {
            let status=if record.origin==Origin::Legacy {"기존 작업"} else if record.saved_path.is_some() {"프로젝트"} else {"자동 복구"};
            let info=crate::interface::translated!("{}   ·   {}장   ·   {}   ·   {}",if record.author.is_empty() {crate::interface::tr("저자 미지정")} else {&record.author},
                number(record.count),when(&record.updated_at),crate::interface::tr(status));
            let entry=row().flex_1().h(px(57.)).rounded(px(8.)).px(px(10.)).gap(px(11.))
                .track_focus(&t.recent_focus[i]).child(icon("BookOpen",17.,c.accent))
                .child(col().flex_1().gap(px(4.)).child(line(record.title.clone(),13.5,630.,c.ink).w_full())
                    .child(line(info,12.,500.,c.muted).w_full())).child(icon("ChevronRight",14.,c.muted));
            recent=recent.child(row().gap(px(7.)).w_full()
                .child(button(entry,("writer-recovery",i),c,cx,move|s,w,cx|s.writer_resume(i,w,cx)).focus(move|d|d.bg(rgb(c.tint))))
                .child(button(toggle(false,"복제",c),("writer-duplicate",i),c,cx,move|s,w,cx|s.manage_writer(i,true,w,cx)))
                .child(button(toggle(false,if record.origin==Origin::Legacy {"숨김"} else {"삭제"},c),
                    ("writer-remove",i),c,cx,move|s,w,cx|s.writer_prompt(Dialog::Remove(i),w,cx))));
        }
        col().size_full().bg(rgb(c.bg)).child(div().id("writer-welcome").size_full().overflow_y_scroll()
            .child(row().justify_center().w_full().child(body.child(recent))))
    }
}
