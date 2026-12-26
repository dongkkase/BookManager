use super::*;
use crate::sharing::direct::{Device,Network,Overview,OverviewSettings,Prompt,Server as Direct};
use std::net::Ipv4Addr;

mod view;
mod delivery;

pub(super) struct Panel {
    pub open:bool,
    pub busy:bool,
    fields:[Entity<TextInput>;2],
    base:Option<OverviewSettings>,
    choices:Vec<Network>,
    manual:bool,
    list:bool,
    help:bool,
    qr:Option<(crate::art::Picture,f32)>,
    server:Option<Arc<Direct>>,
    devices:Vec<Device>,
    jobs:Vec<crate::sharing::direct::Progress>,
    shipment:Option<delivery::Dialog>,
    selected:Option<String>,
    error:Option<String>,
    confirm:Option<Device>,
    prompt:Option<Prompt>,
    scroll:ScrollHandle,
    watcher:u64,
    refresh_after_clear:bool,
}

impl Panel {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let fields=["네트워크 주소","19421"].map(|hint|{
            let field=cx.new(|cx|TextInput::new(hint,cx));
            cx.observe(&field,|_,_,cx|cx.notify()).detach();
            field
        });
        Self{open:false,busy:false,fields,base:None,choices:vec![],manual:false,list:false,
            help:false,qr:None,server:None,devices:vec![],jobs:vec![],shipment:None,selected:None,error:None,confirm:None,prompt:None,scroll:ScrollHandle::new(),watcher:0,refresh_after_clear:false}
    }

    pub fn sending(&self)->bool {self.shipment.as_ref().is_some_and(delivery::Dialog::busy)}
    pub(super) fn cancel_preparation(&self){
        if let Some(dialog)=&self.shipment{dialog.cancel_preparation();}
    }

    pub(super) fn take_server(&mut self)->Option<Arc<Direct>>{
        let server=self.server.take();
        self.clear();
        server
    }
    pub(super) fn running_url(&self)->Option<&str> {
        self.server.as_ref().filter(|v|v.running()).map(|v|v.url.as_str())
    }

    pub fn running(&self)->bool {self.server.as_ref().is_some_and(|v|v.running())}

    fn set(&mut self,i:usize,text:&str,w:&mut Window,cx:&mut App) {
        self.fields[i].update(cx,|f,cx|f.set(text,w,cx));
    }

    pub fn dismiss(&mut self) {self.list=false;self.confirm=None;self.help=false;}

    fn address(&self,cx:&App)->Option<Network> {
        let ip=self.fields[0].read(cx).content.parse::<Ipv4Addr>().ok()?;
        self.choices.iter().find(|c|c.ip==ip).cloned()
    }

    fn port(&self,cx:&App)->Option<u16> {
        let raw=&self.fields[1].read(cx).content;
        if !raw.bytes().all(|c|c.is_ascii_digit()) {return None;}
        raw.parse::<u16>().ok().filter(|n|*n>=1024)
    }

    fn fail(&mut self,text:impl Into<String>) {self.error=Some(text.into());}

    pub(super) fn clear_logs(&mut self) {
        // These messages also signal device or transfer changes. Keep that
        // refresh even when the user discards the corresponding log entries.
        if let Some(server)=&self.server {
            self.refresh_after_clear |= received_logs(&server.events).count()>0;
        }
    }

    fn clear(&mut self) {
        self.watcher+=1;
        self.refresh_after_clear=false;
        self.prompt=None;
        self.server=None;
        self.qr=None;
        self.dismiss();
    }
}

impl Desk {
    pub(in crate::work::sharing) fn show_direct(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let m=&mut self.work.share;
        m.mask(false,cx);
        m.direct.open=true;
        m.confirm=None;
        m.addresses=false;
        self.focus.focus(w,cx);
        self.refresh_direct(w,cx);
    }

