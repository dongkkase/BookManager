//! Selection-aware, reversible operations on the files in a connected library.
pub(crate) mod engine;
pub(crate) mod copy;
pub(crate) mod output;
pub(crate) mod movement;
mod move_dialog;
mod move_previews;
pub(crate) mod rule;

mod preview;
pub(crate) mod removal;
mod trash;
mod delete_dialog;
mod dialog;
mod rename_view;
mod selector;

use super::*;
use std::sync::{Arc,atomic::{AtomicU64,Ordering}};
use engine::{Plan,Remap};
use preview::{Source,Preview};
use rule::Rule;
use unicode_normalization::UnicodeNormalization;

enum PathAction {
    Undo(String),
    FileName,
    FolderName,
    BatchName,
    Series(usize),
    Library { count: usize, root: usize, folder: Option<PathBuf> },
}

#[derive(Default)]
pub(super) struct PathResult {
    pub notice: Option<String>,
    pub destination: Option<PathBuf>,
    pub move_origin: Option<PathBuf>,
    pub library_move: bool,
}

pub struct Dialog {
    inputs:[Entity<TextInput>;5],
    sources:Arc<Vec<Source>>,
    drafts:Vec<(usize,usize)>,
    pub completed:Option<Remap>,
    pub(super) path_result: Option<PathResult>,
    pub movement:Option<move_dialog::MoveDialog>,
    pub deletion:Option<removal::Batch>,
    pub confirming: bool,
    deleted:Option<removal::Batch>,
    serial:Arc<AtomicU64>,
    mode:Rule,
    last:Option<Rule>,
    original: Option<rule::Conversion>,
    inferred: Option<String>,
    before_folder: Option<String>,
    selector: Option<selector::Popup>,
    show_progress: bool,
    pending:bool,
    submit:Option<WindowHandle<Desk>>,
    error:Option<String>,
    preview:Preview,
    widths: Option<[f32;4]>,
    scroll:UniformListScrollHandle,
    horizontal: ScrollHandle,
    pub(crate) return_to_tree: bool,
}

// The number controls display 0 when cleared. The preview uses different
// defaults for unpadded digits, the first sequence number and sequence width.
fn rename_number(value: &str, zero: usize) -> usize {
    match value.parse::<f64>() {
        Ok(0.) => zero,
        Ok(n) if n > 0. && n.fract() == 0. => n as usize,
        _ => usize::MAX,
    }
}

#[::core::prelude::v1::test]
fn rename_numbers_keep_zero_defaults_and_never_truncate_a_fraction() {
    assert_eq!(rename_number("0", 0), 0);
    assert_eq!(rename_number("0", 1), 1);
    assert_eq!(rename_number("0", 3), 3);
    assert_eq!(rename_number("2.0", 3), 2);
    assert_eq!(rename_number("1e2", 0), 100);
    for value in ["-1", "1.7", "NaN", "1e", "inf"] {
        assert_eq!(rename_number(value, 0), usize::MAX);
    }
}

