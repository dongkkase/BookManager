use super::*;
use api::ai::{self,Task as Request};
use anyhow::Context as _;

#[cfg(feature="visual-checks")]
mod probe;

const LANGUAGES:[(Key,Key);3]=[("ko","한국어"),("en","English"),("ja","日本語")];

struct Approval {
    path:PathBuf,
    task:Request,
    recipient:Key,
    index:Option<usize>,
    original:Option<Hit>,
}

impl Approval {
    fn matches(&self,v:&Session)->bool {
        if self.index!=v.current() {return false;}
        match (&self.original,v.current().and_then(|i|v.results.items.get(i))) {
            (None,None)=>true,
            (Some(a),Some(b))=>a.provider==b.provider && a.id==b.id && a.fields==b.fields && a.link==b.link,
            _=>false,
        }
    }
}

struct Pending {
    approval:Approval,
    id:u64,
    cancel:Arc<AtomicBool>,
    picture:Option<Picture>,
}

impl Pending {
    fn request(&self,link:&Shared)->anyhow::Result<ai::Answer> {
        let access=link.provider_access()?;
        let a=&self.approval;
        let data=self.picture.as_ref().map(ai::thumbnail_data).transpose()?;
        if a.task==Request::Identify {data.as_ref().context("표지를 먼저 확인하세요.")?;}
        ai::request(&access,a.recipient,a.task,a.original.as_ref(),data.as_deref(),&self.cancel)
    }
}

#[derive(Default)]
pub(super) struct Assist {
    pub translated:bool,
    pub result:Option<Hit>,
    pub busy:bool,
    confirm:Option<Approval>,
    pub(super) preview:Option<Picture>,
    language:usize,
    candidates:Vec<ai::Title>,
    selected:usize,
    pub(super) status:String,
}

impl Desk {
    pub(super) fn end_assist(&mut self,w:&mut Window,cx:&mut Context<Self>)->bool {
        let state=&mut self.work.metadata;
        let Some(v)=state.explorer.session.as_mut() else {return false;};
        let a=&mut v.assist;
        if a.confirm.is_none() && !a.busy && a.candidates.is_empty() {return false;}
        if a.busy {state.lookup.cancel();}
        a.busy=false;
        a.confirm=None;
        a.candidates.clear();
        a.status.clear();
        if let Some(pic)=a.preview.take() {cx.drop_image(pic,Some(w));}
        self.focus.focus(w,cx);
        cx.notify();
        true
    }

    fn prompt_assist(&mut self,request:Request,w:&mut Window,cx:&mut Context<Self>) {
        let Some(file)=self.metadata_active() else {return;};
        let path=file.path.clone();
        let stamp=file.stamp.clone();
        let cover=file.meta.as_ref().and_then(|v|v.cover.clone());
        let change=file.meta.as_ref().map(|v|v.change.clone()).unwrap_or_default();
        let state=&mut self.work.metadata;
        let d=&mut state.explorer;
        let Some(v)=d.session.as_mut() else {return;};
        if d.saving || state.lookup.pending || v.image_pending || v.assist.confirm.is_some() || v.assist.busy {return;}
        if request!=Request::Identify && v.hit().is_none() {return;}
        self.focus.focus(w,cx);
        let index=v.current();
        let a=&mut v.assist;
        a.status.clear();
        if request!=Request::Identify && a.result.is_some() {
            a.translated = !a.translated;
            cx.notify();
            return;
        }
        if request==Request::Identify && !d.policy.ai_ready {
            a.status=crate::interface::translated!("검색 설정에서 {} 키를 등록하세요.",d.policy.ai);
            cx.notify();
            return;
        }
        a.confirm=Some(Approval{path:path.clone(),task:request,recipient:d.policy.recipient(request),index,
            original:index.map(|i|v.results.items[i].clone())});
        if request==Request::Identify {
            a.busy=true;
            a.status="해당 파일의 표지를 불러오고 있습니다…".into();
            let (id,_)=state.lookup.begin();
            let guard=path.clone();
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
            cx.spawn(async move |view,cx|{
                let preview=worker.await;
                let _=view.update(cx,|s,cx|{
                    if !s.active_discovery(id,&guard) {return;}
                    let state=&mut s.work.metadata;
                    state.lookup.pending=false;
                    if let Some(v)=&mut state.explorer.session {
                        let a=&mut v.assist;
                        a.preview=preview;
                        a.busy=false;
                        a.status.clear();
                        if a.preview.is_none() {a.confirm=None;a.status="표지를 읽을 수 없습니다.".into();}
                    }
                    cx.notify();
                });
            }).detach();
        }
        cx.notify();
    }

