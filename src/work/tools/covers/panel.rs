use super::*;
use crate::work::panel::check;

pub(super) fn description(method:Method)->&'static str {
    match method {
        Method::Replace=>"표지 교체",
        Method::Append=>"맨 앞에 추가",
        Method::Linked=>"DB 표지",
        Method::Text=>"TXT 표지 · DB",
        Method::Convert=>"CBZ로 변환",
    }
}

pub(super) fn box_panel(c:Colors)->Div {
    col().rounded(px(10.)).border_1().border_color(rgb(c.line)).bg(rgb(c.card)).overflow_hidden()
}

impl Desk {
    fn compare_art(&self,new:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let editor=&self.work.tools.covers;
        let preview=editor.preview(new);
        let mut title=row().px(px(12.)).gap(px(7.)).w_full().h(px(41.)).flex_none().border_b_1().border_color(rgb(c.line))
            .child(label(if new {"새 표지"} else {"기존 표지"},13.,680.,c.ink)).child(grow());
        if let Some(book)=editor.current.as_ref() {
            let target=if new && editor.by_group {book.path.parent().unwrap_or(&book.path)} else {&book.path};
            title=title.child(line(filename(target),11.5,590.,c.accent).px(px(6.)).py(px(3.)).rounded(px(5.)).bg(rgb(c.tint)));
        }
        let mut pane=box_panel(c).flex_1().min_h_0().child(title);
        let mut frame=center().relative().w_full().flex_1().min_h_0().overflow_hidden().bg(rgb(c.panel)).p(px(10.));
        let mut actions=row().flex_none().gap(px(4.)).px(px(9.)).h(px(43.)).border_t_1().border_color(rgb(c.line));
        if let Some((asset,photo))=&preview.content {
            let (x,y)=asset.dimensions();
            let title=format!("{x} × {y}  ·  {}",bytes(asset.size()));
            actions=actions.child(line(title,11.5,550.,c.muted).flex_1())
                .child(button(square("Pencil",c),("tool-photo-edit",usize::from(new)),c,cx,
                    move |s,w,cx|s.edit_tool_image(new,w,cx)))
                .child(button(square("Download",c),("tool-photo-save",usize::from(new)),c,cx,
                    move |s,w,cx|s.export_tool_image(new,w,cx)));
            let alpha=preview.fade();
            let max_h=((self.height-221.-if self.audio.is_some(){64.}else{0.})*0.5-110.).max(26.);
            let ratio=((self.tool_width()-24.)/x as f32).min(max_h/y as f32);
            frame=frame.child(div().flex_none().w(px(x as f32*ratio)).h(px(y as f32*ratio)).opacity(alpha)
                .child(img(photo.clone()).size_full().object_fit(ObjectFit::Contain)));
        } else {
            frame=frame.child(col().items_center().gap(px(10.)).child(icon("Image",32.,c.muted))
                .child(label(if new {"이미지를 선택하세요"} else {"등록된 표지가 없습니다"},12.,550.,c.muted)));
            actions=actions.child(grow());
        }
        if new && (preview.content.is_some() || preview.busy) {
            actions=actions.child(button(square("X",c),"artwork-clear",c,cx,Self::clear_tool_image));
        }
        if preview.busy || !preview.notice.is_empty() {
            let text=if preview.busy {"표지를 불러오고 있습니다…"} else {&preview.notice};
            frame=frame.child(line(text.to_owned(),11.5,620.,c.accent).absolute().left(px(6.)).right(px(6.)).bottom(px(6.))
                .rounded(px(6.)).bg(rgb(c.tint)).p(px(8.)).text_center());
        }
        if new && !self.split_web() && let Some(zone)=&editor.transfer.zone {
            frame=frame.child(zone.layer());
        }
        if preview.content.is_some() {
            pane=pane.child(click(frame,("artwork-zoom",usize::from(new)),cx,move |s,w,cx|s.pop(Menu::ArtImage(new),w,cx)));
        } else {pane=pane.child(frame);}
        pane.child(actions)
    }

