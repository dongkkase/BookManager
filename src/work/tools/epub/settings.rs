use super::*;

const PRESETS:[(&str,&str);3]=[
    ("균형","JPEG 품질 82, 최대 2048 px · 표지 제외 · 폰트 및 ZIP 압축"),
    ("용량 우선","JPEG 품질 72, 최대 1600 px · 표지 제외 · 폰트 및 ZIP 압축"),
    ("이미지 원본 유지","이미지 변환을 끄고 폰트 압축과 ZIP 재압축을 켭니다."),
];

impl Editor {
    pub(super) fn preset(&mut self,i:usize,w:&mut Window,cx:&mut Context<Desk>) {
        if let Some(book)=self.selected_mut() {
            book.settings.preset(i);
            self.sync(w,cx);
            self.changed(cx);
        }
    }

    pub(super) fn mode(&mut self,manual:bool,cx:&App) {
        if let Some(book)=self.selected_mut() {
            book.settings.general.manual=manual;
            self.changed(cx);
        }
    }

    pub(super) fn option(&mut self,i:usize,w:&mut Window,cx:&mut Context<Desk>) {
        let Some(book)=self.selected_mut() else {return;};
        let g=&mut book.settings.general;
        match i {
            0=>g.images = !g.images,
            1 if g.images=>g.cover_excluded = !g.cover_excluded,
            2=>g.fonts = !g.fonts,
            3=>g.repack = !g.repack,
            4..=6 if book.estimate.candidates[i-4]>0=>g.remove[i-4] = !g.remove[i-4],
            _=>return,
        }
        self.sync(w,cx);
        self.changed(cx);
    }
}

pub(super) fn inputs(fields:&[Entity<TextInput>;2],enabled:bool,c:Colors,cx:&App)->Div {
    let mut area=col().w_full().gap(px(7.));
    for (i,title) in ["JPEG 품질","최대 긴 변"].into_iter().enumerate() {
        let mut item=row().w_full().gap(px(7.)).h(px(30.)).child(label(title,12.5,560.,c.muted).w(px(78.)));
        if enabled {
            item=item.child(outline(c).h(px(29.)).w(px(85.)).child(fields[i].clone()));
        } else {
            item=item.child(outline(c).h(px(29.)).w(px(85.)).bg(rgb(c.soft))
                .child(label(fields[i].read(cx).content.clone(),12.,560.,c.muted)));
        }
        area=area.child(item.child(label(if i==0 {"40~100"} else {"px"},11.5,520.,c.muted)));
    }
    let valid=!enabled || state::numbers(fields,cx).is_some();
    area.child(label(if valid {"0은 원본 크기 유지 · 256~8192 px"} else {"품질과 긴 변의 범위를 확인하세요."},
        11.5,520.,if valid {c.muted} else {c.gold}))
}

