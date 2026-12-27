//! One opt-in queue for the connected library. Search with author names only.
//! Titles disambiguate replies locally and never form part of a query.
use super::*;
use std::time::{Duration,Instant};

const HOUR:i64=3_600_000;
const WEEK:i64=7*24*HOUR;
const BATCH:usize=100;

#[derive(Default)]
pub(super) struct Queue {
    cursor:usize,
    earliest:Option<i64>,
    due:Option<Instant>,
    timer:Option<Task<()>>,
    active:Option<(String,Arc<AtomicBool>)>,
    configuring:bool,
    paused:bool,
    #[cfg(feature="visual-checks")]
    pub(super) sample:bool,
}

impl Drop for Queue {
    fn drop(&mut self) {self.interrupt();}
}

impl Queue {
    pub(super) fn interrupt(&mut self) {
        if let Some((_,flag))=&self.active {flag.store(true,Ordering::Release);}
        self.cursor=0;
        self.earliest=None;
        self.due=None;
        self.timer=None;
        self.paused=false;
    }

    pub(super) fn pending(&self)->bool {
        self.configuring || self.active.is_some()
    }

    fn simulated(&self)->bool {
        #[cfg(feature="visual-checks")]
        {self.sample}
        #[cfg(not(feature="visual-checks"))]
        {false}
    }

    fn defer(&mut self,seconds:u64) {
        self.due=Some(Instant::now()+Duration::from_secs(seconds));
    }

    pub(super) fn loading(&self,k:&str)->bool {
        self.active.as_ref().is_some_and(|(name,_)|name==k)
    }
}

#[derive(Debug,PartialEq,Eq)]
enum Check { Skip, Later(i64), Now }

fn check(profiles:&store::Profiles,k:&str,now:i64)->Check {
    if k.is_empty() || k.chars().count()>200 || k.contains(['@','/','\\']) || k.chars().any(char::is_control)
        || profiles.manual.contains_key(k) {return Check::Skip;}
    if let Some(a)=profiles.automatic.get(k) {
        if let Some(info)=&a.info {
            if !info.photo.is_empty() {return Check::Skip;}
            if !info.photo_url.is_empty() && !a.failed {return Check::Now;}
        }
        if a.expires>now {return Check::Later(a.expires);}
    }
    Check::Now
}

struct Job {
    name:String,
    k:String,
    revision:i64,
    works:HashSet<String>,
    prior:Option<Profile>,
    scope:[u8;32],
    cancel:Arc<AtomicBool>,
    #[cfg(feature="visual-checks")]
    sample:bool,
}

impl Job {
    fn stopped(&self)->bool {self.cancel.load(Ordering::Acquire)}

    fn lookup(&self)->search::Report {
        #[cfg(feature="visual-checks")]
        if self.sample {
            return search::Report {items:vec![Profile{name:self.name.clone(),provider:"openlibrary".into(),
                id:"fixture".into(),description:"자동 조회 예시".into(),..Default::default()}],..Default::default()};
        }
        search::lookup(&self.name,"automatic",false,None,&self.cancel)
    }

    fn run(&self,root:&std::path::Path)->anyhow::Result<Option<Automatic>> {
        if self.stopped() || !store::can_lookup(root,&self.scope,&self.k,self.revision)? {return Ok(None);}
        let cached=self.prior.as_ref().filter(|p|p.photo.is_empty() && !p.photo_url.is_empty());
        let (mut info,mut failed)=if let Some(prior)=cached {
            (Some(prior.clone()),false)
        } else {
            let report=self.lookup();
            let failed=!report.failures.is_empty();
            let mut found=search::automatic(&report,&self.k,&self.works);
            if failed && found.is_none() {found=self.prior.clone();}
            (found,failed)
        };
        if self.stopped() {return Ok(None);}
        let mut image=None;
        if let Some(p)=&mut info && !p.photo_url.is_empty() && p.photo.is_empty() {
            #[cfg(feature="visual-checks")]
            if self.sample {anyhow::bail!("사진 요청을 차단했습니다.");}
            if let Ok(data)=search::photo(&p.photo_url).and_then(|data|photo::normalized(&data)) {
                p.photo=uuid::Uuid::new_v4().to_string();
                image=Some(data);
            } else {failed=true;}
        }
        let expires=chrono::Utc::now().timestamp_millis()+if failed {HOUR} else {WEEK};
        let entry=Automatic{info,failed,expires};
        if self.stopped() {return Ok(None);}
        store::save_automatic(root,&self.k,self.revision,&entry,image.as_deref(),&self.scope)?;
        Ok(Some(entry))
    }
}