    fn art_row(&self,r:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let q=&self.work.queues[SLOT];
        let editor=&self.work.tools.covers;
        let groups=&editor.groups;
        let base=row().w_full().h(px(37.)).border_b_1().border_color(rgb(c.line)).px(px(9.)).gap(px(7.));
        match groups.rows[r] {
            Row::Group(g)=>{
                let group=&groups.items[g];
                let collapsed=groups.closed.contains(&group.path);
                let mut content=base.bg(rgb(c.soft))
                    .child(button(check(group.count,group.indexes.len(),c),("cover-group-check",g),c,cx,
                        move |s,w,cx|s.tool_select_group(g,true,w,cx)))
                    .child(icon(if collapsed {"ChevronRight"} else {"ChevronDown"},15.,c.muted))
                    .child(icon(if collapsed {"Folder"} else {"FolderOpen"},15.,c.accent))
                    .child(line(filename(&group.path),12.5,650.,c.ink).max_w(px(235.)))
                    .child(label(crate::interface::translated!("{}개",group.indexes.len()),11.5,550.,c.muted))
                    .child(line(group.path.to_string_lossy().into_owned(),11.,500.,c.muted).flex_1());
                if editor.by_group && editor.candidates.contains_key(&Scope::Group(group.path.clone())) {
                    content=content.child(label("표지 선택됨",11.,600.,c.good));
                }
                content=content.child(button(square("X",c),("cover-group-remove",g),c,cx,
                    move |s,w,cx|s.pop(Menu::ArtGroup(g),w,cx)));
                div().child(button(content,("art-group",g),c,cx,move |s,w,cx|s.tool_select_group(g,false,w,cx)))
            }
            Row::File(i)=>{
                let f=&q.files[i];
                let active=q.active==Some(i);
                let method=editor.options.method(&f.path);
                let has=editor.selected(f).is_some();
                let node=base.bg(rgb(if active {c.tint} else {c.card}))
                    .child(button(check(usize::from(f.checked),1,c),("art-check",i),c,cx,move |s,_,_|s.work.queues[SLOT].toggle(i)))
                    .child(icon("File",14.,c.muted))
                    .child(line(filename(&f.path),12.5,if active {680.} else {540.},if active {c.accent} else {c.ink}).flex_1())
                    .child(line(bytes(f.stamp.size),11.5,510.,c.muted).w(px(80.)).text_right())
                    .child(line(description(method),11.5,590.,if matches!(method,Method::Replace|Method::Append) {c.muted} else {c.gold})
                        .w(px(105.)).text_center())
                    .child(line(if has {"지정 완료"} else {"미지정"},11.5,600.,if has {c.good} else {c.muted}).w(px(71.)).text_center())
                    .child(button(square("BookOpen",c),("art-read",i),c,cx,move |s,w,cx|{
                        if let Some(file)=s.work.queues[SLOT].files.get(i) {s.open_file(file.path.clone(),vec![],w,cx);}
                    }));
                div().child(button(node,("art-select",i),c,cx,move |s,w,cx|s.tool_select_file(i,false,w,cx)))
            }
        }
    }

    fn art_options(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let editor=&self.work.tools.covers;
        let mut bar=row().w_full().flex_none().gap(px(8.)).px(px(12.)).py(px(10.)).flex_wrap();
        for (i,titles) in [["그룹 일괄 적용","파일별 설정"],["교체","추가"]].into_iter().enumerate() {
            let mut segment=row().bg(rgb(c.soft)).rounded(px(7.)).p(px(3.)).gap(px(2.));
            for (j,name) in titles.into_iter().enumerate() {
                let on=if i==0 {editor.by_group==(j==0)} else {editor.options.prepend==(j==1)};
                let item=label(name,12.,if on {660.} else {540.},if on {c.accent} else {c.muted})
                    .px(px(10.)).py(px(6.)).rounded(px(5.)).when(on,|v|v.bg(rgb(c.card)));
                segment=segment.child(button(item,("art-option",i*2+j),c,cx,move |s,w,cx|{
                    if i==0 {s.set_art_scope(j==0,w,cx);}
                    else {
                        s.work.tools.covers.options.prepend=j==1;
                        s.work.tools.covers.options.renumber=j==1;
                    }
                }));
            }
            bar=bar.child(segment);
        }
        for (i,(name,selected)) in [("만화 연속 번호",editor.options.renumber),("원본 백업",editor.options.backup)].into_iter().enumerate() {
            bar=bar.child(button(row().gap(px(3.)).rounded(px(5.)).child(check(usize::from(selected),1,c))
                .child(label(name,12.,570.,c.ink)),("art-switch",i),c,cx,move |s,_,_|{
                    let o=&mut s.work.tools.covers.options;
                    if i==0 {o.renumber = !o.renumber;} else {o.backup = !o.backup;}
                }));
        }
        bar
    }