impl Dialog {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let inputs = std::array::from_fn(|index| cx.new(|cx| {
            if index < 2 { TextInput::folder_field("", cx) } else { TextInput::folder_number(cx) }
        }));
        for input in &inputs {
            cx.observe(input,|s,_,cx|{
                if s.menu==Menu::Rename {s.preview_names(cx);}
            }).detach();
        }
        Self {inputs,drafts:vec![],sources:Arc::new(vec![]),serial:Arc::default(),mode:Rule::default(),last:None,
            original:None,inferred:None,before_folder:None,selector:None,show_progress:false,
            completed:None,path_result:None,movement:None,deletion:None,confirming:false,deleted:None,pending:false,submit:None,error:None,preview:Preview::default(),
            widths:None,scroll:UniformListScrollHandle::new(),horizontal:ScrollHandle::new(),return_to_tree:false}
    }

    pub fn dismiss(&mut self) {
        if self.sources.is_empty() {return;}
        self.serial.fetch_add(1,Ordering::Relaxed);
        self.sources=Arc::default();
        self.drafts.clear();
        self.preview=Preview::default();
        self.last=None;
        self.inferred = None;
        self.return_to_tree = false;
        self.before_folder = None;
        self.selector = None;
        self.show_progress = false;
        self.widths = None;
        self.pending=false;
        self.submit=None;
        self.original=None;
        self.error=None;
    }

    pub fn resize(&mut self,slot:usize,width:f32) {
        if let Some(widths) = &mut self.widths {
            widths[slot] = width.max(60.);
        }
    }

    fn current(&self,cx:&App)->Rule {
        let value=|i:usize|self.inputs[i].read(cx).content.nfc().collect::<String>();
        let numeric = |index, enabled, default, zero| if enabled { rename_number(&value(index), zero) } else { default };
        Rule {
            old: value(0), new: value(1),
            start: numeric(2, self.mode.sequence, 1, 0),
            digits: numeric(3, self.mode.pad, 3, 1),
            width: numeric(4, self.mode.sequence, 3, 3),
            ..self.mode.clone()
        }
    }

    fn ready(&self)->usize {
        if self.drafts.is_empty() {self.preview.changes.len()}
        else {self.preview.rows.iter().filter(|r|r.state==preview::State::Ready).count()}
    }

    pub(crate) fn single_name(&self) -> bool {
        self.sources.len() == 1 && self.inferred.is_none()
    }

    fn multi(&self) -> bool { self.inferred.is_some() }

    pub(super) fn file_action_completed(&self) -> bool {
        self.path_result.is_some() || self.deleted.is_some()
    }

    pub(crate) fn select_tabbed_name(&self, w: &mut Window, cx: &mut Context<Desk>) {
        if self.multi() && let Some(field) = self.inputs.iter().find(|field| field.focus_handle(cx).is_focused(w)) {
            field.update(cx, |input, cx| input.highlight_all(w, cx));
        }
    }

    pub(crate) fn focused_name_input(&self, w: &Window, cx: &App) -> Option<Bounds<Pixels>> {
        if !self.multi() { return None; }
        let field = self.inputs.iter().find(|field| field.focus_handle(cx).is_focused(w))?.read(cx);
        let bounds = field.rendered_bounds()?;
        let height = px(interface::size(28.).max(30.));
        Some(Bounds::new(point(bounds.left(), bounds.center().y - height * 0.5), size(bounds.size.width, height)))
    }

    pub(crate) fn rename_scroll(&self) -> ScrollHandle {
        self.scroll.0.borrow().base_handle.clone()
    }

    pub(crate) fn rename_columns(&self) -> ScrollHandle { self.horizontal.clone() }

    pub(crate) fn scroll_rename_columns(&self, right: bool) {
        let step = if right { px(-40.) } else { px(40.) };
        let x = (self.horizontal.offset().x + step).clamp(-self.horizontal.max_offset().x, px(0.));
        self.horizontal.set_offset(point(x, px(0.)));
    }
}

impl Desk {
    pub(crate) fn writable_files(&self) -> bool {
        self.lib.local && (self.lib.shared.is_some() || self.lib.snapshot.is_none())
    }

    // A disk listing may contain a registered library or one of its ancestors.
    // The path, not the transient directory id, determines that boundary.
    fn contains_library(&self, id: usize) -> bool {
        let path = engine::folded(&self.lib.folders[id].path);
        self.lib.roots.iter().any(|&i| engine::folded(&self.lib.folders[i].path).starts_with(&path))
            || self.lib.offline.iter().any(|p| engine::folded(p).starts_with(&path))
    }

