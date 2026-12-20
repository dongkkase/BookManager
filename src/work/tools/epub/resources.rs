use super::*;

fn step(editor:&mut Editor,amount:isize) {
    editor.page=editor.page.saturating_add_signed(amount).min(editor.resources.len().saturating_sub(1)/PAGE);
    editor.assets=ScrollHandle::new();
}

impl Desk {
    fn epub_asset(&self,item:&Book,book:&Analysis,i:usize,r:&Resource,cx:&Context<Self>)->Div {
        let c=self.c;
        let g=item.settings.general;
        let a=item.settings.action(r,book.fixed);
        let possible=r.reason.is_empty() && (r.kind==Kind::Image && g.images || r.kind==Kind::Font && g.fonts)
            && !(r.cover && g.cover_excluded) && !a.remove;
        let usage=if r.removable() {if a.remove {"삭제 예정"} else {"삭제 가능"}}
            else if r.protection=="참조됨" {"참조됨"} else {"삭제 제외"};
        let meta=match r.dimensions {
            Some((width,height))=>format!("{} · {width}×{height}{}",crate::interface::tr(r.kind.title()),if r.cover {format!(" {}",crate::interface::tr("· 표지"))}else{String::new()}),
            None=>r.kind.title().to_owned(),
        };
        let name=r.name.rsplit('/').next().unwrap_or_default().to_owned();
        let folder=r.name.rsplit_once('/').map_or("/",|(v,_)|v);
        let reason=if r.removable() {"사용하는 참조가 발견되지 않았습니다."} else {r.protection};
        let help=format!("{}\n{}  ·  {}\n{}{}",r.name,meta,reason,r.reason,
            if r.cover && g.cover_excluded {" 표지 이미지 변환 제외"}else{""});
        let cell=col().id(("compact-name",i)).flex_1().min_w_0().gap(px(2.)).overflow_hidden()
            .child(line(name,12.5,610.,c.ink).w_full()).child(line(folder.to_string(),11.,480.,c.muted).w_full())
            .child(row().gap(px(5.)).w_full().child(line(meta,11.,540.,c.muted))
                .child(label(usage,11.,550.,if a.remove {c.gold} else if r.removable() {c.good} else {c.muted})))
            .tooltip(move|_,cx|cx.new(|_|Tip(help.clone(),c)).into());
        let mut options=col().flex_none().w(px(if g.manual {132.}else{100.})).gap(px(3.)).items_end();
        let zip=if a.repack {"ZIP 대상"} else {"변환 없음"};
        let status=if a.remove {"삭제 예정"} else if r.name=="mimetype" {"EPUB 형식 정리"}
            else if a.convert && r.kind==Kind::Font {"폰트 변환 대상"}
            else if a.convert {"이미지 변환 대상"} else {zip};
        let status_ink=if a.remove {c.gold} else if a.convert {c.accent} else {c.muted};
        if !g.manual {
            options=options.child(label(status,11.5,600.,status_ink));
            if a.convert && a.repack {options=options.child(label("ZIP 대상",11.,520.,c.muted));}
        } else {
            let mut buttons=row().gap(px(5.));
            if possible {
                buttons=buttons.child(button(row().gap(px(1.)).child(check(usize::from(a.convert),1,c))
                    .child(label("변환",11.5,570.,c.ink)),("compact-enable",i),c,cx,move|s,_,cx|{
                        s.work.tools.epub.change_one(i,cx,|v|v.enable=if a.convert {Some(false)} else {None});
                    }));
            }
            if r.removable() {
                buttons=buttons.child(button(row().gap(px(1.)).child(check(usize::from(a.remove),1,c))
                    .child(label("삭제",11.5,570.,if a.remove {c.gold} else {c.ink})),("compact-delete",i),c,cx,move|s,_,cx|{
                        s.work.tools.epub.change_one(i,cx,|v|v.remove=Some(!a.remove));
                    }));
            }
            options=options.child(buttons);
            if r.kind==Kind::Image && possible {
                let dim=if a.dimension==0 {crate::interface::tr("원본").into()}else{format!("{} px",a.dimension)};
                let title=if r.media=="image/jpeg" {format!("{} · {dim}",a.quality)}else{dim};
                options=options.child(button(toggle(false,&title,c).h(px(24.)),("compact-image",i),c,cx,
                    move|s,w,cx|s.edit_epub_size(i,w,cx)));
            } else {options=options.child(label(status,11.5,560.,status_ink));}
        }
        row().w_full().flex_none().min_h(px(76.)).px(px(7.)).py(px(7.)).gap(px(6.)).border_b_1().border_color(rgb(c.line))
            .when(a.remove,|v|v.bg(rgb(mix(c.card,c.gold,0.08))))
            .child(cell)
            .child(label(bytes(r.packed),11.5,600.,c.ink).text_right().w(px(71.)).flex_none())
            .child(label(bytes(r.size),11.5,520.,c.muted).text_right().w(px(71.)).flex_none()).child(options)
    }

