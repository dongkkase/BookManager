use super::*;
use crate::work::panel::check;
use tree::Row;

impl Desk {
    fn metadata_row(&self,i:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let tree=&self.work.metadata.tree;
        let q=&self.work.queues[2];
        let entry=tree.rows[i];
        let base=row().w_full().h(px(46.)).px(px(9.)).gap(px(5.)).border_b_1().border_color(rgb(c.line));
        let content=match entry {
            Row::Group(g)=>{
                let group=&tree.groups[g];
                base.bg(rgb(if tree.selected==Some(g) {c.tint} else {c.soft}))
                    .child(icon(if tree.closed(g) {"ChevronRight"} else {"ChevronDown"},14.,c.muted))
                    .child(icon(if tree.closed(g) {"Folder"} else {"FolderOpen"},16.,c.accent))
                    .child(line(group.name.clone(),13.,650.,c.ink).flex_1())
                    .child(label(number(group.files.len()),11.5,620.,c.muted))
            }
            Row::File(j)=>{
                let f=&q.files[j];
                let selected=q.active==Some(j);
                let dirty=f.meta.as_ref().is_some_and(|d|d.dirty(&f.fields));
                let date=rules::date(f.media(),&f.fields);
                let mut info=row().w_full().gap(px(5.)).child(line(date,11.,520.,c.muted).flex_1())
                    .child(label(bytes(f.stamp.size),11.,510.,c.muted));
                if dirty {info=info.child(dot(6.,c.accent));}
                base.bg(rgb(if selected {c.tint} else {c.card})).child(button(check(usize::from(f.checked),1,c),
                    ("meta-check",j),c,cx,move |s,_,_|s.work.queues[2].toggle(j)))
                    .child(col().flex_1().gap(px(2.)).child(line(filename(&f.path),12.5,if selected {660.} else {530.},
                        if selected {c.accent} else {c.ink})).child(info))
            }
        };
        let content=content.child(button(center().size(px(19.)).rounded(px(4.)).child(icon("X",12.,c.muted)),
            ("meta-delete",i),c,cx,move |s,w,cx|match entry {
                Row::Group(g)=>s.pop(Menu::MetaRemove(g),w,cx),
                Row::File(_)=>s.metadata_remove(entry,w,cx),
            }));
        div().w_full().child(button(content,("meta-file",i),c,cx,move |s,w,cx|s.metadata_select(entry,true,w,cx)))
    }

    fn metadata_tree(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let q=&self.work.queues[2];
        let tree=&self.work.metadata.tree;
        let title=tree.selected.map(|g|tree.groups[g].name.as_str()).unwrap_or("작업 목록");
        let list=uniform_list("meta-tree",tree.rows.len(),cx.processor(|s,range:std::ops::Range<usize>,_,cx|{
            range.map(|j|s.metadata_row(j,cx)).collect::<Vec<_>>()
        })).size_full().track_scroll(&q.scroll);
        col().h_full().w(px((self.width*0.21).clamp(243.,356.))).flex_none().border_r_1().border_color(rgb(c.line))
            .bg(rgb(c.panel)).child(row().h(px(55.)).flex_none().px(px(10.)).gap(px(6.)).border_b_1().border_color(rgb(c.line))
                .child(button(check(q.checked,q.files.len(),c),"meta-select-all",c,cx,|s,_,_|{
                    let q=&mut s.work.queues[2];q.check_all(q.checked!=q.files.len());
                })).child(line(title.to_owned(),13.,660.,c.ink).flex_1())
                .child(label(format!("{} / {}",number(q.checked),number(q.files.len())),12.,640.,c.accent)))
            .child(div().flex_1().min_h_0().child(list))
    }

