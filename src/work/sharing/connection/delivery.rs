use super::*;
use crate::sharing::direct::{self,FolderItem,Page,Pending,Plan,Summary,Progress};
use serde_json::{Value,json};

mod view;
mod navigation;
mod review;
#[cfg(feature="visual-checks")]
mod probe;

#[derive(Default)]
struct Destination {
    trail:Vec<(Option<String>,String)>,
    entries:Vec<FolderItem>,
    cursors:HashSet<String>,
    revision:String,
    more:Option<String>,
    request:Option<Pending>,
    failed:bool,
    scroll:UniformListScrollHandle,
}

impl Destination {
    fn path(&self)->String {
        self.trail.iter().map(|(_,s)|s.as_str()).collect::<Vec<_>>().join(" / ")
    }
    fn selection(&self)->Option<Value> {
        if self.request.is_some() || self.failed || self.revision.is_empty(){return None;}
        let name=self.path().chars().take(512).collect::<String>();
        Some(json!({"collectionId":self.trail.last()?.0,"name":name,"revision":self.revision}))
    }
    fn ask(&mut self,server:&Direct,device:&Device,cursor:Option<String>) {
        self.request=None;
        if cursor.is_none() {
            self.entries.clear();
            self.cursors.clear();
            self.more=None;
            self.revision.clear();
            self.scroll=UniformListScrollHandle::new();
        }
        if let Some(token)=&cursor {self.cursors.insert(token.clone());}
        let parent=self.trail.last().and_then(|t|t.0.clone());
        self.request=server.request_page(device,parent,cursor).ok();
        self.failed=self.request.is_none();
    }
    fn accept(&mut self,page:Page)->bool {
        if self.trail.last().and_then(|d|d.0.clone())!=page.parent_id ||
            (!self.revision.is_empty() && self.revision!=page.revision) ||
            page.next_cursor.as_ref().is_some_and(|c|self.cursors.contains(c)) ||
            self.cursors.len()>=1000 || self.entries.len()+page.entries.len()>100000 {return false;}
        self.trail.pop();
        self.trail.push((page.parent_id,page.name));
        self.more=page.next_cursor;
        self.revision=page.revision;
        let mut keys=self.entries.iter().enumerate().map(|(i,e)|(e.id.clone(),i)).collect::<HashMap<_,_>>();
        for row in page.entries {
            if let Some(&index)=keys.get(&row.id){self.entries[index]=row;}
            else{keys.insert(row.id.clone(),self.entries.len());self.entries.push(row);}
        }
        true
    }
}

pub(super) struct Dialog {
    paths:Vec<PathBuf>,
    plan:Option<Arc<Plan>>,
    scanning:bool,
    stop:Arc<AtomicBool>,
    excluded:HashSet<usize>,
    selected:Vec<bool>,
    summary:Summary,
    device:Option<Device>,
    destination:Destination,
    list:UniformListScrollHandle,
    sources:bool,
    source_list: ListState,
    show_files: bool,
    skipped: usize,
    body: ScrollHandle,
    picker: address::Picker,
    close_focus: FocusHandle,
    review_focus: FocusHandle,
    dest_focus: FocusHandle,
    review_row: usize,
    dest_row: usize,
    large:bool,
    sending:bool,
    error:Option<String>,
    job:Option<String>,
}

impl Drop for Dialog {
    fn drop(&mut self) {self.stop.store(true,Ordering::Release);}
}

impl Dialog {
    pub(super) fn busy(&self)->bool {self.scanning || self.sending}
    pub(super) fn cancel_preparation(&self){self.stop.store(true,Ordering::Release);}

    fn new(paths:Vec<PathBuf>, cx: &App)->Self {
        let source_list = ListState::new(paths.len(), ListAlignment::Top, px(100.));
        Self{paths,plan:None,scanning:false,stop:Arc::new(AtomicBool::new(false)),
            excluded:HashSet::new(),selected:vec![],summary:Summary::default(),device:None,
            destination:Destination::default(),list:UniformListScrollHandle::new(),sources:false,
            body: ScrollHandle::new(), source_list, show_files: true, skipped: 0,
            picker: address::Picker::new(cx), close_focus: cx.focus_handle().tab_stop(true),
            review_focus: cx.focus_handle().tab_stop(true),
            dest_focus: cx.focus_handle().tab_stop(true), review_row: 0, dest_row: 0,
            large:false,sending:false,error:None,job:None}
    }
    fn change(&mut self,index:Option<usize>,include:bool) {
        let Some(plan)=&self.plan else{return;};
        if self.busy() || self.job.is_some(){return;}
        if let Some(i)=index {
            let Some(item)=plan.items.get(i) else{return;};
            if item.skip.is_some() || item.parent.is_some_and(|p|!self.selected[p]){return;}
            if !include {self.excluded.insert(i);}
            else { self.excluded.remove(&i); }
        }else if include {self.excluded.clear();}
        else{self.excluded=(0..plan.items.len()).collect();}
        (self.selected,self.summary)=plan.selected(&self.excluded);
        self.large=false;
    }
    fn choose(&mut self,device:Option<Device>,server:Option<&Direct>) {
        if self.sending || self.job.is_some(){return;}
        self.destination=Destination::default();
        self.dest_row = 0;
        self.picker.cursor = None;
        self.device=device;
        self.large=false;
        if let (Some(server),Some(device))=(server,&self.device){
            self.destination.ask(server,device,None);
        }
    }
    pub(super) fn sync_devices(&mut self,devices:&[Device]) {
        if self.device.as_ref().is_some_and(|v|!devices.iter().any(|d|d.same(v))){
            self.choose(None,None);
        }
    }
    pub(super) fn poll(&mut self)->bool {
        let d=&mut self.destination;
        let Some(result)=d.request.as_ref().and_then(Pending::poll) else{return false;};
        d.request=None;
        d.failed= !result.is_ok_and(|page|d.accept(page));
        true
    }

