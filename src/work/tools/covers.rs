use super::*;
use crate::{
    publication::{artwork::{self,Candidate},metadata::Media},
    shared::metadata::artwork::{Method,Options,Request,Choices},
    providers::{self as api,Provider},
    work::images::{Book,Gallery,Input},
};
use anyhow::{Context as _,Result,ensure};

mod preview;
mod transfer;
pub(super) mod web;
mod search;
mod preferences;
mod group;
mod panel;
mod save;
mod dialogs;
mod keys;
#[cfg(feature="visual-checks")]
mod probe;
use group::{Groups,Row};
use preview::Preview;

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
    cursor:usize,
    report:Option<save::Report>,
    picker:Entity<TextInput>,
    search_book:Option<PathBuf>,
    search:search::Search,
    hidden_search:search::Search,
    transfer:transfer::Transfer,
}

impl Editor {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        Self{
            groups:Groups::default(),revision:None,by_group:true,candidates:HashMap::new(),missing:0,
            prefs:preferences::Prefs::default(),
            options:Options{backup:true,..Default::default()},old:Preview::default(),new:Preview::default(),
            current:None,scope:None,gallery:Gallery::default(),gallery_job:Progress::default(),fetching:false,
            cursor:0,report:None,picker:cx.new(|cx|TextInput::new("표지 검색어",cx)),search_book:None,search:Default::default(),
            hidden_search:Default::default(),transfer:Default::default(),
        }
    }

    pub(super) fn reset(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.release(w,cx);
        self.groups=Groups::default();
        self.candidates.clear();
        self.revision=None;
        self.search_book=None;
        self.missing=0;
        self.picker.update(cx,|input,cx|input.set("",w,cx));
    }

    pub(super) fn busy(&self)->bool {
        self.old.busy || self.new.busy || self.fetching || self.search.working() || self.prefs.busy || self.new.fade()<1.
            || self.transfer.zone.as_ref().is_some_and(|zone|zone.pending())
    }

    pub(super) fn changed(&mut self) {self.revision=None;}

    pub(super) fn remap(&mut self,map:&crate::files::engine::Remap) {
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
        if !self.candidates.is_empty() {
            let paths=q.files.iter().map(|file|file.path.as_path()).collect::<HashSet<_>>();
            self.candidates.retain(|key,_|match key {
                Scope::File(p)=>paths.contains(p.as_path()),
                Scope::Group(p)=>self.groups.index.contains_key(p),
            });
        }
        self.recount(q);
        if q.files.is_empty() {self.search_book=None;}
    }
}

impl Desk {
    pub(super) fn cover_tool_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let active=self.work.tab==Tab::Tools && self.work.tools.current==Tool::Cover;
        self.cover_options_tick(active,cx);
        let editor=&mut self.work.tools.covers;
        let q=&self.work.queues[SLOT];
        if !active {
            if editor.current.is_some() || editor.fetching {editor.release(w,cx);}
            return;
        }
        editor.sync(q);
        if editor.new.fade()<1. {cx.on_next_frame(w,|_,_,cx|cx.notify());}
        if self.menu!=Menu::ArtGallery && (editor.fetching || !editor.gallery.items.is_empty()) {
            editor.gallery.release(w,cx);
            editor.gallery_job.cancel();
            editor.fetching=false;
        }
        let Some(file)=q.active.and_then(|i|q.files.get(i)) else {
            if editor.current.is_some() || editor.fetching {editor.release(w,cx);}
            return;
        };
        if editor.current.as_ref().is_some_and(|b|b.path==file.path && b.version==file.stamp)
            && matches!(editor.scope.as_ref(),Some(Scope::Group(_)))==editor.by_group {
            self.art_strip_tick(w,cx);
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
            editor.search.reset(w,cx);
            editor.hidden_search.reset(w,cx);
            if editor.search_book.as_ref()!=Some(&book.path) {
                let term=file.fields.get("series").or_else(||file.fields.get("title")).cloned()
                    .unwrap_or_else(||file.path.file_stem().unwrap_or_default().to_string_lossy().into_owned());
                editor.picker.update(cx,|input,cx|input.set(&term,w,cx));
                editor.search_book=Some(book.path.clone());
            }
        }
        if new {editor.scope=Some(scope);editor.new.clear(w,cx);}
        if old {self.load_tool_image(false,false,move |_|preview::existing(&book,cover.as_deref()),w,cx);}
        if new && let Some(art)=candidate {self.load_tool_image(true,false,move |_|Ok(Some(art)),w,cx);}
    }

    fn set_art_scope(&mut self,group:bool,w:&mut Window,cx:&mut Context<Self>) {
        let editor=&mut self.work.tools.covers;
        editor.by_group=group;
        editor.recount(&self.work.queues[SLOT]);
        self.focus.focus(w,cx);
        self.cover_tool_tick(w,cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
