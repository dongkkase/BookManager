use super::*;

type Results=Vec<(usize,Result<Outcome>)>;

fn collect(paths:Vec<PathBuf>,p:&Progress)->Result<Vec<PathBuf>> {
    let mut direct=Vec::new();
    let mut roots=vec![];
    for path in paths {
        if path.is_symlink() && path.is_file() && intake::ext(&path)=="epub" {direct.push(path);}
        else {roots.push(path);}
    }
    direct.extend(intake::walk_book_files(roots,p,|path|intake::ext(path)=="epub",&mut vec![])?);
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
    fn update_queue(&mut self, was_table: bool, w: &mut Window, cx: &mut Context<Desk>) {
        self.queue_button = None;
        self.remove_bounds.set(None);
        if self.books.is_empty() {
            self.clear_books(w, cx);
            return;
        }
        if was_table != (self.count() > 4) {
            self.filters.condition = 0;
            self.filters.sort = 0;
            self.filters.books.update(cx, |field, cx| field.set("", w, cx));
            self.queue_panel.set_offset(Point::default());
            self.compare_table.set_offset(Point::default());
            self.anchor = None;
        }
        self.filter(cx);
        // BookResources is keyed by path. A surviving book keeps the query,
        // per-resource fields and scroll position even if its index changes.
        if self.active.is_none() { self.select_book(0, w, cx); }
    }

    pub(super) fn exclude(&mut self, one: Option<usize>, w: &mut Window, cx: &mut Context<Desk>) {
        let was_table = self.count() > 4;
        let Some(i) = one else {
            let survivor = |id: usize| {
                let book = self.books.get(id)?;
                (!book.checked).then(|| self.books[..id].iter().filter(|b| !b.checked).count())
            };
            self.active = self.active.and_then(survivor);
            self.anchor = self.anchor.and_then(survivor);
            self.books.retain(|book| !book.checked);
            self.update_queue(was_table, w, cx);
            return;
        };
        let Some(slot) = self.visible.iter().position(|&id| id == i) else { return; };
        let remounted = matches!(self.count(), 1 | 5);
        let survivor = |id: usize| (id != i).then_some(id - usize::from(id > i));
        self.books.remove(i);
        self.active = self.active.and_then(survivor);
        self.anchor = self.anchor.and_then(survivor);
        self.update_queue(was_table, w, cx);
        self.leave_queue_row((!remounted).then_some(slot), w, cx);
    }

    pub(super) fn toggle_button(&mut self, id: usize, shift: bool, w: &mut Window, cx: &mut Context<Desk>) {
        // Under Checked or Unchecked, changing a checkbox removes its row.
        // Another Space must not also toggle the selected book.
        let slot = if matches!(self.filters.condition, 1 | 2) && self.count() > 4 {
            self.visible.iter().position(|&i| i == id)
        } else { None };
        self.toggle(id, shift, cx);
        if slot.is_some() { self.leave_queue_row(slot, w, cx); }
    }

    fn leave_queue_row(&mut self, slot: Option<usize>, w: &mut Window, cx: &mut Context<Desk>) {
        self.queue_button = None;
        self.remove_bounds.set(None);
        self.removed_row = slot;
        self.removed_origin.focus(w, cx);
    }

    fn receive(&mut self,new:Vec<Book>,replace:bool,w:&mut Window,cx:&mut Context<Desk>)->usize {
        if new.is_empty() {return 0;}
        if replace { self.clear_books(w, cx); }
        let mut known = self.books.iter().map(|b| intake::key(&b.path)).collect::<HashSet<_>>();
        let old = self.count();
        self.books.extend(new.into_iter().filter(|b| known.insert(intake::key(&b.path))));
        if self.count() != old { self.update_queue(old > 4, w, cx); }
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
        let mut results = results.into_iter().peekable();
        for (i, b) in self.books.iter_mut().enumerate().filter(|(_, book)| book.checked) {
            let mut log = Log { path: b.path.clone(), sizes: None, backup: None, cancelled: false,
                summary:String::new(), detail:vec![], good:true, unchanged:false };
            let Some((_, result)) = results.next_if(|(id, _)| *id == i) else {
                if b.data.is_none() {
                    failed += 1;
                    log.good = false;
                    log.summary = b.error.clone();
                } else {
                    skipped += 1;
                    log.cancelled = true;
                    log.unchanged = true;
                    log.summary = epub_label("중단됨").into();
                    b.outcome = Some("중단됨");
                }
                self.logs.push(log);
                continue;
            };
            let bytes_before=b.size();
            match result {
                Err(e)=>{
                    failed+=1;
                    log.good=false;
                    log.summary=e.to_string();
                    b.invalidate(log.summary.clone());
                }
                Ok(out)=>{
                    log.sizes = Some((bytes_before, out.size));
                    log.backup = out.backup.clone();
                    total+=bytes_before;
                    let diff=bytes_before.saturating_sub(out.size);
                    reduction+=diff;
                    if diff==0 {
                        log.unchanged=true;
                        skipped+=1;
                        log.summary = interface::tr("절감 효과 없음").into();
                    } else {
                        saved+=1;
                        log.summary = format!("{}: {}", interface::tr("원본 용량"), bytes(bytes_before));
                        log.detail.push(format!("{}: {}", interface::tr("저장 결과"), bytes(out.size)));
                        log.detail.push(format!("{}: {}", interface::tr("절감량"), bytes(diff)));
                        log.detail.push(format!("{}: {}", epub_label("저장 위치"), b.path.display()));
                        if !out.removed.is_empty() {
                            let size = b.estimate.bytes.iter().sum();
                            log.detail.push(interface::translated!("삭제한 자료 {}개 · {}", number(out.removed.len()), bytes(size)));
                            log.detail.extend(out.removed.into_iter().map(|name| format!("- {name}")));
                        }
                    }
                    if let Some(previous) = &b.data {
                        log.detail.extend(previous.warnings.iter().map(|warning| summary::notice(warning)));
                    }
                    if diff > 0 {
                        if let Some(next)=out.updated {b.load(Ok(next));}
                        else {b.invalidate("저장 완료 · 다음 실행 전 다시 검사하세요.".into());}
                    }
                    for warning in out.warnings {
                        let message = summary::notice(&warning);
                        if !log.detail.contains(&message) { log.detail.push(message); }
                    }
                    b.outcome = Some(if log.unchanged { "절감 효과 없음" } else { "저장됨" });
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
            t.list(true,cx);
            t.filter(cx);
            t.sync(w,cx);
        });
    }

    pub(super) fn save_epubs(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=&self.work.tools.epub;
        if t.estimates.2==0 {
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
            t.filter(cx);
            t.list(false,cx);
            t.sync(w,cx);
            if changed {s.rescan(w,cx);s.work_sound();}
            s.pop(Menu::EpubLog,w,cx);
        });
    }
}