impl Desk {
    pub(crate) fn automatic_authors(&self)->bool {self.lib.profiles.lookup}

    pub(super) fn author_queued(&self, k: &str) -> bool {
        let queue = &self.portraits.queue;
        self.automatic_authors() && self.can_automate_authors() && !queue.paused
            && (!self.automated || queue.simulated())
            && check(&self.lib.profiles, k, chrono::Utc::now().timestamp_millis()) == Check::Now
    }

    pub(crate) fn can_automate_authors(&self)->bool {
        let store=&self.lib.profiles;
        self.lib.local && !store.error && store.scope.is_some()
    }

    pub(crate) fn author_automation(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let enabled=self.automatic_authors();
        let mut body=col().p(px(8.)).gap(px(12.))
            .child(label(if enabled {"이 서재에서 자동 조회를 사용 중입니다."} else {"이 서재의 저자 정보를 자동으로 찾을까요?"},15.,660.,c.ink).whitespace_normal())
            .child(label("Wikidata, Wikipedia, Open Library에 저자명을 보내고 일치한 소개와 사진을 저장합니다. 책 제목은 이 기기에서만 대조합니다.",13.,510.,c.muted).whitespace_normal())
            .child(label("직접 저장하거나 숨긴 저자는 건너뜁니다. 자동 조회를 꺼도 받은 정보는 유지됩니다.",13.,510.,c.muted).whitespace_normal());
        if self.portraits.queue.configuring {
            body=body.child(label("저장 중",13.,520.,c.muted));
        } else {
            body=body.child(row().w_full().gap(px(8.)).child(grow())
                .child(button(outline(c).child(label("취소",13.,600.,c.muted)),"author-auto-cancel",c,cx,|s,w,cx|{
                    s.menu=Menu::None;s.focus.focus(w,cx);
                }))
                .child(button(chip(if enabled {"X"} else {"RefreshCw"},if enabled {"자동 조회 끄기"} else {"자동 조회 켜기"},c),
                    "author-auto-confirm",c,cx,Self::configure_authors)));
        }
        body
    }

