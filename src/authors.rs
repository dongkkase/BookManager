//! The author catalog, manual profile editor and public provider searches.
use crate::{Desk,Menu,Route,Picture,TextInput,profile,style::*};
use gpui::{prelude::*,*};
use crate::style::outline;
use crate::work::arrival;
use std::{
    collections::{HashMap,HashSet,VecDeque},path::PathBuf,
    sync::{Arc,atomic::{AtomicBool,Ordering}},
};
use store::{Profile,Update,Automatic};

mod background;
mod books;
mod directory;
mod index;
mod photo;
mod search;
mod editor;
mod panel;
mod navigation;
#[cfg(feature="visual-checks")]
mod probe;
pub(crate) mod store;
pub(crate) use index::{key, names};

#[derive(Default)]
pub struct Portraits {
    loading:HashSet<String>,
    cache:HashMap<String,Option<Picture>>,
    order:VecDeque<String>,
    active:HashSet<String>,
    editor:Option<Editor>,
    queue:background::Queue,
    directory: books::Directory,
    drop_zone:Option<crate::image_drop::Zone>,
    thumbnails:HashMap<String,Option<Picture>>,
    fetching:HashSet<String>,
    transient:Vec<Picture>,
}

#[derive(Copy,Clone,PartialEq)]
pub enum Tab { Edit, Find, Pictures, Upload }

struct Editor {
    author:usize,
    key:String,
    revision:i64,
    tab:Tab,
    inputs:[Entity<TextInput>;5],
    biography_height: f32,
    original:Profile,
    selected:Option<usize>,
    editing_result:bool,
    source_picker:Option<usize>,
    photo_history:VecDeque<search::Report>,
    profile_provider:&'static str,
    photo_provider:&'static str,
    searching:bool,
    arrival:arrival::Arrival,
    anchors:arrival::Anchors,
    previous_photo:Option<Picture>,
    animate_upload:bool,
    open_editor:bool,
    focus_edit:bool,
    initial_focus:bool,
    positions:[std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>;5],
    scroll:ScrollHandle,
    preview_scroll:ScrollHandle,
    tab_scroll:ScrollHandle,
    query:Entity<TextInput>,
    draft:Profile,
    pending_profile:Option<Profile>,
    photo_data:Option<Vec<u8>>,
    photo_edit:Option<photo::Edit>,
    photo_source:Option<Profile>,
    source:&'static str,
    notice:Option<String>,
    report:Option<search::Report>,
    shown:usize,
    busy:bool,
    task:Arc<AtomicBool>,
    restore:bool,
    hide:bool,
}

impl Drop for Editor {
    fn drop(&mut self) {self.task.store(true,Ordering::Relaxed);}
}

impl Portraits {
    pub(crate) fn image_parent(&self) -> Option<usize> {
        self.editor.as_ref().map(|edit| edit.author)
    }

    pub fn pending(&self)->bool {
        self.queue.pending() || !self.loading.is_empty() || self.editor.as_ref().is_some_and(|e|e.busy)
            || self.drop_zone.as_ref().is_some_and(|zone|zone.pending())
    }

    pub fn begin(&mut self,menu:Menu) {
        self.active.clear();
        if !matches!(menu,Menu::AuthorEdit(_)|Menu::ImageEditor) {self.editor=None;}
    }

    pub fn reset(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        for image in self.thumbnails.drain().filter_map(|(_,v)|v).chain(self.transient.drain(..)) {
            cx.drop_image(image,Some(w));
        }
        for image in self.cache.drain().filter_map(|(_,v)|v) {cx.drop_image(image,Some(w));}
        *self=Self::default();
    }
}

impl Desk {
    pub(crate) fn resume_portrait(&mut self) {
        if let Some(edit) = self.portraits.editor.as_mut() { edit.focus_edit = true; }
    }