    fn block(&self,on:bool)->Option<&'static str> {
        if self.scanning {return Some("하위 폴더·파일·메타데이터·표지를 검사하는 중…");}
        if self.sending {return Some("전송을 요청하는 중입니다.");}
        if self.job.is_some(){return Some("전송을 요청했습니다.");}
        if !on {return Some("공유 서버 탭에서 리디브 연동을 켜고 기기를 등록해 주세요.");}
        if self.device.is_none(){return Some("받을 기기를 선택하세요");}
        if self.destination.request.is_some(){return Some("보관함을 불러오는 중…");}
        if self.destination.selection().is_none(){return Some("저장할 폴더를 선택해 주세요.");}
        let Some(plan)=&self.plan else{return Some("전체 전송 범위를 검사하지 못했습니다. 파일 접근 권한을 확인하고 다시 검사하세요.");};
        if plan.blocked || self.summary.blocked(){return Some("전송 상한을 넘었거나 전체 범위를 확인하지 못했습니다. 파일 1,000개·폴더 300개·10 GiB·깊이 20 이하로 선택 범위를 줄여 다시 검사하세요.");}
        if self.summary.files==0{return Some("전송할 파일을 하나 이상 선택해 주세요.");}
        if self.summary.large() && !self.large{return Some("대량 전송입니다. 파일 100개·폴더 30개·2 GiB 중 하나를 초과하는 이 전송을 진행합니다.");}
        None
    }
}

impl Desk {
    pub(crate) fn deliver_paths(&mut self,targets:Vec<PathBuf>,w:&mut Window,cx:&mut Context<Self>) {
        if targets.is_empty() || self.lib.shared.is_none() || self.work.share.direct.busy { return; }
        let d = &self.work.share.direct;
        if !d.running() || d.devices.is_empty() {
            self.select_tab(Tab::Sharing, w, cx);
            if self.work.tab != Tab::Sharing { return; }
            let d = &mut self.work.share.direct;
            d.open = true;
            d.scroll.set_offset(Point::default());
            d.attention = (!d.running()).then(Instant::now);
            cx.notify();
            return;
        }
        self.passages.clear();
        self.focus.focus(w, cx);
        let d = &mut self.work.share.direct;
        let mut dialog = Dialog::new(targets, cx);
        let device = d.devices.iter().find(|dev| Some(&dev.id) == self.workspace.readive_device.as_ref())
            .or_else(|| (d.devices.len() == 1).then(|| &d.devices[0]));
        if let Some(current) = device && self.workspace.readive_device.as_ref() != Some(&current.id) {
            self.workspace.readive_device = Some(current.id.clone());
            self.workspace.changed = true;
        }
        dialog.choose(device.cloned(),d.server.as_deref());
        dialog.close_focus.focus(w, cx);
        d.shipment = Some(dialog);
        self.inspect_delivery(w, cx);
    }

    fn choose_delivery(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated {return;}
        let picker=cx.prompt_for_paths(PathPromptOptions{files:true,directories:true,multiple:true,prompt:Some("리디브로 전송".into())});
        cx.spawn_in(w,async move|s,cx|{
            if let Ok(Ok(Some(paths)))=picker.await {
                let _=s.update_in(cx,|s,w,cx|s.deliver_paths(paths,w,cx));
            }
        }).detach();
    }

    fn inspect_delivery(&mut self,_:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.work.share.direct;
        let (Some(link),Some(dialog))=(self.lib.shared.clone(),d.shipment.as_mut()) else{return;};
        if dialog.busy() || dialog.job.is_some(){return;}
        dialog.error=None;
        dialog.scanning=true;
        dialog.plan=None;
        dialog.large=false;
        dialog.stop=Arc::new(AtomicBool::new(false));
        let paths=dialog.paths.clone();
        let stop=dialog.stop.clone();
        let token=stop.clone();
        let task=cx.background_spawn(async move {direct::inspect(&link,paths,&stop)});
        cx.spawn(async move|s,cx|{
            let result=task.await;
            let _=s.update(cx,|s,cx|{
                let Some(dialog)=s.work.share.direct.shipment.as_mut().filter(|d|Arc::ptr_eq(&d.stop,&token)) else{return;};
                dialog.scanning=false;
                if let Ok(plan)=result {
                    dialog.skipped = plan.items.iter().filter(|item| item.skip.is_some()).count();
                    dialog.plan=Some(Arc::new(plan));
                    dialog.change(None,true);
                    dialog.list=UniformListScrollHandle::new();
                    dialog.sources = false;
                    dialog.show_files = true;
                    dialog.review_row = 0;
                    dialog.source_list.reset(dialog.paths.len());
                }else{
                    dialog.error=Some("전체 전송 범위를 검사하지 못했습니다. 파일 접근 권한을 확인하고 다시 검사하세요.".into());
                    dialog.summary=Summary::default();
                }
                cx.notify();
            });
        }).detach();
    }

