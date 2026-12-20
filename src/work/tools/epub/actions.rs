use super::*;

type Results=Vec<(usize,Result<Outcome>)>;

fn collect(paths:Vec<PathBuf>,p:&Progress)->Result<Vec<PathBuf>> {
    let mut direct=Vec::new();
    let mut roots=vec![];
    for path in paths {
        if path.is_symlink() && path.is_file() && intake::ext(&path)=="epub" {direct.push(path);}
        else {roots.push(path);}
    }
    direct.extend(intake::walk(roots,p,|path|intake::ext(path)=="epub",&mut vec![])?);
    let paths=intake::unique(direct,false);
    ensure!(!paths.is_empty(),"추가할 EPUB을 찾지 못했습니다. 기존 목록을 유지합니다.");
    Ok(paths)
}

fn inspect(paths:Vec<PathBuf>,p:&Progress)->Result<Vec<Book>> {
    let mut results=Vec::new();
    let mut count=0;
    let total=paths.len();
    for (i,path) in paths.into_iter().enumerate() {
        ensure!(!p.stopped(),"분석을 중단했습니다.");
        p.mark("EPUB 분석",&filename(&path),i,total);
        let data=Analysis::read(&path,p);
        count+=data.as_ref().map_or(0,|a|a.resources.len());
        ensure!(count<=750_000,"한 번에 분석할 자료가 너무 많습니다. 폴더를 나눠 추가하세요.");
        results.push(Book::new(path,data));
    }
    ensure!(!p.stopped(),"분석을 중단했습니다.");
    Ok(results)
}

impl Editor {
    fn reset_rows(&mut self,selected:Option<PathBuf>,w:&mut Window,cx:&mut Context<Desk>) {
        self.reset_covers(w,cx);
        self.anchor=None;
        self.filter(cx);
        self.active=None;
        if self.books.is_empty() {self.clear(w,cx);return;}
        let i=self.books.iter().position(|b|Some(&b.path)==selected.as_ref())
            .or_else(||self.visible.first().copied()).unwrap_or(0);
        self.activate(i,w,cx);
    }

    pub(super) fn exclude(&mut self,one:Option<usize>,w:&mut Window,cx:&mut Context<Desk>) {
        let path=self.selected().map(|v|v.path.clone());
        if let Some(i)=one {
            if i<self.count() {self.books.remove(i);}
        } else {self.books.retain(|b|!b.checked);}
        self.reset_rows(path,w,cx);
    }

    fn receive(&mut self,new:Vec<Book>,replace:bool,w:&mut Window,cx:&mut Context<Desk>)->usize {
        if new.is_empty() {return 0;}
        let mut known=HashSet::new();
        let selected=if replace {self.clear(w,cx);None} else {
            known.extend(self.books.iter().map(|b|intake::key(&b.path)));
            self.selected().map(|b|b.path.clone())
        };
        let old=self.count();
        self.books.extend(new.into_iter().filter(|b|known.insert(intake::key(&b.path))));
        self.reset_rows(selected,w,cx);
        self.count()-old
    }

    fn report(&mut self,results:Results,stopped:bool)->bool {
        let mut saved=0;
        let mut failed=0;
        let mut skipped=0;
        let mut total=0;
        let mut reduction=0;
        self.logs.clear();
        self.stopped=stopped;
        for (i,result) in results {
            let b=&mut self.books[i];
            let mut log=Log{path:b.path.clone(),summary:String::new(),detail:vec![],good:true,unchanged:false};
            let bytes_before=b.size();
            match result {
                Err(e)=>{
                    failed+=1;
                    log.good=false;
                    log.summary=e.to_string();
                    b.invalidate(log.summary.clone());
                }
                Ok(out)=>{
                    total+=bytes_before;
                    let diff=bytes_before.saturating_sub(out.size);
                    reduction+=diff;
                    if diff==0 {
                        log.unchanged=true;
                        skipped+=1;
                        log.summary=crate::interface::translated!("원본 유지  ·  {}  ·  줄어든 용량 없음",bytes(out.size));
                    } else {
                        saved+=1;
                        log.summary=crate::interface::translated!("{} → {}  ·  {} 절감 ({})",bytes(bytes_before),bytes(out.size),bytes(diff),percent(bytes_before,diff));
                        log.detail.push(crate::interface::translated!("다시 저장 {}개  ·  삭제 {}개",number(out.changed),number(out.removed.len())));
                        log.detail.push(out.backup.map_or_else(||crate::interface::tr("원본 백업 없음").into(),|v|crate::interface::translated!("백업  {}",v.display())));
                        log.detail.extend(out.removed.into_iter().map(|name|crate::interface::translated!("삭제  {}", name)));
                        if let Some(next)=out.updated {b.load(Ok(next));}
                        else {b.invalidate("저장 완료 · 다음 실행 전 다시 검사하세요.".into());}
                    }
                    log.detail.extend(out.warnings);
                    b.outcome=log.summary.clone();
                }
            }
            self.logs.push(log);
        }
        self.message=crate::interface::translated!("{}저장 {}권  ·  유지 {}권  ·  실패 {}권  ·  {} 절감 ({})",
            if stopped {format!("{}  ",crate::interface::tr("중단됨  ·"))}else{String::new()},saved,skipped,failed,bytes(reduction),percent(total,reduction));
        saved>0
    }
}