    pub(crate) fn can_rename_folder(&self, id: usize) -> bool {
        self.writable_files() && self.lib.folders[id].path.file_name().is_some()
            && (self.lib.roots.contains(&id) || !self.contains_library(id))
    }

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
        }
    }

    pub fn rename_target(&mut self,entry:Entry,multi:bool,w:&mut Window,cx:&mut Context<Self>) {
        if !self.writable_files() || self.opening_book || self.tracking_reader {return;}
        let return_to_tree = self.menu == Menu::None && self.tree_focus.is_focused(w);
        let mut entries = if multi { catalog::Picker::selected(entry, &self.browser, &self.lib) } else { vec![entry] };
        // Folder commands and a file in a mixed selection name only the focused item.
        let patterns = multi && !entries.iter().any(|e| matches!(e, Entry::Folder(_)));
        if !patterns { entries = vec![entry]; }
        let mut paths=vec![];
        for e in &entries {
            match *e {
                Entry::Folder(i) if entries.len()==1 && self.can_rename_folder(i)=>paths.push(self.lib.folders[i].path.clone()),
                Entry::Book(i) if i < self.lib.registered().len() || !self.browser.route.reading_list()=>{
                    if let Some(p)=self.lib.path(i) {paths.push(p);}
                }
                _=>{self.message("파일끼리 또는 폴더 하나만 선택하세요.",cx);return;}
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
        },move |s,(files,pattern),w,cx|{
            s.name_editor(files,pattern,Vec::new(),patterns,w,cx);
            s.files.return_to_tree = return_to_tree;
        });
    }

    pub(crate) fn rename_drafts(&mut self,targets:Vec<((usize,usize),PathBuf)>,w:&mut Window,cx:&mut Context<Self>) {
        if targets.is_empty() {return;}
        let (indices,files):(Vec<_>,Vec<_>)=targets.into_iter().map(|(index,path)|{
            (index,Source{old:engine::label(&path),path,version:None})
        }).unzip();
        let pattern=if files.len()==1 {files[0].old.clone()}
            else {rule::infer(&files.iter().map(|f|f.old.clone()).collect::<Vec<_>>())};
        self.name_editor(files,pattern,indices,true,w,cx);
    }

    fn name_editor(&mut self,files:Vec<Source>,pattern:String,drafts:Vec<(usize,usize)>,patterns:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.files.dismiss();
        self.files.drafts=drafts;
        self.files.sources=Arc::new(files);
        self.files.mode=Rule::default();
        self.files.scroll=UniformListScrollHandle::new();
        self.files.horizontal = ScrollHandle::new();
        self.files.inferred = patterns.then(|| pattern.clone());
        self.files.inputs[0].update(cx, |t,cx| t.set(if patterns { &pattern } else { "" }, w, cx));
        for (i, value) in [(2,"1"), (3,"3"), (4,"3")] {
            self.files.inputs[i].update(cx, |t,cx| t.set(value, w, cx));
        }
        self.files.inputs[1].update(cx, |t,cx| t.replace_selection(&pattern, w, cx));
        self.menu=Menu::Rename;
        self.files.inputs[1].focus_handle(cx).focus(w,cx);
        self.preview_names(cx);
    }

    pub fn undo_files(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let link = self.lib.shared.clone();
        if link.is_none() && (!self.lib.local || self.lib.snapshot.is_some()) { return; }
        let folders = self.lib.connections();
        if self.opening_book || self.tracking_reader {return;}
        let from_tree = self.tree_focus.is_focused(w);
        self.run_job("최근 변경 확인",w,cx,move|progress|{
            let (id, changes) = match &link {
                Some(link) => link.undo_paths(&profile::root())?,
                None => shared::undo_local_paths(&folders, &profile::root())?,
            };
            for change in &changes {
                anyhow::ensure!(!progress.stopped(), "중단");
                if !id.starts_with("names-") { change.version.check(&change.from)?; }
            }
            Ok((id, changes))
        }, move |s, (id, changes), w, cx| {
            if from_tree { s.tree_focus.focus(w, cx); }
            s.apply_paths(Plan::new(changes), PathAction::Undo(id), w, cx);
        });
    }

    fn preview_names(&mut self,cx:&mut Context<Self>) {
        if self.files.sources.is_empty() {return;}
        let rule=self.files.current(cx);
        if self.files.last.as_ref()==Some(&rule) {return;}
        self.files.last=Some(rule.clone());
        self.files.submit=None;
        let counter=self.files.serial.clone();
        let id=counter.fetch_add(1,Ordering::Relaxed)+1;
        let sources=self.files.sources.clone();
        let draft=!self.files.drafts.is_empty();
        self.files.error=None;
        self.files.pending = true;
        self.files.show_progress = false;
        let single = self.files.single_name();
        if !single {
            cx.spawn(async move |view, cx| {
                cx.background_executor().timer(Duration::from_millis(300)).await;
                let _ = view.update(cx, |s, cx| {
                    if s.menu == Menu::Rename && s.files.pending && s.files.serial.load(Ordering::Relaxed) == id {
                        s.files.show_progress = true;
                        cx.notify();
                    }
                });
            }).detach();
        }
        cx.notify();
        let delay=cx.background_executor().timer(Duration::from_millis(90));
        let worker=cx.background_spawn(async move {
            delay.await;
            if draft {preview::draft(&sources,&rule,&counter,id)} else {preview::make(&sources,&rule,&counter,id,single)}
        });
        cx.spawn(async move |view,cx|{
            let result=worker.await;
            let submit=view.update(cx,|s,cx|{
                if s.menu!=Menu::Rename || s.files.serial.load(Ordering::Relaxed)!=id {return None;}
                s.files.pending=false;
                s.files.preview=result.unwrap_or_else(|e|{
                    s.files.error=Some(e.to_string());
                    Preview::default()
                });
                cx.notify();
                s.files.submit.take()
            });
            if let Ok(Some(window)) = submit {
                let _ = window.update(cx, |s, w, cx| {
                    if s.menu == Menu::Rename && s.files.serial.load(Ordering::Relaxed) == id
                        && s.files.last.as_ref() == Some(&s.files.current(cx)) {
                        s.submit_filename(w, cx);
                    }
                });
            }
        }).detach();
    }

    fn change_names(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let dialog=&self.files;
        if dialog.pending || dialog.error.is_some() || dialog.ready()==0 {return;}
        if dialog.last.as_ref()!=Some(&dialog.current(cx)) {self.preview_names(cx);return;}
        if !dialog.drafts.is_empty() {
            let changes=dialog.drafts.iter().zip(&dialog.preview.rows).filter(|(_,r)|r.state==preview::State::Ready)
                .map(|(at,r)|(*at,r.next.clone())).collect();
            self.apply_organizer_preview(changes,w,cx);
            return;
        }
        let action = if dialog.multi() { PathAction::BatchName }
            else if dialog.preview.changes[0].version.folder { PathAction::FolderName }
            else { PathAction::FileName };
        let mut plan = Plan::new(dialog.preview.changes.clone());
        plan.selected_paths = dialog.sources.iter().map(|source| source.path.clone()).collect();
        self.apply_paths(plan,action,w,cx);
    }

    fn apply_paths(&mut self,plan:Plan,action:PathAction,w:&mut Window,cx:&mut Context<Self>) {
        let link = self.lib.shared.clone();
        if !self.writable_files() { return; }
        let folders = self.lib.connections();
        if self.audio.is_some() || self.opening_book || self.tracking_reader {
            self.message("열어 둔 책과 오디오 플레이어를 닫아 주세요.",cx);
            return;
        }
        if self.automated {
            let root=profile::root().parent().unwrap().join("books");
            if !runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false)
                || plan.rows.iter().any(|m|!m.from.starts_with(&root) || !m.to.starts_with(&root)) {return;}
        }
        // The input field is removed while the rename job runs. Keep the tree
        // as its return target on both completion and cancellation.
        if self.menu == Menu::Rename && self.files.return_to_tree { self.close_folder_dialog(w, cx); }
        let from_tree = self.tree_focus.is_focused(w);
        let mut undo = None;
        let title = match &action {
            PathAction::Undo(id) => { undo = Some(id.clone()); "최근 변경 취소" }
            PathAction::FileName => "파일 이름 변경",
            PathAction::FolderName => "폴더 이름 변경",
            PathAction::BatchName if self.files.sources.len() > 1 => "여러 파일 이름 바꾸기",
            PathAction::BatchName => "이름 바꾸기",
            PathAction::Series(_) => "책 제목 기반 시리즈 분류",
            PathAction::Library { .. } => "라이브러리로 이동",
        };
        let undo_rename = undo.is_some() && plan.rows.iter().all(|row| row.from.parent() == row.to.parent());
        let origin = match self.browser.route {
            Route::Folder(id) if matches!(action, PathAction::Library { .. }) => Some(self.lib.folders[id].path.clone()),
            _ => None,
        };
        let movement = if let PathAction::Library { count, root, .. } = &action {
            let previews = if cx.global::<settings::Motion>().reduced(cx) { Vec::new() }
                else { self.move_previews(&plan) };
            Some((self.lib.folders[*root].name.clone(), *count, previews, cx.background_executor().clone()))
        } else { None };
        self.run_job(title,w,cx,move|progress|{
            let preview_owner = Arc::new(());
            if let Some((name, count, previews, executor)) = movement {
                progress.library_move(name, count);
                if !previews.is_empty() {
                    let owner = Arc::downgrade(&preview_owner);
                    let feed = progress.clone();
                    executor.spawn(async move {
                        move_previews::publish(previews, &feed, || owner.strong_count() != 0);
                    }).detach();
                }
            }
            let root=profile::root();
            let (map,saved,failed,skipped)=if let Some(link) = &link && undo.as_ref().is_some_and(|id|id.starts_with("names-")) {
                let result=link.optimize_names(&root,&plan,undo.as_deref(),&progress)?;
                (result.map,result.saved,result.errors.len(),result.stopped)
            } else {
                let map = match &link {
                    Some(link) => link.change_paths(&root, &plan, undo.as_deref(), &progress)?,
                    None => shared::change_local_paths(&folders, &root, &plan, undo.as_deref(), &progress)?,
                };
                (map, plan.rows, 0, 0)
            };
            if plan.target.is_some() { progress.mark("목록 갱신 중...", "", 0, 0); }
            let versions=saved.iter().filter(|m|!m.version.folder).filter_map(|row|
                Some((snapshot::key(&row.to),import::identity(&row.to).ok()??))).collect::<HashMap<_,_>>();
            // Moving the final file can also remove its empty parent. Resolve
            // the return location on the worker before the old catalog is lost.
            let origin = origin.and_then(|path| path.ancestors().find(|p| p.is_dir()).map(|p| p.to_owned()));
            Ok((map,versions,saved.len(),failed,skipped,origin))
        },move|s,(map,versions,count,failed,skipped,origin),w,cx|{
            let warning=map.cleanup_warning;
            if from_tree { s.tree_focus.focus(w, cx); }
            let mut result = PathResult::default();
            if !undo_rename && matches!(action, PathAction::Library { .. } | PathAction::Series(_) | PathAction::Undo(_)) && count > 0 {
                s.browser.selection = Default::default();
            }
            let mut message = match action {
                PathAction::Undo(_) if failed + skipped > 0 => interface::translated!(
                    "복원 {}개 · 실패 {}개 · 중단 {}개. 남은 파일의 현재 이름과 변경 여부를 확인하세요.", number(count), number(failed), number(skipped)),
                PathAction::Undo(_) if undo_rename => format!("{} ({} files)", interface::tr("이름 변경이 취소되었습니다."), count),
                PathAction::Undo(_) => interface::translated!("{}개 항목의 경로를 변경했습니다.", number(count)),
                PathAction::FileName => interface::tr("파일 이름이 성공적으로 변경되었습니다.").to_owned(),
                PathAction::FolderName => String::new(),
                PathAction::BatchName => interface::translated!("{}개의 파일 이름을 변경했습니다.", count),
                // A replacement may also move the existing file to a spare name.
                // Only the approved source rows count towards the move.
                PathAction::Series(moved) => interface::translated!("{}개의 파일을 시리즈 폴더로 이동했습니다.", moved),
                PathAction::Library { count: moved, root, folder } => {
                    result.library_move = true;
                    result.move_origin = origin;
                    s.remember_library(root);
                    s.workspace.last_move_target[usize::from(s.lib.snapshot.is_some())] = Some(s.lib.folders[root].path.clone());
                    result.destination = folder;
                    interface::translated!("{}개의 항목을 라이브러리로 이동했습니다.", moved)
                }
            };
            if map.refresh_warning {
                message.push(' ');
                message.push_str(interface::tr("이동은 완료했지만 목록을 갱신하지 못했습니다. 대상 폴더를 새로고침하세요."));
            }
            if warning {
                if !message.is_empty() { message.push(' '); }
                message.push_str(interface::tr("남은 임시 파일과 빈 폴더 정리를 확인하세요."));
            }
            if !message.is_empty() { result.notice = Some(message); }
            if count > 0 {
                s.files.path_result = Some(result);
                s.reconnect_paths(map,&versions,w,cx);
            } else if let Some(text) = result.notice { s.message(text,cx); }
        });
    }

    pub(crate) fn reconnect_paths(&mut self,map:engine::Remap,versions:&HashMap<PathBuf,import::Identity>,w:&mut Window,cx:&mut Context<Self>) {
        self.work.remap(&map,versions);
        self.files.completed=Some(map);
        self.reload_after_file_action(w, cx);
    }

    fn reload_after_file_action(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        // A transient source normally refreshes only its own file list. A
        // move also changes the registered destination and navigation trail.
        let shared = self.lib.shared.is_some();
        let transient = matches!(self.browser.route, Route::Folder(id) if self.lib.folders[id].transient);
        if (!shared || transient) && self.files.file_action_completed() {
            let mut folders = if shared { Vec::new() } else { self.lib.connections() };
            // A root renamed from the local tree has no shared settings to reload.
            if let Some(map) = &self.files.completed {
                for path in &mut folders { map.update(path); }
            }
            self.replace_catalog(folders, shared, w, cx);
        } else {
            self.rescan(w,cx);
        }
    }

}

