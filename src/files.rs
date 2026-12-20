//! Selection-aware, reversible operations on the files in a connected library.
pub(crate) mod engine;
pub(crate) mod copy;
pub(crate) mod output;
pub(crate) mod movement;
mod move_dialog;
pub(crate) mod rule;

mod preview;
pub(crate) mod removal;
mod trash;
mod delete_dialog;
mod dialog;

use super::*;
use std::sync::{Arc,atomic::{AtomicU64,Ordering}};
use engine::{Plan,Remap};
use preview::{Source,Preview};
use rule::Rule;
use unicode_normalization::UnicodeNormalization;

pub struct Dialog {
    inputs:[Entity<TextInput>;3],
    sources:Arc<Vec<Source>>,
    drafts:Vec<(usize,usize)>,
    pub completed:Option<Remap>,
    pub movement:Option<move_dialog::MoveDialog>,
    pub deletion:Option<removal::Batch>,
    deleted:Option<removal::Batch>,
    serial:Arc<AtomicU64>,
    mode:Rule,
    last:Option<Rule>,
    original:Option<(String,String,String,String)>,
    undo:Option<String>,
    pending:bool,
    error:Option<String>,
    preview:Preview,
    widths:[f32;2],
    scroll:UniformListScrollHandle,
}

impl Dialog {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let inputs=["기존 형식","바꿀 형식","1"].map(|place|cx.new(|cx|TextInput::new(place,cx)));
        for input in &inputs {
            cx.observe(input,|s,_,cx|{
                if s.menu==Menu::Rename {s.preview_names(cx);}
            }).detach();
        }
        Self {inputs,drafts:vec![],sources:Arc::new(vec![]),serial:Arc::default(),mode:Rule::default(),last:None,
            original:None,undo:None,completed:None,movement:None,deletion:None,deleted:None,pending:false,error:None,preview:Preview::default(),
            widths:[234.,234.],scroll:UniformListScrollHandle::new()}
    }

    pub fn dismiss(&mut self) {
        if self.sources.is_empty() {return;}
        self.serial.fetch_add(1,Ordering::Relaxed);
        self.sources=Arc::default();
        self.drafts.clear();
        self.preview=Preview::default();
        self.last=None;
        self.undo=None;
        self.pending=false;
        self.original=None;
        self.error=None;
    }

    pub fn resize(&mut self,slot:usize,width:f32) {
        self.widths[slot]=width.clamp(90.,520.);
    }

    fn current(&self,cx:&App)->Rule {
        let value=|i:usize|self.inputs[i].read(cx).content.nfc().collect::<String>();
        Rule {old:value(0),new:value(1),start:if self.mode.sequence {value(2).parse().unwrap_or(usize::MAX)} else {1},
            ..self.mode.clone()}
    }

    fn ready(&self)->usize {
        if self.drafts.is_empty() {self.preview.changes.len()}
        else {self.preview.rows.iter().filter(|r|r.state==preview::State::Ready).count()}
    }

    fn multi(&self)->bool {self.sources.len()>1 && self.undo.is_none()}
}

impl Desk {
    pub fn rename_selection(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.tree_focus.is_focused(w) {
            if let Route::Folder(id)=self.tree_cursor.unwrap_or(self.browser.route) {
                self.rename_target(Entry::Folder(id),false,w,cx);
            }
            return;
        }
        if let Some(e)=self.browser.selection.active.and_then(|i|self.browser.entries.get(i).copied()) {
            if let Entry::Collection(i)=e {self.edit_collection(Some(i),w,cx);}
            else {self.rename_target(e,true,w,cx);}
        } else if let Route::Folder(id)=self.browser.route {
            self.rename_target(Entry::Folder(id),false,w,cx);
        }
    }

