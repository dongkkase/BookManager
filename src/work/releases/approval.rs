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
    pub waiting:bool,
    opening:Option<gpui::Task<()>>,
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
    pub(in crate::work) fn footer_version_label(&self, cx: &App) -> String {
        let current = env!("CARGO_PKG_VERSION");
        if self.preparing_update(cx) {
            interface::tr("업데이트 다운로드 중...").to_owned()
        } else if let Some(offer) = self.work.releases.feed.current_offer() {
            interface::translated!("업데이트 가능: v{} ➔ v{}", current, offer.version)
        } else {
            format!("Version {current}")
        }
    }

    pub(crate) fn footer_version(&self, w: &Window, cx: &Context<Self>) -> (Stateful<Div>, f32) {
        let kind = crate::shell::BarButton::Version;
        let offer = self.work.releases.feed.current_offer();
        let (ink, bg) = self.bar_colors(kind, offer.is_some());
        let title = self.footer_version_label(cx);
        let weight = if offer.is_some() { 650. } else { 500. };
        let face = Lettering::workspace(11., weight, ink);
        let text = face.shape(&title, w);
        let width = f32::from(text.width) + 14. + if offer.is_some() { 19. } else { 0. };
        let node = row().flex_none().h(px(footer_hit())).px(px(7.)).gap(px(5.)).rounded(px(6.)).bg(bg)
            .when(offer.is_some(), |n| n.child(icon("Gift", 14., ink)))
            .child(shaped_caption(text, face.size * 1.25));
        if self.work_busy() {
            return (node.id("build-version"), width);
        }
        (self.bar_button(click(node, "build-version", cx, Self::ask_update), kind, cx), width)
    }

    pub(crate) fn version_button(&self, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let feed = &self.work.releases.feed;
        let (image, title) = if feed.current_offer().is_some() {
            ("Download", "업데이트 확인")
        } else { ("History", "배포 페이지 열기") };
        let key = shell::BarButton::Release("build", 0);
        let inactive = feed.busy && !feed.ready;
        let t = if inactive { 0. } else { self.bar_hover.amount(key) };
        let face = Lettering::workspace(12., 800., c.button);
        let node = center().flex_none().min_h(px(interface::size(34.))).px(px(13.)).gap(px(6.)).rounded(px(8.))
            .bg(rgb(mix(c.accent, c.hover, t)))
            .child(icon(image, 15., c.button)).child(shaped_caption(face.shape(interface::tr(title), w), face.size * 1.25));
        if inactive {
            node.id("release-build").opacity(0.5)
        } else {
            self.bar_button(click(node, "release-build", cx, Self::ask_update), key, cx)
        }
    }

    pub(crate) fn ask_update(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if self.transfer_locked() || self.menu!=Menu::None {return;}
        let r=&mut self.work.releases;
        if r.approval.pending.is_some(){return;}
        r.approval.choice=Choice::Later;
        r.approval.opening=None;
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
            "tab"=>{
                let choices=[Choice::Dismiss,Choice::Later,Choice::Continue];
                let order=if approval.waiting {&choices[..2]} else {&choices[..]};
                let step=if m.shift {order.len()-1}else{1};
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

    fn update_error(&mut self,issue:Issue,offer:Offer,previous:Option<FocusHandle>,w:&mut Window,cx:&mut Context<Self>){
        if self.exit.active(){return;}
        if self.menu!=Menu::None || issue==Issue::Cancelled{
            self.message(issue.message(),cx);
            return;
        }
        let approval=&mut self.work.releases.approval;
        approval.selected=Some(offer);
        approval.issue=Some(issue);
        approval.choice=Choice::Later;
        approval.previous=previous.filter(|source| source.is_rendered(w)).or_else(|| w.focused(cx));
        self.pop(Menu::Update,w,cx);
    }

    // Keep the dialog and its original trigger alive until the OS accepts
    // the request. Dismissing the dialog also drops its completion handler.
    fn open_release_page(&mut self,w:&mut Window,cx:&mut Context<Self>){
        let approval=&mut self.work.releases.approval;
        if approval.opening.is_some(){return;}
        approval.choice=Choice::Continue;
        let enabled=self.lib.local && !self.automated && !cfg!(feature="visual-checks");
        let task=cx.background_spawn(async move {enabled && crate::launch::browser(feed::ROOT)});
        approval.opening=Some(cx.spawn_in(w,async move |view,cx|{
            let opened=task.await;
            let _=view.update_in(cx,|s,w,cx|{
                let approval=&mut s.work.releases.approval;
                approval.opening=None;
                if s.menu!=Menu::Update{return;}
                if opened {
                    s.answer_update(false,w,cx);
                } else {
                    approval.issue=Some(Issue::External);
                    cx.notify();
                }
            });
        }));
    }

    pub(super) fn show_update_notice(&mut self,offer:Offer,previous:Option<FocusHandle>,w:&mut Window,cx:&mut Context<Self>){
        let approval=&mut self.work.releases.approval;
        approval.waiting=true;
        approval.choice=Choice::Later;
        approval.issue=None;
        approval.selected=Some(offer);
        approval.previous=previous;
        self.menu=Menu::Update;
        self.focus.focus(w,cx);
        cx.notify();
    }

    pub(crate) fn close_update_notice(&mut self,w:&mut Window,cx:&mut Context<Self>){
        let approval=&mut self.work.releases.approval;
        if !approval.waiting{return;}
        approval.waiting=false;
        approval.selected=None;
        let previous=approval.previous.take();
        if self.menu==Menu::Update {
            self.menu=Menu::None;
            previous.filter(|handle|handle.is_rendered(w)).unwrap_or_else(||self.focus.clone()).focus(w,cx);
            cx.notify();
        }
    }

    fn answer_update(&mut self,yes:bool,w:&mut Window,cx:&mut Context<Self>){
        if self.menu!=Menu::Update{return;}
        let approval=&self.work.releases.approval;
        if approval.waiting {
            if approval.pending.is_some(){self.request_exit(w,cx);}else{self.close_update_notice(w,cx);}
            return;
        }
        if yes && !self.transfer_locked() && (approval.selected.is_none()
            || matches!(approval.issue,Some(Issue::Missing|Issue::NoKey|Issue::Unsupported|Issue::Development|Issue::External))) {
            self.open_release_page(w,cx);
            return;
        }
        self.work.releases.approval.opening=None;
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
            if matches!(issue,Issue::Stale|Issue::Signature|Issue::Address){
                self.refresh_releases(cx);
            } else {self.ask_update(w,cx);}
            return;
        }
        let Some(offer)=selection else{return;};
        if self.work.metadata_draft(){
            self.update_error(Issue::Unsaved,offer,previous,w,cx);
            return;
        }
        if self.work.releases.feed.current_offer()!=Some(&offer){
            self.update_error(Issue::Stale,offer,previous,w,cx);
            return;
        }
        #[cfg(feature="visual-checks")]
        {self.work.releases.approval.attempted+=1;}
        let download = offer.clone();
        self.run_update_job(offer.version.to_string(),w,cx,move|progress|Ok(update::prepare(download,progress)),
            move |s,result,w,cx|match result {
                Ok(pending) if !s.exit.active() && s.menu==Menu::None=>{
                    s.work.releases.approval.pending=Some(pending);
                    s.show_update_notice(offer,previous,w,cx);
                    // Match the installer's brief acknowledgement. The normal
                    // shutdown path still owns every save check and the commit.
                    cx.spawn_in(w,async move|view,cx|{
                        cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
                        let _=view.update_in(cx,|s,w,cx|{
                            if s.work.releases.approval.waiting {s.request_exit(w,cx);}
                        });
                    }).detach();
                }
                Ok(_)=>s.message(Issue::Cancelled.message(),cx),
                Err(issue)=>s.update_error(issue,offer,previous,w,cx),
            });
    }

    pub(crate) fn disarm_update(&mut self){
        self.work.releases.approval.pending=None;
    }

    pub(crate) fn apply_update_on_exit(&mut self)->bool{
        self.work.releases.approval.pending.take().is_none_or(|pending|pending.commit().is_ok())
    }

    pub(crate) fn update_view(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let r = &self.work.releases.approval;
        let dialog = UpdateDialog { c, version: r.selected.as_ref().map(|s| s.version.to_string()) };
        let action = match r.issue {
            Some(Issue::External) if r.selected.is_none() => "배포 페이지 열기",
            Some(Issue::Missing | Issue::NoKey | Issue::Unsupported | Issue::Development | Issue::External) => "GitHub에서 보기",
            Some(Issue::Stale | Issue::Signature | Issue::Address) => "목록 새로고침",
            Some(_) => "다시 시도",
            None if dialog.version.is_some() => "다운로드 및 설치",
            None => "배포 페이지 열기",
        };
        let focus = |node: Div, choice, radius| node.relative()
            .when(choice == r.choice && self.workspace_focus_visible(), |n| n.child(visible_ring(c.accent, radius, 4.)));
        let key = shell::BarButton::Update(Choice::Dismiss as usize);
        let radius = f32::from(c.round(8.));
        let close = focus(self.bar_icon("X", key, false), Choice::Dismiss, if radius > 0. { radius + 4. } else { 0. });
        let dismiss = click(close, "update-dismiss", cx, |s, w, cx| s.answer_update(false, w, cx));
        let header = dialog.header(w).child(self.bar_button(dismiss, key, cx));
        // The secondary button keeps its 8px end margin when shown alone.
        let mut footer = dialog.footer().when(r.waiting, |n| n.pr(px(28.)));
        let phase = if r.waiting { UpdatePhase::Waiting } else { UpdatePhase::Confirm };
        let cancel = if r.waiting { "닫기" } else { "나중에" };
        for (title, choice) in [(cancel, Choice::Later), (action, Choice::Continue)] {
            if r.waiting && choice == Choice::Continue { continue; }
            let accept = choice == Choice::Continue;
            let key = shell::BarButton::Update(choice as usize);
            let item = dialog.button(title, accept, self.bar_hover.amount(key), w);
            let pick = click(focus(item, choice, 8.), ("update-choice", choice as usize), cx,
                move |s, w, cx| s.answer_update(accept, w, cx));
            footer = footer.child(self.bar_button(pick, key, cx));
        }
        let backdrop = dialog.backdrop().on_click(cx.listener(|s, _, w, cx| s.answer_update(false, w, cx)));
        dialog.render(backdrop, header, dialog.body(phase, r.issue, w), Some(footer), false)
    }

    #[cfg(feature="visual-checks")]
    pub(super) fn update_report(&self)->serde_json::Value{
        let a=&self.work.releases.approval;
        serde_json::json!({
            "shown":self.menu==Menu::Update,"waiting":a.waiting,
            "selected":a.selected.as_ref().map(|o|o.version.to_string()),"yes":a.choice==Choice::Continue,"focus":format!("{:?}",a.choice),
            "attempted":a.attempted,"armed":a.pending.is_some(),"error":a.issue.map(|e|format!("{e:?}"))
        })
    }
}
