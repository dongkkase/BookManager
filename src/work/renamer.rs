//! Internal page order, original filenames and proposed names are separate.
mod options;
mod engine;
mod pages;
mod conflicts;
mod navigation;
use navigation::Field;

pub(crate) use options::{Options,FORMATS,MODES};
pub(super) use pages::Pages;

mod panel;
mod dialogs;
mod actions;

use super::*;
use preview::Target;

#[derive(Clone,PartialEq)]
enum Edit {
    Page{file:usize,row:usize,path:PathBuf,original:Option<String>},
    Start(usize),
    Custom(String),
    Source,
}

pub(super) struct Editor {
    pub opts:Options,
    saved:Options,
    input:Entity<TextInput>,
    editing:Option<Edit>,
    inside:bool,
    tables: [FocusHandle; 2],
    field: Option<Field>,
    show_focus: bool,
    horizontal: [ScrollHandle; 2],
    conflicts: conflicts::Conflicts,
    initialized:bool,
    saving:bool,
    failed:bool,
    legacy_cbr:bool,
    result:Option<engine::ResultSet>,
}

impl Editor {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        let input=cx.new(|cx|TextInput::new("",cx));
        cx.observe(&input,|s,input,cx|{
            let value=input.read(cx);
            if value.marked_range.is_some() {return;}
            let value=value.content.to_string();
            let editor=&mut s.work.rename;
            match &editor.editing {
                Some(Edit::Page{file,row,path,..})=>{
                    if let Some(f)=s.work.queues[1].files.get_mut(*file).filter(|f|f.path==*path)
                        && f.pages.rows.get(*row).is_some_and(|v|!v.deleted) {
                        let generated=f.pages.proposed(*row,f.pages.offset(*row),&f.path,&f.members,&editor.opts);
                        if generated != value {
                            let member = &f.members[f.pages.rows[*row].member].name;
                            editor.conflicts.change(*row, member, &generated, &value, editor.opts.flatten);
                            f.pages.rows[*row].manual = Some(value);
                        }
                    }
                }
                Some(Edit::Custom(_))=>editor.opts.custom=value.chars().take(256).collect(),
                Some(Edit::Start(_))=>if let Ok(n)=value.trim().parse::<usize>() {editor.opts.start=n.min(999999);},
                _=>return,
            }
            cx.notify();
        }).detach();
        Self{opts:Options::default(),saved:Options::default(),input,editing:None,inside:false,
            tables: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)), field: None, show_focus: false,
            horizontal:Default::default(),conflicts:Default::default(),
            initialized:false,saving:false,failed:false,legacy_cbr:false,result:None}
    }

    pub(super) fn clear(&mut self) {
        self.editing=None;
        self.conflicts=Default::default();
        self.horizontal=Default::default();
        self.inside=false;
        self.field=None;
        self.result=None;
    }
}

impl Desk {
    pub(crate) fn backup_originals(&self) -> bool {
        let editor = &self.work.rename;
        if !editor.initialized {
            return self.lib.snapshot.as_ref().and_then(|s| s.display.browse.backup_on).unwrap_or(editor.opts.backup);
        }
        if editor.failed { editor.saved.backup } else { editor.opts.backup }
    }

    pub(crate) fn archive_preferences_pending(&self)->bool {
        let e=&self.work.rename;
        self.lib.shared.is_some() && !self.automated && (e.saving || (!e.failed && e.opts!=e.saved))
    }

    pub(crate) fn apply_archive_preferences(&mut self,options:&Options) {
        let e=&mut self.work.rename;
        if e.saving || e.editing.is_some(){return;}
        e.opts=options.clone();
        e.saved=options.clone();
        e.initialized=true;
        e.failed=false;
    }

    pub(crate) fn restore_archive_options(&mut self) {
        let state=&mut self.work.rename;
        if let Some(snap)=&self.lib.snapshot && (!state.initialized || state.opts==state.saved || state.failed) {
            state.saved=snap.display.browse.archive_actions.clone();
            state.opts=state.saved.clone();
            state.initialized=true;
            state.failed=false;
        }
    }

