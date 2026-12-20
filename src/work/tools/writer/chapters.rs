use super::*;
use crate::work::panel::check;

#[derive(Clone,Copy)]
pub(super) enum Change {
    Add,
    Copy,
    Remove,
    Move(usize,usize),
    Merge(usize),
    Split,
    Toc,
}

impl Desk {
    pub(super) fn writer_chapter(&mut self,change:Change,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&mut t.session else {return;};
        let range=t.body.read(cx).range();
        let title=t.input.read(cx).content.to_string();
        let headings=t.headings;
        let result=s.structure(range.clone(),move|p,i,flow|match change {
            Change::Add=>p.add_chapter(i+1,&format!("새 장 {}",p.chapters.len()+1)),
            Change::Copy=>p.duplicate_chapter(i),
            Change::Remove=>p.remove_chapter(i),
            Change::Move(from,to)=>{
                let id=p.chapters[i].id.clone();
                p.relocate(from,to)?;
                p.chapter(&id).context("이동한 장을 확인하세요.")
            }
            Change::Merge(last)=>p.merge_chapters(i,last,&title,headings),
            Change::Split=>{
                ensure!(range.is_empty(),"나눌 위치에 커서를 놓으세요.");
                p.split_chapter(i,&flow.position(range.start))
            }
            Change::Toc=>{
                let ch=Arc::make_mut(&mut p.chapters[i]);
                ch.in_toc = !ch.in_toc;
                Ok(i)
            }
        });
        match result {
            Err(e)=>{self.message(e.to_string(),cx);return;}
            Ok(())=>t.changed(),
        }
        if matches!(change,Change::Add|Change::Copy|Change::Split|Change::Merge(..)) {
            t.filter.update(cx,|f,cx|f.set("",w,cx));
        }
        if self.width<980. {self.studio_mut().left=None;}
        self.dismiss_tool_menu(w,cx);
        self.writer_sync(w,cx);
        let t=self.studio();
        if matches!(change,Change::Add) {
            let text=t.title.read(cx).content.clone();
            t.title.update(cx,|f,cx|f.replace_selection(&text,w,cx));
            t.title.focus_handle(cx).focus(w,cx);
        } else {t.body.focus_handle(cx).focus(w,cx);}
        cx.notify();
    }

    pub(crate) fn drag_chapter(&mut self,from:usize,at:f32,y:f32) {
        let t=self.studio();
        let n=t.visible.len();
        if n==0 {return;}
        let next=(from as isize+((y-at)/ROW).round() as isize).clamp(0,n as isize-1) as usize;
        t.scroll.scroll_to_item(next,ScrollStrategy::Nearest);
        self.drag=Some(Drag::Chapter(from,at,next));
    }
    pub(crate) fn drop_chapter(&mut self,from:usize,to:usize,w:&mut Window,cx:&mut Context<Self>) {
        if from==to || self.work.tools.current!=Tool::Writer || self.menu!=Menu::None || !self.studio().filter.read(cx).content.is_empty() {return;}
        self.writer_chapter(Change::Move(from,to),w,cx);
    }

    pub(super) fn writer_panel(&mut self,panel:Panel,cx:&mut Context<Self>) {
        let narrow=self.width<980.;
        let t=self.studio_mut();
        t.focus=false;
        if matches!(panel,Panel::Properties) {
            t.right=(t.right!=Some(panel)).then_some(panel);
            if narrow {t.left=None;}
        } else {
            t.left=(t.left!=Some(panel)).then_some(panel);
            if narrow {t.right=None;}
        }
        cx.notify();
    }

