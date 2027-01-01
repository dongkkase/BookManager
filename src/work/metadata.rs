//! A checked file participates in "Save all". Series actions are independent
//! of checkboxes. Each file keeps its own editable and batch values.
use super::*;
use crate::{
    publication::{info::Fields,metadata::{self as tags,Media,Key,get}},
    shared::{Shared,metadata::Draft},
};
use unicode_normalization::UnicodeNormalization;

mod rules;
mod tree;
mod lookup;
mod selector;
mod dropdown;
mod discovery;
mod covers;
use crate::publication::artwork::{Candidate,Change};
use crate::providers::{self as api,Provider};
mod actions;
mod panel;
mod layout;
mod tasks;
mod fields;
mod keywords;
mod dialogs;
mod keys;
mod save;
#[cfg(test)]
mod tests;
#[cfg(feature="visual-checks")]
mod probe;

pub(super) fn prepare(batch:&mut Batch,link:Option<&Shared>,p:&Progress)->anyhow::Result<()> {
    let db=link.map(Shared::read).transpose()?;
    let total=batch.items.len();
    let mut size=0usize;
    for (i,mut file) in std::mem::take(&mut batch.items).into_iter().enumerate() {
        anyhow::ensure!(!p.stopped(),"작업 중단");
        p.mark("기존 서재 정보 연결",&filename(&file.path),i,total);
        let inferred=rules::infer(&file,false);
        let raw=std::mem::take(&mut file.fields);
        match Draft::load(db.as_ref(),&file.path,&file.stamp,raw,inferred,p) {
            Ok(draft)=>{
                size+=draft.saved.values().map(String::len).sum::<usize>();
                anyhow::ensure!(size<64<<20,"서지 정보가 많습니다. 나누어 추가하세요.");
                file.fields=draft.saved.clone();
                file.meta=Some(Box::new(draft));
                batch.items.push(file);
            }
            Err(e)=>batch.omitted.push((file.path,e.to_string())),
        }
    }
    anyhow::ensure!(p.finish(),"작업 중단");
    Ok(())
}

#[derive(Clone,PartialEq)]
struct Edit {
    key:Key,
    bulk:bool,
    path:PathBuf,
    rows:usize,
}

#[derive(Clone,Copy,PartialEq)]
enum Action {
    CopyToBatch,ApplyCurrent,ApplySeries,Reset,Field(Key),Infer(Key),
}

pub(super) struct Editor {
    tree:tree::Tree,
    bound:Option<PathBuf>,
    field:Entity<TextInput>,
    query:Entity<TextInput>,
    query_series: String,
    query_title: String,
    dialog_query: Entity<TextInput>,
    search_focus:bool,
    summary: [fields::SummaryHeight; 2],
    field_heights: HashMap<(Key, bool), f32>,
    filter:Entity<TextInput>,
    picks:lookup::Options,
    history:lookup::History,
    lookup:lookup::Search,
    status: String,
    explorer:discovery::Explorer,
    covers:covers::Covers,
    dropdown: Option<dropdown::Dropdown>,
    picking:Option<(Key,bool)>,
    editing:Option<Edit>,
    apply_empty:bool,
    section: Key,
    section_offset: Pixels,
    align_summary: bool,
    scroll:ScrollHandle,
    tree_panel: FocusHandle,
    tree_focus: FocusHandle,
    pub(super) remove_anchor: FocusHandle,
    volume_anchor: FocusHandle,
    cover_anchor: FocusHandle,
    removed_chip: keywords::RemovedChip,
    resume_file: bool,
    action_scroll: ScrollHandle,
    bottom_scroll: ScrollHandle,
    tab_scroll: ScrollHandle,
    pub(super) travel: Option<(Instant, f32, usize)>,
    result:Option<save::Report>,
}

