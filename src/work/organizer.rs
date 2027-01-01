//! Archive structure organizer. Each checked source can yield multiple volumes.
use super::*;
mod names;
mod layout;
mod engine;
#[cfg(test)]
mod tests;
mod plan;

pub(super) use plan::{Plan,analyze};

mod actions;
mod tree;
mod panel;
mod dialogs;

use layout::{Layout,Output};

pub(super) struct Editor {
    pub layout:Layout,
    #[cfg(feature = "visual-checks")]
    list_probe: std::rc::Rc<std::cell::RefCell<panel::ListProbe>>,
    input:Entity<TextInput>,
    path_edit: Option<(usize, String)>,
    tree_focus: FocusHandle,
    folded_scroll: Option<(f32, f32)>,
    group:Option<usize>,
    format:String,
    flatten:bool,
    legacy_cbr: bool,
    seen:u64,
    checking:Option<Arc<AtomicBool>>,
    outputs:HashMap<(usize,usize),Output>,
    conflicts:Vec<layout::Conflict>,
    error:Option<String>,
    result: Option<(engine::Completion, Vec<PathBuf>)>,
    area:Option<tree::Area>,
}

impl Editor {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        let input = cx.new(|cx| TextInput::folder_field("", cx));
        cx.observe(&input, |_,_,cx| cx.notify()).detach();
        Self{layout:Default::default(),input, tree_focus: cx.focus_handle().tab_stop(true), folded_scroll: None,
            #[cfg(feature = "visual-checks")]
            list_probe: Default::default(),
            path_edit: None,group:None,format:String::new(),flatten:false,legacy_cbr:false,seen:0,checking:None,outputs:HashMap::new(),
            conflicts:Vec::new(),error:None,result:None,area:None}
    }

    pub(super) fn invalidate(&mut self) {
        if let Some(cancel)=self.checking.take() {cancel.store(true,Ordering::Relaxed);}
        self.outputs.clear();
        self.conflicts.clear();
        self.error=None;
        self.format.clear();
    }

    pub(super) fn waiting(&self)->bool {self.checking.is_some()}

    fn ready(&self)->bool {!self.waiting() && self.error.is_none() && !self.outputs.is_empty()}
}

impl Desk {
    pub(super) fn organizer_tick(&mut self,w:&Window,cx:&mut Context<Self>) {
        if self.work.tab!=Tab::Organizer {
            let state=&mut self.work.organizer;
            state.area=None;
            state.path_edit = None;
            if state.waiting() {state.invalidate();}
            return;
        }
        if self.work_busy() {return;}
        let state=&mut self.work.organizer;
        let q=&mut self.work.queues[0];
        let format=&self.work.rename.opts.format;
        if format != "cbr" { state.legacy_cbr = false; }
        let flatten = self.work.rename.opts.flatten;
        if state.layout.invalid || state.layout.len!=q.files.len() || state.flatten != flatten {
            for file in &mut q.files { file.org.select_flatten(flatten); }
            q.totals.set(None);
            state.flatten = flatten;
            state.layout.rebuild(q,false);
            state.folded_scroll = None;
            state.path_edit = None;
            state.area=None;
            state.invalidate();
        }
        if let Some((g,previous)) = &mut state.path_edit {
            let input = state.input.read(cx);
            if input.marked_range.is_none() && input.content.as_ref() != previous.as_str() {
                *previous = input.content.to_string();
                for &index in &state.layout.groups[*g].files {
                    let target = &mut q.files[index].org;
                    target.target = PathBuf::from(previous.trim());
                    target.manual = true;
                }
                state.invalidate();
            }
            if !state.input.focus_handle(cx).is_focused(w) { state.path_edit = None; }
        }
        if &state.format==format && state.seen==q.revision {return;}
        state.invalidate();
        state.format.clone_from(format);
        state.seen=q.revision;
        if q.checked==0 {return;}
        let wanted=layout::desired(&q.files,format);
        let positions = state.layout.file_positions();
        let flag=Arc::new(AtomicBool::new(false));
        state.checking=Some(flag.clone());
        let stop=flag.clone();
        let editing = state.path_edit.is_some();
        let executor = cx.background_executor().clone();
        let future=cx.background_spawn(async move {
            if editing { executor.timer(Duration::from_millis(250)).await; }
            layout::resolve(&wanted, || stop.load(Ordering::Relaxed)).map(|outputs| {
                let conflicts = layout::conflict_order(&wanted, &outputs, &positions);
                (outputs, conflicts)
            })
        });
        cx.spawn(async move |desk,cx|{
            let result=future.await;
            let _=desk.update(cx,|s,cx|{
                let editor=&mut s.work.organizer;
                if !editor.checking.as_ref().is_some_and(|v|Arc::ptr_eq(v,&flag)) {return;}
                editor.checking=None;
                match result {
                    Ok((outputs, conflicts))=>{
                        editor.conflicts = conflicts;
                        editor.outputs=outputs;
                    }
                    Err(err)=>editor.error=Some(err.to_string()),
                }
                cx.notify();
            });
        }).detach();
    }
}

