use super::*;

pub(super) fn check(count:usize,total:usize,c:Colors)->Div {
    let key=if count==0 {"Square"} else if count==total {"SquareCheck"} else {"SquareMinus"};
    center().size(px(22.)).flex_none().child(icon(key,17.,if count>0 {c.accent} else {c.muted}))
}

fn field(label_text:&str,value:String,c:Colors)->Div {
    row().w_full().gap(px(10.)).py(px(8.)).border_b_1().border_color(rgb(c.line)).items_start()
        .child(label(interface::tr(label_text).to_owned(),12.,520.,c.muted).w(px(76.)).flex_none())
        .child(div().min_w_0().flex_1().text_size(px(13.)).text_color(rgb(c.ink)).line_height(px(19.)).child(value))
}

impl Desk {
    pub fn work_tabs(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let room=self.width-if self.sidebar_open {self.left().max(205.)}else{212.}
            -if self.width>1000. && interface::scale()<=1.25 {390.}else{302.};
        let scale=interface::scale().max(1.);
        let full=215.+[320.,457.,461.][interface::current()]*scale;
        let compact=room<full;
        let symbols=room<195.+[151.,219.,239.][interface::current()]*scale;
        let mut tabs=row().h_full().flex_1().min_w_0().gap(px(if compact {2.} else {8.})).overflow_hidden();
        for (i,tab) in ORDER.into_iter().enumerate().filter(|(_,t)|t.available()) {
            let active=self.work.tab==tab;
            let ink=if active {c.accent} else {c.muted};
            let title=if compact {match tab {
                Tab::Organizer=>"평탄화",Tab::Renamer=>"내부 이름",Tab::Metadata=>"정보",Tab::Tools=>"도구",_=>tab.name(),
            }} else {tab.name()};
            let item=row().relative().gap(px(5.)).px(px(5.)).flex_none().h_full()
                .child(icon(tab.icon(),15.,ink)).when(!symbols || active && room>332.,|e|e.child(label(title,12.5,if active {680.} else {560.},ink)))
                .when(active,|n|n.child(div().absolute().bottom_0().left(px(4.)).right(px(4.)).h(px(2.)).bg(rgb(c.accent))));
            tabs=tabs.child(self.tab_target(item,tab,i,cx));
        }
        if self.width>=1220. && room>=full+110.*scale {
            tabs=tabs.child(button(chip("BookOpen","책 열기",c),"open-book",c,cx,Self::pick_book));
        }
        tabs
    }

    pub(super) fn work_toolbar(&self,slot:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let q=&self.work.queues[slot];
        let all=q.checked==q.files.len() && !q.files.is_empty();
        let mut bar=row().h(px(53.)).w_full().flex_none().px(px(16.)).bg(rgb(c.panel)).gap(px(7.))
            .border_b_1().border_color(rgb(c.line))
            .when(slot==3,|n|n.child(button(square("ArrowLeft",c),"tool-list",c,cx,Self::tool_back))
                .child(label(self.work.tools.current.title(),13.,680.,c.ink)).child(rule(c.line,23.)))
            .child(button(chip("FolderPlus","폴더 추가",c),"work-add-dir",c,cx,|s,w,cx|s.choose_work_files(true,w,cx)))
            .child(button(outline(c).child(icon("FilePlus2",15.,c.muted)).child(label("파일 추가",12.,620.,c.ink)),
                "work-add-file",c,cx,|s,w,cx|s.choose_work_files(false,w,cx)))
            .child(rule(c.line,22.));
        for (i,(name,title,enabled)) in [
            ("",if all {"전체 해제"} else {"전체 선택"},!q.files.is_empty()),
            ("Minus","선택 제외",q.checked>0),
            ("Trash2","목록 비우기",!q.files.is_empty()),
        ].into_iter().enumerate() {
            let child=outline(c).gap(px(5.))
                .when(i==0,|e|e.child(check(q.checked,q.files.len(),c)))
                .when(i!=0,|e|e.child(icon(name,14.,c.muted))).child(label(title,12.,590.,c.ink));
            if !enabled {bar=bar.child(child.opacity(0.45));continue;}
            bar=bar.child(button(child,("work-btn",i),c,cx,move |s,w,cx|{
                let q=&mut s.work.queues[slot];
                match i {
                    0=>q.check_all(!all),
                    1=>q.remove(false),
                    _=>s.pop(Menu::ClearWork,w,cx),
                }
            }));
        }
        bar=bar.child(grow());
        if !q.omitted.is_empty() || q.duplicates>0 {
            bar=bar.child(button(chip("AlertCircle",&format!("제외 {}",number(q.omitted.len()+q.duplicates)),c),"work-excluded",c,cx,
                |s,w,cx|s.pop(Menu::WorkReport,w,cx)));
        }
        bar.when(self.width>=960.,|e|e.child(label(format!("선택 {} / 전체 {}",number(q.checked),number(q.files.len())),
            12.,620.,c.accent)))
    }

