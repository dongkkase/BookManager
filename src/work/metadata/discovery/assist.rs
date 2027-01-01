use super::*;
use api::ai::{self,Task as Request};
use anyhow::Context as _;

mod titles;
pub(super) use titles::Titles;
#[cfg(feature="visual-checks")]
mod probe;

struct Pending {
    id:u64,
    cancel:Arc<AtomicBool>,
    picture:Option<Picture>,
    path:PathBuf,
    task:Request,
    recipient:Key,
    index:Option<usize>,
    original:Option<Hit>,
}

impl Pending {
    fn matches(&self,v:&Session)->bool {
        if self.index!=v.current() {return false;}
        match (&self.original,v.current().and_then(|i|v.results.items.get(i))) {
            (None,None)=>true,
            (Some(a),Some(b))=>a.provider==b.provider && a.id==b.id && a.fields==b.fields && a.link==b.link,
            _=>false,
        }
    }
    fn request(&self,link:&Shared)->anyhow::Result<ai::Answer> {
        let access=link.provider_access()?;
        let data=self.picture.as_ref().map(ai::thumbnail_data).transpose()?;
        if self.task==Request::Identify {data.as_ref().context("표지를 먼저 확인하세요.")?;}
        ai::request(&access,self.recipient,self.task,self.original.as_ref(),data.as_deref(),&self.cancel)
    }
}

#[derive(Default)]
pub(super) struct Assist {
    pub translated:bool,
    pub result:Option<Hit>,
    pub(super) running: Option<Request>,
    language:Option<Key>,
    #[cfg(feature="visual-checks")]
    held:Option<Pending>,
    pub(super) status:String,
}

impl Desk {
    pub(super) fn end_assist(&mut self,w:&mut Window,cx:&mut Context<Self>)->bool {
        let state=&mut self.work.metadata;
        let Some(v)=state.explorer.session.as_mut() else {return false;};
        let a=&mut v.assist;
        if a.running.take().is_none() {return false;}
        state.lookup.cancel();
        #[cfg(feature="visual-checks")]
        { a.held=None; }
        a.status.clear();
        self.focus.focus(w,cx);
        cx.notify();
        true
    }

    fn start_assist(&mut self,request:Request,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu!=Menu::MetaSearch {return;}
        let Some(file)=self.metadata_active() else {return;};
        if self.work.metadata.bound.as_ref()!=Some(&file.path) {return;}
        let path=file.path.clone();
        let stamp=file.stamp.clone();
        let cover=file.meta.as_ref().and_then(|v|v.cover.clone());
        let change=file.meta.as_ref().map(|v|v.change.clone()).unwrap_or_default();
        let state=&mut self.work.metadata;
        let d=&mut state.explorer;
        let Some(v)=d.session.as_mut() else {return;};
        if d.saving || state.lookup.pending || v.image_pending || v.assist.running.is_some() {return;}
        if request!=Request::Identify && v.hit().is_none() {return;}
        self.focus.focus(w,cx);
        let index=v.current();
        let a=&mut v.assist;
        a.status.clear();
        if let Request::Translate(lang)=request && a.language==Some(lang) && a.result.is_some() {
            a.translated = !a.translated;
            cx.notify();
            return;
        }
        if request==Request::Identify { d.titles=Titles::default(); }
        if request==Request::Identify && !d.policy.ai_ready {
            a.status=crate::interface::translated!("검색 설정에서 {} 키를 등록하세요.",d.policy.ai);
            cx.notify();
            return;
        }
        let (id,cancel)=state.lookup.begin();
        let pending=Pending {
            id,cancel,path:path.clone(),task:request,recipient:d.policy.recipient(request),index,
            original:index.map(|i|v.results.items[i].clone()),picture:None,
        };
        a.running=Some(request);
        if request==Request::Identify {
            a.status=interface::tr("해당 파일의 표지를 불러오고 있습니다…").into();
            let worker=cx.background_spawn(async move {
                crate::publication::replace::check(&path,&stamp).ok()?;
                let image=match change {
                    Change::Set(data)=>data.preview().ok(),
                    Change::Remove if Media::of(&path)==Media::Audio=>art::full_cover(&path),
                    Change::Remove=>None,
                    Change::Keep=>cover.as_deref().and_then(art::full_bitmap).or_else(||art::full_cover(&path)),
                };
                crate::publication::replace::check(&path,&stamp).ok()?;
                image
            });
            cx.spawn_in(w,async move |view,cx|{
                let picture=worker.await;
                let _=view.update_in(cx,|s,w,cx|{
                    s.submit_assist(Pending{picture,..pending},w,cx);
                });
            }).detach();
        } else {
            self.submit_assist(pending,w,cx);
        }
        cx.notify();
    }

