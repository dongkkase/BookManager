//! All voluntary exits pass through the same editor checks and shutdown
//! sequence. An accepted cancel never interrupts an atomic file replacement.
use super::*;
#[cfg(feature="visual-checks")]
mod probe;

const LIMIT:Duration=Duration::from_secs(30);
const POLL:Duration=Duration::from_millis(75);

#[derive(Default,Debug,PartialEq,Eq,Clone,Copy)]
enum Stage {
    #[default]
    Idle,
    Confirm(bool),
    Waiting(Instant),
    Stopping,
}

#[derive(Default)]
pub(crate) struct Exit {
    stage:Stage,
    restart: bool,
    #[cfg(feature="visual-checks")]
    pub(crate) restart_requests: usize,
    serial:u64,
    previous:Option<FocusHandle>,
    #[cfg(feature="visual-checks")]
    release:std::sync::Arc<std::sync::atomic::AtomicBool>,
    #[cfg(feature="visual-checks")]
    cancelled:std::sync::Arc<std::sync::atomic::AtomicBool>,
}

#[derive(Debug,Eq,PartialEq)]
enum Status { Stale,Wait,Expired,Ready }

impl Exit {
    pub(crate) fn cancel_restart(&mut self) { self.restart = false; }

    pub(crate) fn active(&self)->bool {self.stage!=Stage::Idle}

    pub(crate) fn draining(&self)->bool {matches!(self.stage,Stage::Waiting(_)|Stage::Stopping)}

    fn begin(&mut self)->bool {
        if self.active(){return false;}
        self.serial=self.serial.wrapping_add(1);
        self.stage=Stage::Confirm(false);
        true
    }

    fn wait(&mut self,now:Instant)->Option<u64>{
        if !matches!(self.stage,Stage::Confirm(_)){return None;}
        self.stage=Stage::Waiting(now);
        Some(self.serial)
    }

    fn status(&self,ticket:u64,busy:bool,now:Instant)->Status{
        let Stage::Waiting(since)=self.stage else{return Status::Stale;};
        if ticket!=self.serial {Status::Stale}
        else if !busy {Status::Ready}
        else if now.saturating_duration_since(since)>=LIMIT {Status::Expired}
        else {Status::Wait}
    }
}

gpui::actions!(bookmanager,[ExitApplication]);

pub(crate) fn bind(win:WindowHandle<Desk>,cx:&mut App){
    cx.bind_keys([KeyBinding::new(if cfg!(target_os="macos"){"cmd-q"}else{"ctrl-q"},ExitApplication,None)]);
    cx.on_action(move|_:&ExitApplication,cx|{
        cx.defer(move|cx|{
            let _=win.update(cx,|s,w,cx|s.request_exit(w,cx));
        });
    });
    #[cfg(target_os="macos")]
    cx.set_menus([gpui::Menu::new("BookManager").items([
        MenuItem::action(interface::tr("BookManager 종료"),ExitApplication)
    ])]);
}

impl Desk {
    fn exit_busy(&self,cx:&App)->bool{
        self.history_writing() || self.work_busy() || self.saving_catalog || self.find.index.busy() || self.preference_writing() || self.appearance_writing()
            || self.service_writing() || narration::manage::working(cx) || self.pending && !self.startup_failed()
    }

    pub(crate) fn request_restart(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.exit.active() { return; }
        self.exit.restart = true;
        self.request_exit(w, cx);
    }

    pub(crate) fn request_exit(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if self.exit.active(){return;}
        self.close_update_notice(w,cx);
        self.flush_appearance(w, cx);
        if !self.automated {tray::reveal(w,cx,false);}
        if !self.exit_busy(cx){self.check_editors(w,cx);return;}
        self.exit.begin();
        self.exit.previous=w.focused(cx);
        self.focus.focus(w,cx);
        self.drag=None;
        self.cancel_lift(w,cx);
        cx.notify();
    }

    fn dismiss_exit(&mut self,w:&mut Window,cx:&mut Context<Self>){
        self.exit.cancel_restart();
        self.disarm_update();
        self.clear_exit_prompt(w,cx);
    }

