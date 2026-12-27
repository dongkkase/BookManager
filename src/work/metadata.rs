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
    start:String,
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
    filter:Entity<TextInput>,
    picks:lookup::Options,
    lookup:lookup::Search,
    explorer:discovery::Explorer,
    covers:covers::Covers,
    picking:Option<(Key,bool)>,
    editing:Option<Edit>,
    apply_empty:bool,
    section:usize,
    scroll:ScrollHandle,
    tree_focus: FocusHandle,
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
        let filter=cx.new(|cx|TextInput::new("검색 또는 직접 입력",cx));
        cx.observe(&field,|s,_,cx|{s.flush_metadata(cx);}).detach();
        cx.observe(&filter,|s,_,cx|{
            if s.menu==Menu::MetaPick {
                s.work.metadata.picks.focus(0);
                cx.notify();
            }
        }).detach();
        Self{tree:Default::default(),bound:None,field,query,filter,picks:Default::default(),lookup:Default::default(),explorer:Default::default(),covers:Default::default(),
            picking:None,editing:None,apply_empty:false,section:0,scroll:Default::default(),result:None,
            tree_focus: cx.focus_handle().tab_stop(true), action_scroll: Default::default(),
            bottom_scroll: Default::default(), tab_scroll: Default::default(), travel: None }
    }

    pub(super) fn changed(&mut self) {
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
    fn metadata_active(&self)->Option<&Source> {
        let q=&self.work.queues[2];
        q.active.and_then(|i|q.files.get(i)).filter(|f|f.meta.is_some())
    }

    pub(super) fn metadata_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.work_busy() {return;}
        self.discovery_tick(w,cx);
        self.metadata_artwork_tick(w,cx);
        if self.work.metadata.editing.is_some() && !self.work.metadata.field.focus_handle(cx).is_focused(w) {
            self.finish_metadata_input(w, cx);
        }
        self.update_metadata_scroll(w, cx);
        let state=&mut self.work.metadata;
        if self.work.tab!=Tab::Metadata {
            state.editing=None;
            state.lookup.cancel();
            return;
        }
        let q=&mut self.work.queues[2];
        if state.tree.invalid || state.tree.len!=q.files.len() {state.tree.build(q);}
        let current=q.active.and_then(|i|q.files.get(i));
        if self.menu == Menu::MetaPick && let (Some(file), Some((key,bulk))) = (current,state.picking) {
            let value = get(file.values(bulk),key);
            state.picks.update(key, &state.filter.read(cx).content, value);
        }
        if state.bound.as_ref()!=current.map(|v|&v.path) {
            state.editing=None;
            state.lookup.cancel();
            state.scroll=ScrollHandle::new();
            state.travel = None;
            state.section=0;
            state.bound=current.map(|f|f.path.clone());
            let value=current.map(|file|{
                let series=get(&file.fields,"series");
                if series.is_empty() {get(&file.fields,"title")} else {series}
            }).unwrap_or_default();
            // A folder selection clears the document, not the search.
            if let Some(i) = q.active {
                state.query.update(cx, |f,cx| f.set(value,w,cx));
                state.tree.show(i);
            }
        }
    }

    fn finish_metadata_input(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.work.metadata.editing.is_none() { return; }
        if self.work.metadata.field.read(cx).marked_range.is_some() { return; }
        self.update_draft(false, w, cx);
        self.flush_metadata(cx);
        self.work.metadata.editing = None;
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
        let edit=Edit{key,bulk,path:file.path.clone(),start:start.clone(),rows};
        let state=&mut self.work.metadata;
        state.editing=Some(edit);
        state.field.update(cx,|input,cx|{
            input.lines(rows,cx);
            input.set(&start,w,cx);
        });
        state.field.focus_handle(cx).focus(w,cx);
        cx.notify();
    }
}
