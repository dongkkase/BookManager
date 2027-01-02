use super::*;
use crate::{
    publication::{artwork::{self,Candidate},metadata::Media},
    shared::metadata::artwork::{Method,Options,Request,Choices},
    providers::{self as api,Provider},
    work::images::{Artwork, Book, Gallery, Input},
};
use anyhow::{Context as _,Result,ensure};

fn filename_preview_label() -> &'static str {
    ["파일명 변경 미리보기", "Filename change preview", "ファイル名の変更プレビュー"][interface::current()]
}

mod preview;
use crate::work::arrival;
mod transfer;
pub(super) mod web;
mod search;
mod preferences;
mod group;
mod table;
mod comparison;
mod gallery;
mod options;
mod help;
mod panel;
mod save;
mod dialogs;
mod keys;
#[cfg(feature="visual-checks")]
mod probe;
use group::{Groups,Row};
use preview::Preview;
use options::Origin;

// Prepare the cover workspace's read-only page list off the UI thread, in
// the same order used by the comic writer. Other tools keep all members.
pub(super) fn prepare_cover(file: &mut Source) {
    if Media::of(&file.path) != Media::Comic { return; }
    file.members.retain(|m| artwork::comic::page_name(&m.name));
    let mut keyed = file.members.drain(..).map(|m| (leaf::comic::order_key(&m.name), m)).collect::<Vec<_>>();
    keyed.sort_by(|a, b| leaf::comic::order(&a.0, &b.0));
    file.members.extend(keyed.into_iter().map(|(_, m)| m));
}

#[derive(Clone,PartialEq,Eq,Hash,Debug)]
enum Scope {
    File(PathBuf),
    Group(PathBuf),
}

impl Scope {
    fn for_book(path:&Path,group:bool)->Self {
        if group {Self::Group(path.parent().unwrap_or(path).to_owned())} else {Self::File(path.to_owned())}
    }
}

pub(super) struct Editor {
    groups:Groups,
    anchors: arrival::Anchors,
    panel_height: std::rc::Rc<std::cell::Cell<f32>>,
    table_chrome: std::rc::Rc<std::cell::Cell<f32>>,
    body: ScrollHandle,
    table: ScrollHandle,
    sources: ScrollHandle,
    gallery_scroll: ScrollHandle,
    help_scroll: ScrollHandle,
    names_scroll: ScrollHandle,
    help_focus: Option<usize>,
    queue_focus: FocusHandle,
    queue_origin: FocusHandle,
    split_focus: FocusHandle,
    drop_focus: FocusHandle,
    drop_ring: bool,
    drop_scroll: ScrollHandle,
    queue_ring: bool,
    query_ring: bool,
    queue_button: Option<(usize, usize)>,
    split_ring: bool,
    group_selected: bool,
    capability: options::Capability,
    archive: bool,
    gallery_error: String,
    origins: HashMap<Scope, Origin>,
    revision:Option<(u64,usize)>,
    by_group:bool,
    candidates:HashMap<Scope,Candidate>,
    missing:usize,
    options:Options,
    prefs:preferences::Prefs,
    old:Preview,
    new:Preview,
    current:Option<Book>,
    scope:Option<Scope>,
    gallery:Gallery,
    gallery_job:Progress,
    fetching:bool,
    report:Option<save::Report>,
    picker:Entity<TextInput>,
    search_book:Option<PathBuf>,
    #[cfg(feature = "visual-checks")]
    search_count: usize,
    search:search::Search,
    hidden_search:search::Search,
    transfer:transfer::Transfer,
}

