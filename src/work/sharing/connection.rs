use super::*;
use crate::sharing::direct::{Device,Network,Overview,OverviewSettings,Prompt,Server as Direct};
use std::net::Ipv4Addr;

mod view;
mod address;
mod delivery;

const STATUS_FAILED: &str = "리디브 연동 상태를 확인하지 못했습니다.";

enum ResumeRow {
    Device(String),
    Transfer(String),
}

pub(super) struct Panel {
    pub open:bool,
    pub busy:bool,
    fields:[Entity<TextInput>;2],
    base:Option<OverviewSettings>,
    choices:Vec<Network>,
    manual:bool,
    picker: address::Picker,
    help:bool,
    qr:Option<(crate::art::Picture,f32)>,
    server:Option<Arc<Direct>>,
    status_failed: bool,
    devices:Vec<Device>,
    jobs:Vec<crate::sharing::direct::Progress>,
    history_open: bool,
    history_scroll: ScrollHandle,
    libraries: ScrollHandle,
    shipment:Option<delivery::Dialog>,
    attention: Option<Instant>,
    error:Option<String>,
    confirm:Option<Device>,
    resume_row: Option<ResumeRow>,
    row_anchor: FocusHandle,
    prompt:Option<Prompt>,
    approval: Option<Task<()>>,
    scroll:ScrollHandle,
    watcher:u64,
    refresh_after_clear:bool,
}

impl Panel {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let fields=std::array::from_fn(|_|{
            let field=cx.new(|cx|TextInput::new("",cx));
            cx.observe(&field,|_,_,cx|cx.notify()).detach();
            field
        });
        Self{open:false,busy:false,fields,base:None,choices:vec![],manual:false,picker:address::Picker::new(cx),status_failed:false,
            help:false,qr:None,server:None,devices:vec![],jobs:vec![],history_open:false,history_scroll:ScrollHandle::new(),libraries:ScrollHandle::new(),shipment:None,attention:None,error:None,confirm:None,
            resume_row: None, row_anchor: cx.focus_handle(), prompt:None,approval:None,scroll:ScrollHandle::new(),watcher:0,refresh_after_clear:false}
    }

    pub(super) fn reviewing(&self) -> bool { self.prompt.is_none() && self.shipment.is_some() }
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

    pub fn dismiss(&mut self) {self.picker.dismiss(); self.attention = None; self.confirm=None;self.resume_row=None;self.help=false;}

    // Replacing a button removes its focus handle. Resume Tab before the
    // replacement actions in this row, without adding a new tab stop.
    fn resume_from(&mut self, row: ResumeRow, w: &mut Window, cx: &mut App) {
        self.resume_row = Some(row);
        self.row_anchor.focus(w, cx);
    }

    fn unpair_controls(&mut self, device: Option<Device>, w: &mut Window, cx: &mut App) {
        if let Some(d) = device.as_ref().or(self.confirm.as_ref()) {
            self.resume_from(ResumeRow::Device(d.id.clone()), w, cx);
        }
        self.confirm = device;
    }

    pub(super) fn focused_field(&self, w: &Window, cx: &App) -> Option<usize> {
        self.fields.iter().position(|f| f.focus_handle(cx).is_focused(w)).map(|i| 5 + i)
    }

    pub(super) fn update_picker(&mut self, w: &Window) {
        self.picker.sync_anchor(w);
    }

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

    #[cfg(feature = "visual-checks")]
    pub(super) fn clear_logs(&mut self) {
        // These messages also signal device or transfer changes. Keep that
        // refresh even when the user discards the corresponding log entries.
        if let Some(server)=&self.server {
            self.refresh_after_clear |= received_logs(&server.events).count()>0;
        }
    }

    fn set_jobs(&mut self, jobs: Vec<crate::sharing::direct::Progress>) {
        if self.jobs.is_empty() != jobs.is_empty() { self.history_open = !jobs.is_empty(); }
        self.jobs = jobs;
    }

    fn status_lost(&mut self) -> bool {
        if self.status_failed { return false; }
        self.status_failed = true;
        self.confirm = None;
        if let Some(t) = &mut self.shipment { t.suspend_destination(); }
        true
    }

    fn update_status(&mut self, devices: Vec<Device>, jobs: Vec<crate::sharing::direct::Progress>) -> bool {
        let recovered = std::mem::take(&mut self.status_failed);
        if !recovered && self.devices == devices && self.jobs == jobs { return false; }
        if let Some(t) = &mut self.shipment {
            t.sync_devices(&self.devices, &devices, self.server.as_deref().filter(|_| recovered));
        }
        self.devices = devices;
        self.set_jobs(jobs);
        true
    }

    fn clear(&mut self) {
        self.watcher+=1;
        if std::mem::take(&mut self.status_failed) {
            self.devices.clear();
            self.set_jobs(vec![]);
            self.base = None;
        }
        self.refresh_after_clear=false;
        self.approval = None;
        self.prompt=None;
        self.server=None;
        self.qr=None;
        self.dismiss();
    }
}