impl Desk {
    pub(in crate::work::tools) fn epub_intake(&mut self,launch:Launch,w:&mut Window,cx:&mut Context<Self>) {
        let offer=launch.folder && self.work.tools.epub.count()>0;
        self.intake_job("EPUB 용량 최적화",w,cx,move|p|{
            let paths=collect(launch.paths,&p)?;
            if offer {Ok((Some(paths),vec![]))} else {Ok((None,inspect(paths,&p)?))}
        },move|s,(offer,new),w,cx|{
            if offer.is_some() {
                s.work.tools.epub.offer=offer;
                s.pop(Menu::ToolReceive,w,cx);
            } else {s.got_epubs(new,launch.replace,w,cx);}
        });
    }

    pub(in crate::work::tools) fn receive_epub_paths(&mut self,replace:bool,w:&mut Window,cx:&mut Context<Self>) {
        let Some(paths)=self.work.tools.epub.offer.take() else {return;};
        self.dismiss_tool_menu(w,cx);
        self.intake_job("EPUB 용량 최적화",w,cx,move|p|inspect(paths,&p),
            move|s,new,w,cx|s.got_epubs(new,replace,w,cx));
    }

    fn got_epubs(&mut self,new:Vec<Book>,replace:bool,w:&mut Window,cx:&mut Context<Self>) {
        let n=self.work.tools.epub.receive(new,replace,w,cx);
        if n==0 {self.message("이미 목록에 있는 EPUB입니다.",cx);}
        self.focus.focus(w,cx);
    }

    pub(super) fn inspect_epub(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(item)=self.work.tools.epub.selected() else {return;};
        let path=item.path.clone();
        self.intake_job("EPUB 다시 검사",w,cx,move|p|Ok(Analysis::read(&path,&p)),|s,value,w,cx|{
            let t=&mut s.work.tools.epub;
            if let Some(book)=t.selected_mut() {book.load(value);}
            t.reset_covers(w,cx);
            t.list(true,cx);
            t.filter(cx);
            t.sync(w,cx);
        });
    }

    pub(super) fn save_epubs(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=&self.work.tools.epub;
        if t.estimates.2==0 || !t.valid(cx) {
            self.message("설정과 분석이 완료된 EPUB을 체크해 주세요.",cx);
            return;
        }
        let backup=t.backup;
        let items=t.books.iter().enumerate().filter(|(_,b)|b.checked)
            .filter_map(|(i,b)|b.data.as_ref().map(|d|(i,d.clone(),b.settings.clone()))).collect::<Vec<_>>();
        if !self.work_output_allowed(items.iter().map(|(_,data,_)|&data.path),cx) {return;}
        let Some(link)=self.lib.shared.clone() else {return;};
        self.run_job("EPUB 최적화 실행",w,cx,move|p|{
            let total=items.len();
            let mut results=Results::new();
            for (n,(i,data,settings)) in items.into_iter().enumerate() {
                if p.stopped() {break;}
                p.mark("최적화 · 검증",&filename(&data.path),n,total);
                let result=crate::telemetry::Activity::start(crate::telemetry::Feature::Optimize,Some(crate::telemetry::Format::Epub))
                    .result(data.save(&settings,backup,&link,&p),p.stopped());
                if p.stopped() && result.is_err() {break;}
                results.push((i,result));
            }
            Ok((results,p.stopped()))
        },|s,(results,stopped),w,cx|{
            let t=&mut s.work.tools.epub;
            let changed=t.report(results,stopped);
            t.reset_covers(w,cx);
            t.filter(cx);
            t.list(false,cx);
            t.sync(w,cx);
            if changed {s.rescan(w,cx);s.work_sound();}
            s.pop(Menu::EpubLog,w,cx);
        });
    }