    fn save_archive_options(&mut self,cx:&mut Context<Self>) {
        let editor=&mut self.work.rename;
        if self.automated || editor.failed || editor.saving || editor.saved==editor.opts {return;}
        let Some(link)=self.lib.shared.clone() else {return;};
        editor.saving=true;
        cx.spawn(async move |desk,cx|{
            cx.background_executor().timer(Duration::from_millis(260)).await;
            let Ok((old,next))=desk.read_with(cx,|s,_|(s.work.rename.saved.clone(),s.work.rename.opts.clone())) else {return;};
            let updated=cx.background_spawn(async move {
                if old==next || link.archive_settings(&old,&next).is_ok() {Some(next)} else {None}
            }).await;
            let _=desk.update(cx,|s,cx|{
                let state=&mut s.work.rename;
                state.saving=false;
                if let Some(saved)=updated {state.saved=saved;}
                else {
                    state.failed=true;
                    s.message("압축 설정을 저장하지 못했습니다. 다른 창의 변경을 확인하고 새로 고침하세요.",cx);
                }
                cx.notify();
            });
        }).detach();
    }

    pub(crate) fn work_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if !self.pending {self.save_archive_options(cx);}
        self.organizer_tick(w,cx);
        self.metadata_tick(w,cx);
        self.tool_tick(w,cx);
        self.picture_tick(w,cx);
        self.sharing_tick(w,cx);
        let editing=&mut self.work.rename;
        editing.update_focus(w);
        if editing.editing.is_some() && !editing.input.focus_handle(cx).is_focused(w)
            && !(self.menu==Menu::ArchiveName && editing.editing==Some(Edit::Source)) {
            editing.editing=None;
        }
        if self.work.tab!=Tab::Renamer || self.work_busy() {
            self.clear_previews(w,cx);
            return;
        }
        let queue=&self.work.queues[1];
        let Some(f)=queue.active.and_then(|i|queue.files.get(i)) else {self.clear_previews(w,cx);return;};
        let request=|m:usize|Target{path:f.path.clone(),stamp:f.stamp.clone(),index:f.members[m].index};
        let cover=f.members.get(f.pages.cover).map(|_|request(f.pages.cover));
        let active=f.pages.rows.get(f.pages.active).map(|r|request(r.member));
        self.work_preview(0,cover,w,cx);
        self.work_preview(1,active,w,cx);
    }

    fn start_edit(&mut self,edit:Edit,value:&str,w:&mut Window,cx:&mut Context<Self>) {
        let state=&mut self.work.rename;
        let select=matches!(edit,Edit::Page{..});
        let limit = matches!(edit, Edit::Start(_)).then_some(999999);
        let custom = matches!(edit, Edit::Custom(_));
        state.editing=Some(edit);
        state.input.update(cx, |f, cx| {
            f.set_integer_limit(limit);
            f.placeholder = if custom { interface::tr("사용자 정의") } else { "" }.to_owned().into();
            f.select_name(value, !select, w, cx);
        });
        state.input.focus_handle(cx).focus(w,cx);
        cx.notify();
    }

    fn place_renamer_caret(&self, w: &mut Window, cx: &mut Context<Self>) {
        if !w.last_input_was_keyboard() && self.work.rename.input.focus_handle(cx).is_focused(w) {
            self.work.rename.input.update(cx, |input, cx| input.activate_at(w.mouse_position(), w, cx));
        }
    }

    fn focus_custom_pattern(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let value = self.work.rename.opts.custom.clone();
        self.start_edit(Edit::Custom(value.clone()), &value, w, cx);
    }

    fn edit_page(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        self.focus_page(i,w,cx);
        let q=&self.work.queues[1];
        let Some(file)=q.active else {return;};
        let f=&q.files[file];
        let Some(row)=f.pages.rows.get(i).filter(|row|!row.deleted) else {return;};
        let name=f.pages.proposed(i,f.pages.offset(i),&f.path,&f.members,&self.work.rename.opts);
        self.start_edit(Edit::Page{file,row:i,path:f.path.clone(),original:row.manual.clone()},&name,w,cx);
    }

    fn focus_source(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        self.work.queues[1].activate(i);
        if self.work.queues[1].active.is_none() {
            self.work.rename.clear();
            self.focus.focus(w,cx);
        } else { self.focus_renamer_table(false, w, cx); }
        cx.notify();
    }

    fn focus_page(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        let q=&mut self.work.queues[1];
        let Some(f)=q.active.and_then(|v|q.files.get_mut(v)) else {return;};
        if i>=f.pages.rows.len() {return;}
        f.pages.active=i;
        q.detail.scroll_to_item(i, ScrollStrategy::Nearest);
        self.focus_renamer_table(true, w, cx);
    }

    fn toggle_page_checkbox(&mut self, row: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.focus_page(row, w, cx);
        self.work.rename.field = Some(Field::Delete);
        self.activate_renamer_field(Field::Delete, w, cx);
    }

    fn move_page(&mut self,from:usize,to:usize,w:&mut Window,cx:&mut Context<Self>) {
        let q=&mut self.work.queues[1];
        if let Some(f)=q.active.and_then(|v|q.files.get_mut(v)) {
            f.pages.move_to(from,to,&f.members);
            q.revision += 1;
            self.focus_page(to,w,cx);
        }
    }

    fn remove_source(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        let q=&mut self.work.queues[1];
        if i>=q.files.len() {return;}
        let active=q.active.unwrap_or_default();
        if q.files.remove(i).checked {q.checked-=1;}
        q.revision += 1;
        q.active=None;
        let next=(active-usize::from(active>i)).min(q.files.len().saturating_sub(1));
        self.focus_source(next,w,cx);
    }

    pub(crate) fn archive_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        let cmd = mods.control || mods.platform;
        if self.menu==Menu::ArchiveName {
            if self.work.rename.input.read(cx).marked_range.is_some() {return true;}
            if key=="enter" && self.work.rename.input.focus_handle(cx).is_focused(w) {
                w.prevent_default();
                cx.stop_propagation();
                self.rename_archive(w,cx);
            } else if key=="escape" {self.cancel_archive_name(w,cx);}
            return true;
        }
        if self.menu==Menu::ArchiveConfirm && key=="enter" {self.run_renamer(w,cx);return true;}
        let state=&mut self.work.rename;
        if let Some(edit)=state.editing.clone() && state.input.focus_handle(cx).is_focused(w) {
            if state.input.read(cx).marked_range.is_some() {return true;}
            if matches!(edit, Edit::Start(_)) && !cmd && !mods.alt && matches!(key, "up" | "down") {
                cx.stop_propagation();
                w.prevent_default();
                let value = state.opts.start;
                let next = if key == "up" { (value + 1).min(999999) } else { value.saturating_sub(1) };
                if value != next {
                    state.input.update(cx, |field, cx| field.set(&next.to_string(), w, cx));
                }
                return true;
            }
            if matches!(key,"escape"|"enter") {
                w.prevent_default();
                cx.stop_propagation();
                let page_input = matches!(edit, Edit::Page { .. });
                state.editing=None;
                self.focus.focus(w,cx);
                if key=="escape" {
                    match edit {
                        Edit::Page{file,row,path,original}=>{
                            if let Some(f)=self.work.queues[1].files.get_mut(file).filter(|f|f.path==path)
                                && let Some(page)=f.pages.rows.get_mut(row) {
                                page.manual=original;
                                self.work.queues[1].revision += 1;
                            }
                        }
                        Edit::Custom(v)=>state.opts.custom=v,
                        Edit::Start(n)=>state.opts.start=n,
                        Edit::Source=>{}
                    }
                }
                if page_input { self.focus_renamer_table(true, w, cx); }
                cx.notify();
            }
            return true;
        }
        if self.menu!=Menu::None || self.work.tab!=Tab::Renamer {return false;}
        let queue=&mut self.work.queues[1];
        let Some(index)=queue.active else {return false;};
        if cmd && key=="enter" {return true;}
        if self.keys.focused(w) { return true; }
        if let Some(field) = state.field && matches!(key, "space" | "enter") {
            cx.stop_propagation();
            let checkbox = matches!(field, Field::Check | Field::Optimize | Field::Strip | Field::Delete);
            if !event.is_held && (!checkbox || key == "space") { self.activate_renamer_field(field, w, cx); }
            return true;
        }
        if !state.tables[usize::from(state.inside)].is_focused(w) { return false; }
        if event.is_held && matches!(key,"backspace"|"delete"|"space") { return true; }
        if !state.inside {
            if matches!(key,"backspace"|"delete") {self.remove_source(index,w,cx);return true;}
            if key=="f2" {self.edit_source(w,cx);return true;}
            if matches!(key, "up" | "down" | "home" | "end" | "pageup" | "pagedown") {
                state.field = None;
                self.work_keys(1, key, cmd, w, cx);
                return true;
            }
            return false;
        }
        let pages=&mut queue.files[index].pages;
        let active=pages.active;
        let last=pages.rows.len().saturating_sub(1);
        let next=match key {
            "up"=>active.saturating_sub(1),
            "down"=>(active+1).min(last),
            "home"=>0,
            "end"=>last,
            "pageup"=>active.saturating_sub(7),
            "pagedown"=>(active+7).min(last),
            "enter"|"f2"=>{self.edit_page(active,w,cx);return true;}
            "escape"=>{self.focus_source(index,w,cx);return true;}
            // Only the per-page checkbox marks a page for deletion. Table navigation never reorders it.
            "space" | "delete" | "backspace" => return true,
            _=>return false,
        };
        self.focus_page(next, w, cx);
        true
    }
}

