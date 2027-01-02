//! A single workspace owns listeners, even while another tab is active.
use super::*;
use crate::sharing::{self,Options,Interface,Protocol,Server};
use std::collections::VecDeque;
mod panel;
mod logs;
mod connection;

// Chromium number inputs snap to the nearest integer in the requested
// direction. An out-of-range draft only moves back toward the valid range.
fn stepped_port(raw: &str, up: bool) -> Option<u16> {
    let Some(value) = raw.parse::<f64>().ok().filter(|n| n.is_finite()) else {
        return Some(1024);
    };
    let next = if up { value.floor() + 1. } else { value.ceil() - 1. };
    let next = next.clamp(1024., u16::MAX as f64);
    ((up && next > value) || (!up && next < value)).then_some(next as u16)
}

#[derive(Clone, Copy)]
enum Hover {
    Primary,
    Outline,
    Service,
    Stop,
    Icon,
    HelpOpen,
    Unlink,
    Revoke,
    Transparent,
    Row,
    Summary,
}

impl Desk {
    // A GPUI animation frame must be requested by the rendering view.
    // The service polling path can run with no view on the render stack.
    pub(crate) fn animate_sharing(&mut self, w: &Window, cx: &App) {
        if self.work.tab == Tab::Sharing || self.direct_overlay_open() {
            self.work.share.hover.advance(w, cx);
        }
    }

    pub(crate) fn sharing_overlay(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let focused = self.sharing_target(w).is_some();
        let layer = self.controls(keyboard::Area::SharingDialog, |s|
            s.direct_prompt(cx).or_else(|| s.delivery_view(w, cx)).or_else(|| s.sharing_confirm(cx)));
        // A disabled or removed control no longer receives events. Leave the
        // next Tab or Escape with the window's dialog key handler.
        if focused && self.sharing_target(w).is_none() { self.focus.focus(w, cx); }
        layer.map(|view| view.children(self.peer_options(w, cx)))
    }

    fn sharing_button(&self, node: Div, id: impl Into<ElementId>, kind: Hover, cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static) -> Stateful<Div> {
        let id = id.into();
        self.sharing_hover(click(node, id.clone(), cx, action), id, kind, cx)
    }