impl Desk {
    pub(super) fn epub_settings(&self,item:&Book,book:&Analysis,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=&self.work.tools.epub;
        let g=item.settings.general;
        let mut body=col().w_full().p(px(13.)).gap(px(9.)).child(label("설정 방식",13.,670.,c.ink));
        let mut modes=row().w_full().gap(px(11.));
        for (i,name) in ["공통 설정","자료별 설정"].into_iter().enumerate() {
            let selected=g.manual==(i==1);
            let color=if selected {c.accent} else {c.muted};
            let circle=center().size(px(15.)).rounded_full().border_1().border_color(rgb(color))
                .when(selected,|v|v.child(style::dot(9.,color)));
            modes=modes.child(button(row().h(px(24.)).gap(px(5.)).child(circle)
                .child(label(name,12.5,610.,color)),("compact-mode",i),c,cx,move|s,_,cx|s.work.tools.epub.mode(i==1,cx)));
        }
        body=body.child(modes).child(hairline(c.line)).child(label("빠른 설정",12.5,650.,c.ink));
        let mut presets=row().w_full().flex_wrap().gap(px(5.));
        for (i,(title,hint)) in PRESETS.into_iter().enumerate() {
            presets=presets.child(button(toggle(false,title,c),("compact-preset",i),c,cx,
                move|s,w,cx|s.work.tools.epub.preset(i,w,cx))
                .tooltip(move|_,cx|cx.new(|_|Tip(format!("{}\n{}",crate::interface::tr(hint),crate::interface::tr("자료별 예외와 삭제 선택을 초기화합니다.")),c)).into()));
        }
        body=body.child(presets);
        for (i,(title,hint,on)) in [
            ("이미지 최적화","JPEG는 품질과 해상도, PNG는 투명도를 유지하며 크기를 조절합니다. 확대하지 않습니다.",g.images),
            ("표지 이미지 제외","기존 표지는 변환하지 않습니다. 표지 삭제는 항상 제외됩니다.",g.cover_excluded),
            ("폰트 압축","EPUB 3의 TTF·OTF를 WOFF로 무손실 압축합니다. 글꼴 경로는 유지합니다.",g.fonts),
            ("ZIP 재압축","같은 내용을 더 작게 저장할 수 있을 때만 교체합니다.",g.repack),
        ].into_iter().enumerate() {
            let mut node=row().h(px(24.)).gap(px(4.)).w_full().rounded(px(5.)).child(check(usize::from(on),1,c))
                .child(label(title,12.5,600.,c.ink)).child(icon("CircleHelp",13.,c.muted));
            if i==1 && !g.images {node=node.opacity(0.45);}
            body=body.child(button(node,("compact-option",i),c,cx,move|s,w,cx|s.work.tools.epub.option(i,w,cx))
                .tooltip(move|_,cx|cx.new(|_|Tip(hint.into(),c)).into()));
            if i==0 {
                body=body.child(inputs(&t.inputs,g.images,c,cx));
                if book.fixed && g.images {
                    body=body.child(text(if g.manual {"고정 레이아웃 · 작은 글씨는 축소 시 흐려질 수 있습니다."}
                        else {"고정 레이아웃 · 공통 설정은 원본 크기를 유지합니다."},c));
                }
            }
        }
        body=body.child(hairline(c.line)).child(label("미사용 자료 삭제",13.,650.,c.ink));
        let e=item.estimate;
        for kind in [Kind::Font,Kind::Image,Kind::Audio] {
            let i=kind as usize;
            let possible=e.candidates[i]>0;
            let info=if possible {crate::interface::translated!("{} / {}개  ·  {}",number(e.remove[i]),number(e.candidates[i]),bytes(e.bytes[i]))}
                else {crate::interface::tr("삭제 후보 없음").to_owned()};
            let node=row().w_full().gap(px(4.)).h(px(23.)).rounded(px(5.)).when(!possible,|v|v.opacity(0.5))
                .child(check(usize::from(g.remove[i] && possible),1,c)).child(label(kind.title(),12.,600.,c.ink)).child(grow())
                .child(line(info,11.5,550.,if e.remove[i]>0 {c.gold} else {c.muted}));
            body=body.child(button(node,("compact-remove",i),c,cx,move|s,w,cx|s.work.tools.epub.option(i+4,w,cx)));
        }
        if g.manual {body=body.child(text("개별 삭제 선택이 종류별 선택보다 우선합니다.",c));}
        let can_copy=t.checked>usize::from(item.checked) && t.valid(cx);
        body=body.child(hairline(c.line))
            .child(button(toggle(false,"체크한 파일에 설정 적용",c).w_full().when(!can_copy,|v|v.opacity(0.45)),
                "compact-copy",c,cx,move|s,_,cx|{
                    if can_copy {
                        s.work.tools.epub.copy(cx);
                        s.message("공통 설정을 복사했습니다. 각 책의 자료별 예외는 유지합니다.",cx);
                    }
                }).tooltip(move|_,cx|cx.new(|_|Tip("현재 책의 공통 옵션만 복사합니다. 다른 책의 개별 선택은 유지합니다.".into(),c)).into()));
        card(c).min_h_0().h_full().overflow_hidden().child(div().id("compact-settings").size_full().overflow_y_scroll().child(body))
    }
}