    pub fn rename_target(&mut self,entry:Entry,multi:bool,w:&mut Window,cx:&mut Context<Self>) {
        if !self.lib.local || self.opening_book || self.tracking_reader {return;}
        let entries=if multi {catalog::Picker::selected(entry,&self.browser,&self.lib)} else {vec![entry]};
        let mut paths=vec![];
        for e in &entries {
            match *e {
                Entry::Folder(i) if entries.len()==1 && !self.lib.folders[i].transient=>paths.push(self.lib.folders[i].path.clone()),
                Entry::Book(i) if i<self.lib.registered().len()=>{
                    if let Some(p)=self.lib.path(i) {paths.push(p);}
                }
                _=>{self.message("등록된 파일끼리 또는 폴더 하나만 선택하세요.",cx);return;}
            }
        }
        if paths.is_empty() {return;}
        self.run_job("이름 변경 준비",w,cx,move|progress|{
            let mut files=Vec::new();
            for path in &paths {
                anyhow::ensure!(!progress.stopped(),"중단");
                progress.mark("파일 상태 확인",&engine::label(path),files.len(),paths.len());
                files.push(Source::read(path.clone()));
            }
            let pattern=if files.len()==1 {files[0].old.clone()} else {
                rule::infer(&files.iter().map(|f|f.old.clone()).collect::<Vec<_>>())
            };
            Ok((files,pattern))
        },|s,(files,pattern),w,cx|{
            s.name_editor(files,pattern,Vec::new(),w,cx);
        });
    }

    pub(crate) fn rename_drafts(&mut self,targets:Vec<((usize,usize),PathBuf)>,w:&mut Window,cx:&mut Context<Self>) {
        if targets.is_empty() {return;}
        let (indices,files):(Vec<_>,Vec<_>)=targets.into_iter().map(|(index,path)|{
            (index,Source{old:engine::label(&path),path,version:None})
        }).unzip();
        let pattern=if files.len()==1 {files[0].old.clone()}
            else {rule::infer(&files.iter().map(|f|f.old.clone()).collect::<Vec<_>>())};
        self.name_editor(files,pattern,indices,w,cx);
    }

    fn name_editor(&mut self,files:Vec<Source>,pattern:String,drafts:Vec<(usize,usize)>,w:&mut Window,cx:&mut Context<Self>) {
        self.files.dismiss();
        let folder=files[0].version.as_ref().is_some_and(|v|v.folder);
        self.files.drafts=drafts;
        self.files.sources=Arc::new(files);
        self.files.mode=Rule::default();
        self.files.scroll=UniformListScrollHandle::new();
        let multi=self.files.multi();
        self.files.inputs[0].update(cx,|t,cx|t.set(if multi {&pattern} else {""},w,cx));
        self.files.inputs[2].update(cx,|t,cx|t.set("1",w,cx));
        self.files.inputs[1].update(cx,|t,cx|t.select_name(&pattern,folder,w,cx));
        self.menu=Menu::Rename;
        self.files.inputs[1].focus_handle(cx).focus(w,cx);
        self.preview_names(cx);
    }

    pub fn undo_files(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(link)=self.lib.shared.clone() else {return;};
        if self.opening_book || self.tracking_reader {return;}
        self.run_job("최근 변경 확인",w,cx,move|progress|{
            let (id,changes)=link.undo_paths(&profile::root())?;
            let mut sources=vec![];
            let mut rows=vec![];
            for change in &changes {
                anyhow::ensure!(!progress.stopped(),"중단");
                if !id.starts_with("names-") {change.version.check(&change.from)?;}
                sources.push(Source::read(change.from.clone()));
                rows.push(preview::Row{next:engine::label(&change.to),state:preview::State::Ready});
            }
            Ok((id,sources,Preview{rows,changes}))
        },|s,(id,files,preview),w,cx|{
            s.files.dismiss();
            s.files.undo=Some(id);
            s.files.sources=Arc::new(files);
            s.files.preview=preview;
            s.files.scroll=UniformListScrollHandle::new();
            s.pop(Menu::Rename,w,cx);
        });
    }