const APPROVAL_HELP: &str = "리디브에 표시된 코드의 16자리가 모두 같은 경우에만 승인하세요. 요청하지 않았거나 코드가 다르면 거절하세요.";

fn approval_task(prompt: &Prompt, watcher: u64, w: &mut Window, cx: &mut Context<Desk>) -> Option<Task<()>> {
    let device = interface::translated!("요청 기기: {}", prompt.name);
    let code = interface::translated!("확인 코드: {}", prompt.code);
    let answer = crate::popup::approval(
        w, interface::tr("리디브 기기 등록"), interface::tr("리디브 화면과 확인 코드가 같습니까?"),
        &format!("{device}\n\n{code}\n\n{}", interface::tr(APPROVAL_HELP)), ["거절", "코드가 같습니다 · 승인"], cx,
    )?;
    let request = prompt.clone();
    Some(cx.spawn_in(w, async move |desk, cx| {
        let approve = answer.await;
        let _ = desk.update(cx, |desk, cx| {
            if desk.work.share.direct.watcher == watcher {
                desk.decide_direct(&request, approve, cx);
            }
        });
    }))
}

impl Desk {
    pub(crate) fn service_scroll(&self, index: usize) -> ScrollHandle {
        let m = &self.work.share;
        if (60..=62).contains(&index) && let Some(t) = &m.direct.shipment { return t.visible_scroll(index); }
        if index == 64 { return m.direct.history_scroll.clone(); }
        if index == 59 { m.direct.libraries.clone() }
        else if m.direct.open { m.direct.scroll.clone() } else { m.scroll.clone() }
    }

