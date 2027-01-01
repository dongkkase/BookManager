//! Shared result window for the file workspaces.
use super::*;
use model::{Selection,existing,full_text};
pub(super) use model::{LogEntry,Outcome,Report};

mod model;
mod view;
#[cfg(feature="visual-checks")]
mod probe;

const VIRTUAL_LIMIT: usize = 250;
const MISSING_OUTPUT: &str = "이어갈 수 있는 파일이 남아 있지 않습니다.";

#[derive(Clone,Copy,Default,Debug,PartialEq,Eq,Hash)]
enum Control{
    Dismiss,Search,Format,Copy,Rows,
    #[default]
    Close,
    Continue,
    Dialog,
}

pub(super) struct Results{
    input:Entity<TextInput>,
    report:Option<Report>,
    query:String,
    plain:bool,
    filtered:Selection,
    scroll:UniformListScrollHandle,
    focus:Control,
    keyboard: bool,
    all_selected: bool,
    overview: UniformListScrollHandle,
    copied: bool,
    missing_output: bool,
    checking:Option<Arc<AtomicBool>>,
    pending:bool,
    serial:u64,
    #[cfg(feature="visual-checks")]
    copies:Vec<usize>,
    #[cfg(feature="visual-checks")]
    targets: std::rc::Rc<std::cell::RefCell<HashMap<Control, Point<Pixels>>>>,
}

impl Results{
    pub fn new(cx:&mut Context<Desk>)->Self{
        let input=cx.new(|cx|TextInput::menu_search("작업 내역 검색",cx));
        cx.observe(&input,|s,field,cx|{
            if !s.result_open(){return;}
            let input=field.read(cx);
            if input.marked_range.is_none() && input.content!=s.work.results.query{
                s.work.results.focus = Control::Search;
                s.work.results.query=input.content.to_string();
                s.filter_results(cx);
            }
        }).detach();
        Self{input,report:None,query:String::new(),plain:false,filtered:Selection::default(),focus:Control::Close,
            scroll:UniformListScrollHandle::new(), keyboard: false, all_selected: false,
            overview: UniformListScrollHandle::new(), copied:false,missing_output:false,checking:None,pending:false,serial:0,
            #[cfg(feature="visual-checks")]
            copies:vec![],
            #[cfg(feature="visual-checks")]
            targets:Default::default()}
    }

    fn retire(&mut self){
        if let Some(current)=self.checking.take(){current.store(true,Ordering::Release);}
        self.serial+=1;
        self.pending=false;
        self.report=None;
        self.filtered=Selection::default();
        self.scroll=UniformListScrollHandle::new();
        self.query.clear();
        self.focus=Control::Close;
        self.overview = UniformListScrollHandle::new();
        self.keyboard = false;
        self.all_selected = false;
        self.plain=false;
        self.copied=false;
        self.missing_output=false;
        #[cfg(feature="visual-checks")]
        {
            self.copies.clear();
            self.targets.borrow_mut().clear();
        }
    }

    fn textarea(&self) -> bool {
        self.plain && (1..=VIRTUAL_LIMIT).contains(&self.filtered.lines.len())
    }

    fn has_next(&self)->bool{
        self.report.as_ref().is_some_and(|r|!r.cancelled && r.next.is_some())
    }

    fn controls(&self, transfer_locked: bool)->Vec<Control>{
        use Control::*;
        let mut controls=vec![Dismiss,Search];
        if self.report.as_ref().is_some_and(|r|!r.entries.is_empty()){
            controls.extend([Format,Copy]);
            if !self.filtered.rows.is_empty() { controls.push(Rows); }
        }
        controls.push(Close);
        if self.has_next() && self.checking.is_none() && !transfer_locked {controls.push(Continue);}
        controls
    }
}

impl Drop for Results{
    fn drop(&mut self){
        if let Some(current)=self.checking.take(){current.store(true,Ordering::Release);}
    }
}

impl Desk{
    pub(crate) fn result_open(&self)->bool{
        matches!(self.menu,Menu::OrgDone|Menu::ArchiveDone|Menu::MetaDone|Menu::ArtDone|Menu::OptimizeLog(_)|Menu::EpubLog)
    }