    fn submit_assist(&mut self,pending:Pending,w:&mut Window,cx:&mut Context<Self>) {
        if !self.active_discovery(pending.id,Some(&pending.path)) || pending.cancel.load(Ordering::Acquire) {return;}
        let state=&mut self.work.metadata;
        let d=&mut state.explorer;
        let Some(v)=d.session.as_mut() else {return;};
        if state.bound.as_ref()!=Some(&pending.path) || !pending.matches(v)
            || pending.recipient!=d.policy.recipient(pending.task) {
            self.end_assist(w,cx);
            return;
        }
        if pending.task==Request::Identify && pending.picture.is_none() {
            self.finish_assist(pending,Err(anyhow::anyhow!(interface::tr("표지를 읽을 수 없습니다."))),w,cx);
            return;
        }
        v.assist.status=interface::translated!("{} 응답을 기다리고 있습니다…",pending.recipient);
        cx.notify();
        if self.automated {
            // The isolated UI fixture delivers a reply or cancellation in the next step.
            #[cfg(feature="visual-checks")]
            {
                v.assist.held=Some(pending);
                state.lookup.pending=false;
            }
            return;
        }
        let Some(link)=self.lib.shared.clone() else {
            self.end_assist(w,cx);
            return;
        };
        let worker=cx.background_spawn(async move {
            let answer=pending.request(&link);
            (pending,answer)
        });
        cx.spawn_in(w,async move |view,cx|{
            let (pending,answer)=worker.await;
            let _=view.update_in(cx,|s,w,cx|s.finish_assist(pending,answer,w,cx));
        }).detach();
    }

    fn finish_assist(&mut self,pending:Pending,answer:anyhow::Result<ai::Answer>,w:&mut Window,cx:&mut Context<Self>) {
        if !self.active_discovery(pending.id,Some(&pending.path)) || pending.cancel.load(Ordering::Acquire) {return;}
        let state=&mut self.work.metadata;
        state.lookup.pending=false;
        let Some(v)=state.explorer.session.as_mut() else {return;};
        let applies=pending.matches(v);
        let a=&mut v.assist;
        a.running = None;
        a.status.clear();
        if applies {
            match answer {
                Ok(answer) if pending.task==Request::Identify=>{
                    state.explorer.titles=Titles::new(answer.candidates,answer.references);
                    if self.menu==Menu::MetaSearch {state.dialog_query.focus_handle(cx).focus(w,cx);}
                }
                Ok(answer)=>{
                    if let Request::Translate(lang)=pending.task && let Some(mut hit)=pending.original {
                        a.language=Some(lang);
                        hit.fields.extend(answer.fields);
                        hit.title=get(&hit.fields,"title").to_string();
                        a.result=Some(hit);
                        a.translated=true;
                    }
                }
                Err(e)=>a.status=e.to_string(),
            }
        }
        cx.notify();
    }
}

impl Desk {
    pub(super) fn find_cover_title(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.start_assist(Request::Identify,w,cx);
    }

    pub(super) fn translate_selected(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.start_assist(Request::Translate(interface::LANGUAGES[interface::current()].0),w,cx);
    }

    pub(super) fn assistance(&self,v:&Session,cx:&Context<Self>)->Div {
        let c=self.c;
        let cancel=button(outline(c).child(label("취소",12.,560.,c.muted)),"cancel-assist",c,cx,|s,w,cx|{s.end_assist(w,cx);});
        row().gap(px(7.)).w_full().flex_none().child(line(v.assist.status.clone(),12.,590.,c.muted))
            .child(grow()).child(cancel)
    }
}