    fn metadata_bar(&self,i:usize,cx:&Context<Self>)->Div {
        let state=&self.work.metadata;
        let c=self.c;
        let group=state.tree.group(i);
        let source=self.provider_source(self.work.queues[2].files[i].media());
        let at=group.iter().position(|&n|n==i).unwrap_or_default();
        let mut bar=row().h(px(55.)).w_full().flex_none().gap(px(7.)).px(px(15.)).bg(rgb(c.card)).border_b_1().border_color(rgb(c.line))
            .child(label("검색",12.5,650.,c.muted))
            .child(outline(c).h(px(34.)).min_w_0().flex_1().max_w(px(480.))
                .when(self.menu!=Menu::MetaSearch,|e|e.child(state.query.clone()))
                .when(self.menu==Menu::MetaSearch,|e|e.child(line(state.query.read(cx).content.clone(),13.,550.,c.muted).flex_1())))
            .child(button(outline(c).h(px(34.)).child(label(source.name(),12.,600.,c.ink)).child(icon("ChevronDown",13.,c.muted)),
                "meta-sources",c,cx,Self::choose_source))
            .child(button(chip("Search",if state.lookup.pending {"검색 중"} else if state.key_mode {"검색 S"} else {"검색"},c)
                .h(px(34.)),"meta-search",c,cx,|s,w,cx|s.metadata_lookup(false,w,cx)))
            .child(button(chip("Sparkles",if self.width>1200. {"시리즈 자동 매칭"} else {"자동 매칭"},c).h(px(34.)),
                "meta-auto",c,cx,|s,w,cx|s.discover(1,true,w,cx))).child(grow().max_w(px(12.)));
        for d in [-1isize,1] {
            if d==1 {bar=bar.child(label(format!("{} / {}",at+1,group.len()),12.,590.,c.muted));}
            let node=outline(c).w(px(31.)).px_0().child(icon(if d<0 {"ChevronLeft"} else {"ChevronRight"},14.,c.ink));
            if let Some(j)=state.tree.sibling(i,d) {
                bar=bar.child(button(node,("meta-prev",usize::from(d==1)),c,cx,move |s,w,cx|s.metadata_select(Row::File(j),false,w,cx)));
            } else {bar=bar.child(node.opacity(0.36));}
        }
        bar
    }

    fn metadata_tabs(&self,file:&Source,cx:&Context<Self>)->Div {
        let c=self.c;
        let state=&self.work.metadata;
        let mut tabs=row().gap(px(5.)).h(px(38.)).min_w_0();
        for (j,&(name,_)) in file.media().sections().iter().enumerate() {
            let active=j==state.section;
            let node=center().h_full().px(px(6.)).border_b_2().border_color(rgb(if active {c.accent} else {c.card}))
                .child(label(name,12.,if active {670.} else {570.},if active {c.accent} else {c.muted}));
            tabs=tabs.child(button(node,("meta-tab",j),c,cx,move |s,_,_|{
                s.work.metadata.section=j;
                s.work.metadata.scroll.scroll_to_top_of_item(j);
            }));
        }
        let mut actions=row().gap(px(5.));
        for (j,(title,short,action)) in [
            ("시리즈 초기화","",None),("최신권 불러오기","D",None),("원본 전체 복사","",Some(Action::CopyToBatch)),
            ("현재 책 적용","X",Some(Action::ApplyCurrent)),("시리즈 적용","C",Some(Action::ApplySeries)),
        ].into_iter().enumerate() {
            let mut text=title.to_string();
            if state.key_mode && !short.is_empty() {text=format!("{text}  {short}");}
            let node=outline(c).px(px(8.)).child(label(text,11.7,610.,if j==4 {c.accent} else {c.ink}));
            actions=actions.child(button(node,("meta-action",j),c,cx,move |s,w,cx|{
                if let Some(action)=action {s.metadata_action(action,w,cx);}
                else if j==0 {s.pop(Menu::MetaReset,w,cx);}
                else {s.metadata_lookup(true,w,cx);}
            }));
        }
        let container=row().w_full().flex_none().px(px(12.)).bg(rgb(c.card));
        if self.width<1220. {
            return col().flex_none().child(container.child(tabs))
                .child(row().w_full().h(px(42.)).px(px(12.)).justify_end().bg(rgb(c.card)).child(actions));
        }
        container.h(px(48.)).child(tabs).child(grow()).child(actions)
    }