    fn clear_exit_prompt(&mut self,w:&mut Window,cx:&mut Context<Self>){
        self.exit.stage=Stage::Idle;
        telemetry::quitting(false);
        if let Some(handle)=self.exit.previous.take(){handle.focus(w,cx);}
        cx.notify();
    }

    fn accept_exit(&mut self,w:&mut Window,cx:&mut Context<Self>){
        let Some(ticket)=self.exit.wait(Instant::now()) else{return;};
        self.stop_work();
        self.find.index.cancel();
        narration::manage::stop_installation();
        self.prepare_service_exit(cx);
        cx.notify();
        cx.spawn_in(w,async move|view,cx|{
            loop{
                cx.background_executor().timer(POLL).await;
                let waiting=view.update_in(cx,|s,w,cx|{
                    match s.exit.status(ticket,s.exit_busy(cx),Instant::now()){
                        Status::Stale=>return false,
                        Status::Wait=>return true,
                        Status::Expired=>{
                            s.dismiss_exit(w,cx);
                            s.message("30초 안에 작업이 끝나지 않아 종료를 취소했습니다. 작업 상태를 확인하세요.",cx);
                        }
                        Status::Ready=>{
                            // Finishing the wait must preserve a prepared update
                            // through the editor, server and audio shutdown checks.
                            s.clear_exit_prompt(w,cx);
                            s.check_editors(w,cx);
                        }
                    }
                    false
                });
                if !matches!(waiting,Ok(true)){break;}
            }
        }).detach();
    }