#[cfg(feature="visual-checks")]
impl Desk {
    pub(crate) fn move_preview_sample(&self, progress: work::Progress, cx: &Context<Self>) {
        assert!(self.automated);
        let path = self.lib.folders[self.lib.roots[0]].path.clone();
        let change = engine::Change { version: engine::Version::read(&path).unwrap(), from: path.clone(), to: path };
        let sources = self.move_previews(&Plan::new(vec![change]));
        cx.background_spawn(async move { move_previews::publish(sources, &progress, || true); }).detach();
    }

    pub(crate) fn organizer_sample_names(&mut self, name: &str, w:&mut Window,cx:&mut Context<Self>) {
        assert!((1..=2).contains(&self.files.drafts.len()));
        self.files.inputs[0].update(cx,|t,cx|t.set("",w,cx));
        self.files.inputs[1].update(cx,|t,cx|t.set(name,w,cx));
        self.files.inputs[1].focus_handle(cx).focus(w,cx);
    }

    pub fn probe_files(&mut self,op:&str,epub:usize,w:&mut Window,cx:&mut Context<Self>) {
        match op {
            "organize-files-single"=>{
                self.go(Route::All,w,cx);
                let slot=self.browser.entries.iter().position(|e|*e==Entry::Book(epub)).unwrap();
                self.choose(slot,false,false,w,cx);
            }
            "organize-files-move-book" => {
                let Route::Folder(folder) = self.browser.route else { panic!("expected a folder") };
                let path = self.lib.folders[folder].path.join("move-one.epub");
                let book = self.lib.lookup(&path).expect("registered move fixture");
                self.move_target(Entry::Book(book), false, w, cx);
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
                assert!((1..=2).contains(&self.files.drafts.len()));
                assert!(self.files.preview.changes.is_empty());
                let names=self.files.preview.rows.iter().map(|r|r.next.as_str()).collect::<Vec<_>>();
                assert_eq!(names,["테스트 Series_001.cbz","테스트 Series_002.cbz"]);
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
            "organize-files-direct" => self.rename_target(Entry::Book(epub), false, w, cx),
            "organize-files-folder-name" => {
                assert!(self.files.single_name() && self.files.sources[0].old == "refresh-test");
                self.files.inputs[1].update(cx, |f, cx| f.set("refresh-test.02", w, cx));
                self.preview_names(cx);
            }
            "organize-files-change-type" | "organize-files-no-extension" => {
                assert!(self.files.single_name());
                let name = if op.ends_with("type") { "바꾼 이름.zip" } else { "바꾼 이름" };
                self.files.inputs[1].update(cx, |f,cx| f.set(name, w, cx));
                self.preview_names(cx);
            }
            _=>panic!("unknown file probe"),
        }
        cx.notify();
    }
}

impl Dialog {
    #[cfg(feature = "visual-checks")]
    pub(crate) fn name_label_point(&self, index: usize, cx: &App) -> Point<Pixels> {
        let bounds = self.inputs[index].read(cx).rendered_bounds().unwrap();
        if index < 2 {
            point(bounds.left(), bounds.top() - px(18.))
        } else {
            point(bounds.left() - px(24.), bounds.center().y)
        }
    }