    fn preview_names(&mut self,cx:&mut Context<Self>) {
        if self.files.undo.is_some() || self.files.sources.is_empty() {return;}
        let rule=self.files.current(cx);
        if self.files.last.as_ref()==Some(&rule) {return;}
        self.files.last=Some(rule.clone());
        let counter=self.files.serial.clone();
        let id=counter.fetch_add(1,Ordering::Relaxed)+1;
        let sources=self.files.sources.clone();
        let draft=!self.files.drafts.is_empty();
        self.files.error=None;
        self.files.pending=true;
        cx.notify();
        let delay=cx.background_executor().timer(Duration::from_millis(90));
        let worker=cx.background_spawn(async move {
            delay.await;
            if draft {preview::draft(&sources,&rule,&counter,id)} else {preview::make(&sources,&rule,&counter,id)}
        });
        cx.spawn(async move |view,cx|{
            let result=worker.await;
            let _=view.update(cx,|s,cx|{
                if s.menu!=Menu::Rename || s.files.serial.load(Ordering::Relaxed)!=id {return;}
                s.files.pending=false;
                s.files.preview=result.unwrap_or_else(|e|{
                    s.files.error=Some(e.to_string());
                    Preview::default()
                });
                cx.notify();
            });
        }).detach();
    }

    fn change_names(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let dialog=&self.files;
        if dialog.pending || dialog.error.is_some() || dialog.ready()==0 {return;}
        if dialog.undo.is_none() && dialog.last.as_ref()!=Some(&dialog.current(cx)) {self.preview_names(cx);return;}
        if !dialog.drafts.is_empty() {
            let changes=dialog.drafts.iter().zip(&dialog.preview.rows).filter(|(_,r)|r.state==preview::State::Ready)
                .map(|(at,r)|(*at,r.next.clone())).collect();
            self.apply_organizer_preview(changes,w,cx);
            return;
        }
        self.apply_paths(Plan::new(dialog.preview.changes.clone()),dialog.undo.clone(),w,cx);
    }

    fn apply_paths(&mut self,plan:Plan,undo:Option<String>,w:&mut Window,cx:&mut Context<Self>) {
        let Some(link)=self.lib.shared.clone() else {return;};
        if self.audio.is_some() || self.opening_book || self.tracking_reader {
            self.message("열어 둔 책과 오디오 플레이어를 닫아 주세요.",cx);
            return;
        }
        if self.automated {
            let root=profile::root().parent().unwrap().join("books");
            if !runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false)
                || plan.rows.iter().any(|m|!m.from.starts_with(&root) || !m.to.starts_with(&root)) {return;}
        }
        let title=if undo.is_some() {"최근 변경 취소"} else {"서재 경로 변경"};
        self.run_job(title,w,cx,move|progress|{
            let root=profile::root();
            let (map,saved,failed,skipped)=if undo.as_ref().is_some_and(|id|id.starts_with("names-")) {
                let result=link.optimize_names(&root,&plan,undo.as_deref(),&progress)?;
                (result.map,result.saved,result.errors.len(),result.stopped)
            } else {
                (link.change_paths(&root,&plan,undo.as_deref(),&progress)?,plan.rows,0,0)
            };
            let versions=saved.iter().filter(|m|!m.version.folder).filter_map(|row|
                Some((snapshot::key(&row.to),import::identity(&row.to).ok()??))).collect::<HashMap<_,_>>();
            Ok((map,versions,saved.len(),failed,skipped))
        },move|s,(map,versions,count,failed,skipped),w,cx|{
            let warning=map.cleanup_warning;
            if count>0 {s.reconnect_paths(map,&versions,w,cx);}
            let mut message=if failed+skipped>0 {
                crate::interface::translated!("복원 {}개 · 실패 {}개 · 중단 {}개. 남은 파일의 현재 이름과 변경 여부를 확인하세요.",number(count),number(failed),number(skipped))
            } else {crate::interface::translated!("{}개 항목의 경로를 변경했습니다.",number(count))};
            if warning {message.push_str(" 남은 임시 파일과 빈 폴더 정리를 확인하세요.");}
            s.message(message,cx);
        });
    }

    pub(crate) fn reconnect_paths(&mut self,map:engine::Remap,versions:&HashMap<PathBuf,import::Identity>,w:&mut Window,cx:&mut Context<Self>) {
        self.work.remap(&map,versions);
        self.files.completed=Some(map);
        self.rescan(w,cx);
    }

    pub fn rename_key(&mut self,key:&str,shift:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.files.inputs.iter().any(|t|t.read(cx).marked_range.is_some()) {return;}
        match key {
            "escape"=>{self.menu=Menu::None;self.focus.focus(w,cx);}
            "tab" if self.files.multi()=>{
                let n=if self.files.mode.sequence {3} else {2};
                let old=self.files.inputs.iter().position(|input|input.focus_handle(cx).is_focused(w)).unwrap_or(1);
                let next=(old+if shift {n-1} else {1})%n;
                self.files.inputs[next].focus_handle(cx).focus(w,cx);
            }
            "enter" if self.files.undo.is_none() && self.files.inputs[0].focus_handle(cx).is_focused(w)=>
                self.files.inputs[1].focus_handle(cx).focus(w,cx),
            "enter" if self.files.undo.is_none()=>self.change_names(w,cx),
            _=>return,
        }
        cx.notify();
    }
}

