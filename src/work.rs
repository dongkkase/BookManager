//! Native workspace tabs and file transfers. Editing a queue never deletes a source file.
use crate::*;
use crate::style::{outline,button};
use std::{collections::{HashMap,HashSet},path::{Path,PathBuf},sync::{Arc,atomic::{AtomicBool,Ordering}}};

mod intake;

pub(crate) fn cover_format(format: &str) -> bool {
    match format {
        "CBZ" | "ZIP" | "RAR" | "CBR" | "CB7" | "7Z" | "TXT" | "PDF" | "EPUB" => true,
        _ => intake::accepts(Tab::Tools, &format.to_ascii_lowercase()),
    }
}
mod dropped;
mod exclusions;
pub(crate) mod limits;
mod organizer;
mod metadata;
mod tools;
pub(crate) use tools::{google_images, ToolChoice};
pub(crate) mod container;
pub(crate) mod bitmap;
mod jobs;
mod results;
mod sharing;
mod releases;
mod guide;
pub(crate) mod update;
pub(crate) mod renamer;
mod panel;
mod comic_button;
mod heading;
mod commands;
mod preview;
mod images;
pub(crate) use images::menu::WebPicture;
pub(crate) use images::{Input as ImageInput,web::{clipboard as image_address,bytes as image_bytes,origin as image_origin}};
mod imaging;
pub(crate) mod arrival;
mod history;
pub(crate) mod sound;
mod transfer;
mod marquee;
#[cfg(feature="visual-checks")]
mod probe;
#[cfg(test)]
mod tests;

#[derive(Debug,Clone,Copy,PartialEq,Eq,Default)]
pub enum Tab {
    #[default]
    Folder,
    Organizer,
    Renamer,
    Metadata,
    Tools,
    Sharing,
    Releases,
}

const ORDER:[Tab;7]=[Tab::Folder,Tab::Organizer,Tab::Renamer,Tab::Metadata,Tab::Tools,Tab::Sharing,Tab::Releases];
const TARGETS:[Tab;3]=[Tab::Organizer,Tab::Renamer,Tab::Metadata];

impl Tab {
    pub fn resolve(id:&str,index:Option<usize>)->Self {
        ORDER.into_iter().find(|tab|tab.id()==id).or_else(||{
            let n=id.trim().parse::<usize>().ok().filter(|&n|n<6).or(index)?;
            [Self::Folder,Self::Organizer,Self::Renamer,Self::Metadata,Self::Sharing,Self::Releases].get(n).copied()
        }).unwrap_or_default()
    }

    pub fn id(self)->&'static str {
        match self {
            Self::Folder=>"folder",Self::Organizer=>"organizer",Self::Renamer=>"renamer",Self::Metadata=>"metadata",
            Self::Tools=>"tools",Self::Sharing=>"sharing",Self::Releases=>"releases",
        }
    }

    pub fn name(self)->&'static str {
        match self {
            Self::Folder=>"폴더",Self::Organizer=>"압축 평탄화",Self::Renamer=>"내부 파일명 변경",Self::Metadata=>"메타데이터",
            Self::Tools=>"파일 도구",Self::Sharing=>"공유 서버",Self::Releases=>"업데이트",
        }
    }

    fn available(self)->bool {matches!(self,Self::Folder|Self::Sharing|Self::Releases) || self.slot().is_some()}

    fn icon(self)->&'static str {
        match self {
            Self::Folder=>"Folders",Self::Organizer=>"FileArchive",Self::Renamer=>"FilePenLine",Self::Metadata=>"Tags",
            Self::Tools=>"Wrench",Self::Sharing=>"Server",Self::Releases=>"History",
        }
    }

    pub fn slot(self)->Option<usize> {if self==Self::Tools {Some(3)} else {TARGETS.iter().position(|&t|t==self)}}
}

use intake::{Batch,Source,filename,key};
pub(crate) use jobs::Progress;

#[derive(Default)]
struct Queue {
    files:Vec<Source>,
    active:Option<usize>,
    checked:usize,
    viewport: ScrollHandle,
    scroll:UniformListScrollHandle,
    detail:UniformListScrollHandle,
    omitted:Vec<(PathBuf,String)>,
    omitted_list: Option<ListState>,
    duplicates:usize,
    revision:u64,
    totals: std::cell::Cell<Option<(u64, panel::ArchiveTotals)>>,
}