    pub(super) fn epub_resources(&self,item:&Book,book:&Analysis,cx:&Context<Self>)->Div {
        let t=&self.work.tools.epub;
        let c=self.c;
        let f=&t.filters;
        let manual=item.settings.general.manual;
        let count=t.resources.len();
        let begin=t.page*PAGE;
        let end=count.min(begin+PAGE);
        let mut bar=row().w_full().flex_none().min_h(px(28.)).gap(px(7.)).child(label("내부 자료",13.5,660.,c.ink))
            .child(line(crate::interface::translated!("{} / {}개",number(count),number(book.resources.len())),12.,580.,c.accent)).child(grow());
        if manual {
            bar=bar.child(button(toggle(false,"예외 초기화",c),"compact-reset-one",c,cx,|s,_,cx|{
                let t=&mut s.work.tools.epub;
                if let Some(b)=t.selected_mut() {b.settings.resources.clear();t.changed(cx);}
            }));
        } else {
            bar=bar.child(button(toggle(false,"자료별 설정",c),"compact-to-manual",c,cx,|s,_,cx|s.work.tools.epub.mode(true,cx)));
        }
        let mut filters=row().w_full().flex_none().gap(px(5.)).flex_wrap()
            .child(outline(c).flex_1().min_w(px(113.)).child(icon("Search",13.,c.muted)).child(f.assets.clone()));
        for (i,index) in [f.kind,f.status,f.order].into_iter().enumerate() {
            let choices=dialogs::CHOICES[i];
            filters=filters.child(button(toggle(index!=0,choices[index],c).gap(px(3.)).child(icon("ChevronDown",11.,c.muted)),
                ("compact-select",i),c,cx,move|s,w,cx|s.epub_choices(i,w,cx)));
        }
        filters=filters.child(button(square("RotateCcw",c),"compact-reset-assets",c,cx,|s,w,cx|s.work.tools.epub.reset_filter(w,cx)));
        let columns=row().w_full().flex_none().h(px(30.)).px(px(7.)).gap(px(6.)).bg(rgb(c.soft)).rounded(px(6.))
            .child(label("파일명 · 경로",11.5,600.,c.muted).flex_1())
            .child(label("EPUB 내부",11.5,600.,c.muted).w(px(71.)).text_right())
            .child(label("압축 해제",11.5,600.,c.muted).w(px(71.)).text_right())
            .child(label(if manual {"자료별 설정"}else{"처리 예정"},11.5,600.,c.muted).w(px(if manual {132.}else{100.})).text_right());
        let mut cells=col().w_full().flex_none();
        for &i in &t.resources[begin..end] {cells=cells.child(self.epub_asset(item,book,i,&book.resources[i],cx));}
        if count==0 {cells=cells.child(center().h(px(80.)).child(label("검색 조건에 맞는 자료가 없습니다.",12.,540.,c.muted)));}
        let mut foot=row().w_full().h(px(30.)).flex_none().gap(px(5.)).child(line(
            if count==0 {crate::interface::tr("표시할 자료 없음").into()}else{crate::interface::translated!("{}–{} / {}개",number(begin+1),number(end),number(count))},
            11.5,550.,c.muted)).child(grow());
        if count>PAGE {
            foot=foot.child(button(square("ChevronLeft",c),"compact-prev",c,cx,|s,_,_|step(&mut s.work.tools.epub,-1)))
                .child(label(format!("{} / {}",t.page+1,count.div_ceil(PAGE)),12.,590.,c.ink))
                .child(button(square("ChevronRight",c),"compact-next",c,cx,|s,_,_|step(&mut s.work.tools.epub,1)));
        }
        card(c).h_full().min_h_0().min_w_0().flex_1().overflow_hidden().p(px(12.)).gap(px(7.))
            .child(bar).child(filters).child(columns)
            .child(div().id("compact-assets").flex_1().min_h_0().overflow_y_scroll().track_scroll(&t.assets).child(cells))
            .child(foot).child(line("폰트 변환과 삭제 시 연결된 문서의 참조 정보도 갱신합니다.",11.5,510.,c.muted).w_full().flex_none())
    }
}
