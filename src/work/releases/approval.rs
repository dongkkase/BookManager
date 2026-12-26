//! The version button opens a snapshot. A refresh can invalidate an answer
//! but can never change which package the user approved.
use super::*;
use update::{Issue,Offer,Pending};

#[derive(Default)]
pub(super) struct Approval {
    selected:Option<Offer>,
    yes:bool,
    issue:Option<Issue>,
    pub pending:Option<Pending>,
    #[cfg(feature="visual-checks")]
    attempted:usize,
}

impl Feed {
    fn latest(&self)->Option<&Offer>{
        self.notes.iter().filter_map(|n|n.offer.as_ref()).max_by_key(|offer|offer.version)
    }

    fn current_offer(&self)->Option<&Offer>{
        if !self.ready || self.cached || self.busy || self.error.is_some(){return None;}
        self.latest()
    }
}

impl Desk {
    pub(crate) fn brand_button(&self,compact:bool,show_title:bool,cx:&Context<Self>)->Stateful<Div>{
        let c=self.c;
        let current=env!("CARGO_PKG_VERSION");
        let next=self.work.releases.feed.current_offer();
        let tip=next.map_or_else(||interface::format("현재 버전  {}",&[current]),|offer|
            interface::format("업데이트 가능  {} → {}",&[current,&offer.version.to_string()]));
        let title=col().min_w_0().child(line("BookManager",16.,710.,c.ink)
            .font_family("Helvetica Neue").text_size(px(16.)).line_height(px(23.)))
            .when(compact,|n|n.child(line(format!("v{current}"),10.,610.,c.muted)
                .text_size(px(11.)).line_height(px(14.))));
        let badge=row().relative().rounded(px(6.)).gap(px(7.)).min_w_0().child(icon("Brand",26.,c.accent))
            .when(show_title, |n| n.child(title)).when(next.is_some(),|n|n.child(dot(7.,c.accent).absolute().left(px(20.)).top_0()));
        explain(button(badge,"brand-version",c,cx,Self::ask_update),tip,c)
    }

    pub(crate) fn version_button(&self,compact:bool,cx:&Context<Self>)->Stateful<Div>{
        let c=self.c;
        let feed=&self.work.releases.feed;
        let current=env!("CARGO_PKG_VERSION");
        let new=feed.current_offer().map(|s|s.version.to_string());
        let tip=if let Some(v)=&new {interface::format("업데이트 가능  {} → {}",&[current,v])}
            else{interface::format("현재 버전  {}",&[current])};
        let ink=if new.is_some(){c.accent}else{c.muted};
        let caption=match &new {
            Some(latest) if !compact=>format!("v{current} → {latest}"),
            _=>format!("v{current}"),
        };
        let button=button(row().flex_none().h(px(25.)).px(px(7.)).gap(px(5.)).rounded(px(6.))
            .when(new.is_some(),|n|n.bg(rgb(c.tint)).child(icon("Gift",14.,ink)))
            .child(label(caption,if compact {11.}else{12.},650.,ink)),
            if self.work.tab==Tab::Releases && !compact {"release-build"}else{"build-version"},c,cx,Self::ask_update);
        explain(button,tip,c)
    }

    pub(crate) fn ask_update(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if self.transfer_locked() || self.menu!=Menu::None {return;}
        let r=&mut self.work.releases;
        if r.approval.pending.is_some(){return;}
        r.approval.yes=false;
        r.approval.issue=None;
        r.approval.selected=r.feed.current_offer().cloned();
        self.pop(Menu::Update,w,cx);
    }