    pub(in crate::work::sharing::connection) fn dismiss_delivery(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let d = &mut self.work.share.direct;
        if d.shipment.as_ref().is_some_and(|t| t.sending) { return; }
        d.shipment = None;
        self.passages.clear();
        self.focus.focus(w, cx);
        if self.work.tab == Tab::Sharing && self.work.share.direct.open {
            self.focus_tool_control("send-picker".into(), w, cx);
        }
        cx.notify();
    }

    fn pick_device(&mut self,id:&str) {
        let d=&mut self.work.share.direct;
        let device=d.devices.iter().find(|v|v.id==id).cloned();
        if let Some(dialog) = &mut d.shipment && !dialog.sending && dialog.job.is_none() {
            if let Some(peer) = &device && self.workspace.readive_device.as_ref() != Some(&peer.id) {
                self.workspace.readive_device = Some(peer.id.clone());
                self.workspace.changed = true;
            }
            dialog.choose(device, d.server.as_deref());
        }
    }

    fn browse_device(&mut self,op:&str,index:Option<usize>){
        let d=&mut self.work.share.direct;
        let (Some(server),Some(dialog))=(&d.server,&mut d.shipment) else{return;};
        let Some(device)=&dialog.device else{return;};
        let dest=&mut dialog.destination;
        if dialog.sending || dialog.job.is_some() || dest.request.is_some(){return;}
        let mut cursor=None;
        match op {
            "up" if dest.trail.len()>1=>{dest.trail.pop();}
            "refresh"=>{}
            "more" if !dest.failed && dest.more.is_some()=>cursor=dest.more.clone(),
            "open" if !dest.failed=>{
                let Some(entry)=index.and_then(|i|dest.entries.get(i)).filter(|r|r.kind=="directory") else{return;};
                if dest.trail.iter().any(|(id,_)|id.as_ref()==Some(&entry.id)){return;}
                dest.trail.push((Some(entry.id.clone()),entry.name.clone()));
            }
            _=>return,
        }
        dialog.large=false;
        if cursor.is_none() { dialog.dest_row = 0; }
        dest.ask(server,device,cursor);
    }

    fn enqueue_delivery(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.work.share.direct;
        let Some(server)=d.server.clone() else{return;};
        let Some(dialog)=&mut d.shipment else{return;};
        if dialog.block(server.running()).is_some(){return;}
        let (Some(device),Some(dest),Some(plan))=(dialog.device.clone(),dialog.destination.selection(),dialog.plan.clone()) else{return;};
        dialog.sending=true;
        dialog.error=None;
        let excluded=dialog.excluded.clone();
        let large=dialog.large;
        let token=dialog.stop.clone();
        let task=cx.background_spawn(async move{
            let result=server.send_plan(&plan,&device,&excluded,&dest,large);
            (result,server.history())
        });
        cx.spawn_in(w, async move |s, cx| {
            let (result,jobs)=task.await;
            let _=s.update_in(cx, |s, w, cx| {
                let d=&mut s.work.share.direct;
                if let Ok(list)=jobs {d.set_jobs(list);}
                let Some(dialog)=d.shipment.as_mut().filter(|d|Arc::ptr_eq(&d.stop,&token)) else{return;};
                dialog.sending=false;
                if let Ok(id)=result {
                    dialog.job=Some(id);
                    // The shorter result has its own viewport. Do not reuse the form's scroll range.
                    dialog.body = ScrollHandle::new();
                    if d.prompt.is_none() { s.work.share.gate.root().focus(w, cx); }
                }else{
                    dialog.error=Some("전송을 시작하지 못했습니다. 파일 변경, 만료된 검사 결과 또는 기기 연결을 확인한 후 다시 검사하세요.".into());
                    dialog.destination.failed=true;
                }
                cx.notify();
            });
        }).detach();
    }

    fn cancel_delivery(&mut self,job:Progress,cx:&mut Context<Self>) {
        let d=&mut self.work.share.direct;
        if d.busy || job.done(){return;}
        let Some(server)=d.server.clone() else{return;};
        d.busy=true;
        let task=cx.background_spawn(async move {server.cancel_transfer(&job).and_then(|_|server.history())});
        cx.spawn(async move|s,cx|{
            let result=task.await;
            let _=s.update(cx,|s,cx|{
                let d=&mut s.work.share.direct;
                d.busy=false;
                if let Ok(list)=result {d.set_jobs(list);}
                else{d.fail("전송 취소를 확인하지 못했습니다. 상태를 새로 고치세요.");}
                cx.notify();
            });
        }).detach();
    }
}
