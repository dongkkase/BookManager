//! A single workspace owns listeners, even while another tab is active.
use super::*;
use crate::sharing::{self,Options,Interface,Protocol,Server};
use std::collections::VecDeque;
mod panel;
mod connection;

// Capture the queue length once. Requests arriving during a clear belong
// to the next batch, and a busy server cannot keep the UI draining forever.
fn received_logs<T>(rx:&crossbeam_channel::Receiver<T>)->impl Iterator<Item=T> + '_ {
    rx.try_iter().take(rx.len())
}

pub(super) struct Service {
    base:Option<Options>,
    direct:connection::Panel,
    draft:Options,
    fields:[Entity<TextInput>;5],
    devices:Vec<Interface>,
    started:[Option<Server>;3],
    loading:bool,
    saving:bool,
    busy:Option<Protocol>,
    launch:Option<Protocol>,
    confirm:Option<Protocol>,
    error:Option<String>,
    did_enter:bool,
    visible:bool,
    help:bool,
    addresses:bool,
    logs:VecDeque<(String,String,bool)>,
    lines:ScrollHandle,
    scroll:ScrollHandle,
    watch:bool,
    tx:crossbeam_channel::Sender<sharing::Log>,
    rx:crossbeam_channel::Receiver<sharing::Log>,
    debounce:u64,
    pending:bool,
}

impl Service {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        let (tx,rx)=crossbeam_channel::bounded(512);
        let fields=["8080","8082","8081","아이디","비밀번호"].map(|hint|{
            let entry=cx.new(|cx|TextInput::new(hint,cx));
            cx.observe(&entry,|_,_,cx|cx.notify()).detach();
            entry
        });
        Self{base:None,direct:connection::Panel::new(cx),draft:Options::read(&serde_json::Value::Null),fields,
            devices:vec![],started:[None,None,None],loading:false,saving:false,busy:None,launch:None,confirm:None,
            error:None,did_enter:false,visible:false,help:false,addresses:false,logs:VecDeque::new(),
            lines:ScrollHandle::new(),scroll:ScrollHandle::new(),watch:false,tx,rx,debounce:0,pending:false}
    }

    pub(super) fn waiting(&self)->bool {self.loading || self.saving || self.busy.is_some() || self.pending || self.direct.busy || self.direct.sending()}

    fn enabled(&self)->bool {self.base.is_some() && !self.loading && self.busy.is_none() && self.launch.is_none()}

    pub(super) fn count(&self)->usize {self.started.iter().flatten().filter(|s|s.running()).count()}

    fn disabled(&self,i:usize)->bool {
        !self.enabled() || self.started[i.min(2)].is_some()
    }

    fn note(&mut self,line:String,error:bool) {
        while self.logs.len()>=200 {self.logs.pop_front();}
        let stamp=chrono::Local::now().format("%H:%M:%S").to_string();
        self.logs.push_back((stamp,line,error));
        self.lines.scroll_to_bottom();
    }

    fn collect_requests(&mut self)->bool {
        let events=received_logs(&self.rx).collect::<Vec<_>>();
        if events.is_empty() {return false;}
        for event in events {
            self.note(format!("{}  {}  {}",event.kind.title(),event.method,event.status),event.status>=400);
        }
        true
    }

    fn clear_logs(&mut self) {
        received_logs(&self.rx).for_each(drop);
        self.direct.clear_logs();
        self.logs.clear();
    }

    fn fail(&mut self,message:impl Into<String>) {
        let message=message.into();
        self.note(message.clone(),true);
        self.error=Some(message);
        self.launch=None;
    }

    fn mask(&mut self,visible:bool,cx:&mut App) {
        self.visible=visible;
        self.fields[4].update(cx,|field,cx|field.mask(!visible,cx));
    }

    fn set(&mut self,i:usize,text:&str,w:&mut Window,cx:&mut App) {
        if self.fields[i].read(cx).content.as_ref()!=text {
            self.fields[i].update(cx,|field,cx|field.set(text,w,cx));
        }
    }

    fn apply(&mut self,options:Options,w:&mut Window,cx:&mut App) {
        for (i,port) in options.ports.iter().enumerate() {self.set(i,&port.to_string(),w,cx);}
        self.set(3,&options.username,w,cx);
        self.mask(false,cx);
        self.set(4,&options.password,w,cx);
        self.draft=options.clone();
        self.base=Some(options);
    }

    fn capture(&mut self,w:&mut Window,cx:&mut App,all:bool)->bool {
        if !self.enabled() {return false;}
        let before=self.draft.clone();
        for (i,kind) in Protocol::ALL.into_iter().enumerate() {
            if self.disabled(i) {continue;}
            let raw=self.fields[i].read(cx).content.clone();
            if all || !self.fields[i].focus_handle(cx).is_focused(w) {
                let port=kind.port(&raw);
                self.draft.ports[i]=port;
                self.set(i,&port.to_string(),w,cx);
            } else if let Ok(port)=raw.parse::<u16>() && port>=1024 {
                self.draft.ports[i]=port;
            }
        }
        for i in 3..5 {
            if self.disabled(i) || self.fields[i].read(cx).marked_range.is_some() {continue;}
            let raw=self.fields[i].read(cx).content.clone();
            let value=raw.trim();
            if all || !self.fields[i].focus_handle(cx).is_focused(w) {self.set(i,value,w,cx);}
            else if value.is_empty() || raw.as_ref()!=value {continue;}
            if i==3 {self.draft.username=value.to_owned();}else{self.draft.password=value.to_owned();}
        }
        self.draft!=before
    }
}