    fn begin_assist(&mut self,w:&mut Window,cx:&mut Context<Self>)->Option<Pending> {
        if self.menu!=Menu::MetaSearch {return None;}
        let path=&self.metadata_active()?.path;
        let state=&self.work.metadata;
        let d=&state.explorer;
        let v=d.session.as_ref()?;
        if v.assist.busy || d.saving || state.lookup.pending {return None;}
        let prompt=v.assist.confirm.as_ref()?;
        if *path!=prompt.path || state.bound.as_ref()!=Some(path) || !prompt.matches(v)
            || prompt.recipient!=d.policy.recipient(prompt.task) || prompt.task==Request::Identify && v.assist.preview.is_none() {
            self.end_assist(w,cx);
            return None;
        }
        let state=&mut self.work.metadata;
        let a=&mut state.explorer.session.as_mut()?.assist;
        let approval=a.confirm.take()?;
        let picture=a.preview.clone();
        a.busy=true;
        a.status=crate::interface::translated!("{} 응답을 기다리고 있습니다…",approval.recipient);
        let (id,cancel)=state.lookup.begin();
        cx.notify();
        Some(Pending{approval,id,cancel,picture})
    }

    fn request_assist(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated {return;}
        let Some(link)=self.lib.shared.clone() else {return;};
        let Some(pending)=self.begin_assist(w,cx) else {return;};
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
        let approval=pending.approval;
        if !self.active_discovery(pending.id,&approval.path) || pending.cancel.load(Ordering::Acquire) {return;}
        let state=&mut self.work.metadata;
        state.lookup.pending=false;
        let Some(v)=state.explorer.session.as_mut() else {return;};
        let applies=approval.matches(v);
        let a=&mut v.assist;
        a.busy=false;
        a.status.clear();
        if let Some(pic)=a.preview.take() {cx.drop_image(pic,Some(w));}
        if applies {
            match answer {
                Ok(answer) if approval.task==Request::Identify=>{
                    a.status=crate::interface::translated!("웹 검색 대조 · 자료 {}건",answer.references);
                    a.candidates=answer.candidates;
                    a.selected=0;
                    if self.menu==Menu::MetaSearch {state.query.focus_handle(cx).focus(w,cx);}
                }
                Ok(answer)=>{
                    if let Some(mut hit)=approval.original {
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
        self.prompt_assist(Request::Identify,w,cx);
    }

    pub(super) fn translate_selected(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(v) = &self.work.metadata.explorer.session {
            self.prompt_assist(Request::Translate(LANGUAGES[v.assist.language].0),w,cx);
        }
    }

    fn next_assist_language(&mut self,_:&mut Window,cx:&mut Context<Self>) {
        if let Some(v)=self.work.metadata.explorer.session.as_mut() {
            let a=&mut v.assist;
            if a.busy || a.confirm.as_ref().is_some_and(|request| request.task == Request::Identify) { return; }
            a.language=(a.language+1)%LANGUAGES.len();
            if let Some(confirm) = &mut a.confirm {
                confirm.task = Request::Translate(LANGUAGES[a.language].0);
                confirm.recipient = self.work.metadata.explorer.policy.recipient(confirm.task);
            }
            a.translated=false;
            a.result=None;
            a.status.clear();
            cx.notify();
        }
    }

    fn set_candidate(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        let state=&mut self.work.metadata;
        let Some(v)=&mut state.explorer.session else {return;};
        let Some(candidate)=v.assist.candidates.get(i) else {return;};
        state.query.update(cx,|f,cx|f.set(&candidate.title,w,cx));
        v.assist.candidates.clear();
        v.assist.status.clear();
        self.discover(1,false,w,cx);
        cx.notify();
    }

    pub(super) fn assist_key(&mut self,key:&str,w:&mut Window,cx:&mut Context<Self>)->bool {
        let Some(v)=&mut self.work.metadata.explorer.session else {return false;};
        let a=&mut v.assist;
        if a.confirm.is_some() || a.busy {return matches!(key,"up"|"down"|"enter"|"s"|"c"|"x");}
        if a.candidates.is_empty() {return false;}
        match key {
            "up"|"down"=>{
                let len=a.candidates.len();
                a.selected=(a.selected+if key=="up" {len-1} else {1})%len;
                cx.notify();
            }
            "enter"=>{let i=a.selected;self.set_candidate(i,w,cx);}
            _=>return false,
        }
        true
    }

    pub(super) fn assistance(&self,v:&Session,cx:&Context<Self>)->(Div,f32) {
        let c=self.c;
        let a=&v.assist;
        let mut controls=row().gap(px(7.)).w_full().flex_none();
        let cancel=button(outline(c).child(label("취소",12.,560.,c.muted)),"cancel-assist",c,cx,|s,w,cx|{s.end_assist(w,cx);});
        if a.busy {
            return (controls.child(line(a.status.clone(),12.,590.,c.muted)).child(grow()).child(cancel),40.);
        }
        if let Some(approval)=a.confirm.as_ref() {
            let title=match approval.task {
                Request::Translate(_)=>"선택한 결과의 제목, 저자, 태그, 줄거리 등 서지 정보를 번역합니다.",
                Request::Identify=>"이 표지를 축소해 전송하고 읽은 글자를 웹 검색으로 대조합니다.",
            };
            if let Some(pic)=a.preview.as_ref() {
                controls=controls.child(img(pic.clone()).w(px(55.)).h(px(72.)).object_fit(ObjectFit::Contain));
            }
            if matches!(approval.task, Request::Translate(_)) {
                let lang = outline(c).child(label(LANGUAGES[a.language].1,12.,600.,c.muted)).child(icon("ChevronRight",13.,c.muted));
                controls = controls.child(button(lang,"translate-language",c,cx,Self::next_assist_language));
            }
            let node=controls.child(col().gap(px(3.)).flex_1().min_w_0()
                .child(label(crate::interface::translated!("{}에 전송 · 요금이 발생할 수 있습니다",approval.recipient),12.5,650.,c.ink))
                .child(label(title,12.,530.,c.muted).whitespace_normal())).child(cancel)
                .child(button(chip("Check","전송",c),"send-meta",c,cx,Self::request_assist));
            return (node,if a.preview.is_some() {82.} else {54.});
        }
        if !a.candidates.is_empty() {
            let mut items=col().w_full().gap(px(3.));
            for (i,candidate) in a.candidates.iter().enumerate() {
                let active=a.selected==i;
                let node=row().w_full().h(px(28.)).gap(px(10.)).px(px(9.)).rounded(px(5.)).when(active,|e|e.bg(rgb(c.tint)))
                    .child(line(candidate.kind,11.5,540.,c.muted).w(px(96.)).flex_none())
                    .child(line(candidate.title.clone(),13.,600.,if active {c.accent} else {c.ink}).min_w_0())
                    .when(!candidate.author.is_empty(),|n|n.child(line(format!("({})",candidate.author),12.,520.,c.muted).min_w_0()));
                items=items.child(button(node,("cover-candidate",i),c,cx,move |s,w,cx|s.set_candidate(i,w,cx))
                    .on_hover(cx.listener(move |s,inside:&bool,_,cx|{
                        if *inside && let Some(v)=s.work.metadata.explorer.session.as_mut() && i<v.assist.candidates.len() {
                            v.assist.selected=i;
                            cx.notify();
                        }
                    })));
            }
            let size=49.+a.candidates.len() as f32*31.;
            return (col().w_full().gap(px(6.)).child(controls.child(label("검색어 후보",13.,650.,c.ink))
                .child(label(a.status.clone(),11.5,540.,c.muted))
                .child(line(crate::interface::translated!("선택하면 {}에서 바로 검색합니다.",v.source.name()),11.5,540.,c.muted).flex_1())
                .child(cancel)).child(items),size);
        }
        (div(), 0.)
    }
}
