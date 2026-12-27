//! The version button opens a snapshot. A refresh can invalidate an answer
//! but can never change which package the user approved.
use super::*;
use update::{Issue,Offer,Pending};

#[derive(Clone,Copy,Debug,Default,PartialEq)]
enum Choice {
    Dismiss,
    #[default]
    Later,
    Continue,
}

#[derive(Default)]
pub(super) struct Approval {
    selected:Option<Offer>,
    choice:Choice,
    previous:Option<FocusHandle>,
    issue:Option<Issue>,
    pub pending:Option<Pending>,
    #[cfg(feature="visual-checks")]
    attempted:usize,
}

impl Feed {
    fn latest(&self)->Option<&Offer>{
        self.notes.iter().filter_map(|n|n.offer.as_ref()).max_by_key(|offer|offer.version)
    }

    pub(super) fn current_offer(&self)->Option<&Offer>{
        if !self.ready || self.cached || self.busy || self.error.is_some(){return None;}
        self.latest()
    }
}

impl Desk {
    pub(crate) fn version_button(&self,compact:bool,cx:&Context<Self>)->Stateful<Div>{
        let c=self.c;
        let feed=&self.work.releases.feed;
        let current=env!("CARGO_PKG_VERSION");
        let new=feed.current_offer().map(|s|s.version.to_string());
        if compact {
            let kind=crate::shell::BarButton::Version;
            let (ink,bg)=self.bar_colors(kind,new.is_some());
            let title=new.as_ref().map_or_else(||format!("Version {current}"),|v|
                interface::translated!("업데이트 가능: v{} ➔ v{}",current,v));
            let node=row().flex_none().h(px(24.)).px(px(7.)).gap(px(5.)).rounded(px(6.)).bg(bg)
                .when(new.is_some(),|n|n.child(icon("Gift",14.,ink)))
                .child(label(title,11.,if new.is_none() {500.} else {650.},ink));
            return self.bar_button(click(node,"build-version",cx,Self::ask_update),kind,cx);
        }
        let tip=if let Some(v)=&new {interface::format("업데이트 가능  {} → {}",&[current,v])}
            else{interface::format("현재 버전  {}",&[current])};
        let button = {
            let (image, title) = if new.is_some() { ("Download", "업데이트 확인") } else { ("History", "배포 페이지 열기") };
            let node = center().flex_none().min_h(px(interface::row_height(34.))).px(px(13.)).gap(px(6.)).rounded(px(8.)).bg(rgb(c.accent))
                .child(icon(image, 15., c.button)).child(label(title, 12., 620., c.button));
            click(node, "release-build", cx, Self::ask_update)
                .hover(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.12))))
        };
        explain(button,tip,c)
    }

    pub(crate) fn ask_update(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if self.transfer_locked() || self.menu!=Menu::None {return;}
        let r=&mut self.work.releases;
        if r.approval.pending.is_some(){return;}
        r.approval.choice=Choice::Later;
        r.approval.previous=w.focused(cx);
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
            "tab"|"left"|"right"=>{
                let order=[Choice::Dismiss,Choice::Later,Choice::Continue];
                let step=if key=="left" || (key=="tab" && m.shift) {order.len()-1}else{1};
                approval.choice=order[(approval.choice as usize+step)%order.len()];
                cx.notify();
            }
            "escape"=>self.answer_update(false,w,cx),
            "space"|"enter"=>{
                let yes=approval.choice==Choice::Continue;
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
        approval.choice=Choice::Later;
        approval.previous=w.focused(cx);
        self.pop(Menu::Update,w,cx);
    }

    fn answer_update(&mut self,yes:bool,w:&mut Window,cx:&mut Context<Self>){
        if self.menu!=Menu::Update{return;}
        self.menu=Menu::None;
        let previous=self.work.releases.approval.previous.take();
        previous.as_ref().unwrap_or(&self.focus).focus(w,cx);
        cx.notify();
        let r=&mut self.work.releases;
        let issue=r.approval.issue.take();
        let selection=r.approval.selected.take();
        r.approval.choice=Choice::Later;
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
        let version=r.selected.as_ref().map(|s|s.version.to_string());
        let (symbol,description,action)=if let Some(issue)=r.issue {
            let action=match issue {
                Issue::Missing|Issue::NoKey|Issue::Unsupported|Issue::Development=>"GitHub에서 보기",
                Issue::Stale|Issue::Signature|Issue::Address=>"목록 새로고침",
                _=>"다시 시도",
            };
            ("AlertCircle",interface::tr(issue.message()).to_owned(),action)
        }else if let Some(version)=&version {
            ("Download",interface::translated!("v{} 버전을 다운로드한 뒤 앱을 종료하고 실행 파일을 교체합니다. 계속하시겠습니까?",version),
                "다운로드 및 설치")
        }else{
            ("History",interface::tr("업데이트 페이지로 이동하시겠습니까?").to_owned(),"배포 페이지 열기")
        };
        let focus=|node:Div,choice|node.relative().when(choice==r.choice,|n|n.child(keyboard_ring(c,8.,4.)));
        let close=button(focus(header_icon("X",false,c),Choice::Dismiss),"update-dismiss",c,cx,
            |s,w,cx|s.answer_update(false,w,cx));
        let header=row().w_full().flex_none().px(px(20.)).py(px(14.)).justify_between().border_b_1().border_color(rgb(c.line))
            .child(label("업데이트 확인",16.,700.,c.ink)).child(explain(close,"닫기",c));
        let versions=row().gap(px(10.)).flex_wrap().child(label(env!("CARGO_PKG_VERSION"),13.,400.,c.muted))
            .when_some(version,|n,v|n.child(icon("ArrowRight",14.,c.muted)).child(label(v,13.,700.,c.ink)));
        let details=row().w_full().gap(px(14.))
            .child(center().flex_none().size(px(48.)).bg(rgb(c.tint)).rounded(px(13.)).child(icon(symbol,22.,c.accent)))
            .child(col().flex_1().gap(px(2.)).child(label("BookManager",13.,700.,c.ink)).child(versions));
        let text=label(description,12.,400.,c.muted).line_height(px(interface::size(12.)*1.65)).whitespace_normal()
            .when(r.issue.is_some(),|n|n.rounded(c.round(8.)).bg(rgb(mix(c.card,c.danger,0.1))).text_color(rgb(c.danger))
                .px(px(12.)).py(px(10.)));
        let body=col().w_full().flex_none().px(px(20.)).py(px(24.)).gap(px(18.)).child(details).child(text);
        let mut footer=row().w_full().flex_none().gap(px(10.)).px(px(20.)).py(px(14.)).flex_wrap()
            .justify_end().border_t_1().border_color(rgb(c.line));
        for (title,choice) in [(if r.issue.is_some() {"닫기"}else{"나중에"},Choice::Later),(action,Choice::Continue)] {
            let accept=choice==Choice::Continue;
            let item=center().min_h(px(interface::row_height(34.))).px(px(13.)).rounded(c.round(4.))
                .when(accept,|n|n.bg(rgb(c.accent)))
                .child(label(title,12.,620.,if accept {c.button}else{c.ink}).whitespace_normal());
            let pick=click(focus(item,choice),("update-choice",choice as usize),cx,move|s,w,cx|s.answer_update(accept,w,cx))
                .hover(move|n|n.bg(rgb(if accept {mix(c.accent,c.ink,0.12)}else{c.hover})))
                .active(move|n|n.bg(rgb(if accept {mix(c.accent,c.ink,0.22)}else{c.tint})));
            footer=footer.child(pick);
        }
        let dialog=card(c).bg(rgb(c.card)).shadow(c.floating_shadow()).w(px(438.)).max_w_full().max_h_full().occlude()
            .id("update-dialog").overflow_y_scroll().child(header).child(body).child(footer);
        center().absolute().inset_0().p(px(16.)).child(div().absolute().inset_0().occlude()
            .child(crate::style::backdrop(c.scrim(),6.)).id("update-backdrop")
            .on_click(cx.listener(|s,_,w,cx|s.answer_update(false,w,cx)))).child(dialog)
    }

    #[cfg(feature="visual-checks")]
    pub(super) fn update_report(&self)->serde_json::Value{
        let a=&self.work.releases.approval;
        serde_json::json!({
            "shown":self.menu==Menu::Update,
            "selected":a.selected.as_ref().map(|o|o.version.to_string()),"yes":a.choice==Choice::Continue,"focus":format!("{:?}",a.choice),
            "attempted":a.attempted,"armed":a.pending.is_some(),"error":a.issue.map(|e|format!("{e:?}"))
        })
    }
}