impl Editor {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        let field=cx.new(|cx|TextInput::new("",cx));
        let query=cx.new(|cx|TextInput::new("도서명 검색",cx));
        let dialog_query = cx.new(|cx| TextInput::new("", cx));
        let filter=cx.new(|cx|TextInput::new("검색 또는 직접 입력",cx));
        cx.observe(&field,|s,_,cx|{s.flush_metadata(cx);}).detach();
        cx.observe(&filter,|s,_,cx|{
            if s.menu==Menu::MetaPick && s.work.metadata.picking.is_some() {
                s.update_custom_choice(cx);
                s.work.metadata.picks.focus(0);
                cx.notify();
            }
        }).detach();
        Self{tree:Default::default(),bound:None,field,query,query_series:String::new(),query_title:String::new(),dialog_query,search_focus:false,summary:Default::default(),field_heights:HashMap::new(),filter,picks:Default::default(),lookup:Default::default(),status:String::new(),explorer:Default::default(),covers:Default::default(),dropdown:None,
            history:Default::default(),picking:None,editing:None,apply_empty:false,
            section: "title", section_offset: px(0.), align_summary: false, scroll:Default::default(), result:None,
            remove_anchor: cx.focus_handle(), volume_anchor: cx.focus_handle(), removed_chip: Default::default(), resume_file: false,
            cover_anchor: cx.focus_handle().tab_stop(false),
            tree_panel: cx.focus_handle().tab_stop(true), tree_focus: cx.focus_handle().tab_stop(true), action_scroll: Default::default(),
            bottom_scroll: Default::default(), tab_scroll: Default::default(), travel: None }
    }

    pub(super) fn reset_file_views(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        self.covers.release(w, cx);
        self.tree = tree::Tree::default();
        self.scroll.set_offset(Point::default());
        self.result = None;
        self.travel = None;
    }

    pub(super) fn changed(&mut self) {
        self.status = "완료".into();
        self.tree.invalid=true;
        self.bound=None;
        self.editing=None;
        self.lookup.cancel();
    }

    pub(super) fn waiting(&self)->bool {self.lookup.pending || self.explorer.loading || self.explorer.saving || self.covers.busy()}
}

impl Source {
    fn values(&self,bulk:bool)->&Fields {
        if bulk {&self.meta.as_ref().unwrap().bulk} else {&self.fields}
    }

    fn values_mut(&mut self,bulk:bool)->&mut Fields {
        if bulk {&mut self.meta.as_mut().unwrap().bulk} else {&mut self.fields}
    }

    fn media(&self)->Media {Media::of(&self.path)}
}

impl Desk {
    pub(crate) fn metadata_operation_status(&self) -> &str {
        self.work.metadata.covers.progress().unwrap_or(&self.work.metadata.status)
    }

    fn metadata_active(&self)->Option<&Source> {
        let q=&self.work.queues[2];
        q.active.and_then(|i|q.files.get(i)).filter(|f|f.meta.is_some())
    }