    pub(crate) fn begin_result(&mut self,w:&mut Window,cx:&mut Context<Self>){
        let report=match self.menu{
            Menu::OrgDone=>self.organizer_report(),
            Menu::ArchiveDone=>self.renamer_report(),
            Menu::MetaDone=>self.metadata_report(),
            Menu::ArtDone=>self.cover_report(),
            Menu::OptimizeLog(errors)=>self.optimizer_log_report(errors),
            Menu::EpubLog=>self.compact_report(),
            _=>return,
        };
        let Some(report)=report else{self.menu=Menu::None;self.focus.focus(w,cx);return;};
        if matches!(self.menu, Menu::OrgDone | Menu::ArchiveDone) && !report.cancelled {
            let [saved, skipped, failed] = report.counts();
            if failed > 0 {
                self.message(report.issue_summary(), cx);
            } else {
                self.message(interface::translated!("작업 완료! (성공: {}건 / 스킵: {}건 / 오류: {}건)", saved, skipped, failed), cx);
            }
        }
        self.install_result(report,w,cx);
    }

    fn install_result(&mut self,report:Report,w:&mut Window,cx:&mut Context<Self>){
        let panel=&mut self.work.results;
        panel.retire();
        panel.input.update(cx,|input,cx|input.reset(w,cx));
        panel.filtered=Selection::new(&report.entries,"",false);
        panel.report=Some(report);
        panel.keyboard = w.last_input_was_keyboard();
        self.focus.focus(w,cx);
        cx.notify();
    }

    pub(in crate::work) fn optimization_results_scroll(&self) -> ScrollHandle {
        self.work.results.overview.0.borrow().base_handle.clone()
    }

    pub(crate) fn result_waiting(&self)->bool{
        let p=&self.work.results;
        self.result_open() && (p.pending || p.checking.is_some())
    }

