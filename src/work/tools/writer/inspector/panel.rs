use super::*;

fn color(value:&Value,default:u32)->u32 {
    value.as_str().and_then(|v|u32::from_str_radix(v.strip_prefix('#')?,16).ok()).unwrap_or(default)
}

fn preview_cover(f:&Inspector,p:&Project,c:Colors)->Div {
    let body=center().w_full().h(px(285.)).overflow_hidden().flex_none();
    if p.cover["mode"]=="image" {
        if let Some(pic)=&f.picture {return body.child(img(pic.clone()).object_fit(ObjectFit::Contain).size_full());}
        return body.child(muted(if f.loading {"표지 불러오는 중"} else {"표지 이미지를 선택하세요."},c));
    }
    let bg=color(&p.cover["background"],0x253c34);
    let fg=color(&p.cover["color"],0xf5f0df);
    let mut design=div().relative().w(px(190.)).h(px(285.)).bg(rgb(bg)).text_color(rgb(fg)).overflow_hidden()
        .font_family(if cfg!(target_os="macos") {"AppleMyungjo"} else {"Batang"});
    for y in [30.,247.] {
        design=design.child(div().absolute().left(px(19.)).top(px(y)).w(px(152.)).h(px(1.)).bg(rgb(fg)));
    }
    let text=|value:String,baseline:f32,size:f32|div().absolute().left(px(19.)).top(px(baseline-size))
        .w(px(159.)).line_height(px(size*1.24)).text_size(px(size)).whitespace_nowrap().overflow_hidden().child(value);
    design=design.child(text(p.meta("publisher").to_string(),52.,6.5))
        .child(text(p.cover["subtitle"].as_str().unwrap_or_default().to_string(),226.,7.))
        .child(text(p.meta("author").to_string(),263.,7.5));
    let chars=p.meta("title").chars().take(112).collect::<Vec<_>>();
    for (i,chunk) in chars.chunks(14).enumerate() {
        design=design.child(text(chunk.iter().collect(),88.7+i as f32*15.83,10.15));
    }
    body.child(design)
}

impl Desk {
    fn inspector_field(&self,p:&Project,i:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let f=&self.studio().inspector;
        let title=property(i).1;
        let mut input=outline(c).w_full().gap(px(5.)).px(px(6.)).rounded(px(6.)).when(f.invalid[i],|d|d.border_color(rgb(0xcc5544)));
        if i==5 {input=input.h(px(112.)).py(px(4.));}
        if matches!(i,9|10|16..19) {
            input=input.child(div().size(px(16.)).flex_none().rounded(px(4.)).border_1().border_color(rgb(c.line)).bg(rgb(color(read(p,i),c.ink))));
        }
        let field=f.fields[i].clone();
        if (11..16).contains(&i) {
            let mut strip=row().w_full().gap(px(4.)).child(label(title,12.,550.,c.muted).w(px(63.)));
            for minus in [true,false] {
                if !minus {strip=strip.child(outline(c).flex_1().min_w_0().px(px(7.)).child(field.clone()));}
                strip=strip.child(button(toggle(false,if minus {"−"} else {"+"},c).w(px(26.)).px_0(),
                    (if minus {"property-dec"} else {"property-inc"},i),c,cx,move|d,w,cx|d.number_step(i,minus,w,cx)));
            }
            return strip;
        }
        col().w_full().gap(px(4.)).flex_none().child(label(title,12.,600.,c.muted)).child(input.child(field))
    }

    fn inspector_assets(&self,p:&Project,font:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut form=col().w_full().gap(px(5.)).flex_none();
        let mut files=col().id("book-asset-list").max_h(px(164.)).overflow_y_scroll().gap(px(3.)).w_full();
        let key=if font {"font"} else {"image"};
        if font {
            let mut strip=row().w_full().gap(px(4.)).flex_wrap();
            for (i,(value,name)) in [("serif","명조"),("sans-serif","고딕"),("monospace","고정폭")].into_iter().enumerate() {
                strip=strip.child(button(toggle(p.style["font"]==value,name,c),("book-font",i),c,cx,
                    move|d,w,cx|d.set_book("font",value,w,cx)));
            }
            form=form.child(strip);
        }
        let mut any=false;
        for (i,a) in p.assets.iter().enumerate().filter(|(_,a)|a.kind==key) {
            any=true;
            let value=if font {format!("font-{}",a.id)} else {a.id.clone()};
            let active=if font {p.style["font"]==value} else {p.cover["assetId"]==value};
            let item=row().w_full().h(px(27.)).flex_none().px(px(6.)).rounded(px(5.)).when(active,|d|d.bg(rgb(c.tint)))
                .child(line(a.name.clone(),12.,600.,if active {c.good} else {c.ink}).flex_1().min_w_0());
            files=files.child(button(item,("book-asset",i),c,cx,move|d,w,cx|d.set_book(key,&value,w,cx)));
        }
        if any {form=form.child(files);}
        form.child(button(toggle(false,if font {"+ 글꼴 추가"} else {"+ 표지 이미지 추가"},c).w_full(),"book-register",c,cx,Self::choose_writer_assets))
    }