    pub(in crate::work::sharing) fn show_direct(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let m=&mut self.work.share;
        m.mask(false,cx);
        m.help = false;
        m.direct.open=true;
        m.direct.scroll.set_offset(Point::default());
        m.confirm=None;
        m.direct.picker.dismiss();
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
                        d.update_status(status.devices, status.jobs);
                        let settings=status.settings;
                        if d.server.is_none() {
                            d.manual=false;
                            let ip=d.choices.iter().find(|n|n.ip.to_string()==settings.address)
                                .or_else(||d.choices.first()).map(|n|n.ip.to_string()).unwrap_or_default();
                            d.set(0,&ip,w,cx);
                            d.set(1,&settings.port.to_string(),w,cx);
                        }
                        d.base=Some(settings);
                        if d.attention.is_some() { d.attention = Some(Instant::now()); }
                    }
                    Err(_) if d.running() => { d.status_lost(); }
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
            let reload = d.status_failed;
            d.clear();
            d.busy=true;
            let task=cx.background_spawn(async move {server.stop()});
            cx.spawn_in(w,async move|s,cx|{
                let result=task.await;
                let _=s.update_in(cx,|s,w,cx|{
                    let m=&mut s.work.share;
                    m.direct.busy=false;
                    if result.is_ok() {m.note("리디브 연동을 껐습니다.".into(),false);}
                    else {m.direct.fail("리디브 연결 종료를 확인하지 못했습니다.");}
                    if reload && result.is_ok() { s.refresh_direct(w, cx); }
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
                        d.attention = None;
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
                        // Dropping the task dismisses the system dialog on cancellation or timeout.
                        d.approval = None;
                        d.prompt = prompt;
                        if let Some(request) = &d.prompt {
                            if !s.automated { d.approval = approval_task(request, token, w, cx); }
                            if d.approval.is_none() { s.focus.focus(w, cx); }
                        }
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
                    Some(server.status())
                }).await;
                let Some(refreshed)=refreshed else{break;};
                let _=s.update(cx,|s,cx|{
                    let d=&mut s.work.share.direct;
                    if d.watcher!=token || d.busy {return;}
                    let changed = match refreshed {
                        Ok((devices, jobs)) => d.update_status(devices, jobs),
                        Err(_) => d.status_lost(),
                    };
                    if changed { cx.notify(); }
                });
            }
        }).detach();
    }

    fn revoke_direct(&mut self,_:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.work.share.direct;
        if d.busy {return;}
        let (Some(device),Some(link))=(d.confirm.clone(),self.lib.shared.clone()) else{return;};
        let server=d.server.clone();
        d.busy=true;
        let task=cx.background_spawn(async move {
            let result = if let Some(active) = server {
                active.revoke(&device).and_then(|_| active.history())
            } else {
                Overview::revoke(&link, &device)
            };
            (device,result)
        });
        cx.spawn(async move|s,cx|{
            let (device,result)=task.await;
            let _=s.update(cx,|s,cx|{
                let m=&mut s.work.share;
                m.direct.busy=false;
                if let Ok(jobs) = result {
                    m.direct.confirm = None;
                    m.direct.resume_row = None;
                    m.direct.set_jobs(jobs);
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
        d.approval = None;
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

    pub(crate) fn service_overlay_visible(&self) -> bool {
        self.direct_overlay_open() || self.work.share.confirm.is_some()
    }

    pub(in crate::work::sharing) fn service_port_step(&mut self, forward: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let m = &mut self.work.share;
        let input = if m.direct.open {
            let d = &m.direct;
            if d.server.is_some() || d.busy || d.base.is_none() { return false; }
            &d.fields[1]
        } else {
            let Some(i) = (0..3).find(|&i| !m.disabled(i) && m.fields[i].focus_handle(cx).is_focused(w)) else { return false; };
            &m.fields[i]
        };
        if !input.focus_handle(cx).is_focused(w) || input.read(cx).marked_range.is_some() { return false; }
        if let Some(port) = stepped_port(&input.read(cx).content, forward) {
            input.update(cx, |f, cx| f.set_step(&port.to_string(), w, cx));
        }
        true
    }

    #[cfg(feature = "visual-checks")]
    pub(super) fn service_input(&self, w: &Window, cx: &App) -> Option<&Entity<TextInput>> {
        let m = &self.work.share;
        let fields: &[Entity<TextInput>] = if m.direct.open { &m.direct.fields } else { &m.fields };
        fields.iter().chain(&m.urls).find(|f| f.focus_handle(cx).is_focused(w))
    }

    pub(super) fn service_tab(&self, reverse: bool, w: &mut Window, cx: &mut Context<Self>) {
        let m = &self.work.share;
        let fields: &[Entity<TextInput>] = if m.direct.open { &m.direct.fields } else { &m.fields };
        if fields.iter().any(|f| f.read(cx).marked_range.is_some()) { return; }
        if reverse { w.focus_prev(cx); } else { w.focus_next(cx); }
        let bounds = fields.iter().chain(&m.urls).find(|f| f.focus_handle(cx).is_focused(w))
            .and_then(|field| {
                let mut rect = field.read(cx).rendered_bounds()?;
                field.update(cx, |input, cx| input.highlight_all(w, cx));
                let height = px(interface::row_height(if m.direct.open { 31. } else { 29. }));
                rect.origin.y = rect.center().y - height * 0.5;
                rect.size.height = height;
                Some(rect)
            }).or_else(|| self.toolbar_target(w).map(|(_, rect)| rect));
        if let Some(mut rect) = bounds {
            if let Some(("cancel-delivery", _)) = self.toolbar_target(w) {
                rect.origin.y += keyboard::reveal_navigation(&m.direct.history_scroll, rect);
            }
            keyboard::reveal_navigation(&self.service_scroll(58), rect);
        }
    }

    pub(crate) fn direct_capture(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.work_busy() || self.exit.active() { return; }
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if self.service_overlay_visible() {
            if self.work.share.direct.approval.is_some() {
                cx.stop_propagation();
                return;
            }
            let delivery = self.work.share.direct.reviewing();
            if delivery && self.passage_key(event, w, cx) { return; }
            if delivery && self.delivery_key(event, w, cx) {
                cx.stop_propagation();
                cx.notify();
                return;
            }
            let gate = &self.work.share.gate;
            let focused = gate.contains(w, cx);
            let close = key == "escape" || ((mods.platform || mods.control) && matches!(key, "w" | "q"));
            if key == "tab" && !mods.platform && !mods.control && !mods.alt {
                gate.step(mods.shift, w, cx);
                if delivery { self.reveal_delivery(mods.shift, w); }
            } else if close || (key == "enter" && !focused) {
                if let Some(prompt) = self.work.share.direct.prompt.clone() {
                    self.decide_direct(&prompt, false, cx);
                } else if self.work.share.direct.shipment.is_some() {
                    if close { self.dismiss_delivery(w, cx); }
                } else {
                    self.work.share.confirm = None;
                }
            } else if focused && !mods.modified() && matches!(key, "enter" | "space") && !event.is_held {
                return;
            }
            cx.stop_propagation();
            cx.notify();
        } else if self.work.tab == Tab::Sharing && self.menu == Menu::None &&
            !mods.platform && !mods.control && !mods.alt &&
            (self.address_key(key, w, cx) || (matches!(key, "up" | "down")
                && self.service_port_step(key == "up", w, cx))) {
            cx.stop_propagation();
            cx.notify();
        }
    }
}

#[cfg(feature="visual-checks")]
impl Desk {
    pub(crate) fn sharing_menu_moving(&self) -> bool {
        let d = &self.work.share.direct;
        self.work.share.hover.running() || d.picker.moving() || d.shipment.as_ref().is_some_and(|t| t.picker_moving())
    }

    pub(in crate::work::sharing) fn direct_probe(&self, w: &Window)->serde_json::Value {
        let d=&self.work.share.direct;
        #[cfg(target_os = "macos")]
        let native_approval = crate::popup::sheet_attached(w);
        #[cfg(not(target_os = "macos"))]
        let native_approval = d.approval.is_some();
        serde_json::json!({"open":d.open,"error":d.error.is_some() || d.status_failed,"devices":d.devices.len(),"running":d.running(),
            "statusFailed":d.status_failed,
            "pickerOutline":self.keys.focus_visible(&d.picker.focus, w),
            "deliveryOutline":d.shipment.is_some() && self.keys.focus_visible(self.work.share.gate.root(), w),
            "picker":d.picker.cursor,"manual":d.manual,"delivery":self.delivery_probe(),"jobs":d.jobs.len(), "jobDevices":d.jobs.iter().map(|job| &job.device).collect::<Vec<_>>(),
            "jobStates":d.jobs.iter().map(|job| &job.state).collect::<Vec<_>>(), "historyOpen":d.history_open,"libraries":self.lib.registrations.len(),"qr":d.qr.is_some() && !d.status_failed,"confirm":d.confirm.is_some(),"nativeApproval":native_approval,"prompt":d.prompt.as_ref().map(|p|p.code.clone())})
    }

    pub(in crate::work::sharing) fn exercise_direct(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        assert!(self.automated && runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false));
        let d=&mut self.work.share.direct;
        assert!(d.choices.iter().all(|n|n.ip.is_loopback()));
        match op {
            cmd if cmd.starts_with("send-")=>self.exercise_delivery(&cmd[5..],w,cx),
            "open"=>self.show_direct(w,cx),
            "port-low" | "port-high" | "port-fraction" | "port-restore" => {
                assert!(d.open && !d.running() && d.fields[1].focus_handle(cx).is_focused(w));
                let value = match op {
                    "port-low" => "50".to_owned(),
                    "port-high" => "65540".to_owned(),
                    "port-fraction" => "1234.5".to_owned(),
                    _ => d.base.as_ref().unwrap().port.to_string(),
                };
                d.set(1, &value, w, cx);
            }
            "on"|"off"=>self.toggle_direct(w,cx),
            "help"=>d.help=true,
            "address" => self.focus_tool_control("readive-address".into(), w, cx),
            "history" => self.focus_tool_control("send-history".into(), w, cx),
            "inspect"|"qr"=>{},
            "jobs"=>d.scroll.set_offset(point(px(0.),px(-9900.))),
            "top"=>d.scroll.set_offset(point(px(0.),px(0.))),
            "manual"=>{d.manual=true;d.set(0,"10.8.5.1",w,cx);}
            "local"=>d.set(0,"127.0.0.1",w,cx),
            "native-approval" => {
                let request = d.prompt.as_ref().expect("pending request");
                assert!(d.approval.is_none());
                d.approval = approval_task(request, d.watcher, w, cx);
            }
            "approve"|"deny"=>{
                let prompt=d.prompt.clone().expect("pending request");
                self.decide_direct(&prompt,op=="approve",cx);
            }
            "unpair-last" => {
                let index = d.devices.len() - 1;
                self.focus_tool_control(("unpair", index).into(), w, cx);
            }
            "revoke"=>d.confirm=d.devices.last().cloned(),
            "cancel"=>d.confirm=None,
            "confirm"=>self.revoke_direct(w,cx),
            _=>panic!("unknown direct command"),
        }
    }
}