impl Queue {
    fn select_row(&mut self, index: usize) -> bool {
        if index >= self.files.len() || self.active == Some(index) { return false; }
        self.detail = UniformListScrollHandle::new();
        self.files[index].pages.active = 0;
        self.active = Some(index);
        true
    }

    fn activate(&mut self,index:usize) {
        if index>=self.files.len() {return;}
        self.select_row(index);
        self.scroll.scroll_to_item(index,ScrollStrategy::Nearest);
    }

    fn receive(&mut self,mut data:Batch,replace:bool)->usize {
        if replace && !data.items.is_empty() {
            // Commit the new analysis as one fresh list. Matching paths must not
            // carry over checks, draft fields, or an old list's scroll position.
            let count = data.items.len();
            *self = Self {
                checked: data.items.iter().filter(|file| file.checked).count(),
                files: data.items, active: Some(0), omitted: data.omitted,
                revision: self.revision.wrapping_add(1), ..Self::default()
            };
            return count;
        }
        self.omitted=data.omitted;
        self.duplicates=data.duplicates;
        if data.items.is_empty() {return 0;}
        self.revision+=1;
        let mut count=data.items.len();
        let mut first=None;
        let mut changed=None;
        let old:HashMap<_,_>=self.files.iter().enumerate().map(|(i,f)|(key(&f.path),i)).collect();
        for mut f in data.items.drain(..) {
            if let Some(&i)=old.get(&key(&f.path)) {
                f.checked=self.files[i].checked;
                if let Some(old)=&self.files[i].meta && let Some(next)=&mut f.meta {
                    if old.dirty(&self.files[i].fields) {
                        count-=1;
                        self.omitted.push((f.path,"저장하지 않은 편집 내용이 있어 기존 작업을 유지합니다.".into()));
                        continue;
                    }
                    next.bulk.clone_from(&old.bulk);
                }
                self.files[i]=f;
                changed.get_or_insert(i);
            } else {
                first.get_or_insert(self.files.len());
                self.files.push(f);
            }
        }
        self.checked=self.files.iter().filter(|f|f.checked).count();
        self.detail=UniformListScrollHandle::new();
        if let Some(i)=first.or(changed) {self.activate(i);}
        count
    }

    fn toggle(&mut self,i:usize) {
        if let Some(file)=self.files.get_mut(i) {
            self.revision+=1;
            file.checked = !file.checked;
            if file.checked {self.checked+=1;} else {self.checked-=1;}
        }
    }

    fn check_all(&mut self,value:bool) {
        self.revision+=1;
        self.checked=if value {self.files.len()} else {0};
        for file in &mut self.files {file.checked=value;}
    }

    fn remove(&mut self,all:bool) {
        self.revision+=1;
        let active=self.active.unwrap_or_default();
        let index=self.files.iter().take(active).filter(|f|!f.checked).count();
        if all {self.files.clear();} else {self.files.retain(|f|!f.checked);}
        self.checked=0;
        self.active=None;
        if !self.files.is_empty() {self.activate(index.min(self.files.len()-1));}
        else {self.scroll=UniformListScrollHandle::new();}
    }
}

struct Incoming {
    tab:Tab,
    files:Vec<usize>,
    paths:Vec<PathBuf>,
    replace:bool,
}

pub struct Work {
    pub tab:Tab,
    queues:[Queue;4],
    tools:tools::Bench,
    imaging:Option<imaging::Editor>,
    image_menu: Option<images::menu::MenuState>,
    job:Option<jobs::Job>,
    impact:Option<comic_button::Impact>,
    #[cfg(feature = "visual-checks")]
    completion_cues: std::cell::Cell<usize>,
    results:results::Results,
    from_catalog: FocusHandle,
    after_queue: FocusHandle,
    incoming:Option<Incoming>,
    command:Entity<TextInput>,
    pub(crate) command_return: FocusHandle,
    command_query:SharedString,
    cursor:usize,
    commands:ScrollHandle,
    transfer:transfer::Transfer,
    drops:dropped::Requests,
    previews:[preview::Preview;2],
    rename:renamer::Editor,
    organizer:organizer::Editor,
    metadata:metadata::Editor,
    share:sharing::Service,
    releases:releases::Releases,
    guide:guide::Guide,
    guide_dialog:guide::Guide,
}