    pub(in crate::work::tools) fn epub_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let k=&event.keystroke;
        let cmd=k.modifiers.platform || k.modifiers.control;
        let key=k.key.as_str();
        let t=&mut self.work.tools.epub;
        let focus=t.inputs.iter().chain([&t.filters.books,&t.filters.assets]).position(|f|f.focus_handle(cx).is_focused(w));
        if let Menu::EpubChoices(i)=self.menu {
            let n=dialogs::CHOICES[i].len();
            match key {
                "escape"=>self.dismiss_tool_menu(w,cx),
                "enter"|"space" if !event.is_held=>{
                    let value=t.cursor;
                    self.choose_epub_filter(i,value,w,cx);
                }
                "up"=>t.cursor=(t.cursor+n-1)%n,
                "down"=>t.cursor=(t.cursor+1)%n,
                "home"=>t.cursor=0,
                "end"=>t.cursor=n-1,
                _=>{}
            }
        } else if matches!(self.menu,Menu::EpubLog|Menu::EpubReview|Menu::EpubSize(_)) {
            if !event.is_held {
                match key {
                    "escape"=>self.dismiss_tool_menu(w,cx),
                    "enter"=>if let Menu::EpubSize(i)=self.menu {self.commit_epub_size(i,false,w,cx);}
                        else {self.dismiss_tool_menu(w,cx);},
                    "tab"=>if let Menu::EpubSize(_)=self.menu {
                        let i=usize::from(t.exception[0].focus_handle(cx).is_focused(w));
                        t.exception[i].focus_handle(cx).focus(w,cx);
                    },
                    _=>return true,
                }
            }
        } else if self.menu!=Menu::None {return false;}
        else if let Some(index)=focus {
            let field=[&t.inputs[0],&t.inputs[1],&t.filters.books,&t.filters.assets][index];
            if field.read(cx).marked_range.is_some() {return true;}
            match key {
                "escape" if index>1=>{field.update(cx,|v,cx|v.set("",w,cx));self.focus.focus(w,cx);}
                "enter"|"down" if index==2 && !t.visible.is_empty()=>{t.activate(t.visible[0],w,cx);self.focus.focus(w,cx);}
                "escape"|"enter"=>{t.sync(w,cx);self.focus.focus(w,cx);}
                "tab"=>t.inputs[usize::from(t.inputs[0].focus_handle(cx).is_focused(w))].focus_handle(cx).focus(w,cx),
                _=>return true,
            }
        } else {
            match key {
                "k" if cmd=>return false,
                "o" if cmd=>self.choose_work_files(false,w,cx),
                "escape" if !event.is_held && t.compare=>t.compare=false,
                "escape" if !event.is_held=>self.tool_back(w,cx),
                "a" if cmd && !event.is_held=>t.check_all(false,false,cx),
                "s" if cmd && !event.is_held=>self.save_epubs(w,cx),
                "f5" if !event.is_held=>self.inspect_epub(w,cx),
                "f" if cmd && t.count()>4=>t.filters.books.focus_handle(cx).focus(w,cx),
                "space" if !event.is_held=>if let Some(i)=t.active.filter(|i|t.visible.contains(i)) {t.toggle(i,k.modifiers.shift,cx);},
                "backspace"|"delete" if !event.is_held=>t.exclude(None,w,cx),
                "enter" if !event.is_held=>t.compare=false,
                "up"|"down"|"left"|"right"|"home"|"end"|"pageup"|"pagedown" if !t.visible.is_empty()=>{
                    let last=t.visible.len()-1;
                    let pos=t.visible.iter().position(|&b|Some(b)==t.active);
                    let step=if key.starts_with("page") {((self.height-320.)/ROW).max(1.) as usize} else {1};
                    let index=match key {
                        "home"=>0,
                        "end"=>last,
                        "up"|"left"|"pageup"=>pos.map_or(last,|i|i.saturating_sub(step)),
                        _=>pos.map_or(0,|i|(i+step).min(last)),
                    };
                    t.activate(t.visible[index],w,cx);
                }
                _=>{}
            }
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}