#[cfg(feature="visual-checks")]
impl Desk {
    pub(crate) fn organizer_sample_names(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        assert_eq!(self.files.drafts.len(),2);
        self.files.inputs[0].update(cx,|t,cx|t.set("",w,cx));
        self.files.inputs[1].update(cx,|t,cx|t.set("Saved",w,cx));
        self.files.inputs[1].focus_handle(cx).focus(w,cx);
    }

    pub fn probe_files(&mut self,op:&str,epub:usize,w:&mut Window,cx:&mut Context<Self>) {
        match op {
            "organize-files-single"=>{
                self.go(Route::All,w,cx);
                let slot=self.browser.entries.iter().position(|e|*e==Entry::Book(epub)).unwrap();
                self.choose(slot,false,false,w,cx);
            }
            "organize-files-move"|"organize-files-series"=>{
                self.move_target(Entry::Book(epub),op.ends_with("-series"),w,cx);
            }
            "organize-files-move-apply"=>{
                assert!(runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
                self.confirm_moves(w,cx);
            }
            "organize-files-trash"=>{
                assert_eq!(self.menu,Menu::DeleteFiles);
                assert!(runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
                self.apply_deletion(w,cx);
            }
            "organize-files-recent"|"organize-files-want"|"organize-files-collection"=>{
                let route=match op {
                    "organize-files-recent"=>Route::Recent,
                    "organize-files-want"=>Route::Want,
                    _=>Route::Collection(0),
                };
                self.go(route,w,cx);
                assert!(!self.browser.entries.is_empty());
                self.choose(0,false,false,w,cx);
            }
            "organize-files-batch"=>{
                assert!(self.files.multi());
                self.files.mode.sequence=true;
                self.files.mode.before=false;
                self.files.mode.pad=true;
                self.files.inputs[0].update(cx,|f,cx|f.set("%1",w,cx));
                self.files.inputs[1].update(cx,|f,cx|f.set("테스트 %1",w,cx));
                self.preview_names(cx);
            }
            "organize-files-draft-check"=>{
                assert_eq!(self.files.drafts.len(),2);
                assert!(self.files.preview.changes.is_empty());
                let names=self.files.preview.rows.iter().map(|r|r.next.as_str()).collect::<Vec<_>>();
                assert_eq!(names,["테스트 One 001권_001.cbz","테스트 Two 002권_002.cbz"]);
            }
            "organize-files-invalid"=>{
                self.files.mode.regex=true;
                self.files.inputs[0].update(cx,|f,cx|f.set("(",w,cx));
                self.preview_names(cx);
            }
            "organize-files-regex"=>self.regex_toggle(w,cx),
            "organize-files-set"=>{
                assert_eq!(self.menu,Menu::Rename);
                assert_eq!(self.files.sources.len(),1);
                self.files.inputs[1].update(cx,|f,cx|f.set("바꾼 이름.epub",w,cx));
                self.preview_names(cx);
            }
            "organize-files-undo"=>{
                assert!(self.files.undo.is_some());
                assert!(runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
                self.change_names(w,cx);
            }
            _=>panic!("unknown file probe"),
        }
        cx.notify();
    }
}

impl Dialog {
    pub fn waiting(&self)->bool {self.pending}

    pub fn probe(&self)->[usize;3] {
        [self.sources.len(),self.ready(),usize::from(self.error.is_some())]
    }
}