    pub(super) fn configure_authors(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(scope)=self.lib.profiles.scope else {return;};
        if self.menu!=Menu::AuthorAuto || self.saving_catalog || self.pending || self.lib.profiles.error {return;}
        let enabled=!self.automatic_authors();
        let queue=&mut self.portraits.queue;
        if queue.configuring {return;}
        queue.interrupt();
        queue.configuring=true;
        let generation=self.generation;
        let task=cx.background_spawn(async move {store::set_lookup(&profile::root(),&scope,enabled)});
        cx.spawn_in(w,async move |view,cx|{
            let result=task.await;
            let _=view.update_in(cx,|s,w,cx|{
                if generation!=s.generation {return;}
                s.portraits.queue.configuring=false;
                if result.is_ok() {
                    s.lib.profiles.lookup=enabled;
                    if s.menu==Menu::AuthorAuto {
                        s.menu=Menu::None;
                        s.focus.focus(w,cx);
                    }
                    s.message(if enabled {"저자 자동 조회를 켰습니다."} else {"저자 자동 조회를 껐습니다."},cx);
                } else {s.message("저자 자동 조회 설정을 저장하지 못했습니다.",cx);}
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(crate) fn author_queue_tick(&mut self,cx:&mut Context<Self>) {
        let Some(scope)=self.lib.profiles.scope else {return;};
        if !self.automatic_authors() || !self.can_automate_authors() || self.saving_catalog || self.pending
            || self.lib.authors.is_empty() || self.portraits.editor.is_some() {return;}
        let queue=&mut self.portraits.queue;
        if self.automated && !queue.simulated() {return;}
        if queue.active.is_some() || queue.timer.is_some() || queue.configuring || queue.paused {return;}
        let now=Instant::now();
        let due=*queue.due.get_or_insert_with(||now+Duration::from_secs(5));
        let due=if queue.simulated() && self.lib.profiles.automatic.is_empty() {now}else{due};
        if due>now {
            queue.timer=Some(cx.spawn(async move |view,cx|{
                cx.background_executor().timer(due-now).await;
                let _=view.update(cx,|s,cx|{
                    s.portraits.queue.timer=None;
                    cx.notify();
                });
            }));
            return;
        }
        let now=chrono::Utc::now().timestamp_millis();
        let mut found=None;
        let preferred=match self.browser.route {Route::Author(id)=>Some(id),_=>None};
        for i in preferred.into_iter().chain((queue.cursor..self.lib.authors.len()).take(BATCH)) {
            let Some((name,_))=self.lib.authors.get(i) else {continue;};
            if i==queue.cursor {queue.cursor+=1;}
            let k=key(name);
            match check(&self.lib.profiles,&k,now) {
                Check::Skip=>{}
                Check::Later(at)=>queue.earliest=Some(queue.earliest.map_or(at,|time|at.min(time))),
                Check::Now=>{found=Some((i,k,name.clone()));break;}
            }
        }
        let Some((i,k,name))=found else {
            if queue.cursor>=self.lib.authors.len() {
                queue.cursor=0;
                if let Some(at)=queue.earliest.take() {queue.defer(((at-now).max(1000)/1000) as u64);}
                else {queue.paused=true;}
            }
            if !queue.paused {cx.notify();}
            return;
        };
        let works=self.lib.author_items[i].iter().map(|&id|key(&self.lib.books[id].title)).collect();
        let revision=self.lib.profiles.revision(&k);
        let prior=self.lib.profiles.automatic.get(&k).and_then(|a|a.info.clone());
        let cancel=Arc::new(AtomicBool::new(false));
        let job=Job{name,k:k.clone(),works,revision,prior,scope,cancel:cancel.clone(),
            #[cfg(feature="visual-checks")]
            sample:queue.sample,
        };
        queue.active=Some((k.clone(),cancel.clone()));
        let task=cx.background_spawn(async move {job.run(&profile::root())});
        cx.spawn(async move |view,cx|{
            let result=task.await;
            let _=view.update(cx,|s,cx|{
                let queue=&mut s.portraits.queue;
                if !queue.active.as_ref().is_some_and(|(_,token)|Arc::ptr_eq(&cancel,token)) {return;}
                queue.active=None;
                match result {
                    Ok(Some(a)) if s.lib.profiles.revision(&k)==revision=>{
                        if let Some(e)=&mut s.portraits.editor && e.key==k && e.revision==revision {e.revision+=1;}
                        queue.defer(if a.failed {60} else {5});
                        queue.earliest=Some(queue.earliest.map_or(a.expires,|time|time.min(a.expires)));
                        s.lib.profiles.apply(k,Update::Automatic(a),revision+1);
                    }
                    _ if cancel.load(Ordering::Acquire)=>{},
                    _=>{
                        queue.paused=true;
                        s.message("자동 조회가 중단됐습니다. F5로 저자 정보를 다시 확인하세요.",cx);
                    }
                }
                cx.notify();
            });
        }).detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{check,Check,Queue,store,Update,Profile,Automatic,WEEK,Arc,AtomicBool,Ordering};
    use anyhow::Result;

    #[test]
    fn cooldown_and_hidden_profiles_do_not_start_requests() {
        let mut profiles=store::Profiles::default();
        for skip in ["","writer@example.test","/books/folder","C:\\books"] {
            assert_eq!(check(&profiles,skip,55),Check::Skip);
        }
        assert_eq!(check(&profiles,"new",21),Check::Now);
        profiles.manual.insert("new".into(),None);
        assert_eq!(check(&profiles,"new",21),Check::Skip);
        let previous=Automatic{expires:100,failed:true,info:None};
        profiles.automatic.insert("retry".into(),previous.clone());
        assert_eq!(check(&profiles,"retry",20),Check::Later(100));
        assert_eq!(check(&profiles,"retry",100),Check::Now);
        let mut photo=Profile{photo_url:"https://covers.openlibrary.org/a/id/9.jpg".into(),..Profile::default()};
        profiles.automatic.insert("result".into(),Automatic {info:Some(photo.clone()),failed:false,..previous.clone()});
        assert_eq!(check(&profiles,"result",50),Check::Now);
        photo.photo="stored".into();
        profiles.automatic.insert("result".into(),Automatic {info:Some(photo),..previous});
        assert_eq!(check(&profiles,"result",101),Check::Skip);
        let cancel=Arc::new(AtomicBool::new(false));
        let mut queue=Queue::default();
        queue.active.replace(("name".into(),cancel.clone()));
        queue.cursor=200;
        queue.interrupt();
        assert!(cancel.load(Ordering::Acquire));
        assert_eq!(queue.cursor,0);
    }

    #[test]
    fn automatic_results_cannot_replace_newer_or_hidden_profiles_or_bypass_opt_out()->Result<()> {
        let dir=tempfile::tempdir()?;
        let root=dir.path().join("rust");
        let name="writer";
        let scope=[2u8;32];
        let other=[3u8;32];
        let reload=|id|->Result<store::Profiles>{
            let mut profiles=store::Profiles::default();
            profiles.scope=Some(id);
            profiles.overlay(&root)?;
            Ok(profiles)
        };
        let reply=Automatic{info:Some(Profile{name:"automatic".into(),..Default::default()}),expires:WEEK,failed:false};
        let apply=|revision|store::save_automatic(&root,name,revision,&reply,None,&scope);
        assert!(!reload(scope)?.lookup && !store::can_lookup(&root,&scope,name,0)?);
        store::set_lookup(&root,&scope,true)?;
        assert!(reload(scope)?.lookup && !reload(other)?.lookup);
        assert!(store::can_lookup(&root,&scope,name,0)?);
        assert!(!store::can_lookup(&root,&other,name,0)?);
        store::set_lookup(&root,&scope,false)?;
        assert!(apply(0).is_err());
        store::set_lookup(&root,&scope,true)?;
        apply(0)?;
        let manual=Profile{name:"user".into(),..Default::default()};
        store::save(&root,name,1,&Update::Manual(Some(manual)),None)?;
        assert!(!store::can_lookup(&root,&scope,name,2)?);
        assert!(apply(1).is_err() && apply(2).is_err());
        assert_eq!(reload(scope)?.current(name).unwrap().name,"user");
        store::save(&root,name,2,&Update::Manual(None),None)?;
        assert!(apply(3).is_err());
        assert!(reload(scope)?.current(name).is_none());
        store::save(&root,name,3,&Update::Restore,None)?;
        assert_eq!(reload(scope)?.current(name).unwrap().name,"automatic");
        assert!(apply(0).is_err());
        assert!(store::can_lookup(&root,&scope,name,4)?);
        store::set_lookup(&root,&scope,false)?;
        assert!(!reload(scope)?.lookup && reload(scope)?.current(name).is_some());
        Ok(())
    }
}
