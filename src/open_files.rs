//! Translate command-line requests in the sender's working directory.
//! Both OS open events and later invocations use the same ordered queue.
use super::*;
use std::path::Path;

pub(super) fn arguments(args:&[String],base:&Path)->(Vec<PathBuf>,Vec<PathBuf>){
    let mut files=vec![];
    let mut folders=vec![];
    let mut args=args.iter();
    let mut literal=false;
    while let Some(arg)=args.next(){
        let (item,folder)=match arg.as_str(){
            "--" if !literal=>{literal=true;continue;}
            "--folder"|"--open" if !literal=>(args.next(),arg=="--folder"),
            _ if !literal && arg.starts_with('-')=>continue,
            _=>(Some(arg),false),
        };
        let Some(raw)=item.filter(|s|!s.is_empty()) else{continue;};
        let path=if raw.starts_with("file://") {
            let Some(path)=file_url(raw) else {continue;};
            path
        }else{base.join(raw)};
        if folder {folders.push(path);}else{files.push(path);}
    }
    (files,folders)
}

#[derive(Default)]
struct Batch {
    books:Vec<PathBuf>,
    folders:Vec<PathBuf>,
    invalid:bool,
}

fn same_key(path:&Path)->PathBuf {
    #[cfg(windows)]
    let path=&PathBuf::from(path.to_string_lossy().replace('/',"\\").to_lowercase());
    snapshot::key(path)
}

impl Batch {
    fn resolve(paths:Vec<PathBuf>)->Self{
        let mut batch=Self::default();
        let mut seen=HashSet::new();
        for path in paths {
            // Detect repeated spellings without replacing the catalog path
            // with a symlink's target or a Windows extended-length path.
            let identity=path.canonicalize().unwrap_or_else(|_|path.clone());
            if !seen.insert(same_key(&identity)){continue;}
            if path.is_dir(){batch.folders.push(path);}
            else if reading::supported(&path){batch.books.push(path);}
            else{batch.invalid=true;}
        }
        batch
    }
}

impl Desk {
    fn opening_request(&self)->bool{
        self.preparing_book || reader::opening() || self.audio.as_ref().is_some_and(audio::Audio::loading)
    }

    fn can_open_request(&self)->bool {
        !self.exit.active() && self.splash.is_none() && !self.opening_request() && !self.pending && !self.saving_catalog && !self.find.index.busy()
            && !self.work_busy() && !self.preference_waiting() && self.menu==Menu::None
    }
}

async fn ready(win:WindowHandle<Desk>,cx:&mut AsyncApp)->bool{
    loop {
        match win.update(cx,|s,_,_|s.can_open_request()){
            Ok(true)=>return true,
            Err(_)=>return false,
            Ok(false)=>cx.background_executor().timer(Duration::from_millis(35)).await,
        }
    }
}

pub(super) async fn receive(win:WindowHandle<Desk>,incoming:async_channel::Receiver<Vec<PathBuf>>,
    automated:bool,cx:&mut AsyncApp){
    while let Ok(mut paths)=incoming.recv().await {
        if paths.is_empty(){
            if win.update(cx,|_,w,cx|{
                if !automated {cx.activate(true);w.activate_window();}
            }).is_err(){break;}
            if automated {println!("BM_HANDOFF focus");}
            continue;
        }
        while paths.len()<2048 {
            let Ok(extra)=incoming.try_recv() else{break;};
            paths.extend(extra);
        }
        if !automated && win.update(cx,|s,w,cx|{
            if s.splash.is_none() && !s.can_open_request() {cx.activate(true);w.activate_window();}
        }).is_err() {return;}
        let batch=cx.background_executor().spawn(async move{Batch::resolve(paths)}).await;
        if !batch.folders.is_empty() || batch.books.is_empty() {
            if !ready(win,cx).await {return;}
            if win.update(cx,|s,w,cx|{
                if !automated {cx.activate(true);w.activate_window();}
                if !batch.folders.is_empty(){s.load(batch.folders,w,cx);}
                else if batch.invalid {s.message("지원하는 도서 파일이나 서재 폴더를 선택해 주세요.",cx);}
            }).is_err(){return;}
        }
        for path in &batch.books {
            if !ready(win,cx).await {return;}
            let result=win.update(cx,|s,w,cx|{
                if s.external_viewer(path).is_none() && reader::open_path(cx).is_some_and(|p|same_key(&p)==same_key(path))
                    && reader::raise(cx,automated){
                    return true;
                }
                if !automated {cx.activate(true);}
                s.open_file(path.clone(),batch.books.clone(),w,cx);
                false
            });
            let Ok(reused)=result else{return;};
            if automated {
                if !ready(win,cx).await{return;}
                let Ok(ok)=win.update(cx,|s,_,cx|reader::open_path(cx).is_some_and(|p|same_key(&p)==same_key(path))
                    || s.audio.as_ref().is_some_and(|a|same_key(a.path())==same_key(path))) else{return;};
                let format=reader::kind(path).unwrap_or("audio");
                let status=if !ok {"error"}else if reused {"reused"}else{"opened"};
                println!("BM_HANDOFF {format} {status}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Batch,arguments};
    #[test]
    fn caller_working_directory_mixed_flags_and_duplicate_files()->anyhow::Result<()> {
        let temp=tempfile::tempdir()?;
        let parent=temp.path();
        let dir=parent.join("books");
        std::fs::create_dir(&dir)?;
        let book=dir.join("가을 #1.PDF");
        std::fs::write(&book,[])?;
        let args=["--open","books/가을 #1.PDF","--folder","books","books/./가을 #1.PDF",
            "books/../books/가을 #1.PDF","--open","상권.epub","--","-두 번째.TXT"].map(String::from);
        let (mut files,folders)=arguments(&args,parent);
        assert_eq!(folders,vec![dir.clone()]);
        files.extend(folders);
        let batch=Batch::resolve(files);
        assert_eq!(batch.books,vec![book,parent.join("상권.epub"),parent.join("-두 번째.TXT")]);
        assert_eq!(batch.folders,vec![dir]);
        assert!(!batch.invalid);
        Ok(())
    }
}