    pub(in crate::work::sharing) fn refresh_direct(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.work.share.direct;
        if d.busy {return;}
        let Some(link)=self.lib.shared.clone().filter(|_|!self.automated ||
            runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false)) else {
            d.fail("기존 서재 DB에 연결한 뒤 사용할 수 있습니다.");
            return;
        };
        d.busy=true;
        d.dismiss();
        let active=self.automated;
        let task=cx.background_spawn(async move {Overview::load(&link)});
        cx.spawn_in(w,async move|s,cx|{
            let result=task.await;
            let _=s.update_in(cx,|s,w,cx|{
                let d=&mut s.work.share.direct;
                d.busy=false;
                match result {
                    Ok(status)=>{
                        d.error=None;
                        d.choices=status.choices;
                        if active {
                            d.choices.clear();
                            #[cfg(feature="visual-checks")]
                            d.choices.push(Network::isolated());
                        }
                        d.devices=status.devices;
                        d.jobs=status.jobs;
                        let settings=status.settings;
                        if d.server.is_none() {
                            d.manual=false;
                            let ip=d.choices.iter().find(|n|n.ip.to_string()==settings.address)
                                .or_else(||d.choices.first()).map(|n|n.ip.to_string()).unwrap_or_default();
                            d.set(0,&ip,w,cx);
                            d.set(1,&settings.port.to_string(),w,cx);
                        }
                        d.base=Some(settings);
                    }
                    Err(_)=>{
                        d.base=None;
                        d.devices.clear();
                        d.fail("연동 상태를 확인하지 못했습니다. 기존 기기 정보와 설정 파일을 확인하세요.");
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    fn toggle_direct(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.work.share.direct;
        if d.busy {return;}
        d.dismiss();
        d.error=None;
        if let Some(server)=d.server.take() {
            d.clear();
            d.busy=true;
            let task=cx.background_spawn(async move {server.stop()});
            cx.spawn(async move|s,cx|{
                let result=task.await;
                let _=s.update(cx,|s,cx|{
                    let m=&mut s.work.share;
                    m.direct.busy=false;
                    if result.is_ok() {m.note("리디브 연동을 껐습니다.".into(),false);}
                    else {m.direct.fail("리디브 연결 종료를 확인하지 못했습니다.");}
                    cx.notify();
                });
            }).detach();
            return;
        }
        let (Some(link),Some(previous),Some(address),Some(port))=
            (self.lib.shared.clone(),d.base.clone(),d.address(cx),d.port(cx)) else{return;};
        if self.automated && !address.ip.is_loopback(){return;}
        let settings=OverviewSettings{address:address.ip.to_string(),port};
        d.busy=true;
        self.focus.focus(w,cx);
        let task=cx.background_spawn(async move {Direct::start(link,address,port,&previous)});
        cx.spawn_in(w,async move|s,cx|{
            let result=task.await;
            let _=s.update_in(cx,|s,w,cx|{
                let m=&mut s.work.share;
                let d=&mut m.direct;
                d.busy=false;
                match result {
                    Ok(mut server)=>{
                        d.base=Some(settings);
                        let modules=(server.qr.width()/4) as f32;
                        d.qr=Some((crate::art::texture(std::mem::take(&mut server.qr)),modules));
                        d.server=Some(Arc::new(server));
                        m.note("리디브 연동을 켜고 기기 등록용 QR을 만들었습니다.".into(),false);
                        s.watch_direct(w,cx);
                    }
                    Err(error)=>d.fail(error.to_string()),
                }
                cx.notify();
            });
        }).detach();
    }

    fn direct_updates(&mut self,cx:&mut Context<Self>) {
        if self.pending || self.saving_catalog || self.lib.shared.is_none() ||
            matches!(self.menu,Menu::Rating(_)|Menu::EditBook(_)) {return;}
        let Some(changes)=self.work.share.direct.server.as_ref().and_then(|s|s.changes()) else{return;};
        let mut updated=HashSet::new();
        for (path,score) in changes.ratings {
            if let Some(id)=self.lib.lookup(&path) && self.lib.books[id].rating!=score {
                self.lib.books[id].rating=score;
                self.lib.activity.dates[2].insert(id,chrono::Utc::now().timestamp_millis());
                updated.insert(id);
            }
        }
        if !updated.is_empty(){
            self.lib.catalog_revision+=1;
            self.lib.updated.retain(|id|!updated.contains(id));
            let mut ids=updated.into_iter().collect::<Vec<_>>();
            ids.sort_unstable();
            self.lib.updated.splice(..0,ids);
            self.lib.updated.truncate(1000);
        }
        if changes.progress && snapshot::Snapshot::reload_progress(&mut self.lib).is_err(){
            self.work.share.direct.fail("독서 기록을 저장했습니다. F5로 서재를 새로 고치세요.");
        }
        self.browser.update_stats(&self.lib);
        cx.notify();
    }

    fn watch_direct(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.work.share.direct.watcher+=1;
        let token=self.work.share.direct.watcher;
        cx.spawn_in(w,async move|s,cx|{
            let mut tick=0;
            loop {
                cx.background_executor().timer(Duration::from_millis(300)).await;
                tick+=1;
                let result=s.update_in(cx,|s,w,cx|{
                    if s.work.share.direct.watcher!=token {return None;}
                    s.direct_updates(cx);
                    let m=&mut s.work.share;
                    let d=&mut m.direct;
                    let server=d.server.as_ref()?;
                    if !server.running() {
                        d.clear();
                        d.fail("리디브 연동 서버가 종료되었습니다.");
                        cx.notify();
                        return None;
                    }
                    if let Some(prompt)=server.prompt() && d.prompt!=prompt {
                        if prompt.is_some(){s.focus.focus(w,cx);}
                        d.prompt=prompt;
                        cx.notify();
                    }
                    if let Some(dialog)=d.shipment.as_mut() && dialog.poll() {cx.notify();}
                    let events=received_logs(&server.events).collect::<Vec<_>>();
                    let load=std::mem::take(&mut d.refresh_after_clear) || !events.is_empty() || tick%6==0;
                    let weak=Arc::downgrade(server);
                    for event in events {m.note(event.into(),false);cx.notify();}
                    Some((load,weak))
                });
                let Ok(Some((load,weak)))=result else{break;};
                if !load {continue;}
                let refreshed=cx.background_executor().spawn(async move {
                    let server=weak.upgrade()?;
                    Some(server.devices().and_then(|devices|Ok((devices,server.history()?))))
                }).await;
                let Some(refreshed)=refreshed else{break;};
                let _=s.update(cx,|s,cx|{
                    let d=&mut s.work.share.direct;
                    if d.watcher!=token || d.busy {return;}
                    match refreshed {
                        Ok((devices,jobs)) if devices!=d.devices || jobs!=d.jobs=>{
                            d.devices=devices;
                            d.jobs=jobs;
                            if let Some(dialog)=d.shipment.as_mut(){dialog.sync_devices(&d.devices);}
                            cx.notify();
                        }
                        Err(_) if d.error.is_none()=>{d.fail("기기 목록을 갱신하지 못했습니다.");cx.notify();}
                        _=>{}
                    }
                });
            }
        }).detach();
    }

    fn revoke_direct(&mut self,_:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.work.share.direct;
        if d.busy {return;}
        let (Some(device),Some(link))=(d.confirm.take(),self.lib.shared.clone()) else{return;};
        let server=d.server.clone();
        d.busy=true;
        let task=cx.background_spawn(async move {
            let result=if let Some(active)=server {active.revoke(&device)}else{Overview::revoke(&link,&device)};
            (device,result)
        });
        cx.spawn(async move|s,cx|{
            let (device,result)=task.await;
            let _=s.update(cx,|s,cx|{
                let m=&mut s.work.share;
                m.direct.busy=false;
                if result.is_ok() {
                    m.direct.devices.retain(|item|item.id!=device.id);
                    m.note("기기 등록을 해제했습니다.".into(),false);
                } else {m.direct.fail("등록 정보가 변경되었거나 해제에 실패했습니다. 다시 확인하세요.");}
                cx.notify();
            });
        }).detach();
    }

    fn decide_direct(&mut self,prompt:&Prompt,approve:bool,cx:&mut Context<Self>) {
        let d=&mut self.work.share.direct;
        if d.prompt.as_ref()!=Some(prompt){return;}
        d.prompt=None;
        if let Some(server)=d.server.as_ref() && server.decide(prompt,approve).is_err() {
            d.fail("만료되었거나 취소된 등록 요청입니다.");
        }
        cx.notify();
    }

    pub(in crate::work) fn direct_overlay_open(&self)->bool {
        let d=&self.work.share.direct;
        d.prompt.is_some() || d.shipment.is_some()
    }

    pub(crate) fn direct_capture(&mut self,event:&KeyDownEvent,_:&mut Window,cx:&mut Context<Self>) {
        if self.work_busy(){return;}
        let key=event.keystroke.key.as_str();
        let mods=event.keystroke.modifiers;
        if let Some(prompt)=self.work.share.direct.prompt.clone() {
            if matches!(key,"escape"|"enter") || ((mods.platform || mods.control) && matches!(key,"w"|"q")) {
                self.decide_direct(&prompt,false,cx);
            }
            cx.stop_propagation();
        } else if self.work.share.direct.shipment.is_some() {
            if key=="escape" || ((mods.platform || mods.control) && matches!(key,"q"|"w")) {self.dismiss_delivery(cx);}
            cx.stop_propagation();
        }
    }

    pub(in crate::work::sharing) fn direct_key(&mut self,key:&str,_shift:bool,w:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.work.share.direct;
        if key=="escape" || key=="enter" {
            d.dismiss();
            self.focus.focus(w,cx);
        } else if key=="tab" && d.server.is_none() && !d.busy && d.base.is_some() && !d.choices.is_empty() {
            let target=usize::from(!d.manual || !d.fields[1].focus_handle(cx).is_focused(w));
            d.fields[target].focus_handle(cx).focus(w,cx);
        } else {return;}
        cx.stop_propagation();
        cx.notify();
    }
}

#[cfg(feature="visual-checks")]
impl Desk {
    pub(in crate::work::sharing) fn direct_probe(&self)->serde_json::Value {
        let d=&self.work.share.direct;
        serde_json::json!({"open":d.open,"error":d.error.is_some(),"devices":d.devices.len(),"running":d.running(),
            "delivery":self.delivery_probe(),"jobs":d.jobs.len(),"qr":d.qr.is_some(),"confirm":d.confirm.is_some(),"prompt":d.prompt.as_ref().map(|p|p.code.clone())})
    }

    pub(in crate::work::sharing) fn exercise_direct(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        assert!(self.automated && runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false));
        let d=&mut self.work.share.direct;
        assert!(d.choices.iter().all(|n|n.ip.is_loopback()));
        match op {
            cmd if cmd.starts_with("send-")=>self.exercise_delivery(&cmd[5..],w,cx),
            "open"=>self.show_direct(w,cx),
            "on"|"off"=>self.toggle_direct(w,cx),
            "help"=>d.help=true,
            "inspect"|"qr"=>{},
            "jobs"=>d.scroll.set_offset(point(px(0.),px(-9900.))),
            "top"=>d.scroll.set_offset(point(px(0.),px(0.))),
            "manual"=>{d.manual=true;d.set(0,"10.8.5.1",w,cx);}
            "local"=>d.set(0,"127.0.0.1",w,cx),
            "approve"|"deny"=>{
                let prompt=d.prompt.clone().expect("pending request");
                self.decide_direct(&prompt,op=="approve",cx);
            }
            "revoke"=>d.confirm=d.devices.last().cloned(),
            "cancel"=>d.confirm=None,
            "confirm"=>self.revoke_direct(w,cx),
            _=>panic!("unknown direct command"),
        }
    }
}