    pub(crate) fn update_key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>){
        cx.stop_propagation();
        if e.is_held || e.prefer_character_input{return;}
        let m=e.keystroke.modifiers;
        if m.alt || m.control || m.platform{return;}
        let key=e.keystroke.key.as_str();
        let approval=&mut self.work.releases.approval;
        match key {
            "tab"|"left"|"right"=>{approval.yes = !approval.yes;cx.notify();}
            "escape"=>self.answer_update(false,w,cx),
            "space"|"enter"=>{
                let yes=approval.yes;
                self.answer_update(yes,w,cx);
            }
            _=>{}
        }
    }

    fn update_error(&mut self,issue:Issue,w:&mut Window,cx:&mut Context<Self>){
        if self.exit.active(){return;}
        if self.menu!=Menu::None || issue==Issue::Cancelled{
            self.message(issue.message(),cx);
            return;
        }
        let approval=&mut self.work.releases.approval;
        approval.issue=Some(issue);
        approval.yes=false;
        self.pop(Menu::Update,w,cx);
    }

    fn answer_update(&mut self,yes:bool,w:&mut Window,cx:&mut Context<Self>){
        if self.menu!=Menu::Update{return;}
        self.menu=Menu::None;
        self.focus.focus(w,cx);
        cx.notify();
        let r=&mut self.work.releases;
        let issue=r.approval.issue.take();
        let selection=r.approval.selected.take();
        r.approval.yes=false;
        if !yes || self.transfer_locked(){return;}
        if let Some(issue)=issue {
            if matches!(issue,Issue::Missing|Issue::NoKey|Issue::Unsupported|Issue::Development) {
                self.open_help_link(feed::ROOT,cx);
            } else if matches!(issue,Issue::Stale|Issue::Signature|Issue::Address){
                self.refresh_releases(cx);
            } else {self.ask_update(w,cx);}
            return;
        }
        let Some(offer)=selection else{
            self.open_help_link(feed::ROOT,cx);
            return;
        };
        if self.work.metadata_draft(){
            self.update_error(Issue::Unsaved,w,cx);
            return;
        }
        if self.work.releases.feed.current_offer()!=Some(&offer){
            self.update_error(Issue::Stale,w,cx);
            return;
        }
        #[cfg(feature="visual-checks")]
        {self.work.releases.approval.attempted+=1;}
        self.run_job("업데이트 준비",w,cx,move|progress|Ok(update::prepare(offer,progress)),
            |s,result,w,cx|match result {
                Ok(pending) if !s.exit.active() && s.menu==Menu::None=>{
                    s.work.releases.approval.pending=Some(pending);
                    s.request_exit(w,cx);
                }
                Ok(_)=>s.message(Issue::Cancelled.message(),cx),
                Err(issue)=>s.update_error(issue,w,cx),
            });
    }

    pub(crate) fn disarm_update(&mut self){
        self.work.releases.approval.pending=None;
    }

    pub(crate) fn apply_update_on_exit(&mut self)->bool{
        self.work.releases.approval.pending.take().is_none_or(|pending|pending.commit().is_ok())
    }

    pub(crate) fn update_view(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let r=&self.work.releases.approval;
        let current=env!("CARGO_PKG_VERSION");
        let mut body=col().w_full().p(px(11.)).gap(px(14.));
        let (detail,yes,no)=if let Some(issue)=r.issue{
            let action=match issue {
                Issue::Missing|Issue::NoKey|Issue::Unsupported|Issue::Development=>"GitHub에서 보기",
                Issue::Stale|Issue::Signature|Issue::Address=>"목록 새로고침",
                _=>"다시 시도",
            };
            (issue.message(),action,"닫기")
        }else if let Some(version)=r.selected.as_ref().map(|s|s.version){
            body=body.child(row().gap(px(12.)).child(icon("Gift",22.,c.accent))
                .child(label(format!("v{current}  →  v{version}"),17.,720.,c.ink)));
            ("업데이트를 설치할까요? 파일을 확인한 뒤 앱을 종료하고 새 버전으로 다시 엽니다.","예","아니요")
        }else{
            body=body.child(label(format!("BookManager  v{current}"),16.,720.,c.ink));
            ("GitHub에서 BookManager 배포 페이지를 열까요?","예","아니요")
        };
        let mut controls=row().gap(px(8.)).child(grow());
        for (i,(title,accept)) in [(no,false),(yes,true)].into_iter().enumerate(){
            let focused=accept==r.yes;
            let node=outline(c).min_w(px(80.)).h(px(33.)).justify_center()
                .when(focused,|n|n.bg(rgb(c.tint)).border_color(rgb(c.accent)))
                .child(label(title,12.5,640.,if focused {c.accent}else{c.ink}));
            controls=controls.child(button(node,("update-choice",i),c,cx,move|s,w,cx|s.answer_update(accept,w,cx)));
        }
        body.child(div().w_full().text_size(px(interface::size(13.))).line_height(px(interface::size(21.)))
            .text_color(rgb(c.ink)).child(interface::tr(detail))).child(controls)
    }

    #[cfg(feature="visual-checks")]
    pub(super) fn update_report(&self)->serde_json::Value{
        let a=&self.work.releases.approval;
        serde_json::json!({
            "shown":self.menu==Menu::Update,
            "selected":a.selected.as_ref().map(|o|o.version.to_string()),"yes":a.yes,
            "attempted":a.attempted,"armed":a.pending.is_some(),"error":a.issue.map(|e|format!("{e:?}"))
        })
    }
}