#[cfg(feature="visual-checks")]
impl Desk {
    pub(crate) fn organizer_probe(&self)->[usize;5] {
        let state=&self.work.organizer;
        [state.layout.groups.len(),state.layout.rows.len(),state.layout.selected_count(),state.outputs.len(),state.conflicts.len()]
    }

    pub(crate) fn organizer_selection(&self, w: &Window, cx: &App) -> serde_json::Value {
        let state = &self.work.organizer;
        serde_json::json!({
            "active": state.layout.active(),
            "firstRow": (!state.layout.rows.is_empty()).then(|| state.list_probe.borrow().clone()),
            "preview": state.area.as_ref().and_then(|a| a.preview.as_ref())
                .map(|range| state.layout.rows[range.clone()].iter().filter(|r| r.at.is_some()).count()),
            "proposed": state.layout.rows.iter().filter_map(|row| row.at).take(16)
                .map(|(i,j)| self.work.queues[0].files[i].org.volumes[j].proposed(&self.work.rename.opts.format))
                .collect::<Vec<_>>(),
            "titles": state.layout.rows.iter().filter_map(|row| state.outputs.get(&row.at?))
                .take(16).map(|out| filename(&out.path)).collect::<Vec<_>>(),
            "scroll": f32::from(-self.archive_scroll(19).offset().y),
            "extent": f32::from(self.archive_scroll(19).max_offset().y),
            "tree": state.tree_focus.is_focused(w),
            "path": state.input.focus_handle(cx).is_focused(w),
            "pathSelected": state.input.read(cx).selected_all(),
            "caret": state.input.read(cx).cursor_offset(),
            "rowHover": [
                self.bar_hover.amount(shell::BarButton::Archive("root-row", 0)),
                self.bar_hover.amount(shell::BarButton::Archive("volume-row", 1)),
            ],
            "missingPath": self.work.queues[0].files.iter().any(|f| f.org.target.as_os_str().is_empty()),
        })
    }

    pub(crate) fn organizer_title_point(&self, index: usize) -> Point<Pixels> {
        let layout = &self.work.organizer.layout;
        let m = tree::Metrics::new(self.width, self.height);
        let scroll = self.archive_scroll(19);
        let center = (m.top(layout, index) + m.top(layout, index + 1)) / 2.;
        let y = if layout.rows[index].at.is_none() { center - interface::size(9.) } else { center };
        scroll.bounds().origin + point(px(112.), scroll.offset().y + px(y))
    }

    pub(crate) fn exercise_organizer(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        match op {
            "organize-org-add"=>{
                assert!(runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
                self.work.rename.opts.format="cbz".into();
                self.work.rename.opts.backup=true;
                self.work.rename.opts.flatten=true;
                let folder=profile::root().parent().unwrap().join("books");
                self.receive_work(Tab::Organizer,vec![folder.join("Series.zip"),folder.join("Series 02.zip")],true,w,cx);
            }
            "organize-org-fold"=>{self.organizer_key("left",Default::default(),w,cx);}
            "organize-org-expand"=>{self.organizer_key("right",Default::default(),w,cx);}
            "organize-org-path"=>self.edit_organizer_path(0,w,cx),
            "organize-org-rules"=>self.organizer_rule_menu(Menu::OrgRules,None,w,cx),
            "organize-org-drafts" | "organize-org-remaining" => {
                let rows = &self.work.organizer.layout.rows;
                let start = rows.iter().position(|row| row.at.is_some_and(|(file, volume)| {
                    self.work.queues[0].files[file].path.ends_with("Series.zip") && volume == 0
                })).unwrap();
                let select_pair = op == "organize-org-drafts";
                if select_pair { self.organizer_highlight(start, false, false, w, cx); }
                self.organizer_highlight(start + 1, select_pair, false, w, cx);
                self.organizer_key("r", gpui::Modifiers { shift: true, ..Default::default() }, w, cx);
            }
            "organize-org-assign"=>{
                assert_eq!(self.menu,Menu::Rename);
                self.organizer_sample_names(w,cx);
            }
            "organize-org-run"=>self.run_organizer(w,cx),
            "organize-org-next"=>self.result_continue(w,cx),
            _=>panic!("unknown organizer operation"),
        }
        cx.notify();
    }
}