impl Editor {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        Self{
            groups:Groups::default(),revision:None,by_group:true,candidates:HashMap::new(),missing:0,
            panel_height: Default::default(), table_chrome: Default::default(),
            anchors: Default::default(), body: ScrollHandle::new(), table: ScrollHandle::new(), sources: ScrollHandle::new(),
            gallery_scroll: ScrollHandle::new(), help_scroll: ScrollHandle::new(), names_scroll: ScrollHandle::new(), help_focus: None, queue_focus: cx.focus_handle().tab_stop(true),
            drop_focus: cx.focus_handle().tab_stop(true), drop_ring: false, drop_scroll: ScrollHandle::new(),
            queue_origin: cx.focus_handle().tab_stop(false),
            split_focus: cx.focus_handle().tab_stop(true), queue_ring: false, query_ring: false, queue_button: None, split_ring: false,
            group_selected: false, archive: false, gallery_error: String::new(),
            capability: Default::default(), origins: HashMap::new(),
            prefs:preferences::Prefs::default(),
            options:Options{backup:true,..Default::default()},old:Preview::default(),new:Preview::default(),
            current:None,scope:None,gallery:Gallery::default(),gallery_job:Progress::default(),fetching:false,
            report:None,picker:cx.new(|cx| {
                let mut input = TextInput::single_line("", cx);
                input.max_length = Some(300);
                input
            }),search_book:None,search:Default::default(),
            #[cfg(feature = "visual-checks")]
            search_count: 0,
            hidden_search:Default::default(),transfer:Default::default(),
        }
    }

    pub(super) fn reset(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.release(w,cx);
        self.groups=Groups::default();
        self.candidates.clear();
        self.origins.clear();
        self.group_selected = false;
        self.archive = false;
        self.queue_button = None;
        self.body.set_offset(Point::default());
        self.table.set_offset(Point::default());
        self.report = None;
        self.revision=None;
        self.search_book=None;
        #[cfg(feature = "visual-checks")]
        { self.search_count = 0; }
        self.missing=0;
        self.picker.update(cx,|input,cx|input.set("",w,cx));
    }

    pub(super) fn busy(&self)->bool {
        self.old.busy || self.new.busy || self.fetching || self.search.working() || self.prefs.busy || self.new.arrival.active()
            || self.transfer.zone.as_ref().is_some_and(|zone|zone.pending())
    }

    pub(super) fn added_books(&mut self, kept_selection: bool) {
        self.report = None;
        if !kept_selection { self.group_selected = false; }
        self.queue_button = None;
    }

    pub(super) fn changed(&mut self) {self.revision=None;}

    pub(super) fn remap(&mut self,map:&crate::files::engine::Remap) {
        self.origins = std::mem::take(&mut self.origins).into_iter().map(|(mut scope, value)| {
            match &mut scope { Scope::File(p) | Scope::Group(p) => map.update(p) }
            (scope, value)
        }).collect();
        self.candidates=std::mem::take(&mut self.candidates).into_iter().map(|(mut scope,value)|{
            match &mut scope {Scope::File(p)|Scope::Group(p)=>map.update(p)}
            (scope,value)
        }).collect();
        self.changed();
    }

    fn release(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.transfer=Default::default();
        self.search.reset(w,cx);
        self.hidden_search.reset(w,cx);
        self.old.clear(w,cx);
        self.new.clear(w,cx);
        self.gallery.release(w,cx);
        self.gallery_job.cancel();
        self.fetching=false;
        self.gallery_error.clear();
        self.current=None;
        self.scope=None;
    }

    fn selected(&self,file:&Source)->Option<&Candidate> {
        self.candidates.get(&Scope::for_book(&file.path,self.by_group))
    }

    fn recount(&mut self,q:&Queue) {
        self.missing=q.files.iter().filter(|f|f.checked && self.selected(f).is_none()).count();
    }

    fn sync(&mut self,q:&Queue) {
        let revision=(q.revision,q.files.len());
        if Some(revision)==self.revision {return;}
        self.revision=Some(revision);
        self.groups.build(q);
        self.capability = options::Capability::new(q);
        if !self.candidates.is_empty() {
            let paths=q.files.iter().map(|file|file.path.as_path()).collect::<HashSet<_>>();
            self.candidates.retain(|key,_|match key {
                Scope::File(p)=>paths.contains(p.as_path()),
                Scope::Group(p)=>self.groups.index.contains_key(p),
            });
        }
        self.origins.retain(|key, _| self.candidates.contains_key(key));
        self.recount(q);
        if q.files.is_empty() {self.search_book=None;}
    }
}