    fn check_editors(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if self.confirm_text_quit(w,cx) || self.confirm_writer_quit(w,cx){return;}
        self.exit.stage=Stage::Stopping;
        telemetry::quitting(true);
        self.open_request.cancel();
        cx.notify();
        let Some(stop)=self.take_service_shutdown() else{
            self.finish_exit(w,cx);
            return;
        };
        let worker=cx.background_spawn(async move{
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(stop)).unwrap_or(false)
        });
        cx.spawn_in(w,async move|view,cx|{
            let stopped=worker.await;
            let _=view.update_in(cx,|s,w,cx|{
                if stopped {
                    s.finish_exit(w,cx);
                }else{
                    s.dismiss_exit(w,cx);
                    s.message("공유 서버 종료를 확인하지 못했습니다. 서버 상태를 확인한 뒤 다시 시도하세요.",cx);
                }
            });
        }).detach();
    }

    fn finish_exit(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if self.exit.stage!=Stage::Stopping{return;}
        if self.finish_audio(cx).is_err(){
            self.dismiss_exit(w,cx);
            self.message("오디오북 재생 종료를 확인하지 못했습니다. 독서 기록을 확인하세요.",cx);
            return;
        }
        if !self.apply_update_on_exit() {
            self.dismiss_exit(w,cx);
            self.message("교체 절차를 시작하지 못했습니다. 현재 앱을 유지합니다.",cx);
            return;
        }
        narration::manage::close(cx);
        reader::close(cx);
        if !std::mem::take(&mut self.exit.restart) {
            w.remove_window();
            return;
        }
        if self.automated {
            #[cfg(feature="visual-checks")]
            { self.exit.restart_requests += 1; }
            self.clear_exit_prompt(w, cx);
            return;
        }
        // GPUI starts the replacement after this process releases its profile.
        // If the platform cannot launch the helper, it leaves the app running.
        cx.restart();
        cx.spawn_in(w, async move |view, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let _ = view.update_in(cx, |s, w, cx| {
                if s.exit.stage == Stage::Stopping {
                    s.dismiss_exit(w, cx);
                    s.message("앱을 자동으로 다시 시작하지 못했습니다. 직접 종료한 뒤 다시 열어 주세요.", cx);
                }
            });
        }).detach();
    }

    pub(crate) fn exit_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>){
        let key=event.keystroke.key.as_str();
        let mods=event.keystroke.modifiers;
        if !self.exit.active(){
            if (mods.platform || mods.control) && !mods.alt && !mods.shift && matches!(key,"w"|"q"){
                if !event.is_held {self.request_exit(w,cx);}
                cx.stop_propagation();
            }
            return;
        }
        cx.stop_propagation();
        if event.is_held{return;}
        match self.exit.stage {
            Stage::Confirm(yes)=>match key {
                "escape"=>self.dismiss_exit(w,cx),
                "enter"|"space" if yes=>self.accept_exit(w,cx),
                "enter"|"space"=>self.dismiss_exit(w,cx),
                "tab"|"left"|"right"=>{
                    self.exit.stage=Stage::Confirm(!yes);
                    cx.notify();
                }
                _=>{}
            }
            Stage::Waiting(_) if key=="escape"=>self.dismiss_exit(w,cx),
            _=>{}
        }
    }

    pub(crate) fn exit_overlay(&self,cx:&Context<Self>)->Div{
        let c=self.c;
        let waiting=matches!(self.exit.stage,Stage::Waiting(_));
        let finishing=self.exit.stage==Stage::Stopping;
        let yes=matches!(self.exit.stage,Stage::Confirm(true));
        let title=if finishing{"종료 준비 중"}else if waiting{"작업이 끝날 때까지 기다리고 있습니다"}else{"종료 확인"};
        let body=if finishing{"공유 서버와 뷰어를 닫고 독서 기록을 저장하고 있습니다."}
            else if waiting{"저장 중인 변경을 마친 뒤 종료합니다. 30초가 지나면 종료를 취소합니다."}
            else{"현재 작업이 진행 중입니다. 작업을 중단하고 BookManager를 종료하시겠습니까?"};
        let choice=|name:&'static str,selected:bool|center().rounded(px(7.)).px(px(21.)).h(px(35.))
            .border_1().border_color(rgb(if selected{c.accent}else{c.edge}))
            .bg(rgb(if selected{c.accent}else{c.card})).child(label(name,13.,630.,if selected{c.card}else{c.ink}));
        let mut panel=card(c).w(px(435.)).gap(px(15.)).p(px(22.))
            .child(row().gap(px(9.)).child(self.art.logo(19., c.dark)).child(label(title,16.,660.,c.ink).whitespace_normal()))
            .child(label(body,14.,530.,c.ink).whitespace_normal());
        if !finishing {
            let mut actions=row().w_full().justify_end().gap(px(9.));
            if !waiting {
                actions=actions.child(click(choice("예",yes),"quit-yes",cx,Self::accept_exit));
            }
            actions=actions.child(click(choice(if waiting{"종료 취소"}else{"아니오"},!yes),"quit-no",cx,Self::dismiss_exit));
            panel=panel.child(actions);
        }
        center().absolute().left_0().top_0().size_full().bg(rgba(0x0e1b3064)).occlude().child(panel)
    }
}

#[cfg(test)]
mod tests {
    use super::{Exit,Stage,Status,Instant,LIMIT};
    #[test]
    fn one_prompt_defaults_to_no_and_one_cancel_signal_survives_repeated_close(){
        let mut flow=Exit::default();
        assert!(flow.begin());
        assert_eq!(flow.stage,Stage::Confirm(false));
        assert!(!flow.begin());
        assert!(flow.wait(Instant::now()).is_some());
        assert!(flow.wait(Instant::now()).is_none());
        assert!(!flow.begin());
    }
    #[test]
    fn timeout_cannot_close_over_a_more_recent_request(){
        let now=Instant::now();
        let mut flow=Exit::default();
        assert!(flow.begin());
        let old=flow.wait(now).unwrap();
        assert_eq!(flow.status(old,true,now),Status::Wait);
        assert_eq!(flow.status(old,true,now+LIMIT),Status::Expired);
        flow.stage=Stage::Idle;
        assert!(flow.begin());
        let ticket=flow.wait(now).unwrap();
        assert_eq!(flow.status(old,false,now+LIMIT),Status::Stale);
        assert_eq!(flow.status(ticket,false,now),Status::Ready);
        flow.stage=Stage::Stopping;
        assert_eq!(flow.status(ticket,false,now),Status::Stale);
        assert!(!flow.begin());
    }
}
