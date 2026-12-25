//! Files dragged from the desktop may live on an unresponsive network
//! volume. Let the user continue browsing and retire superseded results.
use super::*;

#[derive(Default)]
pub(super) struct Requests {
    task:Option<Arc<AtomicBool>>,
    report:Option<Report>,
}

impl Requests {
    fn begin(&mut self)->Arc<AtomicBool> {
        self.cancel();
        let token=Arc::new(AtomicBool::new(false));
        self.task=Some(token.clone());
        token
    }
    fn finish(&mut self,token:&Arc<AtomicBool>)->bool {
        if !self.task.as_ref().is_some_and(|t|Arc::ptr_eq(t,token)) {return false;}
        self.task=None;
        !token.load(Ordering::Acquire)
    }
    pub(super) fn cancel(&mut self) {
        if let Some(task)=self.task.take(){task.store(true,Ordering::Release);}
        self.report=None;
    }
    #[cfg(feature="visual-checks")]
    pub(super) fn summary(&self)->Option<[usize;3]> {
        self.report.as_ref().map(|r|[r.files.len(),r.folders.len(),r.rejected.len()])
    }
    pub(super) fn waiting(&self)->bool {self.task.is_some()}
}

impl Drop for Requests {
    fn drop(&mut self){self.cancel();}
}

#[derive(Default)]
struct Report {
    files:Vec<PathBuf>,
    folders:Vec<PathBuf>,
    rejected:Vec<(PathBuf,&'static str)>,
}

impl Report {
    fn inspect(paths:Vec<PathBuf>,stop:&AtomicBool)->Option<Report> {
        let mut out=Self::default();
        for raw in intake::unique(paths,false) {
            if stop.load(Ordering::Acquire){return None;}
            if !raw.is_absolute() {
                out.rejected.push((raw,"경로 형식을 확인하세요."));
                continue;
            }
            match leaf::book_file::locate(&raw) {
                Ok((path,meta)) if meta.is_dir()=>out.folders.push(path),
                Ok((path,meta)) if meta.is_file() && reading::supported(&path)=>out.files.push(path),
                Ok((path,meta))=>out.rejected.push((path,if meta.is_file() {"지원하지 않는 형식"}else{"링크 또는 특수 파일"})),
                Err(_)=>out.rejected.push((raw,"경로를 읽을 수 없음")),
            }
        }
        (!stop.load(Ordering::Acquire)).then_some(out)
    }

    fn total(&self)->usize {self.files.len()+self.folders.len()}
}

impl Desk {
    pub(super) fn dropped_books(&mut self,paths:Vec<PathBuf>,w:&mut Window,cx:&mut Context<Self>){
        if paths.is_empty() || !self.work.folder() || self.menu!=Menu::None || self.transfer_locked(){return;}
        let task=self.work.drops.begin();
        let background=task.clone();
        let route=self.browser.route;
        let generation=self.generation;
        let request=self.open_request.current();
        let scan=cx.background_spawn(async move{Report::inspect(paths,&background)});
        cx.spawn_in(w,async move |view,cx|{
            let result=scan.await;
            let _=view.update_in(cx,|s,w,cx|{
                if !s.work.drops.finish(&task) {return;}
                cx.notify();
                if s.transfer_locked() || !s.work.folder() || s.menu!=Menu::None
                    || s.browser.route!=route || s.generation!=generation || request.cancelled() {return;}
                let Some(report)=result else{return;};
                if report.rejected.is_empty(){s.open_drop(report,w,cx);}
                else {
                    s.work.drops.report=Some(report);
                    s.pop(Menu::DropReport,w,cx);
                }
            });
        }).detach();
        cx.notify();
    }

    pub(crate) fn cancel_book_drop(&mut self)->bool {
        let pending=self.work.drops.waiting();
        if pending {self.work.drops.cancel();}
        pending
    }

    pub(crate) fn checking_book_drop(&self)->bool {self.work.drops.waiting()}

    pub(crate) fn guard_book_drops(&mut self){
        if !self.work.folder() || self.transfer_locked() || !matches!(self.menu,Menu::None|Menu::DropReport) {
            self.work.drops.cancel();
            if self.menu==Menu::DropReport {self.menu=Menu::None;}
        } else if self.menu!=Menu::DropReport {
            self.work.drops.report=None;
        }
    }