    fn sharing_hover(&self, node: Stateful<Div>, id: impl Into<ElementId>, kind: Hover, cx: &Context<Self>) -> Stateful<Div> {
        if keyboard::is_passive() { return node; }
        let id = id.into();
        let c = self.c;
        let (_, amount) = self.work.share.hover.hover(&id);
        let fade = |color| rgba((color << 8) | (amount * 255.).round() as u32);
        let node = match kind {
            Hover::Primary => node.bg(rgb(mix(c.accent, c.ink, 0.14 * amount))),
            Hover::Outline => node.bg(rgb(mix(c.card, c.hover, amount))).border_color(rgb(mix(c.line, c.edge, amount))),
            Hover::Transparent => node.bg(fade(c.hover)).border_color(fade(c.edge)),
            Hover::Service => node.bg(rgb(mix(c.card, c.soft, amount))).border_color(rgb(mix(c.line, c.edge, amount))),
            Hover::Stop => node.bg(rgb(mix(c.card, c.soft, amount))).border_color(rgb(mix(c.line, c.danger, amount)))
                .text_color(rgb(mix(c.ink, c.danger, amount))),
            Hover::Icon => node.bg(fade(c.soft)).border_color(fade(c.edge)),
            Hover::HelpOpen => node.bg(rgb(mix(c.tint, c.soft, amount))),
            Hover::Unlink => node.bg(rgb(mix(c.card, c.danger, 0.10 * amount))).text_color(rgb(mix(c.accent, c.danger, amount))),
            Hover::Revoke => node.border_color(rgb(mix(c.line, c.edge, amount))),
            Hover::Row => node.bg(fade(c.hover)),
            Hover::Summary => node.text_color(rgb(mix(c.muted, c.ink, amount))),
        };
        node.on_hover(cx.listener(move |s, over: &bool, _, cx| {
            if s.work.share.hover.update(&id, *over) { cx.notify(); }
        }))
    }
}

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
    urls: [Entity<TextInput>; 3],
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
    focus: Option<usize>,
    gate: keyboard::FocusLoop,
    https: style::SwitchEffect,
    hover: style::ButtonHover,
    logs:VecDeque<logs::Entry>,
    lines:ListState,
    omitted:usize,
    log_focus:FocusHandle,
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
        let urls = std::array::from_fn(|_| cx.new(TextInput::read_only));
        Self{urls,https:style::SwitchEffect::new(false),hover:style::ButtonHover::default(),base:None,direct:connection::Panel::new(cx),draft:Options::read(&serde_json::Value::Null),fields,
            devices:vec![],started:[None,None,None],loading:false,saving:false,busy:None,launch:None,confirm:None,
            error:None,did_enter:false,visible:false,help:false,focus:None,gate:keyboard::FocusLoop::new(cx),logs:VecDeque::new(),
            lines:ListState::new(0,ListAlignment::Top,px(1100.)),omitted:0,log_focus:cx.focus_handle().tab_stop(true),
            scroll:ScrollHandle::new(),watch:false,tx,rx,debounce:0,pending:false}
    }

    pub(super) fn waiting(&self)->bool {self.loading || self.saving || self.busy.is_some() || self.pending || self.direct.busy || self.direct.sending()}

    fn enabled(&self)->bool {self.base.is_some() && !self.loading && self.busy.is_none() && self.launch.is_none()}

    pub(super) fn count(&self)->usize {self.started.iter().flatten().filter(|s|s.running()).count()}

    fn disabled(&self,i:usize)->bool {
        !self.enabled() || self.started[i.min(2)].is_some()
    }

    fn collect_requests(&mut self)->bool {
        let events=received_logs(&self.rx).collect::<Vec<_>>();
        if events.is_empty() {return false;}
        for event in events {
            self.note(format!("{}  {}  {}",event.kind.title(),event.method,event.status),event.status>=400);
        }
        true
    }

    #[cfg(feature = "visual-checks")]
    fn clear_logs(&mut self) {
        received_logs(&self.rx).for_each(drop);
        self.direct.clear_logs();
        self.logs.clear();
        self.lines.reset(0);
        self.omitted = 0;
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

    fn refresh_urls(&self, w: &mut Window, cx: &mut App) {
        for kind in Protocol::ALL {
            let i = kind as usize;
            let value = if let Some(server) = &self.started[i] {
                server.url.clone()
            } else {
                let port = &self.fields[i].read(cx).content;
                kind.url(self.draft.address, port, self.draft.tls)
            };
            if self.urls[i].read(cx).content.as_ref() != value {
                self.urls[i].update(cx, |input, cx| input.set(&value, w, cx));
            }
        }
    }

    fn apply(&mut self,options:Options,w:&mut Window,cx:&mut App) {
        for (i,port) in options.ports.iter().enumerate() {self.set(i,&port.to_string(),w,cx);}
        self.set(3,&options.username,w,cx);
        self.mask(false,cx);
        self.set(4,&options.password,w,cx);
        self.https = style::SwitchEffect::new(options.tls);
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
                let port=if raw.is_empty() {1024} else {kind.port(&raw)};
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
        let automated = self.automated;
        let get = cx.background_spawn(async move {
            let devices = if automated {
                vec![Interface { ip: std::net::Ipv4Addr::LOCALHOST, name: "Loopback".into() }]
            } else {
                sharing::interfaces()
            };
            (link.sharing_options(), devices)
        });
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
        if !tab && m.did_enter { m.hover = style::ButtonHover::default(); }
        if !tab && !m.did_enter {return;}
        let enter=tab && !m.did_enter;
        m.did_enter=tab;
        m.focus = if !tab { None } else if m.direct.open { m.direct.focused_field(w, cx) }
            else { m.fields.iter().position(|f| f.focus_handle(cx).is_focused(w))
                .or_else(|| m.urls.iter().position(|f| f.focus_handle(cx).is_focused(w)).map(|i| 7 + i)) };
        m.direct.update_picker(w);
        if !tab {
            m.mask(false,cx);
            m.direct.dismiss();
            m.confirm=None;
        }
        if enter && !m.waiting() {
            let direct=m.direct.open;
            self.load_services(w,cx);
            if direct {self.refresh_direct(w,cx);}
            return;
        }
        let changed = m.capture(w, cx, !tab);
        if tab && !m.direct.open { m.refresh_urls(w, cx); }
        if changed {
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
                self.focus.focus(w, cx);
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
        if self.log_key(key, shift, w, cx) { cx.stop_propagation(); cx.notify(); return; }
        if key == "tab" {
            self.service_tab(shift, w, cx);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let m = &mut self.work.share;
        // The address menu and approval dialogs handle Escape in capture.
        // An inline note, password toggle or ordinary field keeps its state.
        if m.direct.open || key != "enter" { return; }
        m.capture(w, cx, true);
        self.save_services(cx);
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

    #[cfg(feature="visual-checks")]
    pub(super) fn sharing_probe(&self, w: &Window, cx: &App)->serde_json::Value {
        let m=&self.work.share;
        let scroll = self.service_scroll(58);
        let log = m.lines.viewport_bounds();
        let top = m.lines.logical_scroll_top();
        let log_row = m.lines.bounds_for_item(top.item_ix);
        let last_log = m.lines.item_count().checked_sub(1).and_then(|i| m.lines.bounds_for_item(i));
        serde_json::json!({"ready":m.enabled(),"started":m.count(),"running":self.running_services(),"masked":!m.visible,"events":m.logs.len(),"queuedEvents":m.rx.len(),
            "control":self.toolbar_target(w).map(|(id, _)| id),"modal":self.sharing_target(w).map(|(id, _)| id),
            "scroll": f32::from(-scroll.offset().y), "overflow": f32::from(scroll.max_offset().y),
            "console": { "focused":m.log_focus.is_focused(w), "first":top.item_ix, "within":f32::from(top.offset_in_item),
                "top": f32::from(log.top() - self.titlebar), "height": f32::from(log.size.height), "width": f32::from(log.size.width),
                "row":log_row.map(|r| f32::from(r.size.height)), "offset":f32::from(-m.lines.scroll_px_offset_for_scrollbar().y),
                "lastBottom": last_log.map(|r| f32::from(r.bottom() - log.bottom())),
                "overflow":f32::from(m.lines.max_offset_for_scrollbar().y) },
            "caretAtStart":self.service_input(w, cx).is_some_and(|f| f.read(cx).selection_offsets() == [0, 0]),
            "port":m.focus.filter(|&i| i < 3).map(|i| m.draft.ports[i]),
            "portEntry":m.focus.filter(|&i|i < 3 || i == 6).and_then(|_|self.service_input(w, cx)).map(|entry|{
                let field=entry.read(cx);
                serde_json::json!({"value":field.content.parse::<f64>().ok(),"selected":field.selected_all(),
                    "held":self.number_repeat.as_ref().is_some_and(|(id, _, _)|*id==entry.entity_id())})
            }),
            "focus":m.focus,"help":m.help,"omitted":m.omitted,"error":m.error.is_some(),"confirm":m.confirm.is_some(),"waiting":m.waiting(),"direct":self.direct_probe(w)})
    }

    #[cfg(feature="visual-checks")]
    pub(super) fn exercise_service(&mut self,command:&str,w:&mut Window,cx:&mut Context<Self>) {
        let m=&mut self.work.share;
        assert!(self.automated && m.draft.address.is_loopback() && m.enabled() && self.work.tab==Tab::Sharing);
        match command {
            op if op.starts_with("direct-")=>self.exercise_direct(&op[7..],w,cx),
            op if op.starts_with("pointer-") => {
                assert!(runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false));
                let mut parts = op[8..].split('-');
                let event = parts.next().unwrap();
                let target = parts.next().unwrap();
                let position = match target {
                    "current" => self.toolbar_target(w).unwrap().1.center(),
                    "padding" => {
                        let field = self.service_input(w, cx).unwrap().read(cx).rendered_bounds().unwrap();
                        point(field.left() - px(6.), field.center().y)
                    }
                    direction @ ("plus" | "minus") => {
                        assert!(self.work.share.focus.is_some_and(|i| i < 3 || i == 6));
                        let field = self.service_input(w, cx).unwrap().read(cx).rendered_bounds().unwrap();
                        point(field.right() + px(9.), field.center().y + px(if direction == "plus" { -4. } else { 4. }))
                    }
                    x => point(px(f32::from(x.parse::<u16>().unwrap())),
                        self.titlebar + px(f32::from(parts.next().unwrap().parse::<u16>().unwrap()))),
                };
                let m = &self.work.share;
                if matches!(event, "down" | "drag" | "up") && !matches!(target, "plus" | "minus") && !m.direct.reviewing() {
                    let log = m.lines.viewport_bounds();
                    assert!(!m.logs.is_empty() && position.x >= log.right() && position.x <= log.right() + px(10.));
                    assert!(position.y >= log.top() && position.y <= log.bottom());
                }
                let overlay = self.direct_overlay_open();
                let viewport = gpui::Bounds::new(point(px(0.), self.titlebar), size(px(self.width), px(self.height)));
                assert!(if overlay { viewport } else { self.service_scroll(58).bounds() }.contains(&position));
                let button = MouseButton::Left;
                let modifiers = Modifiers::default();
                let input = match event {
                    "click" => None,
                    "over" | "drag" => Some(PlatformInput::MouseMove(MouseMoveEvent {
                        position, pressed_button: (event == "drag").then_some(button), ..Default::default()
                    })),
                    "down" => Some(PlatformInput::MouseDown(MouseDownEvent {
                        position, button, modifiers, click_count: 1, first_mouse: false,
                    })),
                    "up" => Some(PlatformInput::MouseUp(MouseUpEvent { position, button, modifiers, click_count: 1 })),
                    _ => panic!("unknown pointer action"),
                };
                w.on_next_frame(move |w, cx| {
                    if let Some(input) = input { w.dispatch_event(input, cx); }
                    else { runcheck::click_at(position.x.into(), position.y.into(), 1, modifiers, w, cx); }
                });
            }
            "credentials"=>{
                m.set(3,"qa-reader",w,cx);
                m.set(4,"fixture only",w,cx);
                self.service_key("enter",false,w,cx);
            }
            "run"|"stop"=>self.toggle_service(Protocol::Dav,w,cx),
            "web"|"web-off"=>self.toggle_service(Protocol::Web,w,cx),
            "opds"|"opds-off"=>self.toggle_service(Protocol::Opds,w,cx),
            "reset"=>m.clear_logs(),
            "focus-log" => {
                if let Some((_, rect)) = self.focus_tool_without_scrolling("service-log".into(), w, cx) {
                    keyboard::reveal_navigation(&self.service_scroll(58), rect);
                }
            }
            "one-log" | "many-logs" | "later-log" | "latest-log" => {
                let range = match command {
                    "one-log" => 0..=0, "many-logs" => 1..=36, "later-log" => 37..=37, _ => 38..=38,
                };
                for i in range {
                    let text = if i % 5 == 0 { "One two     three\nSecond line".to_owned() }
                        else if i % 3 == 0 { "폴더 탐색을 마쳤습니다. ".repeat(7) + "마지막 폴더" }
                        else { "BookManager".to_owned() };
                    m.note(format!("Log {i:02} · {text}"), i % 4 == 0);
                }
            }
            "info"=>m.help=true,
            "address" => self.focus_tool_control("network-list".into(), w, cx),
            "help" => self.focus_tool_control("network-help".into(), w, cx),
            "mask" => self.focus_tool_control("show-password".into(), w, cx),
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
    fn port_steps_follow_the_field_direction_and_preserve_out_of_range_drafts() {
        for (value, down, up) in [
            ("", Some(1024), Some(1024)),
            ("50", None, Some(1024)),
            ("1024", None, Some(1025)),
            ("1234.5", Some(1234), Some(1235)),
            ("19421", Some(19420), Some(19422)),
            ("65535", Some(65534), None),
            ("65540", Some(65535), None),
        ] {
            assert_eq!(super::stepped_port(value, false), down, "{value}");
            assert_eq!(super::stepped_port(value, true), up, "{value}");
        }
    }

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