#[cfg(feature="visual-checks")]
impl Desk {
    pub(crate) fn renamer_selection(&self, w: &Window, cx: &App) -> serde_json::Value {
        let editor = &self.work.rename;
        let q = &self.work.queues[1];
        let Some(file) = q.active.and_then(|i| q.files.get(i)) else { return serde_json::Value::Null; };
        let names = file.pages.rows.iter().take(4).enumerate().map(|(i, _)| {
            file.pages.proposed(i, file.pages.offset(i), &file.path, &file.members, &editor.opts)
        }).collect::<Vec<_>>();
        serde_json::json!({
            "active": q.active, "row": file.pages.active, "inside": editor.inside,
            "table": editor.tables.iter().position(|h| h.is_focused(w)),
            "field": editor.field.map(|f| format!("{f:?}")),
            "names": names, "editing": editor.input.focus_handle(cx).is_focused(w),
            "caret": editor.input.read(cx).cursor_offset(), "selectedAll": editor.input.read(cx).selected_all(),
            "confirmed": [file.checked, file.pages.optimize, file.pages.strip],
            "currentPage": file.pages.rows.get(file.pages.active).map(|page| &file.members[page.member].name),
            "order": file.pages.rows.iter().take(4).map(|page| &file.members[page.member].name).collect::<Vec<_>>(),
            "conflicts": editor.conflicts.rows.len(), "start": editor.opts.start,
            "scroll": ([20,21].map(|index| {
                let s = self.archive_scroll(index);
                [f32::from(s.bounds().size.width), f32::from(s.bounds().size.height), f32::from(s.max_offset().y), f32::from(-s.offset().y)]
            })),
            "horizontal": editor.horizontal.each_ref().map(|h| f32::from(h.max_offset().x)),
        })
    }