    fn source_row(&self,slot:usize,i:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let queue=&self.work.queues[slot];
        let file=&queue.files[i];
        let selected=queue.active==Some(i);
        let title=filename(&file.path);
        let parent=file.path.parent().unwrap_or(Path::new("")).to_string_lossy().into_owned();
        let row=row().w_full().h(px(50.)).gap(px(8.)).px(px(9.)).border_b_1().border_color(rgb(c.line))
            .bg(rgb(if selected {c.tint} else {c.card}))
            .child(button(check(usize::from(file.checked),1,c),("work-check",i),c,cx,
                move |s,_,_|s.work.queues[slot].toggle(i)))
            .child(icon(if file.members.is_empty() {"FileText"} else {"FileArchive"},16.,if selected {c.accent} else {c.muted}))
            .child(col().min_w_0().flex_1().gap(px(1.))
                .child(line(title,13.,620.,if selected {c.accent} else {c.ink}))
                .child(line(parent,11.,490.,c.muted)))
            .child(label(bytes(file.stamp.size),11.,530.,c.muted));
        div().child(button(row,("work-source",i),c,cx,move |s,_,_|s.work.queues[slot].activate(i)))
    }

    fn file_detail(&self,slot:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let q=&self.work.queues[slot];
        let mut pane=col().h_full().flex_1().min_w_0().bg(rgb(c.card));
        let Some(i)=q.active else {return pane;};
        let file=&q.files[i];
        let title=filename(&file.path);
        let readable=reading::supported(&file.path);
        pane=pane.child(row().w_full().h(px(50.)).flex_none().gap(px(10.)).px(px(15.)).bg(rgb(c.panel))
            .border_b_1().border_color(rgb(c.line)).child(icon(self.work.tab.icon(),17.,c.accent))
            .child(line(title,14.,680.,c.ink)).child(grow())
            .when(readable,|n|n.child(button(chip("BookOpen","열기",c),"work-view",c,cx,move |s,w,cx|{
                if let Some(f)=s.work.queues[slot].files.get(i) {s.open_file(f.path.clone(),vec![],w,cx);}
            })))
            .child(button(square("FolderOpen",c),"work-show",c,cx,move |s,w,cx|{
                if let Some(f)=s.work.queues[slot].files.get(i) {s.reveal_book(f.path.clone(),w,cx);}
            })));
        if self.work.tab==Tab::Metadata {
            let mut info=col().id(("work-book",i)).flex_1().min_h_0().overflow_y_scroll().px(px(16.))
                .child(field("경로",file.path.to_string_lossy().into_owned(),c));
            for (k,name) in [("title","제목"),("writer","저자"),("series","시리즈"),("number","번호"),
                ("volume","권"),("publisher","출판사"),("genre","장르"),("tags","태그"),("language","언어"),
                ("publish_date","발행일"),("isbn","ISBN"),("rating","평점"),("summary","소개")] {
                if let Some(v)=file.fields.get(k) {info=info.child(field(name,v.clone(),c));}
            }
            if file.fields.is_empty() {
                info=info.child(line("원본에서 읽은 서지 정보가 없습니다.",12.,500.,c.muted).py(px(16.)));
            }
            return pane.child(info);
        }
        let count=file.members.len();
        let details=uniform_list(("work-members",slot),count,cx.processor(move |s,range:std::ops::Range<usize>,_,_|{
            let c=s.c;
            let members=&s.work.queues[slot].files[i].members;
            range.map(|j|{
                let item=&members[j];
                let name=if item.image {"FileImage"} else if item.nested {"FileArchive"} else {"File"};
                row().w_full().h(px(32.)).gap(px(9.)).px(px(14.)).border_b_1().border_color(rgb(c.line))
                    .child(label((item.index+1).to_string(),11.,510.,c.muted).w(px(36.)))
                    .child(icon(name,14.,if item.image {c.accent} else {c.muted}))
                    .child(line(item.name.clone(),12.5,540.,c.ink).flex_1())
                    .child(label(bytes(item.size),11.,510.,c.muted))
            }).collect::<Vec<_>>()
        })).size_full().track_scroll(&q.detail);
        pane.child(row().h(px(34.)).bg(rgb(c.soft)).flex_none().px(px(15.))
            .child(label(format!("내부 항목 {}개",number(count)),12.,610.,c.muted)))
            .child(div().flex_1().min_h_0().child(details))
    }