impl Desk {
    pub(super) fn cover_tool_tick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.refresh_cover_editor(false, w, cx);
    }

    // Only a deliberate row or group selection searches. Initial display,
    // restoring a preview and checking files also refresh this editor.
    fn select_cover_subject(&mut self, group: bool, w: &mut Window, cx: &mut Context<Self>) {
        let editor = &mut self.work.tools.covers;
        editor.group_selected = group;
        if group { editor.new.clear_suggestion(w, cx); }
        editor.queue_focus.focus(w, cx);
        self.refresh_cover_editor(true, w, cx);
        if !group { self.preview_first_image(w, cx); }
        self.begin_art_search(1, w, cx);
        cx.notify();
    }

    fn refresh_cover_editor(&mut self, selected: bool, w: &mut Window, cx: &mut Context<Self>) {
        let active=self.work.tab==Tab::Tools && self.work.tools.current==Tool::Cover;
        self.cover_options_tick(active,cx);
        let clear = active && self.toolbar_target(w).is_some_and(|(name, _)| name == "art-source-clear");
        let editor=&mut self.work.tools.covers;
        let q=&self.work.queues[SLOT];
        if !active {
            if editor.current.is_some() || editor.fetching {editor.release(w,cx);}
            return;
        }
        editor.sync(q);
        editor.drop_ring = self.keys.focus_visible(&editor.drop_focus, w);
        editor.queue_ring = self.keys.focus_visible(&editor.queue_focus, w);
        editor.query_ring = clear || editor.picker.focus_handle(cx).is_focused(w);
        editor.split_ring = self.keys.focus_visible(&editor.split_focus, w);
        if !editor.queue_focus.is_focused(w) { editor.queue_button = None; }
        let hidden = editor.archive || editor.search.catalog || self.menu != Menu::None || editor.report.is_some()
            || (!self.automated && !w.is_window_active());
        editor.new.arrival.advance(&editor.anchors, hidden, w, cx);
        if !editor.archive && (editor.fetching || !editor.gallery.items.is_empty()) {
            editor.gallery.release(w,cx);
            editor.gallery_job.cancel();
            editor.fetching=false;
        }
        let Some(file)=q.active.and_then(|i|q.files.get(i)) else {
            if editor.current.is_some() || editor.fetching {editor.release(w,cx);}
            return;
        };
        let search_path = if editor.group_selected { file.path.parent().unwrap_or(&file.path) } else { &file.path };
        let changed = editor.search_book.as_deref() != Some(search_path);
        if changed || selected {
            let term = web::search_title(search_path, editor.group_selected);
            if changed || editor.picker.read(cx).content.as_ref() != term {
                editor.search.reset(w, cx);
                editor.hidden_search.reset(w, cx);
                editor.picker.update(cx, |input, cx| input.set(&term, w, cx));
            }
            if changed { editor.search_book = Some(search_path.to_owned()); }
        } else if editor.search.pending_other_query(&editor.picker.read(cx).content) {
            editor.search.reset(w, cx);
        }
        if editor.current.as_ref().is_some_and(|b|b.path==file.path && b.version==file.stamp)
            && matches!(editor.scope.as_ref(),Some(Scope::Group(_)))==editor.by_group {
            if !editor.archive { self.art_strip_tick(w,cx); }
            return;
        }
        let book=Book::new(file);
        let scope=Scope::for_book(&book.path,editor.by_group);
        let old=editor.current.as_ref()!=Some(&book);
        let new=editor.scope.as_ref()!=Some(&scope);
        let cover=file.meta.as_ref().and_then(|v|v.cover.clone());
        let candidate=editor.candidates.get(&scope).cloned();
        if old || new {editor.transfer=Default::default();}
        if old {
            editor.old.clear(w,cx);
            editor.current=Some(book.clone());
            editor.gallery.release(w, cx);
            editor.gallery_job.cancel();
            editor.gallery_error.clear();
            editor.fetching = false;
        }
        if new {
            editor.scope = Some(scope);
            editor.new.clear(w, cx);
        } else if old {
            editor.new.clear_suggestion(w, cx);
        }
        let archive = old && editor.archive;
        if old {self.load_tool_image(false,None,move |_|preview::existing(&book,cover.as_deref()),w,cx);}
        if new && let Some(art)=candidate {self.load_tool_image(true,None,move |_|Ok(Some(art)),w,cx);}
        if archive { self.tool_gallery(0, w, cx); }
    }

    fn set_art_scope(&mut self,group:bool,w:&mut Window,cx:&mut Context<Self>) {
        let editor=&mut self.work.tools.covers;
        editor.by_group=group;
        editor.recount(&self.work.queues[SLOT]);
        self.cover_tool_tick(w,cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