    pub(crate) fn archive_cell_center(&self, target: &str) -> Point<Pixels> {
        let scroll = self.archive_scroll(if target.starts_with("page-") { 21 } else { 20 });
        let frame = scroll.bounds();
        let (column, row) = match target {
            "page-name" => (0.50, 0.5),
            "page-delete" => (0.045, 0.5),
            "page-first" => (0.2, 0.5),
            "page-next" => (0.2, 1.5),
            "file-next" => (0.2, 1.5),
            "file-menu" => (0.104, 0.5),
            "file-opt" => (0.75, 0.5),
            "file-mark" => (0.017, 0.5),
            "file-remove-over" => (0.955, 0.5),
            _ => unreachable!(),
        };
        let height = panel::row_height(self.width <= 1200. || self.height <= 810.);
        frame.origin + point(frame.size.width * column, px(row * height))
    }

    pub(super) fn probe_forward(&self)->Option<usize>{
        self.work.rename.result.as_ref().map(|r|r.forward_count(self.pass_skipped()))
    }

    pub(crate) fn exercise_renamer(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        match op {
            "organize-ren-duplicate" => {
                assert!(self.lib.shared.is_none() && self.lib.snapshot.is_none());
                assert!(matches!(self.work.rename.editing, Some(Edit::Page { row: 0, .. })));
                let q = &self.work.queues[1];
                let f = &q.files[q.active.unwrap()];
                let value = f.pages.proposed(1, 1, &f.path, &f.members, &self.work.rename.opts);
                self.work.rename.input.update(cx, |field, cx| field.set(&value, w, cx));
            }
            "organize-ren-add"=>{
                assert!(runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
                let path=profile::root().parent().unwrap().join("books/Pages.cbz");
                self.receive_work(Tab::Renamer,vec![path],true,w,cx);
            }
            "organize-ren-pattern"=>self.pop(Menu::ArchivePattern,w,cx),
            "organize-ren-source"=>self.pop(Menu::ArchiveSource,w,cx),
            "organize-ren-name"=>{
                assert!(runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
                assert_eq!(self.menu,Menu::ArchiveSource);
                self.edit_source(w,cx);
            }
            "organize-ren-set"|"organize-ren-revert"=>{
                assert_eq!(self.menu,Menu::ArchiveName);
                self.work.rename.opts.pattern=2;
                self.work.rename.opts.keep=false;
                let name=if op.ends_with("set") {"Next Volume.cbz"} else {"Pages.cbz"};
                self.work.rename.input.update(cx,|f,cx|f.set(name,w,cx));
            }
            "organize-ren-sync"=>{
                let q=&self.work.queues[1];
                let active=&q.files[q.active.unwrap()];
                assert!(active.path.ends_with("Next Volume.cbz") && active.checked);
                let opts=&self.work.rename.opts;
                let proposed=active.pages.proposed(0,0,&active.path,&active.members,opts);
                assert!(proposed.starts_with("Next_Volume_"));
                self.reload_archive(w,cx);
            }
            "organize-ren-edit"=>{
                self.work.rename.opts.pattern=1;
                self.work.rename.opts.start=1;
                self.work.rename.opts.flatten=true;
                self.work.rename.opts.backup=true;
                self.work.rename.opts.format="zip".into();
                self.move_page(1,0,w,cx);
                self.edit_page(1,w,cx);
                self.work.rename.input.update(cx,|f,cx|f.set("Second.png",w,cx));
            }
            "organize-ren-delete"=>{
                let file=&mut self.work.queues[1].files[0];
                assert_eq!(file.pages.rows[1].manual.as_deref(),Some("Second.png"));
                self.toggle_page_checkbox(2, w, cx);
            }
            "organize-ren-cbr"=>{
                assert!(runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
                let opts=&mut self.work.rename.opts;
                opts.format="cbr".into();
                opts.keep=true;
                opts.flatten=false;
                self.confirm_renamer(w,cx);
                assert!(!self.work.rename.legacy_cbr);
            }
            "organize-ren-compat"=>{
                assert_eq!(self.menu,Menu::ArchiveConfirm);
                self.work.rename.legacy_cbr=true;
            }
            "organize-ren-run"=>self.confirm_renamer(w,cx),
            "organize-ren-next"=>self.result_continue(w,cx),
            _=>panic!("unknown internal page probe"),
        }
        cx.notify();
    }
}