    fn book_options(&self,s:&Session,cx:&Context<Self>)->Div {
        let f=&self.studio().inspector;
        let c=self.c;
        let p=s.project();
        let mut pane=col().w_full().gap(px(10.)).p(px(11.)).child(label("책 정보",14.,660.,c.ink));
        if !f.valid() {pane=pane.child(muted(crate::interface::tr(&f.error).to_owned(),c));}
        if p.meta("title").trim().is_empty() {pane=pane.child(muted("EPUB을 만들려면 제목을 입력하세요.",c));}
        for i in (0..8).chain([19]) {pane=pane.child(self.inspector_field(p,i,cx));}
        let mut modes=row().w_full().gap(px(5.)).flex_wrap();
        for (i,(mode,title)) in [("design","디자인"),("image","이미지"),("none","없음")].into_iter().enumerate() {
            modes=modes.child(button(toggle(p.cover["mode"]==mode,title,c),("book-cover",i),c,cx,move|d,w,cx|d.set_book("mode",mode,w,cx)));
        }
        pane=pane.child(hairline(c.line)).child(label("표지",14.,655.,c.ink)).child(modes);
        if p.cover["mode"]=="design" {
            for i in 8..11 {pane=pane.child(self.inspector_field(p,i,cx));}
        } else if p.cover["mode"]=="image" {pane=pane.child(self.inspector_assets(p,false,cx));}
        if p.cover["mode"]!="none" {pane=pane.child(preview_cover(f,p,c));}
        pane
    }

    fn style_options(&self,s:&Session,cx:&Context<Self>)->Div {
        let c=self.c;
        let p=s.project();
        let mut pane=col().w_full().gap(px(10.)).p(px(11.)).child(label("책 기본 서식",14.,655.,c.ink))
            .child(muted("직접 지정한 서식을 제외하고 모든 장에 적용합니다.",c));
        let f=&self.studio().inspector;
        if !f.valid() {pane=pane.child(muted(crate::interface::tr(&f.error).to_owned(),c));}
        let mut strip=row().w_full().gap(px(6.));
        for (i,(key,title)) in [("literary","문학"),("modern","현대"),("quiet","차분")].into_iter().enumerate() {
            let v=crate::writer::preset(key);
            let tile=col().flex_1().h(px(57.)).rounded(px(7.)).items_center().justify_center().gap(px(2.)).border_1()
                .bg(rgb(color(&v["background"],c.card))).border_color(rgb(if v==p.style {c.good} else {c.line}))
                .child(label("Aa",16.5,630.,color(&v["accent"],c.ink))).child(label(title,11.5,550.,color(&v["color"],c.ink)));
            strip=strip.child(button(tile,("book-preset",i),c,cx,move|d,w,cx|d.set_book("preset",key,w,cx)));
        }
        pane=pane.child(strip).child(label("글꼴",12.,600.,c.muted)).child(self.inspector_assets(p,true,cx));
        for i in 11..19 {pane=pane.child(self.inspector_field(p,i,cx));}
        pane.child(hairline(c.line)).child(label("공통 CSS",13.,650.,c.ink))
            .child(muted("모든 장의 XHTML에 적용하는 스타일입니다.",c))
            .child(button(toggle(false,"공통 CSS 편집",c).w_full(),"book-common",c,cx,|d,w,cx|d.writer_prompt(Dialog::Css(false),w,cx)))
    }

    pub(in crate::work::tools::writer) fn writer_inspector(&self,s:&Session,cx:&Context<Self>)->Div {
        let c=self.c;
        let active=self.studio().right.unwrap_or(Panel::Properties);
        let mut tabs=row().w_full().gap(px(4.)).p(px(7.)).flex_none().flex_wrap();
        for (i,(panel,title)) in [(Panel::Properties,"속성"),(Panel::Styles,"스타일"),(Panel::Book,"책 정보")].into_iter().enumerate() {
            tabs=tabs.child(button(toggle(panel==active,title,c).flex_grow(1.),("book-tab",i),c,cx,move|d,w,cx|{
                d.studio_mut().right=Some(panel);
                d.studio().body.focus_handle(cx).focus(w,cx);
            }));
        }
        let detail=match active {Panel::Styles=>self.style_options(s,cx),Panel::Book=>self.book_options(s,cx),_=>self.chapter_details(s,cx)};
        let width=246.+(crate::interface::scale()-1.).max(0.)*134.;
        col().h_full().w(px(width)).flex_none().bg(rgb(c.card)).border_l_1().border_color(rgb(c.line)).child(tabs)
            .child(hairline(c.line)).child(div().id(("write-right",active as usize)).flex_1().min_h_0().w_full().overflow_y_scroll().child(detail))
    }
}