impl Work {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let command=cx.new(|cx|TextInput::menu_search("탭, 도구 또는 설정 검색",cx));
        cx.observe(&command,|s,input,cx|{
            let text=&input.read(cx).content;
            if s.menu==Menu::Commands && *text!=s.work.command_query {
                s.work.command_query=text.clone();
                s.bar_hover.reset_command();
                s.work.cursor=0;
                s.work.commands.set_offset(Default::default());
                cx.notify();
            }
        }).detach();
        Self {tab:Tab::Folder,queues:Default::default(),tools:tools::Bench::new(cx),imaging:None,image_menu:None,job:None,incoming:None,command,
            command_return: cx.focus_handle().tab_stop(false),
            command_query:SharedString::default(),cursor:0,commands:ScrollHandle::new(),transfer:Default::default(),drops:Default::default(),results:results::Results::new(cx),
            impact: None,
            #[cfg(feature = "visual-checks")]
            completion_cues: Default::default(),
            from_catalog: cx.focus_handle().tab_stop(false),
            after_queue: cx.focus_handle().tab_stop(false),
            previews:Default::default(),rename:renamer::Editor::new(cx),organizer:organizer::Editor::new(cx),metadata:metadata::Editor::new(cx),
            share:sharing::Service::new(cx),releases:Default::default(),guide:guide::Guide::new(false,cx),
            guide_dialog:guide::Guide::new(true,cx)}
    }

    pub fn prune(&mut self,gone:&crate::files::removal::Removed) {
        for q in &mut self.queues {
            let old=q.files.len();
            q.files.retain(|v|!gone.includes(&v.path));
            if q.files.len()!=old {
                q.revision+=1;
                q.active=q.files.len().checked_sub(1).map(|last|q.active.unwrap_or(0).min(last));
                q.checked=q.files.iter().filter(|v|v.checked).count();
                q.detail=UniformListScrollHandle::new();
            }
            q.omitted.retain(|(path,_)|!gone.includes(path));
            if q.omitted.is_empty() { q.omitted_list = None; }
            else if let Some(log) = &q.omitted_list { log.reset(q.omitted.len()); }
        }
    }

    pub fn remap(&mut self,map:&crate::files::engine::Remap,versions:&HashMap<PathBuf,crate::import::Identity>) {
        self.organizer.layout.invalid=true;
        self.metadata.changed();
        self.tools.remap(map);
        for queue in &mut self.queues {
            queue.revision+=1;
            for file in &mut queue.files {
                if let Some(next)=map.find(&file.path) {
                    if let Some(v)=versions.get(&crate::snapshot::key(&next))
                        && file.stamp.size==v.size && file.stamp.modified_time()==v.modified_time() {
                        file.stamp=v.clone();
                    }
                    if !file.org.target.as_os_str().is_empty() {map.update(&mut file.org.target);}
                    if let Some(draft)=&mut file.meta {draft.path_changed();}
                    file.path=next;
                }
            }
            for (path,_) in &mut queue.omitted {map.update(path);}
        }
    }

    pub fn folder(&self)->bool {self.tab==Tab::Folder}

    pub(super) fn metadata_draft(&self)->bool {
        self.queues[2].files.iter().any(|f|f.meta.as_ref().is_some_and(|d|d.dirty(&f.fields)))
    }
}

impl Desk {
    pub(crate) fn task_counts(&self)->[usize;3] {
        std::array::from_fn(|i|self.work.queues[i].files.len())
    }

    pub(crate) fn task_editing_busy(&self)->bool {
        self.work_busy() || self.work.metadata.waiting()
    }

    pub(crate) fn reset_task_queues(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.clear_previews(w,cx);
        self.work.incoming=None;
        for tab in TARGETS { self.reset_task_queue(tab, cx); }
    }

    fn reset_other_tasks(&mut self, completed: Tab, cx: &mut Context<Self>) {
        // A successful file operation invalidates the other tabs' previews, drafts and cached group rows.
        for tab in TARGETS {
            if tab != completed { self.reset_task_queue(tab, cx); }
        }
    }