    fn art_queue(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let editor=&self.work.tools.covers;
        let q=&self.work.queues[SLOT];
        let header=row().bg(rgb(c.panel)).h(px(34.)).w_full().flex_none().border_y_1().border_color(rgb(c.line))
            .gap(px(7.)).px(px(9.)).child(button(check(q.checked,q.files.len(),c),"tool-check-all",c,cx,|s,_,_|{
                let q=&mut s.work.queues[SLOT];
                q.check_all(q.checked!=q.files.len());
            })).child(label("파일명",12.,620.,c.muted).flex_1()).child(label("크기",12.,610.,c.muted).w(px(80.)).text_right())
            .child(label("저장 방식",12.,610.,c.muted).w(px(105.)).text_center())
            .child(label("새 표지",12.,610.,c.muted).w(px(71.)).text_center()).child(div().w(px(30.)));
        let table=uniform_list("art-file-list",editor.groups.rows.len(),cx.processor(|s,range:std::ops::Range<usize>,_,cx|{
            range.map(|r|s.art_row(r,cx)).collect::<Vec<_>>()
        })).size_full().track_scroll(&q.scroll);
        box_panel(c).w_full().child(self.art_options(cx)).child(header)
            .child(div().min_h_0().flex_1().child(table))
            .child(row().h(px(29.)).px(px(12.)).flex_none().border_t_1().border_color(rgb(c.line)).child(grow())
                .child(label(crate::interface::translated!("{}개 그룹   ·   전체 {}개",number(editor.groups.items.len()),number(q.files.len())),11.5,550.,c.muted)))
    }

    pub(in crate::work::tools) fn cover_workspace(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let q=&self.work.queues[SLOT];
        let editor=&self.work.tools.covers;
        let body=col().size_full().min_h_0().bg(rgb(c.bg)).child(self.work_toolbar(SLOT,cx));
        let mut footer=row().w_full().h(px(52.)).flex_none().gap(px(9.)).px(px(16.)).bg(rgb(c.card))
            .border_t_1().border_color(rgb(c.line));
        if editor.report.is_some() {
            footer=footer.child(button(chip("History","최근 결과",c),"art-report",c,cx,|s,w,cx|s.pop(Menu::ArtDone,w,cx)));
        }
        if q.files.is_empty() {
            let empty=center().size_full().child(col().gap(px(12.)).items_center()
                .child(icon("Image",35.,c.accent)).child(label("표지를 바꿀 책을 추가하세요",17.,680.,c.ink))
                .child(line("만화 압축 파일 · EPUB · TXT · PDF · 오디오북",13.,530.,c.muted))
                .child(button(chip("FilePlus2","파일 추가",c),"art-empty",c,cx,|s,w,cx|s.choose_work_files(false,w,cx))));
            return body.child(div().flex_1().min_h_0().p(px(16.)).child(box_panel(c).size_full().child(empty))).child(footer);
        }
        let ready=q.checked>0 && editor.missing==0 && !editor.new.busy;
        let status=if editor.new.busy {crate::interface::tr("새 표지를 확인하고 있습니다…").into()} else if q.checked==0 {crate::interface::tr("저장할 파일을 체크하세요.").into()}
            else if editor.missing>0 {crate::interface::translated!("선택 {}권 중 표지 미지정 {}권",number(q.checked),number(editor.missing))}
            else {crate::interface::translated!("선택한 {}권에 표지를 지정했습니다.",number(q.checked))};
        footer=footer.child(grow()).child(label(status,12.5,610.,if ready {c.good} else {c.muted}));
        let save=chip("Save","표지 저장",c);
        if ready {footer=footer.child(button(save,"art-save",c,cx,Self::art_confirm));}
        else {footer=footer.child(save.opacity(0.45));}
        let previews=col().h_full().flex_none().gap(px(10.)).w(px(self.tool_width()))
            .child(self.compare_art(false,cx)).child(self.compare_art(true,cx));
        let height=self.work.tools.height;
        let available=self.height-225.-if self.audio.is_some(){64.}else{0.};
        let h=if height==0. {available*0.56} else {height}.clamp(178.,(available-146.).max(178.));
        let grip=center().h(px(10.)).w_full().flex_none().id("art-grip").cursor_row_resize()
            .hover(move |v|v.bg(rgb(c.tint))).child(div().w(px(40.)).h(px(2.)).rounded_full().bg(rgb(c.edge)))
            .on_mouse_down(MouseButton::Left,cx.listener(move |s,e:&MouseDownEvent,_,cx|{
                s.drag=Some(Drag::ToolHeight(f32::from(e.position.y),h));
                cx.stop_propagation();
            }));
        let main=col().flex_1().h_full().min_w_0().child(self.art_queue(cx).h(px(h)).flex_none()).child(grip)
            .child(self.art_inputs(cx));
        body.child(row().flex_1().min_h_0().p(px(12.)).w_full().child(previews).child(self.tool_divider(cx)).child(main)).child(footer)
    }
}
