//! The update feed is global to the main window. Loading, aging and read
//! receipts remain independent of whether a release card is mounted.
use super::*;
use chrono::Utc;
use feed::{Feed,Problem,Request};
use std::rc::Rc;

fn version_height(small: bool) -> f32 {
    if small { (interface::size(13.) * 1.3 + 12.).max(32.) }
    else { interface::size(34.).max(38.) }
}

mod approval;
mod dialog;
pub(super) use dialog::{UpdateDialog,UpdatePhase};
mod feed;
mod markup;
mod pictures;
mod scroll;
mod view;
#[cfg(feature="visual-checks")]
mod probe;

#[derive(Default)]
pub(super) struct Releases {
    feed:Feed,
    approval:approval::Approval,
    enabled:bool,
    initialized:bool,
    saving:bool,
    temporary:bool,
    scroll:scroll::Position,
    pictures:pictures::Pictures,
    #[cfg(feature="visual-checks")]
    visibility:Option<(bool,bool)>,
}

impl Releases {
    fn can_refresh(&self) -> bool {
        if !self.initialized || self.feed.busy { return false; }
        #[cfg(feature="visual-checks")]
        if self.visibility.is_some() { return true; }
        self.enabled
    }

    fn begin_refresh(&mut self, reason: Request) -> Option<u64> {
        let ticket = self.feed.begin(reason, Instant::now())?;
        if self.feed.error.is_none() && !self.feed.notes.is_empty() {
            self.scroll.pin();
        }
        Some(ticket)
    }
}

impl Desk {
    pub(crate) fn start_releases(&mut self,enabled:bool,cx:&mut Context<Self>){
        let enabled=enabled && !self.automated && !cfg!(feature="visual-checks");
        let state=&mut self.work.releases;
        if !enabled {
            state.feed.error=Some(Problem::Restricted);
            state.initialized=true;
            return;
        }
        state.enabled=true;
        let disk=cx.background_spawn(async{feed::restore(&profile::root(),true)});
        cx.spawn(async move|view,cx|{
            let restored=disk.await;
            let _=view.update(cx,|s,cx|{
                let state=&mut s.work.releases;
                state.feed.restore(restored,Utc::now().timestamp_millis());
                state.pictures.retain(&state.feed.notes);
                state.initialized=true;
                s.fetch_releases(Request::Start,cx);
                cx.notify();
            });
            loop{
                cx.background_executor().timer(Duration::from_secs(60)).await;
                if view.update(cx,|s,cx|{
                    let feed=&mut s.work.releases.feed;
                    let before=feed.unread.len();
                    feed.age(Utc::now().timestamp_millis());
                    if before!=feed.unread.len(){cx.notify();}
                    s.fetch_releases(Request::Timer,cx);
                }).is_err(){break;}
            }
        }).detach();
    }

    pub(crate) fn releases_on_focus(&mut self,cx:&mut Context<Self>){
        self.work.releases.feed.age(Utc::now().timestamp_millis());
        self.fetch_releases(Request::Focus,cx);
        cx.notify();
    }

    pub(in crate::work) fn releases_moving(&self)->bool {
        self.work.tab==Tab::Releases && self.work.guide.page==guide::Page::News && self.work.releases.scroll.moving()
    }

    pub(in crate::work) fn unread_release_date(&self)->Option<&str> {
        let feed=&self.work.releases.feed;
        if feed.unread.is_empty() {return None;}
        feed.notes.iter().find(|note|note.key().is_some_and(|id|feed.unread.contains(&id))).map(|note|note.date.as_str())
    }

    pub(crate) fn refresh_releases(&mut self,cx:&mut Context<Self>){
        #[cfg(feature="visual-checks")]
        if self.work.releases.visibility.is_some() && !self.work.releases.enabled {
            // Keep the real focus order. Only the fixture can supply a result.
            if self.work.releases.begin_refresh(Request::Manual).is_some() { cx.notify(); }
            return;
        }
        self.fetch_releases(Request::Manual,cx);
    }

    fn fetch_releases(&mut self,reason:Request,cx:&mut Context<Self>){
        let r=&mut self.work.releases;
        if !r.enabled || !r.initialized || self.exit.active(){return;}
        let Some(ticket)=r.begin_refresh(reason) else{return;};
        let task=cx.background_spawn(async{feed::fetch()});
        cx.spawn(async move|view,cx|{
            let response=task.await;
            let _=view.update(cx,|s,cx|s.receive_releases(ticket,response,cx));
        }).detach();
        cx.notify();
    }

    fn receive_releases(&mut self,ticket:u64,response:feed::Page,cx:&mut Context<Self>){
        let r=&mut self.work.releases;
        let success=response.is_ok();
        let previous=r.feed.notes.get(r.scroll.selected).map(|n|n.id.clone());
        if !r.feed.complete(ticket,response,Utc::now().timestamp_millis()){return;}
        if success {
            r.scroll.reconcile(previous,&r.feed.notes);
            r.pictures.retain(&r.feed.notes);
        }
        cx.notify();
    }

    pub(crate) fn release_tick(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if !self.exit.active()
            && self.menu!=Menu::TxtConfirm && !self.work.tools.waiting_for_quit(self.menu) {
            // Cancelling either editor's leave prompt also cancels the exit intent.
            self.exit.cancel_restart();
            if self.work.releases.approval.pending.is_some() && !self.work.releases.approval.waiting {
                self.disarm_update();
            }
        }
        let tab=self.work.tab==Tab::Releases && self.work.guide.page==guide::Page::News;
        let visible=tab && self.menu==Menu::None && !self.transfer_locked();
        let r=&mut self.work.releases;
        if !r.initialized{return;}
        if tab && visible {
            let active=w.is_window_active();
            let visible=active && crate::tray::main_visible(w);
            #[cfg(feature="visual-checks")]
            let (active,visible)=r.visibility.unwrap_or((active,visible));
            r.feed.viewed(true,active,visible,Utc::now().timestamp_millis());
        } else if !tab {r.feed.highlight.clear();}
        if r.feed.dirty && r.enabled && !r.saving {
            r.saving=true;
            r.feed.dirty=false;
            let keys=r.feed.seen.clone();
            let task=cx.background_spawn(async move{feed::save_seen(&profile::root(),&keys)});
            cx.spawn(async move|view,cx|{
                let saved=task.await;
                let _=view.update(cx,|s,cx|{
                    let r=&mut s.work.releases;
                    r.saving=false;
                    r.temporary = !saved;
                    cx.notify();
                });
            }).detach();
        }
        if tab {
            r.scroll.update(r.feed.notes.len(),w,cx);
            if r.enabled && visible {self.load_release_pictures(cx);}
        } else {r.scroll.cancel();}
    }

    pub(crate) fn open_help_link(&mut self,link:&str,cx:&mut Context<Self>){
        let Some(address)=markup::web(link) else{
            self.message("허용되지 않은 외부 주소입니다.",cx);
            return;
        };
        if !self.lib.local && !self.automated {
            self.message("예시 화면에서는 외부 페이지를 열지 않습니다.",cx);
            return;
        }
        if self.automated || cfg!(feature="visual-checks"){
            self.message("검사 중에는 외부 페이지를 열지 않습니다.",cx);
            return;
        }
        let task=cx.background_spawn(async move{crate::launch::browser(address.as_str())});
        cx.spawn(async move|view,cx|{
            if !task.await{
                let _=view.update(cx,|s,cx|s.message("브라우저를 열지 못했습니다. 기본 브라우저와 주소를 확인하세요.",cx));
            }
        }).detach();
    }
}