    pub(super) fn metadata_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.work_busy() {return;}
        self.discovery_tick(w,cx);
        self.metadata_artwork_tick(w,cx);
        self.sync_metadata_options(w, cx);
        if self.work.metadata.editing.is_some() && !self.work.metadata.field.focus_handle(cx).is_focused(w) {
            self.finish_metadata_input(w, cx);
        }
        self.update_metadata_scroll(w, cx);
        let input_width = layout::Layout::new(self).input_width();
        self.work.metadata.search_focus = self.menu == Menu::None &&
            (self.work.metadata.query.focus_handle(cx).is_focused(w) || self.keys.metadata_settings_focused(w));
        let state=&mut self.work.metadata;
        if self.work.tab!=Tab::Metadata {
            state.editing=None;
            state.lookup.cancel();
            return;
        }
        let q=&mut self.work.queues[2];
        if state.tree.invalid || state.tree.len!=q.files.len() {state.tree.build(q);}
        let current=q.active.and_then(|i|q.files.get(i));
        if self.menu == Menu::MetaPick {state.refresh_choices(current,cx);}
        let switched = state.bound.as_ref() != current.map(|v| &v.path);
        state.removed_chip.clear_unfocused(w);
        if switched {
            if let Some(menu) = state.dropdown.take() && self.menu == menu.popup.field.menu() {
                self.menu = menu.popup.field.parent();
            }
            state.removed_chip = Default::default();
            state.editing=None;
            state.lookup.cancel();
            // Switching books replaces the editor inside the same scroll area.
            // The group placeholder has its own, non-scrollable form.
            if current.is_none() || state.bound.is_none() {
                state.scroll = ScrollHandle::new();
                state.section = "title";
                state.section_offset = px(0.);
                state.align_summary = false;
            } else {
                state.align_summary = true;
                cx.on_next_frame(w, |_, _, cx| cx.notify());
            }
            state.travel = None;
            state.field_heights.clear();
            state.bound=current.map(|f|f.path.clone());
            if let Some(i) = q.active {
                let before = state.tree.scroll.offset();
                state.tree.show(i);
                if before != state.tree.scroll.offset() {
                    crate::style::scroll::reveal(&state.tree.scroll, before, w, cx);
                }
            }
        }
        if let Some(file) = current {
            // Follow the active book's own Series and Title. A batch draft
            // or a folder selection leaves the user's search text intact.
            let series = get(&file.fields, "series");
            let title = get(&file.fields, "title");
            if switched || state.query_series != series || state.query_title != title {
                series.clone_into(&mut state.query_series);
                title.clone_into(&mut state.query_title);
                let value = discovery::query_for(file);
                if switched || state.query.read(cx).content.as_ref() != value {
                    state.query.update(cx, |f,cx| f.set(&value,w,cx));
                }
            }
            for (i,summary) in state.summary.iter_mut().enumerate() {
                summary.measure(get(file.values(i==1),"summary"),input_width,cx);
            }
            if let Some(edit) = state.editing.as_ref().filter(|edit|keywords::is_tag(edit.key)) {
                let fields = file.values(edit.bulk);
                let empty = get(fields,edit.key).trim().is_empty() &&
                    (!lookup::pairs(file,edit.key) || get(fields,"tags").trim().is_empty());
                let hint = if empty { "입력 후 Enter..." } else { "" };
                if state.field.read(cx).placeholder.as_ref() != hint {
                    state.field.update(cx,|input,cx|{input.placeholder=hint.into();cx.notify();});
                }
            }
            if let Some(edit) = state.editing.as_ref().filter(|edit|edit.rows>1) {
                let height = state.multiline_height(edit.key, edit.bulk);
                state.field.update(cx,|field,cx|field.textarea(height-12.,interface::size(13.)*1.45,cx));
            }
        }
    }

    fn finish_metadata_input(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.work.metadata.editing.is_none() { return; }
        if self.work.metadata.field.read(cx).marked_range.is_some() { return; }
        self.update_draft(false, w, cx);
        self.flush_metadata(cx);
        let queue = &mut self.work.queues[2];
        if let Some(edit) = self.work.metadata.editing.take()
            && let Some(file) = queue.active.and_then(|i| queue.files.get_mut(i)).filter(|v| v.path == edit.path)
            && let Some(value) = rules::blurred_number(file.media(), edit.key, get(file.values(edit.bulk), edit.key))
            && get(file.values(edit.bulk), edit.key) != value {
            file.values_mut(edit.bulk).insert(edit.key, value);
            cx.notify();
        }
    }

    fn flush_metadata(&mut self,cx:&mut Context<Self>) {
        let state=&self.work.metadata;
        let Some(edit)=&state.editing else {return;};
        if keywords::is_tag(edit.key) { return; }
        let input=state.field.read(cx);
        if input.marked_range.is_some() {return;}
        let q=&mut self.work.queues[2];
        if let Some(file)=q.active.and_then(|i|q.files.get_mut(i)).filter(|v|v.path==edit.path) {
            let value=input.content.to_string();
            let fields=file.values_mut(edit.bulk);
            if get(fields,edit.key)!=value {fields.insert(edit.key,value);}
            cx.notify();
        }
    }

    fn edit_metadata(&mut self,key:Key,bulk:bool,rows:usize,w:&mut Window,cx:&mut Context<Self>) {
        self.finish_metadata_input(w, cx);
        let Some(file)=self.metadata_active() else {return;};
        let start = if keywords::is_tag(key) { String::new() } else { get(file.values(bulk),key).to_owned() };
        let numeric = rules::numeric(file.media(), key);
        let edit=Edit{key,bulk,path:file.path.clone(),rows};
        let state=&mut self.work.metadata;
        state.editing=Some(edit);
        state.field.update(cx,|input,cx|{
            input.placeholder = "".into();
            input.set_centered(numeric);
            input.lines(rows,cx);
            if rows > 1 { input.follow_paragraph_caret(&state.scroll); }
            input.set(&start,w,cx);
        });
        state.field.focus_handle(cx).focus(w,cx);
        cx.notify();
    }
}