    pub(super) fn chapter_panel(&self,s:&Session,cx:&Context<Self>)->Div {
        let t=self.studio();
        let c=self.c;
        let count=s.project().chapters.len();
        let controls=row().w_full().gap(px(4.)).flex_wrap()
            .child(button(toggle(false,"추가",c),"write-add",c,cx,|s,w,cx|s.writer_chapter(Change::Add,w,cx)))
            .child(button(toggle(false,"복제",c),"write-copy",c,cx,|s,w,cx|s.writer_chapter(Change::Copy,w,cx)))
            .child(button(toggle(false,"삭제",c).when(count<=1,|d|d.opacity(0.45)),"write-del",c,cx,move|s,w,cx|
                if count>1 {s.writer_prompt(Dialog::Delete,w,cx);}));
        let count_bar=row().w_full().h(px(29.)).gap(px(6.))
            .child(label(crate::interface::translated!("장 {} / {}",number(t.visible.len()),number(count)),12.,630.,c.muted)).child(grow())
            .child(button(toggle(false,"↶",c),"write-undo-list",c,cx,|s,w,cx|s.writer_history(false,true,w,cx)))
            .child(button(toggle(false,"↷",c),"write-redo-list",c,cx,|s,w,cx|s.writer_history(true,true,w,cx)));
        let mut panel=col().w_full().flex_1().gap(px(7.)).p(px(10.)).child(controls)
            .child(button(toggle(false,"TXT 파일 불러오기",c).w_full(),"writer-chapter-plain",c,cx,|s,w,cx|s.begin_writer_text(None,w,cx)))
            .child(outline(c).w_full().gap(px(5.)).child(icon("Search",14.,c.muted)).child(t.filter.clone())).child(count_bar);
        if t.visible.is_empty() {return panel.child(muted("검색 결과가 없습니다.",c));}
        let list=uniform_list("write-chapters",t.visible.len(),cx.processor(|s,range:Range<usize>,_,cx|{
            let t=s.studio();
            range.filter_map(|n|t.visible.get(n).map(|&i|s.chapter_item(i,cx))).collect::<Vec<_>>()
        })).size_full().track_scroll(&t.scroll);
        panel=panel.child(div().flex_1().min_h_0().child(list));
        let filtered = !t.filter.read(cx).content.is_empty();
        let mut shift=row().w_full().gap(px(4.)).flex_wrap();
        for (j,v) in ["위로","아래로"].into_iter().enumerate() {
            let i=s.i;
            let next=if j==0 {i.saturating_sub(1)} else {(i+1).min(count-1)};
            shift=shift.child(button(toggle(false,v,c).when(filtered || i==next,|d|d.opacity(0.4)),("writer-shift",j),c,cx,
                move|s,w,cx|if i!=next && !filtered {s.writer_chapter(Change::Move(i,next),w,cx);}));
        }
        panel.child(shift).child(muted(if filtered {"검색을 지우면 순서를 바꿀 수 있습니다."}
            else {"장 번호를 끌어 순서를 바꿉니다."},c))
    }

    fn chapter_item(&self,i:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=self.studio();
        let Some(s)=&t.session else {return div();};
        let ch=&s.project().chapters[i];
        let active=s.i==i;
        let filtered = !t.filter.read(cx).content.is_empty();
        let moving=matches!(self.drag,Some(Drag::Chapter(from,_,to)) if to==i && from!=i);
        let handle=center().w(px(30.)).h(px(31.)).rounded(px(6.)).flex_none().id(("chapter-drag",i))
            .child(label((i+1).to_string(),11.,600.,if active {c.accent} else {c.muted}))
            .when(!filtered,|d|d.cursor_grab().hover(move|e|e.bg(rgb(c.hover)))
                .on_mouse_down(MouseButton::Left,cx.listener(move|s,e:&MouseDownEvent,_,cx|{
                    s.drag=Some(Drag::Chapter(i,e.position.y.into(),i));
                    cx.stop_propagation();
                })));
        let entry=row().flex_1().h(px(35.)).rounded(px(7.)).gap(px(5.))
            .child(line(ch.name().to_owned(),12.5,if active {680.} else {540.},if active {c.accent} else {c.ink}).flex_1())
            .when(!ch.in_toc,|d|d.child(label("제외",10.,520.,c.muted)));
        row().w_full().h(px(ROW)).py(px(2.)).pr(px(6.)).gap(px(3.)).rounded(px(7.))
            .when(active,|d|d.bg(rgb(c.tint))).when(moving,|d|d.border_t_2().border_color(rgb(c.accent))).child(handle)
            .child(button(entry,("chapter",i),c,cx,move|s,w,cx|{
                s.writer_choose(i,w,cx);
                if s.width<980. {s.studio_mut().left=None;}
            }))
    }