    pub fn work_screen(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let tab=self.work.tab;
        if tab==Tab::Sharing {return self.sharing_view(cx);}
        if tab==Tab::Tools {return self.tools_screen(cx);}
        if tab==Tab::Renamer {return self.rename_screen(cx);}
        let slot=tab.slot().expect("active queue");
        let q=&self.work.queues[slot];
        let mut body=col().relative().size_full().min_h_0().bg(rgb(c.bg)).child(self.work_toolbar(slot,cx));
        if tab==Tab::Metadata && !q.files.is_empty() {return self.metadata_screen(body,cx);}
        if tab==Tab::Organizer && !q.files.is_empty() {return self.organizer_screen(body,cx);}
        if q.files.is_empty() {
            let accepted=if tab==Tab::Metadata {"만화 압축 파일 · EPUB · PDF · TXT · 오디오북"} else {"ZIP · CBZ · 7Z · CB7 · RAR · CBR"};
            let shortcut=format!("F{}",slot+1);
            return body.child(center().flex_1().w_full().p(px(24.)).child(
                col().size_full().items_center().justify_center().rounded(px(13.)).border_1().border_color(rgb(c.line))
                    .gap(px(13.)).bg(rgb(c.panel))
                    .child(center().size(px(68.)).bg(rgb(c.tint)).rounded(px(18.)).child(icon(tab.icon(),33.,c.accent)))
                    .child(label(tab.name(),21.,710.,c.ink))
                    .child(label("작업할 파일이나 폴더를 여기에 놓으세요.",14.,550.,c.ink))
                    .child(label(accepted,12.,510.,c.muted))
                    .child(row().gap(px(8.)).mt(px(9.))
                        .child(button(chip("FolderPlus","폴더 추가",c),"work-empty-folder",c,cx,|s,w,cx|s.choose_work_files(true,w,cx)))
                        .child(button(outline(c).child(icon("FilePlus2",15.,c.muted)).child(label("파일 추가",12.,600.,c.ink)),
                            "work-empty-file",c,cx,|s,w,cx|s.choose_work_files(false,w,cx))))
                    .child(button(center().gap(px(7.)).h(px(30.)).px(px(9.)).rounded(px(7.))
                        .child(label("폴더에서 선택해 보내기",12.,590.,c.accent))
                        .child(label(shortcut,11.,600.,c.accent).px(px(6.)).rounded(px(5.)).bg(rgb(c.tint))),
                        "work-to-library",c,cx,|s,w,cx|s.return_folder(w,cx)))));
        }
        let files=uniform_list(("work-files",slot),q.files.len(),cx.processor(move |s,range:std::ops::Range<usize>,_,cx|{
            range.map(|i|s.source_row(slot,i,cx)).collect::<Vec<_>>()
        })).size_full().track_scroll(&q.scroll);
        let list=col().h_full().w(px((self.width*0.39).clamp(300.,610.))).bg(rgb(c.card)).border_r_1().border_color(rgb(c.line))
            .child(row().w_full().h(px(40.)).flex_none().bg(rgb(c.panel)).px(px(15.)).child(label("작업 목록",13.,670.,c.ink))
                .child(grow()).child(label(format!("{}개 선택 · {}개",number(q.checked),number(q.files.len())),12.,550.,c.muted)))
            .child(div().flex_1().min_h_0().child(files));
        body=body.child(row().w_full().flex_1().min_h_0().items_stretch().child(list).child(self.file_detail(slot,cx)));
        body.child(row().w_full().px(px(16.)).h(px(42.)).flex_none().bg(rgb(c.panel)).border_t_1().border_color(rgb(c.line))
            .child(icon("Info",14.,c.muted)).gap(px(8.))
            .child(line("체크한 파일을 작업 목록에서 제외해도 원본은 그대로 유지됩니다.",12.,520.,c.muted)))
    }