    pub fn update_portraits(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let state=&mut self.portraits;
        let showing = matches!(self.menu, Menu::AuthorEdit(_));
        if let Some(e) = &mut state.editor {
            let interrupt = !showing || e.tab != Tab::Upload || e.busy;
            if std::mem::take(&mut e.animate_upload) && !interrupt {
                e.arrival.start_photo(&e.anchors, w);
            }
            e.arrival.advance(&e.anchors, interrupt, w, cx);
            if !e.arrival.in_flight() { e.previous_photo = None; }
            if showing && std::mem::take(&mut e.open_editor) {
                cx.on_next_frame(w, |s, w, cx| {
                    if matches!(s.menu, Menu::AuthorEdit(_)) { s.adjust_portrait(w, cx); }
                });
            }
            if showing && std::mem::take(&mut e.focus_edit) {
                cx.on_next_frame(w, |s, w, cx| {
                    if matches!(s.menu, Menu::AuthorEdit(_)) {
                        s.focus_popup_option("author-edit-photo", w, cx);
                    }
                });
            }
        }
        if showing && state.editor.as_ref().is_some_and(|e|e.accepts_drop()) {
            if state.drop_zone.is_none() {
                state.drop_zone=crate::image_drop::Zone::attach(w,cx,|s,input,_,cx|{
                    if let Some(item)=input {s.receive_portrait(item,cx);}
                    else if let Some(e)=s.portraits.editor.as_mut() {
                        e.notice=Some("사진 파일이나 웹 이미지 주소 한 개를 끌어 놓으세요.".into());
                        cx.notify();
                    }
                });
            }
        } else {state.drop_zone=None;}
        if state.editor.is_none() && state.thumbnails.is_empty() && state.transient.is_empty() {return;}
        let mut visible=Vec::new();
        let mut urls=Vec::new();
        if let Some(e)=&state.editor {
            if let Some(p)=&e.photo_edit {visible.push(p.image.clone());}
            if let Some(p) = &e.previous_photo { visible.push(p.clone()); }
            if matches!(e.tab, Tab::Pictures|Tab::Find) && let Some(report)=e.current(cx) {
                urls.extend(report.items.iter().take(e.shown).map(|p|p.photo_url.clone()));
            }
        }
        for old in std::mem::replace(&mut state.transient,visible) {
            if !state.transient.iter().any(|p|Arc::ptr_eq(p,&old)) {cx.drop_image(old,Some(w));}
        }
        state.thumbnails.retain(|url,image|{
            if urls.contains(url) {return true;}
            if let Some(texture)=image.take() {cx.drop_image(texture,Some(w));}
            false
        });
        let Some(editor)=&state.editor else {return;};
        for url in urls {
            if state.fetching.len()>=2 {break;}
            if self.automated || url.is_empty() || state.thumbnails.contains_key(&url) || !state.fetching.insert(url.clone()) {continue;}
            let generation=self.generation;
            let token=editor.task.clone();
            let remote=url.clone();
            let load=cx.background_spawn(async move {
                if token.load(Ordering::Relaxed) {return None;}
                let data=search::photo(&remote).ok()?;
                if token.load(Ordering::Relaxed) {return None;}
                photo::thumbnail(&data).ok()
            });
            let id=editor.task.clone();
            cx.spawn_in(w,async move |view,cx|{
                let result=load.await;
                let _=view.update(cx,|s,cx|{
                    if s.generation!=generation {return;}
                    let state=&mut s.portraits;
                    state.fetching.remove(&url);
                    if state.editor.as_ref().is_some_and(|e|matches!(e.tab, Tab::Pictures|Tab::Find) && Arc::ptr_eq(&id,&e.task)) {
                        state.thumbnails.insert(url,result);
                    }
                    cx.notify();
                });
            }).detach();
        }
    }

    pub fn request_author(&mut self,id:usize,w:&mut Window,cx:&mut Context<Self>) {
        let name=&self.lib.authors[id].0;
        let Some(record)=self.lib.profiles.current(name) else {return;};
        let photo=record.photo.clone();
        let state=&mut self.portraits;
        if photo.is_empty() || state.active.len()>=128 || !state.active.insert(photo.clone())
            || state.cache.contains_key(&photo) || state.loading.len()>=4 || !state.loading.insert(photo.clone()) {return;}
        let generation=self.generation;
        let key=photo.clone();
        let load=cx.background_spawn(async move {
            store::photo(&profile::root(),&key).and_then(|data|photo::thumbnail(&data)).ok()
        });
        cx.spawn_in(w,async move |view,cx|{
            let image=load.await;
            let _=view.update_in(cx,|s,w,cx|{
                if s.generation!=generation {return;}
                let state=&mut s.portraits;
                state.loading.remove(&photo);
                if state.active.contains(&photo) {
                    state.order.push_back(photo.clone());
                    state.cache.insert(photo,image);
                    if state.order.len()>128 {
                        let slot=state.order.iter().position(|id|!state.active.contains(id)).unwrap_or(0);
                        if let Some(old)=state.order.remove(slot) && let Some(Some(texture))=state.cache.remove(&old) {
                            cx.drop_image(texture,Some(w));
                        }
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    pub fn open_contributors(&mut self,id:usize,w:&mut Window,cx:&mut Context<Self>) {
        let names=index::names(&self.lib.books[id].author);
        if names.len()==1 && let Some(author)=self.lib.author_id(&names[0].1) {
            self.go(Route::Author(author),w,cx);
        } else if !names.is_empty() {
            self.pop(Menu::Contributors(id),w,cx);
        }
    }

    pub fn contributor_list(&self,id:usize,cx:&Context<Self>)->Div {
        let mut body=col().w_full().gap(px(5.)).p(px(6.));
        let c=self.c;
        for (_,name) in index::names(&self.lib.books[id].author) {
            let Some(author)=self.lib.author_id(&name) else {continue;};
            body=body.child(button(row().w_full().p(px(8.)).gap(px(10.)).rounded(px(8.))
                .child(self.author_avatar(author,34.)).child(line(name,14.,650.,c.ink))
                .child(grow()).child(icon("ChevronRight",14.,c.muted)),("co-author",author),c,cx,
                move |s,w,cx|s.go(Route::Author(author),w,cx)));
        }
        body
    }

}