    pub(super) fn chapter_details(&self,s:&Session,cx:&Context<Self>)->Div {
        let t=self.studio();
        let c=self.c;
        let ch=s.current();
        let row_at=s.flow.row(t.body.read(cx).range().start);
        let n=s.project().chapters.len();
        let mut panel=col().w_full().p(px(13.)).gap(px(9.))
            .child(label("장 제목",12.5,610.,c.muted)).child(outline(c).w_full().child(t.title.clone()))
            .child(button(row().gap(px(7.)).rounded(px(6.)).h(px(27.)).child(check(usize::from(ch.in_toc),1,c))
                .child(label("목차에 포함",12.5,570.,c.ink)),"write-toc",c,cx,|s,w,cx|s.writer_chapter(Change::Toc,w,cx)));
        if let Some(node)=ch.content.at(&row_at.path) && let Some(asset)=s.project().asset(node.attr("assetId")) {
            panel=panel.child(muted("선택한 자료",c)).child(line(asset.name.clone(),12.5,630.,c.ink).w_full());
        }
        if row_at.node.kind=="image" {panel=panel.child(self.picture_details(&row_at.node,cx));}
        if ch.in_toc {panel=panel.child(label("목차에 표시할 이름",12.,570.,c.muted)).child(outline(c).w_full().child(t.toc.clone()));}
        let i=s.i;
        panel.child(hairline(c.line).my(px(5.)))
            .child(label("장 구성",13.,640.,c.ink))
            .child(button(toggle(false,"커서에서 장 나누기",c).w_full(),"write-split",c,cx,|s,w,cx|s.writer_chapter(Change::Split,w,cx)))
            .child(button(toggle(false,"장 합치기",c).w_full().when(i+1==n,|d|d.opacity(0.4)),"write-merge",c,cx,
                move|s,w,cx|if i+1<n {s.writer_prompt(Dialog::Merge,w,cx);}))
            .child(muted(crate::interface::translated!("{}개 요소 · {}자",number(s.flow.rows.len()),number(s.flow.text.len_chars())),c))
    }

    pub(super) fn element_list(&self,s:&Session,cx:&Context<Self>)->Div {
        let list=uniform_list("writer-elements",s.flow.rows.len(),cx.processor(|s,range:Range<usize>,_,cx|{
            let Some(session)=&s.studio().session else {return vec![];};
            range.filter_map(|i|session.flow.rows.get(i).map(|r|{
                let c=s.c;
                let range=r.start..r.end;
                let name=match r.node.kind.as_str() {
                    "heading"=>"제목","paragraph"=>"문단","image"=>"이미지","audio"=>"오디오","codeBlock"=>"코드",
                    "horizontalRule"=>"구분선","media"=>"미디어",_=>"구성",
                };
                let text=session.flow.text.byte_slice(range.clone()).chars().take(36).collect::<String>();
                let tile=col().w_full().gap(px(2.)).px(px(7.)).justify_center().h(px(46.)).rounded(px(6.))
                    .child(label(format!("{}   {}",i+1,name),11.,560.,c.muted))
                    .child(line(text,12.,550.,c.ink).w_full());
                div().h(px(47.)).w_full().child(button(tile,("write-element",i),c,cx,move|s,w,cx|{
                    let body=&s.studio().body;
                    body.focus_handle(cx).focus(w,cx);
                    body.update(cx,|m,cx|m.show(range.clone(),false,w,cx));
                }))
            })).collect::<Vec<_>>()
        })).size_full();
        col().w_full().flex_1().min_h_0().p(px(7.)).child(list)
    }
}