    fn open_drop(&mut self,report:Report,w:&mut Window,cx:&mut Context<Self>){
        if let Some(path)=report.files.first(){
            if report.total()>1 {self.message(interface::tr("여러 항목 중 첫 번째 파일을 엽니다."),cx);}
            self.open_file(path.clone(),report.files,w,cx);
        } else if let Some(path)=report.folders.into_iter().next(){
            if let Some(id)=self.lib.directory(&path){self.go(Route::Folder(id),w,cx);}
            else {
                self.edit_path(w,cx);
                self.goto(path,w,cx);
            }
        } else {self.message(interface::tr("지원하는 도서 파일이나 서재 폴더를 선택해 주세요."),cx);}
    }

    pub(crate) fn finish_drop_report(&mut self,accept:bool,w:&mut Window,cx:&mut Context<Self>){
        if self.menu!=Menu::DropReport {return;}
        let report=self.work.drops.report.take();
        self.menu=Menu::None;
        self.focus.focus(w,cx);
        if let Some(report)=report && accept && self.work.folder() && !self.transfer_locked() && report.total()>0 {
            self.open_drop(report,w,cx);
        }
        cx.notify();
    }

    pub(crate) fn drop_report(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let Some(report)=self.work.drops.report.as_ref() else{return div();};
        let rows=uniform_list("folder-rejected",report.rejected.len(),cx.processor(move |s,range:std::ops::Range<usize>,_,_|{
            let Some(report)=&s.work.drops.report else{return vec![];};
            range.filter_map(|i|{
                let (path,reason)=report.rejected.get(i)?;
                let item=col().h(px(interface::row_height(54.))).justify_center()
                    .child(line(filename(path),13.,600.,c.ink))
                    .child(line(*reason,12.,530.,c.muted));
                Some(explain(item.id(("drop-path",i)),path.to_string_lossy().into_owned(),c))
            }).collect()
        })).w_full().h(px((interface::row_height(54.)*report.rejected.len() as f32).min(265.)));
        let can_open=report.total()>0;
        let details=interface::translated!("도서 {}개 · 폴더 {}개 · 제외 {}개",number(report.files.len()),
            number(report.folders.len()),number(report.rejected.len()));
        let next=if report.files.is_empty() {"폴더 열기"}else{"첫 번째 파일 열기"};
        col().gap(px(12.)).p(px(10.)).child(line(details,13.,630.,c.ink))
            .child(rows)
            .child(row().gap(px(8.)).child(grow()).child(button(outline(c).child(label(if can_open {"취소"}else{"확인"},13.,560.,c.ink)),
                "drop-dismiss",c,cx,|s,w,cx|s.finish_drop_report(false,w,cx)))
                .when(can_open,|bar|bar.child(button(chip("FolderOpen",next,c),"open-dropped",c,cx,
                    |s,w,cx|s.finish_drop_report(true,w,cx)))))
    }
}

#[cfg(test)]
mod tests {
    use super::{Report,Requests,AtomicBool,Ordering};
    use std::fs;

    #[test]
    fn a_later_drop_or_a_modal_retires_every_earlier_result() {
        let mut check=Requests::default();
        let old=check.begin();
        let current=check.begin();
        assert!(old.load(Ordering::Acquire));
        assert!(!check.finish(&old));
        assert!(check.waiting());
        assert!(check.finish(&current));
        assert!(!check.finish(&current));
        let overlaid=check.begin();
        check.cancel();
        assert!(!check.finish(&overlaid));
        assert!(Report::inspect(vec![],&overlaid).is_none());
    }

    #[test]
    fn supported_books_stay_in_source_order_ahead_of_folders_and_rejections()->anyhow::Result<()> {
        let temp=tempfile::tempdir()?;
        let create=|name:&str|->anyhow::Result<_>{
            let p=temp.path().join(name);
            fs::write(&p,[])?;
            Ok(p)
        };
        let folder=temp.path().join("books.epub");
        fs::create_dir(&folder)?;
        let files=["A.M4B","B.Pdf","C.cB7","D.md","E.tXt","F.WebM","G.caf","H.epUB","I.3GP","J.TEXT","K.LOG"]
            .into_iter().map(create).collect::<anyhow::Result<Vec<_>>>()?;
        let mut list=vec![folder.clone(),files[0].clone(),create("skip.dat")?,temp.path().join("missing.epub")];
        list.extend(files.clone());
        let report=Report::inspect(list,&AtomicBool::new(false)).unwrap();
        assert_eq!(report.files,files);
        assert_eq!(report.folders,[folder]);
        assert_eq!(report.rejected.len(),2);
        assert_eq!(report.rejected[0].1,"지원하지 않는 형식");
        assert_eq!(report.rejected[1].1,"경로를 읽을 수 없음");
        Ok(())
    }
}