    fn filter_results(&mut self,cx:&mut Context<Self>){
        let panel=&mut self.work.results;
        let Some(report)=&panel.report else{return;};
        let items=report.entries.clone();
        let plain=panel.plain;
        let query=panel.query.clone();
        panel.serial+=1;
        let serial=panel.serial;
        panel.pending=true;
        panel.all_selected = false;
        let delay=!query.is_empty() && items.len()>2000;
        cx.spawn(async move|weak,cx|{
            if delay{
                cx.background_executor().timer(Duration::from_millis(70)).await;
                if !weak.read_with(cx,|s,_|s.result_open() && s.work.results.serial==serial).unwrap_or(false){return;}
            }
            let results=cx.background_spawn(async move{Selection::new(&items,&query,plain)}).await;
            let _=weak.update(cx,|s,cx|{
                if !s.result_open(){return;}
                let p=&mut s.work.results;
                if p.serial!=serial{return;}
                p.filtered=results;
                p.pending=false;
                p.scroll=UniformListScrollHandle::new();
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    fn focus_result(&mut self,control:Control,w:&mut Window,cx:&mut Context<Self>){
        let panel=&mut self.work.results;
        panel.focus=control;
        panel.keyboard = w.last_input_was_keyboard();
        // A read-only textarea restores its selection on focus. VirtualLog clears it on blur.
        if control != Control::Rows && !panel.textarea() { panel.all_selected = false; }
        if control==Control::Search{panel.input.focus_handle(cx).focus(w,cx);}
        else{self.focus.focus(w,cx);}
        cx.notify();
    }

    fn close_result(&mut self,w:&mut Window,cx:&mut Context<Self>){
        let result = self.menu;
        self.work.results.retire();
        self.menu=Menu::None;
        self.focus.focus(w,cx);
        match result {
            Menu::MetaDone | Menu::OrgDone | Menu::ArchiveDone
                if matches!(self.work.tab, Tab::Metadata | Tab::Organizer | Tab::Renamer) => {
                self.work.after_queue.focus(w, cx);
            }
            Menu::ArtDone => self.focus_tool_control("cover-report".into(), w, cx),
            Menu::EpubLog => self.return_from_epub_result(w, cx),
            _ => {}
        }
        cx.notify();
    }

    fn copy_log(&mut self,text:String,cx:&mut Context<Self>){
        if text.is_empty(){return;}
        if !self.automated{
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }else{
            #[cfg(feature="visual-checks")]
            self.work.results.copies.push(text.lines().count());
        }
        cx.notify();
    }

    fn activate_result(&mut self,control:Control,w:&mut Window,cx:&mut Context<Self>){
        if !self.result_open(){return;}
        self.focus_result(control,w,cx);
        match control{
            Control::Close|Control::Dismiss=>self.close_result(w,cx),
            Control::Copy=>if let Some(report)=&self.work.results.report{
                self.copy_log(full_text(report.entries.iter()),cx);
                self.work.results.copied = true;
            }
            Control::Format=>{
                self.work.results.plain = !self.work.results.plain;
                self.filter_results(cx);
            }
            Control::Continue=>self.result_continue(w,cx),
            Control::Rows|Control::Search|Control::Dialog=>{}
        }
    }

    pub(in crate::work) fn result_continue(&mut self,w:&mut Window,cx:&mut Context<Self>){
        let origin=self.menu;
        if !self.result_open() || self.transfer_locked(){return;}
        let panel=&mut self.work.results;
        if panel.checking.is_some() || !panel.has_next(){return;}
        let Some((target,paths))=panel.report.as_ref().and_then(|r|r.next.clone()) else{return;};
        let check=Arc::new(AtomicBool::new(false));
        panel.checking=Some(check.clone());
        panel.missing_output=false;
        self.focus_result(Control::Dialog,w,cx);
        let flag=check.clone();
        let worker=cx.background_spawn(async move{existing(paths,&flag)});
        cx.spawn_in(w,async move|weak,cx|{
            let files=worker.await;
            let _=weak.update_in(cx,|s,w,cx|{
                let panel=&mut s.work.results;
                if s.menu!=origin || panel.checking.take_if(|v|Arc::ptr_eq(v,&check)).is_none(){return;}
                if files.is_empty(){
                    panel.missing_output=true;
                    cx.notify();
                    return;
                }
                if s.transfer_locked(){cx.notify();return;}
                s.close_result(w,cx);
                if origin==Menu::OrgDone{s.retire_organizer_result();}
                if origin==Menu::ArchiveDone{s.retire_renamer_result();}
                s.add_work(target,files,true,w,cx);
            });
        }).detach();
    }

    pub(crate) fn select_result_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.work.results.all_selected = false;
        self.focus_result(Control::Rows, w, cx);
    }

    pub(crate) fn result_keys(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>){
        use Control::*;
        let p=&self.work.results;
        let input=p.input.focus_handle(cx).is_focused(w);
        if event.prefer_character_input || (input && p.input.read(cx).marked_range.is_some()){return;}
        let key=event.keystroke.key.as_str();
        let mods=event.keystroke.modifiers;
        let cmd=mods.platform || mods.control;
        let focus=p.focus;
        if cmd && key=="f"{
            self.focus_result(Search,w,cx);
            self.work.results.input.update(cx, |v, cx| v.highlight_all(w, cx));
        }else if cmd && key=="a" && focus==Rows && !input {
            self.passages.clear();
            self.work.results.all_selected = true;
            cx.notify();
        }else if cmd && key=="c" && !input && focus==Rows && p.all_selected{
            if let Some(r)=&p.report && !p.pending{
                self.copy_log(full_text(p.filtered.rows.iter().map(|&i|&r.entries[i])),cx);
            }
        }else if cmd || mods.alt{return;}
        else{
            match key{
                "escape" if !event.is_held=>self.close_result(w,cx),
                "tab"=>{
                    let controls=p.controls(self.transfer_locked());
                    let index = controls.iter().position(|&item| item == focus);
                    let next = if mods.shift {
                        index.unwrap_or(0).checked_sub(1).unwrap_or(controls.len() - 1)
                    } else {
                        index.map_or(0, |i| (i + 1) % controls.len())
                    };
                    self.focus_result(controls[next], w, cx);
                }
                "enter" if input => {}
                "enter"|"space" if !input && !matches!(focus, Rows | Dialog)=>{
                    if !event.is_held{self.activate_result(focus,w,cx);}
                }
                "home" | "end" | "up" | "down" | "pageup" | "pagedown" | "space" | "left" | "right"
                    if focus == Rows && !input && !p.filtered.rows.is_empty() => {
                    let handle = self.result_scroll();
                    if matches!(key, "left" | "right") {
                        crate::style::scroll::horizontal(&handle, key, w, cx);
                    } else {
                        crate::style::scroll::vertical(&handle, crate::style::scroll::page_key(key, mods.shift), w, cx);
                    }
                }
                _=>return,
            }
        }
        cx.stop_propagation();
        cx.notify();
    }
}