    fn reset_task_queue(&mut self, tab: Tab, cx: &mut Context<Self>) {
        match tab {
            Tab::Organizer => {
                self.work.organizer.invalidate();
                self.work.organizer = organizer::Editor::new(cx);
            }
            Tab::Renamer => self.work.rename.clear(),
            Tab::Metadata => {
                self.work.metadata.changed();
                self.work.metadata = metadata::Editor::new(cx);
            }
            _ => return,
        }
        self.work.queues[tab.slot().unwrap()] = Queue::default();
    }

    pub(crate) fn preview_waiting(&self)->bool {
        self.releases_moving() || self.work.drops.waiting() || self.work.previews.iter().any(|p|p.loading) || self.work.organizer.waiting() || self.work.metadata.waiting() || self.work.metadata.travel.is_some() || self.work.tools.waiting()
            || self.work.imaging.as_ref().is_some_and(imaging::Editor::waiting) || self.work.share.waiting()
    }

    pub fn restore_tab(&mut self) {
        if self.automated {return;}
        let old=self.lib.snapshot.as_ref().map(|s|&s.display.browse);
        let id=self.workspace.tab_id.as_deref().or_else(||old.map(|p|p.last_tab_id.as_str())).unwrap_or_default();
        let saved=Tab::resolve(id,old.and_then(|p|p.last_tab_index));
        if saved.available() {self.work.tab=saved;}
    }

    fn open_workspace_tab(&mut self, tab: Tab, w: &mut Window, cx: &mut Context<Self>) {
        // Reselecting File Tools from the EPUB editor exits via its recovery
        // checkpoint. Switching back from another tab resumes the open draft.
        if tab == Tab::Tools && self.work.tab == tab && self.work.tools.current == tools::Tool::Writer {
            if !self.work_busy() && !self.saving_catalog && !self.find.index.busy() {
                self.tool_back(w, cx);
            }
        } else {
            self.select_tab(tab, w, cx);
        }
    }

    fn select_tab(&mut self,tab:Tab,w:&mut Window,cx:&mut Context<Self>) {
        if self.work_busy() || self.saving_catalog || self.find.index.busy() {return;}
        self.menu=Menu::None;
        self.focus.focus(w,cx);
        self.drag=None;
        if self.work.tab!=tab{
            self.work.drops.cancel();
            if self.work.folder() {
                self.table.wheel.stop();
                self.cancel_folder_alert();
            }
            crate::telemetry::menu(tab.id());
        }
        self.work.tab=tab;
        if tab == Tab::Tools { self.resume_writer(w, cx); }
        if !self.automated && self.workspace.tab_id.as_deref()!=Some(tab.id()) {
            self.workspace.tab_id=Some(tab.id().into());
            self.workspace.changed=true;
        }
        cx.notify();
    }

    pub fn return_folder(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if !self.work.folder() {self.select_tab(Tab::Folder,w,cx);}
    }

