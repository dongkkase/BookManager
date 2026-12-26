//! The author catalog, manual profile editor and public provider searches.
use crate::{Desk,Menu,Route,Picture,TextInput,profile,style::*};
use gpui::{prelude::*,*};
use crate::style::outline;
use std::{
    collections::{HashMap,HashSet,VecDeque},path::PathBuf,
    sync::{Arc,atomic::{AtomicBool,Ordering}},
};
use store::{Profile,Update,Automatic};

mod background;
mod index;
mod photo;
mod search;
mod editor;
mod panel;
#[cfg(feature="visual-checks")]
mod probe;
pub(crate) mod store;
pub(crate) use index::key;

#[derive(Default)]
pub struct Portraits {
    loading:HashSet<String>,
    cache:HashMap<String,Option<Picture>>,
    order:VecDeque<String>,
    active:HashSet<String>,
    editor:Option<Editor>,
    queue:background::Queue,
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
    inputs:[Entity<TextInput>;7],
    query:Entity<TextInput>,
    draft:Profile,
    pending_profile:Option<Profile>,
    photo_data:Option<Vec<u8>>,
    preview:Option<Picture>,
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
    pub fn pending(&self)->bool {
        self.queue.pending() || !self.loading.is_empty() || self.editor.as_ref().is_some_and(|e|e.busy)
            || self.drop_zone.as_ref().is_some_and(|zone|zone.pending())
    }

    pub fn begin(&mut self,menu:Menu) {
        self.active.clear();
        if !matches!(menu,Menu::AuthorEdit(_)) {self.editor=None;}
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
    pub fn update_portraits(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let state=&mut self.portraits;
        if state.editor.as_ref().is_some_and(|e|e.tab==Tab::Upload && e.photo_edit.is_none() && !e.busy) {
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
            if let Some(p)=&e.preview && e.photo_data.is_some() {visible.push(p.clone());}
            if e.tab==Tab::Pictures && let Some(report)=e.current(cx) {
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
            if url.is_empty() || state.thumbnails.contains_key(&url) || !state.fetching.insert(url.clone()) {continue;}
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
                    if state.editor.as_ref().is_some_and(|e|e.tab==Tab::Pictures && Arc::ptr_eq(&id,&e.task)) {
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

    pub fn author_avatar(&self,id:usize,d:f32)->Div {
        let name=&self.lib.authors[id].0;
        let record=self.lib.profiles.current(name);
        let image=record.and_then(|p|self.portraits.cache.get(&p.photo)).and_then(Option::as_ref);
        let text=record.map_or(name,|p|&p.name);
        let initials:String=if text.split_whitespace().count()>1 {
            text.split_whitespace().take(2).filter_map(|s|s.chars().next()).collect()
        } else {text.chars().take(2).collect()};
        let index=name.chars().fold(0usize,|n,c|n.wrapping_mul(31).wrapping_add(c as usize));
        let shade=[0x297b79,0x365fab,0x925498,0x417569,0xac5a31,0x7a60ce,0xa13a60][index%7];
        let c=self.c;
        let round=center().size(px(d)).rounded_full().overflow_hidden().flex_none()
            .bg(rgb(mix(c.card,shade,if c.dark {0.38} else {0.12})));
        if let Some(image)=image {round.child(img(image.clone()).size_full().rounded_full().object_fit(ObjectFit::Cover))}
        else {round.child(label(initials,d*0.31,710.,if c.dark {mix(0xffffff,shade,0.3)} else {shade}))}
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

    pub fn author_header_size(&self)->f32 {
        if matches!(self.browser.route,Route::Author(_)) {
            if self.height<720. {75.} else {106.}
        } else {0.}
    }

    pub fn author_header(&self,id:usize,side:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let (name,count)=&self.lib.authors[id];
        let record=self.lib.profiles.current(name);
        let manual=self.lib.profiles.manual.contains_key(&key(name));
        let display=record.map_or(name,|p|&p.name);
        let height=self.author_header_size().max(if self.browser.route==Route::Authors {90.} else {0.});
        let size=if side {92.} else {height-22.};
        let avatar=click(center().child(self.author_avatar(id,size)),"author-avatar",cx,
            move |s,w,cx|s.edit_author(id,Tab::Pictures,w,cx));
        let mut labels=col().gap(px(4.)).min_w_0().child(row().gap(px(9.)).child(line(display.clone(),19.,710.,c.ink))
            .child(label(crate::interface::translated!("소장 {}권",crate::number(*count)),11.5,660.,c.accent)
                .px(px(7.)).py(px(2.)).rounded(px(5.)).bg(rgb(c.tint))));
        let mut extra=vec![];
        if let Some(p)=record {
            if display!=name {extra.push(name.to_owned());}
            if !p.birth_date.is_empty() || !p.death_date.is_empty() {
                extra.push([p.birth_date.as_str(),p.death_date.as_str()].into_iter().filter(|s|!s.is_empty()).collect::<Vec<_>>().join(" – "));
            }
            if !p.top_work.is_empty() {extra.push(crate::interface::translated!("대표작  {}",p.top_work));}
            extra.push(format!("{} · {}",if manual {"직접 저장"} else {"자동 정보"},search::label(&p.provider)));
        } else if !manual {
            let k=key(name);
            let status=if self.portraits.queue.loading(&k) {"저자 정보를 찾고 있습니다."}
                else if let Some(a)=self.lib.profiles.automatic.get(&k) {
                    if a.failed {"일부 서비스에 연결하지 못했습니다. 직접 검색할 수 있습니다."}
                    else {"일치하는 저자가 없습니다. 후보를 직접 선택해 주세요."}
                } else {"저자 소개와 대표작을 추가해 보세요."};
            extra.push(crate::interface::tr(status).into());
        } else {extra.push("현재 정보를 해제했습니다.".into());}
        labels=labels.child(line(extra.join("   ·   "),12.,500.,c.muted));
        if let Some(p)=record && !p.description.is_empty() && (side || height>80.) {
            labels=if side {labels.child(div().text_size(px(13.)).line_height(px(21.)).text_color(rgb(c.ink))
                .child(p.description.clone()))} else {labels.child(line(p.description.clone(),12.,540.,c.ink))};
        }
        let mut actions=if side {col()} else {row()};
        if let Some(p)=record && search::profile_reference(p) {
            let link=p.source_url.clone();
            actions=actions.child(button(outline(c).child(label("출처",12.,540.,c.muted)),"author-reference",c,cx,
                move |_,_,cx|cx.open_url(&link)));
        }
        actions=actions.gap(px(7.)).child(button(chip("Pencil","저자 정보 편집",c),"edit-author",c,cx,
            move |s,w,cx|s.edit_author(id,Tab::Edit,w,cx)));
        if side {
            col().w_full().items_center().gap(px(12.)).child(avatar).child(labels.w_full())
                .child(button(chip("BookOpen","소장 도서 보기",c),"author-open",c,cx,move |s,w,cx|s.go(Route::Author(id),w,cx))).child(actions)
        } else {
            row().h(px(height)).flex_none().px(px(20.)).gap(px(16.)).bg(rgb(c.panel)).border_b_1().border_color(rgb(c.line))
                .child(avatar).child(labels.flex_1()).child(actions)
        }
    }
}