impl Desk {
    fn load_services(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let m=&mut self.work.share;
        if m.waiting() {return;}
        let Some(link)=self.lib.shared.clone().filter(|_|!self.automated ||
            runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false)) else {
            m.error=Some("서버는 기존 서재 DB에 연결한 뒤 사용할 수 있습니다.".into());
            return;
        };
        m.loading=true;
        let get=cx.background_spawn(async move {(link.sharing_options(),sharing::interfaces())});
        cx.spawn_in(w,async move|s,cx|{
            let (options,devices)=get.await;
            let _=s.update_in(cx,|s,w,cx|{
                let m=&mut s.work.share;
                m.loading=false;
                m.devices=devices;
                match options {
                    Ok(options)=>{
                        let valid=m.devices.iter().any(|n|n.ip==options.address);
                        if m.count()==0 {
                            m.apply(options,w,cx);
                            m.error=(!valid).then(||"저장된 네트워크가 없습니다. 사용할 주소를 선택하세요.".to_owned());
                        } else if m.base.as_ref()!=Some(&options) {
                            m.fail("공유 설정이 변경되었습니다. 서버를 중지한 뒤 다시 확인하세요.");
                        }
                    }
                    Err(_)=>m.fail("공유 설정을 불러오지 못했습니다."),
                }
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn sharing_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let tab=self.work.tab==Tab::Sharing;
        let m=&mut self.work.share;
        if !tab && !m.did_enter {return;}
        let enter=tab && !m.did_enter;
        m.did_enter=tab;
        if !tab {
            m.mask(false,cx);
            m.direct.dismiss();
            m.confirm=None;
            m.addresses=false;
        }
        if enter && !m.waiting() {
            let direct=m.direct.open;
            self.load_services(w,cx);
            if direct {self.refresh_direct(w,cx);}
            return;
        }
        if m.capture(w,cx,!tab) {
            m.pending=true;
            m.debounce+=1;
            let update=m.debounce;
            cx.spawn(async move|s,cx|{
                cx.background_executor().timer(Duration::from_millis(380)).await;
                let _=s.update(cx,|s,cx|{
                    if s.work.share.debounce==update {s.save_services(cx);}
                });
            }).detach();
        }
    }

    fn save_services(&mut self,cx:&mut Context<Self>) {
        let m=&mut self.work.share;
        if m.saving {return;}
        m.pending=false;
        m.debounce+=1;
        let Some(base)=m.base.clone() else {return;};
        let draft=m.draft.clone();
        if draft==base {
            if let Some(kind)=m.launch.take() {self.start_service(kind,cx);}
            return;
        }
        let Some(link)=self.lib.shared.clone() else {m.fail("서재 연결을 다시 확인하세요.");return;};
        m.saving=true;
        let submitted=draft.clone();
        let write=cx.background_spawn(async move {link.save_sharing(&base,&submitted)});
        cx.spawn(async move|s,cx|{
            let result=write.await;
            let _=s.update(cx,|s,cx|{
                let m=&mut s.work.share;
                m.saving=false;
                match result {
                    Ok(saved) if saved==draft=>{
                        m.base=Some(saved);
                        m.error=None;
                        if m.pending || m.launch.is_some() {s.save_services(cx);}
                    }
                    Ok(_) | Err(_)=>{
                        m.pending=false;
                        m.fail("공유 설정 저장에 실패했거나 다른 창에서 변경했습니다. 다시 확인하세요.");
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    fn toggle_service(&mut self,kind:Protocol,w:&mut Window,cx:&mut Context<Self>) {
        let m=&mut self.work.share;
        if !m.enabled() {return;}
        let i=kind as usize;
        if let Some(listener)=m.started[i].take() {
            m.busy=Some(kind);
            let stop=cx.background_spawn(async move {listener.stop()});
            cx.spawn(async move|s,cx|{
                let result=stop.await;
                let _=s.update(cx,|s,cx|{
                    let m=&mut s.work.share;
                    m.busy=None;
                    m.collect_requests();
                    if result.is_ok() {m.note(crate::interface::translated!("{} 서버를 중지했습니다.",kind.title()),false);}
                    else {m.fail("서버 종료를 확인하지 못했습니다.");}
                    cx.notify();
                });
            }).detach();
        } else {
            m.capture(w,cx,true);
            m.mask(false,cx);
            if let Err(e)=m.draft.check(kind) {m.fail(e.to_string());cx.notify();return;}
            if !m.draft.address.is_loopback() && m.confirm!=Some(kind) {
                m.confirm=Some(kind);
                cx.notify();
                return;
            }
            m.confirm=None;
            m.launch=Some(kind);
            self.save_services(cx);
        }
        cx.notify();
    }

    fn start_service(&mut self,kind:Protocol,cx:&mut Context<Self>) {
        let m=&mut self.work.share;
        if let Some(options)=m.base.clone() && let Some(link)=self.lib.shared.clone() {
            if self.automated && !options.address.is_loopback() {m.fail("검사에서는 이 컴퓨터에서만 연결할 수 있습니다.");return;}
            m.busy=Some(kind);
            let log=m.tx.clone();
            let job=cx.background_spawn(async move {
                crate::telemetry::Activity::start(crate::telemetry::Feature::Sharing,None)
                    .result(Server::start(link,kind,&options,log),false)
            });
            cx.spawn(async move|s,cx|{
                let result=job.await;
                let _=s.update(cx,|s,cx|{
                    let m=&mut s.work.share;
                    m.busy=None;
                    match result {
                        Ok(server)=>{
                            m.started[kind as usize]=Some(server);
                            m.error=None;
                            m.note(crate::interface::translated!("{} 서버를 시작했습니다.",kind.title()),false);
                            s.watch_services(cx);
                        }
                        Err(e)=>m.fail(e.to_string()),
                    }
                    cx.notify();
                });
            }).detach();
        }
    }

    fn watch_services(&mut self,cx:&mut Context<Self>) {
        let m=&mut self.work.share;
        if m.watch {return;}
        m.watch=true;
        cx.spawn(async move|s,cx|{
            loop {
                cx.background_executor().timer(Duration::from_millis(300)).await;
                if !s.update(cx,|s,cx|{
                    let m=&mut s.work.share;
                    let mut changed=m.collect_requests();
                    for kind in Protocol::ALL {
                        let slot=&mut m.started[kind as usize];
                        if slot.as_ref().is_some_and(|v|!v.running()) {
                            *slot=None;
                            m.fail(crate::interface::translated!("{} 서버가 종료되었습니다.",kind.title()));
                            changed=true;
                        }
                    }
                    if changed {cx.notify();}
                    m.watch=m.count()>0;
                    m.watch
                }).unwrap_or(false) {break;}
            }
        }).detach();
    }

    pub(crate) fn service_key(&mut self,key:&str,shift:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.work.share.direct.open {self.direct_key(key,shift,w,cx);return;}
        let m=&mut self.work.share;
        if key=="escape" {
            m.addresses=false;
            m.help=false;
            m.confirm=None;
            m.mask(false,cx);
            self.focus.focus(w,cx);
        } else if key=="enter" {
            m.capture(w,cx,true);
            self.focus.focus(w,cx);
            self.save_services(cx);
        } else if key=="tab" {
            let order=[0,1,3,4,2].into_iter().filter(|i|!m.disabled(*i)).collect::<Vec<_>>();
            if !order.is_empty() {
                let pos=order.iter().position(|i|m.fields[*i].focus_handle(cx).is_focused(w));
                let n=order.len();
                let next=if shift {pos.map_or(n-1,|p|(p+n-1)%n)}else{pos.map_or(0,|p|(p+1)%n)};
                m.fields[order[next]].focus_handle(cx).focus(w,cx);
            }
        } else {return;}
        cx.stop_propagation();
        cx.notify();
    }
}

impl Desk {
    pub(crate) fn running_services(&self)->Vec<(&'static str,&str)> {
        let service=&self.work.share;
        let mut active=Vec::new();
        for (kind,server) in Protocol::ALL.into_iter().zip(&service.started) {
            if let Some(s)=server.as_ref().filter(|s|s.running()) {
                active.push((kind.title(),s.url.as_str()));
            }
        }
        if let Some(url)=service.direct.running_url() {
            active.push(("ReaDive",url));
        }
        active
    }

    pub(crate) fn service_writing(&self)->bool{
        let service=&self.work.share;
        service.saving || service.pending || service.busy.is_some() || service.direct.busy || service.direct.sending()
    }

    pub(crate) fn prepare_service_exit(&mut self,cx:&mut Context<Self>){
        let service=&mut self.work.share;
        service.launch=None;
        service.direct.cancel_preparation();
        if service.pending {self.save_services(cx);}
    }

    pub(crate) fn take_service_shutdown(&mut self)->Option<impl FnOnce()->bool+Send+'static+use<>>{
        let service=&mut self.work.share;
        let servers=std::mem::take(&mut service.started);
        let direct=service.direct.take_server();
        if servers.iter().all(Option::is_none) && direct.is_none(){return None;}
        Some(move||{
            let mut ok=true;
            for server in servers.into_iter().flatten(){ok&=server.stop().is_ok();}
            if let Some(server)=direct{ok&=server.stop().is_ok();}
            ok
        })
    }

    pub(crate) fn open_services(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.select_tab(Tab::Sharing,w,cx);
    }

    #[cfg(feature="visual-checks")]
    pub(super) fn sharing_probe(&self)->serde_json::Value {
        let m=&self.work.share;
        serde_json::json!({"ready":m.enabled(),"started":m.count(),"running":self.running_services(),"masked":!m.visible,"events":m.logs.len(),"queuedEvents":m.rx.len(),
            "error":m.error.is_some(),"confirm":m.confirm.is_some(),"waiting":m.waiting(),"direct":self.direct_probe()})
    }

    #[cfg(feature="visual-checks")]
    pub(super) fn exercise_service(&mut self,command:&str,w:&mut Window,cx:&mut Context<Self>) {
        let m=&mut self.work.share;
        assert!(self.automated && m.draft.address.is_loopback() && m.enabled() && self.work.tab==Tab::Sharing);
        match command {
            op if op.starts_with("direct-")=>self.exercise_direct(&op[7..],w,cx),
            "credentials"=>{
                m.set(3,"qa-reader",w,cx);
                m.set(4,"fixture only",w,cx);
                self.service_key("enter",false,w,cx);
            }
            "run"|"stop"=>self.toggle_service(Protocol::Dav,w,cx),
            "web"|"web-off"=>self.toggle_service(Protocol::Web,w,cx),
            "opds"|"opds-off"=>self.toggle_service(Protocol::Opds,w,cx),
            "reset"=>m.clear_logs(),
            "info"=>m.help=true,
            "jump"=>self.service_key("tab",false,w,cx),
            "toggle"=>m.mask(!m.visible,cx),
            _=>panic!("unknown command"),
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn clearing_requests_keeps_events_sent_after_the_click() {
        let (tx,rx)=crossbeam_channel::bounded(4);
        for status in [200,401,404] {tx.try_send(status).unwrap();}
        let before=super::received_logs(&rx);
        tx.try_send(207).unwrap();
        assert_eq!(before.collect::<Vec<_>>(),[200,401,404]);
        assert_eq!(super::received_logs(&rx).collect::<Vec<_>>(),[207]);
        let empty=super::received_logs(&rx);
        tx.try_send(206).unwrap();
        assert_eq!(empty.count(),0);
        assert_eq!(rx.try_recv(),Ok(206));
    }
}