    fn add_work(&mut self,tab:Tab,paths:Vec<PathBuf>,replace:bool,w:&mut Window,cx:&mut Context<Self>) {
        let Some(slot)=tab.slot() else {return;};
        if paths.is_empty() || self.pending || self.work_busy() || self.saving_catalog {return;}
        self.select_tab(tab,w,cx);
        let known=if replace || tab==Tab::Metadata {HashSet::new()}
            else {self.work.queues[slot].files.iter().map(|f|key(&f.path)).collect()};
        let threads=self.work.rename.opts.max_threads;
        let link=self.lib.shared.clone();
        let load_titles = tab == Tab::Organizer && self.work.organizer.titles.is_none();
        self.run_job("작업할 파일을 분석하고 있습니다",w,cx,
            move |signal|{
                let mut batch=intake::collect(tab,paths,known,signal.clone(),threads)?;
                if tab==Tab::Metadata {metadata::prepare(&mut batch,link.as_ref(),&signal)?;}
                let titles = (load_titles && !batch.items.is_empty()).then(|| organizer::Titles::load(&profile::root()));
                Ok((batch, titles))
            },
            move |s,(mut batch, titles),w,cx|{
                if s.menu!=Menu::None || s.transfer_locked() || s.work.tab!=tab {return;}
                if let Some(result) = titles {
                    match result {
                        Ok(titles) => s.work.organizer.titles = Some(titles),
                        Err(_) => s.notice(notice::Tone::Error, "이전 책 제목을 읽지 못했습니다.", cx),
                    }
                }
                if replace && !batch.items.is_empty() {
                    match tab {
                        Tab::Organizer | Tab::Renamer => s.work_preview(slot, None, w, cx),
                        Tab::Metadata => s.work.metadata.reset_file_views(w, cx),
                        _ => {}
                    }
                }
                if tab==Tab::Renamer {
                    for item in &mut batch.items {
                        item.pages.optimize=s.work.rename.opts.optimize;
                        item.pages.strip=s.work.rename.opts.strip;
                    }
                    s.work.rename.clear();
                }
                if tab==Tab::Organizer && !batch.items.is_empty() {
                    if replace { s.work.organizer.reset_file_views(); }
                    s.work.organizer.layout.invalid=true;
                }
                if tab==Tab::Metadata && !batch.items.is_empty() {s.work.metadata.changed();}
                let queue=&mut s.work.queues[slot];
                let rejected = batch.omitted.len();
                let added = queue.receive_analysis(tab, batch, replace);
                if rejected > 0 || (tab == Tab::Metadata && !queue.omitted.is_empty()) {
                    let first = if tab == Tab::Renamer { queue.omitted.len().saturating_sub(rejected) } else { 0 };
                    s.show_analysis_warnings(tab, first, w, cx);
                } else if queue.duplicates > 0 && matches!(tab, Tab::Organizer | Tab::Renamer) {
                    // Already queued paths keep their drafts and are not failed analyses.
                    cx.notify();
                } else if added == 0 {
                    s.message("추가할 파일이 없어 기존 목록을 유지합니다.", cx);
                } else if !matches!(tab, Tab::Organizer | Tab::Renamer | Tab::Metadata) {
                    s.message(crate::interface::translated!("{}개 분석 완료", number(added)), cx);
                }
            });
    }

    pub fn receive_work(&mut self,tab:Tab,paths:Vec<PathBuf>,replace:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu==Menu::Preferences || self.work_busy() || self.saving_catalog || self.pending || self.find.index.busy() {return;}
        if tab==Tab::Tools {
            self.active_tool_files(paths,replace,w,cx);
            return;
        }
        let paths=intake::unique(paths,false);
        if paths.is_empty() {self.message("먼저 도서나 폴더를 선택하세요.",cx);return;}
        if tab.slot().is_some() { self.add_work(tab, paths, replace, w, cx); }
    }

    // Shelf commands, the file picker and tab drops already identify the
    // desired paths. Only a drop in the metadata workspace asks about parents.
    fn metadata_drop(&mut self, paths: Vec<PathBuf>, replace: bool, w: &mut Window, cx: &mut Context<Self>) {
        let tab = Tab::Metadata;
        let paths = intake::unique(paths, false);
        if paths.is_empty() || self.menu != Menu::None || self.transfer_locked() { return; }
        let check=paths.clone();
        self.run_job("대상 경로 확인",w,cx,move |signal|{
            let mut files=Vec::new();
            for (i,p) in check.iter().enumerate() {
                anyhow::ensure!(!signal.stopped(),"작업 중단");
                if i%32==0 {signal.mark("파일과 폴더 구분",&filename(p),i,check.len());}
                if p.symlink_metadata().is_ok_and(|a|a.is_file()) && intake::accepts(tab,&intake::ext(p)) {
                    files.push(i);
                }
            }
            anyhow::ensure!(signal.finish(),"작업 중단");
            Ok(files)
        },move |s,files,w,cx|{
            if s.menu!=Menu::None || s.transfer_locked() {return;}
            if !files.is_empty() {
                s.choose_metadata_scope(Incoming { tab, files, paths, replace }, w, cx);
            } else {s.add_work(tab,paths,replace,w,cx);}
        });
    }