    fn metadata_head(&self,file:&Source,cx:&Context<Self>)->Div {
        let c=self.c;
        let state=&self.work.metadata;
        row().w_full().h(px(42.)).px(px(15.)).flex_none().gap(px(7.)).bg(rgb(c.panel))
            .border_y_1().border_color(rgb(c.line)).child(div().w(px(fields::label_width(self.width))).flex_none())
            .child(row().flex_1().gap(px(7.)).child(label("내 원본",12.,670.,c.ink)).child(line(filename(&file.path),11.5,520.,c.muted)))
            .child(div().w(px(54.)).flex_none())
            .child(row().flex_1().gap(px(6.)).child(label("일괄 편집",12.,680.,c.accent)).child(grow())
                .child(button(row().gap(px(1.)).child(check(usize::from(state.apply_empty),1,c))
                    .child(label("빈 값 덮어쓰기",11.5,550.,c.muted)),"meta-empty",c,cx,|s,_,_|{
                        s.work.metadata.apply_empty = !s.work.metadata.apply_empty;
                    })))
    }

    fn metadata_footer(&self,file:Option<&Source>,cx:&Context<Self>)->Div {
        let c=self.c;
        let state=&self.work.metadata;
        let q=&self.work.queues[2];
        let mut bar=row().w_full().h(px(55.)).px(px(13.)).gap(px(7.)).flex_none().bg(rgb(c.panel)).border_t_1().border_color(rgb(c.line))
            .child(button(row().gap(px(3.)).child(check(usize::from(state.key_mode),1,c)).child(label("단축키",12.,560.,c.muted)),
                "meta-key-mode",c,cx,|s,_,_|s.work.metadata.key_mode = !s.work.metadata.key_mode));
        if let Some(file)=file {
            let hint=tags::supported(&file.path,file.stamp.size).unwrap_or_else(||match file.media() {
                Media::Text=>"TXT는 본문을 유지하고 서재 DB에 저장합니다.",
                Media::Comic=>"ComicInfo.xml",Media::Book=>"EPUB · OPF",Media::Pdf=>"PDF · XMP",Media::Audio=>"오디오 태그",
            });
            bar=bar.child(line(hint,11.5,540.,c.muted).flex_1());
        } else {bar=bar.child(grow());}
        for all in [false,true] {
            let enabled=if all {q.checked>0} else {file.is_some_and(|v|tags::supported(&v.path,v.stamp.size).is_none())};
            let title=if all {crate::interface::translated!("모두 저장 ({})",number(q.checked))} else {crate::interface::tr("한 권 저장").into()};
            let node=if all {chip("Save",&title,c)} else {outline(c).child(icon("Save",14.,c.muted)).child(label(title,12.,610.,c.ink))};
            if enabled {
                bar=bar.child(button(node.h(px(34.)),("meta-save",usize::from(all)),c,cx,move |s,w,cx|s.metadata_confirm(all,w,cx)));
            } else {bar=bar.child(node.h(px(34.)).opacity(0.42));}
        }
        bar
    }

    pub(crate) fn metadata_screen(&self,body:Div,cx:&Context<Self>)->Div {
        let q=&self.work.queues[2];
        let file=self.metadata_active();
        let c=self.c;
        let mut editor=col().h_full().flex_1().min_w_0().bg(rgb(c.card));
        if let (Some(i),Some(f))=(q.active,file) {
            editor=editor.child(self.metadata_bar(i,cx)).child(self.metadata_tabs(f,cx))
                .child(self.metadata_head(f,cx)).child(self.metadata_fields(f,cx));
        } else {
            editor=editor.child(center().flex_1().gap(px(8.)).child(icon("Tags",18.,c.muted))
                .child(label("왼쪽에서 편집할 파일을 선택하세요.",13.,550.,c.muted)));
        }
        body.child(row().min_h_0().flex_1().child(self.metadata_tree(cx)).child(editor.child(self.metadata_footer(file,cx))))
    }
}