    #[cfg(feature="visual-checks")]
    pub(crate) fn rename_first_width(&self) -> f32 {
        self.widths.map_or_else(|| f32::from(self.rename_scroll().bounds().size.width) * 0.30, |widths| widths[0])
    }

    #[cfg(feature="visual-checks")]
    pub(crate) fn rename_probe(&self, w: &Window, cx: &App) -> serde_json::Value {
        let rule = self.current(cx);
        let active = self.inputs.iter().position(|field| field.focus_handle(cx).is_focused(w));
        serde_json::json!({
            "patterns": self.multi(), "returnToTree": self.return_to_tree,
            "widths": self.widths,
            "scroll": [-f32::from(self.rename_scroll().offset().y), f32::from(self.rename_scroll().max_offset().y)],
            "horizontal": [-f32::from(self.horizontal.offset().x), f32::from(self.horizontal.max_offset().x)],
            "value": active.map(|i| self.inputs[i].read(cx).content.to_string()),
            "input": active, "selected": active.is_some_and(|i| self.inputs[i].read(cx).selected_all()),
            "pad": rule.pad, "digits": rule.digits,
            "all": self.inputs[1].read(cx).selected_all(),
            "sequence": rule.sequence, "start": rule.start, "width": rule.width,
            "before": rule.before, "place": self.sequence_choice(),
            "parent": self.before_folder.is_some(), "regex": rule.regex,
        })
    }

    pub fn waiting(&self)->bool {self.pending}

    pub fn probe(&self)->[usize;3] {
        [self.sources.len(),self.ready(),usize::from(self.error.is_some())]
    }
}