    pub fn work_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut body=col().w_full().gap(px(9.)).p(px(10.));
        let cancel=button(outline(c).child(label("취소",13.,590.,c.muted)),"work-back",c,cx,|s,w,cx|{
            s.menu=Menu::None;
            s.focus.focus(w,cx);
        });
        if menu==Menu::MetadataScope {
            let Some(request)=&self.work.incoming else {return body;};
            return body.child(label(format!("선택한 파일 {}개가 있는 폴더도 분석할까요?",number(request.files.len())),14.,620.,c.ink))
                .child(line("선택한 폴더는 하위 파일까지 확인합니다.",12.,530.,c.muted))
                .child(row().w_full().gap(px(7.)).mt(px(9.)).child(grow()).child(cancel)
                    .child(button(outline(c).child(label("파일만",13.,600.,c.ink)),"meta-files",c,cx,|s,w,cx|s.apply_scope(false,w,cx)))
                    .child(button(chip("FolderOpen","폴더 전체",c),"meta-dirs",c,cx,|s,w,cx|s.apply_scope(true,w,cx))));
        }
        let Some(slot)=self.work.tab.slot() else {return body;};
        let queue=&self.work.queues[slot];
        if menu==Menu::ClearWork {
            return body.child(line(format!("{}개 항목을 작업 목록에서만 제외합니다.",number(queue.files.len())),13.,570.,c.ink))
                .child(row().gap(px(8.)).child(grow()).child(cancel)
                    .child(button(chip("Check","비우기",c),"work-remove",c,cx,move |s,_,_|{
                        s.work.queues[slot]=Queue::default();
                        s.menu=Menu::None;
                    })));
        }
        body=body.child(line(format!("중복 {}개 · 제외 {}개",number(queue.duplicates),number(queue.omitted.len())),13.,640.,c.ink));
        if !queue.omitted.is_empty() {
            let nested=queue.omitted.iter().filter(|(_,why)|why.contains("내부 압축") || why.contains("중첩") || why.contains("다른 압축")).count();
            if nested>0 {body=body.child(line(format!("중첩 압축 {}개  ·  그 외 {}개",number(nested),number(queue.omitted.len()-nested)),12.,580.,c.muted));}
            let rows=uniform_list("work-report",queue.omitted.len(),cx.processor(move |s,range:std::ops::Range<usize>,_,_|{
                let c=s.c;
                range.map(|i|{
                    let (path,why)=&s.work.queues[slot].omitted[i];
                    col().h(px(48.)).w_full().justify_center()
                        .child(line(filename(path),12.,610.,c.ink)).child(line(why.clone(),11.,500.,c.muted))
                }).collect::<Vec<_>>()
            })).w_full().h(px(48.*queue.omitted.len().min(7) as f32));
            body=body.child(rows);
        }
        body.child(row().child(grow()).child(button(chip("Check","확인",c),"work-report-ok",c,cx,|s,_,_|s.menu=Menu::None)))
    }
}