    fn choose_metadata_scope(&mut self, request: Incoming, w: &mut Window, cx: &mut Context<Self>) {
        if self.automated {
            self.work.incoming = Some(request);
            self.pop(Menu::MetadataScope, w, cx);
            return;
        }
        let answers = [
            PromptButton::ok(interface::tr("예")),
            PromptButton::new(interface::tr("아니오")),
            PromptButton::cancel(interface::tr("취소")),
        ];
        let message = [
            "파일이 선택되었습니다.",
            "선택한 파일이 포함된 '폴더 전체(시리즈)'를 추가하시겠습니까?",
            "",
            "• Yes: 파일이 속한 폴더의 모든 압축파일 함께 추가",
            "• No: 드래그한 파일만 개별 추가",
        ].map(interface::tr).join("\n");
        let (title, detail) = if cfg!(target_os = "macos") { (message.as_str(), None) }
            else { (interface::tr("추가 방식 선택"), Some(message.as_str())) };
        let reply = w.prompt(PromptLevel::Info, title, detail, &answers, cx);
        let generation = self.generation;
        cx.spawn_in(w, async move |weak, cx| {
            let Ok(answer @ (0 | 1)) = reply.await else { return; };
            let _ = weak.update_in(cx, |s,w,cx| {
                if s.generation != generation || s.work.tab != Tab::Metadata || s.menu != Menu::None
                    || s.transfer_locked() { return; }
                s.add_metadata_paths(request, answer == 0, w, cx);
            });
        }).detach();
    }

    fn apply_scope(&mut self,parents:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.menu=Menu::None;
        let Some(request)=self.work.incoming.take() else {return;};
        self.add_metadata_paths(request, parents, w, cx);
    }

    fn add_metadata_paths(&mut self, request: Incoming, parents: bool, w: &mut Window, cx: &mut Context<Self>) {
        let mut paths=request.paths;
        if parents {
            for index in request.files {paths[index].pop();}
        }
        self.add_work(request.tab,intake::unique(paths,false),request.replace,w,cx);
    }

    fn choose_work_files(&mut self,folders:bool,w:&mut Window,cx:&mut Context<Self>) {
        let tab=self.work.tab;
        let tool=self.work.tools.current;
        let chosen=cx.prompt_for_paths(PathPromptOptions {
            files:!folders,directories:folders,multiple:true,prompt:Some("작업 목록에 추가".into()),
        });
        cx.spawn_in(w,async move |view,cx| {
            let result=chosen.await;
            let _=view.update_in(cx,|s,w,cx|match result {
                Ok(Ok(Some(paths))) if !paths.is_empty() && s.work.tab==tab && (tab!=Tab::Tools || tool==s.work.tools.current)=>s.receive_work(tab,paths,false,w,cx),
                Ok(Err(_))=>s.message("선택한 경로를 열 수 없습니다.",cx),
                _=>{}
            });
        }).detach();
    }

    pub fn work_keys(&mut self,slot:usize,key:&str,cmd:bool,w:&mut Window,cx:&mut Context<Self>) {
        let queue=&mut self.work.queues[slot];
        let n=queue.files.len();
        let active=queue.active.unwrap_or_default();
        // A bare workspace does not own either archive table's checkboxes or removal keys.
        if slot < 2 && self.focus.is_focused(w) && !(cmd && key == "o") { return; }
        let page=((self.height-246.)/50.).max(1.) as usize;
        match key {
            "o" if cmd=>self.choose_work_files(false,w,cx),
            "a" if cmd=>queue.check_all(true),
            "escape"=>queue.check_all(false),
            "backspace"|"delete" if queue.checked>0=>queue.remove_checked(self.work.tab),
            _ if n==0=>return,
            "home"=>queue.activate(0),
            "end"=>queue.activate(n-1),
            "up"=>queue.activate(active.saturating_sub(1)),
            "down"=>queue.activate((active+1).min(n-1)),
            "pageup"=>queue.activate(active.saturating_sub(page)),
            "pagedown"=>queue.activate((active+page).min(n-1)),
            "space"=>queue.toggle(active),
            "enter"=>{
                let path=queue.files[active].path.clone();
                self.open_file(path,Vec::new(),w,cx);
            }
            _=>return,
        }
        cx.notify();
    }
}

fn refresh_outputs(link:&shared::Shared,mut outputs:Vec<PathBuf>,p:&Progress)->anyhow::Result<()> {
    let roots=link.registrations()?.iter().map(|r|snapshot::key(&r.path)).collect::<Vec<_>>();
    outputs.retain(|path|{
        let k=snapshot::key(path);
        roots.iter().any(|r|k.starts_with(r))
    });
    if !outputs.is_empty() {
        let report=link.scan(shared::scan::Scope::Books(outputs),p)?;
        anyhow::ensure!(report.failed==0,"일부 표지와 메타데이터를 확인하세요.");
    }
    Ok(())
}
