use super::*;
use api::ai::{self,Task as Request};
use anyhow::Context as _;

const LANGUAGES:[(Key,Key);3]=[("ko","한국어"),("en","English"),("ja","日本語")];

#[derive(Default)]
pub(super) struct Assist {
    pub translated:bool,
    pub result:Option<Hit>,
    pub busy:bool,
    confirm:Option<Request>,
    pub(super) preview:Option<Picture>,
    language:usize,
    candidates:Vec<String>,
    selected:usize,
    status:String,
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
        if d.saving || state.lookup.pending || v.image_pending {return;}
        if request!=Request::Identify && v.hit().is_none() {return;}
        self.focus.focus(w,cx);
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
        a.confirm=Some(request);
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

    fn request_assist(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated {return;}
        let Some(link)=self.lib.shared.clone() else {return;};
        let state=&mut self.work.metadata;
        let Some(guard)=state.bound.clone() else {return;};
        let d=&mut state.explorer;
        let Some(v)=d.session.as_mut() else {return;};
        if v.assist.busy || d.saving || state.lookup.pending {return;}
        let Some(task)=v.assist.confirm.take() else {return;};
        let hit=v.current().map(|i|v.results.items[i].clone());
        let recipient=d.policy.recipient(task);
        let picture=v.assist.preview.clone();
        v.assist.busy=true;
        v.assist.status=crate::interface::translated!("{} 응답을 기다리고 있습니다…",recipient);
        let (id,cancel)=state.lookup.begin();
        let worker=cx.background_spawn(async move {
            let access=link.provider_access()?;
            let data=picture.as_ref().map(ai::thumbnail_data).transpose()?;
            if task==Request::Identify {data.as_ref().context("표지를 먼저 확인하세요.")?;}
            ai::request(&access,recipient,task,hit.as_ref(),data.as_deref(),&cancel)
        });
        cx.spawn_in(w,async move |view,cx|{
            let result=worker.await;
            let _=view.update_in(cx,|s,w,cx|{
                if !s.active_discovery(id,&guard) {return;}
                let state=&mut s.work.metadata;
                state.lookup.pending=false;
                let Some(v)=state.explorer.session.as_mut() else {return;};
                let a=&mut v.assist;
                a.busy=false;
                if let Some(pic)=a.preview.take() {cx.drop_image(pic,Some(w));}
                match result {
                    Ok(answer) if task==Request::Identify=>{
                        a.status=crate::interface::translated!("웹 검색 대조 · 자료 {}건",answer.references);
                        a.candidates=answer.candidates;
                        a.selected=0;
                    }
                    Ok(answer)=>{
                        if let Some(i)=v.visible.get(v.selected) {
                            let mut hit=v.results.items[*i].clone();
                            hit.fields.extend(answer.fields);
                            hit.title=get(&hit.fields,"title").to_string();
                            a.result=Some(hit);
                            a.translated=true;
                            a.status.clear();
                        }
                    }
                    Err(e)=>a.status=e.to_string(),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }
}

impl Desk {
    fn set_candidate(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        let state=&mut self.work.metadata;
        let Some(v)=&mut state.explorer.session else {return;};
        let Some(text)=v.assist.candidates.get(i) else {return;};
        state.query.update(cx,|f,cx|f.set(text,w,cx));
        v.assist.candidates.clear();
        v.assist.status.clear();
        state.query.focus_handle(cx).focus(w,cx);
        cx.notify();
    }

    pub(super) fn assist_key(&mut self,key:&str,w:&mut Window,cx:&mut Context<Self>)->bool {
        let Some(v)=&mut self.work.metadata.explorer.session else {return false;};
        let a=&mut v.assist;
        if a.confirm.is_some() || a.busy {return matches!(key,"up"|"down"|"enter"|"s"|"c"|"x");}
        if a.candidates.is_empty() {return false;}
        match key {
            "up"|"down"=>{
                a.selected=a.selected.saturating_add_signed(if key=="up" {-1} else {1}).min(a.candidates.len()-1);
                cx.notify();
            }
            "enter"=>{let i=a.selected;self.set_candidate(i,w,cx);}
            _=>return false,
        }
        true
    }

    pub(super) fn assistance(&self,v:&Session,cx:&Context<Self>)->(Div,f32) {
        let c=self.c;
        let d=&self.work.metadata.explorer;
        let a=&v.assist;
        let mut controls=row().gap(px(7.)).w_full().flex_none();
        let cancel=button(outline(c).child(label("취소",12.,560.,c.muted)),"cancel-assist",c,cx,|s,w,cx|{s.end_assist(w,cx);});
        if a.busy {
            return (controls.child(line(a.status.clone(),12.,590.,c.muted)).child(grow()).child(cancel),40.);
        }
        if let Some(task)=a.confirm {
            let title=match task {
                Request::Translate(_)=>"선택한 결과의 제목, 저자, 태그, 줄거리 등 서지 정보를 번역합니다.",
                Request::Identify=>"이 표지를 축소해 전송하고 읽은 글자를 웹 검색으로 대조합니다.",
            };
            if let Some(pic)=a.preview.as_ref() {
                controls=controls.child(img(pic.clone()).w(px(55.)).h(px(72.)).object_fit(ObjectFit::Contain));
            }
            let node=controls.child(col().gap(px(3.)).flex_1().min_w_0()
                .child(label(crate::interface::translated!("{}에 전송 · 요금이 발생할 수 있습니다",d.policy.recipient(task)),12.5,650.,c.ink))
                .child(label(title,12.,530.,c.muted).whitespace_normal())).child(cancel)
                .child(button(chip("Check","전송",c),"send-meta",c,cx,Self::request_assist));
            return (node,if a.preview.is_some() {82.} else {54.});
        }
        if !a.candidates.is_empty() {
            let mut items=col().w_full().gap(px(3.));
            for (i,title) in a.candidates.iter().enumerate() {
                let active=a.selected==i;
                let node=row().w_full().h(px(28.)).px(px(9.)).rounded(px(5.)).when(active,|e|e.bg(rgb(c.tint)))
                    .child(line(title.clone(),13.,600.,if active {c.accent} else {c.ink}));
                items=items.child(button(node,("cover-candidate",i),c,cx,move |s,w,cx|s.set_candidate(i,w,cx)));
            }
            let size=49.+a.candidates.len() as f32*31.;
            return (col().w_full().gap(px(6.)).child(controls.child(label("검색어 후보",13.,650.,c.ink))
                .child(label(a.status.clone(),11.5,540.,c.muted)).child(grow()).child(cancel)).child(items),size);
        }
        controls=controls.child(button(chip("Sparkles","표지로 제목 추정",c),"identify-local",c,cx,
            |s,w,cx|s.prompt_assist(Request::Identify,w,cx))).child(line(a.status.clone(),12.,540.,c.muted).flex_1());
        if v.hit().is_some() {
            let (language,name)=LANGUAGES[a.language];
            let text=if a.translated {"원문"} else {"번역"};
            controls=controls.child(button(outline(c).child(label(name,12.,600.,c.muted)).child(icon("ChevronRight",13.,c.muted)),
                "translate-language",c,cx,|s,_,_|{
                    if let Some(v)=s.work.metadata.explorer.session.as_mut() {
                        v.assist.language=(v.assist.language+1)%LANGUAGES.len();
                        v.assist.translated=false;
                        v.assist.result=None;
                    }
                })).child(button(outline(c).child(label(text,12.,630.,c.accent)),"translate-selection",c,cx,
                    move |s,w,cx|s.prompt_assist(Request::Translate(language),w,cx)));
        }
        (controls,40.)
    }
}
