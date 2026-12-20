//! A paired device publishes only the collection page explicitly requested
//! by the desktop. Switching devices invalidates in-flight requests.
use super::*;
use std::collections::{HashSet,VecDeque};

const MISSING:Fault=Fault(409,"destination_unavailable");
const BAD:Fault=Fault(400,"invalid_destination_page");

#[derive(Clone,serde::Deserialize)]
pub(crate) struct FolderItem {
    pub id:String,
    pub name:String,
    pub kind:String,
    pub size:Option<u64>,
}

#[derive(Clone,serde::Deserialize)]
#[serde(rename_all="camelCase")]
pub(crate) struct Page {
    pub parent_id:Option<String>,
    pub name:String,
    pub entries:Vec<FolderItem>,
    pub next_cursor:Option<String>,
    pub revision:String,
}

fn valid(text:&str,max:usize)->bool {
    !text.trim().is_empty() && text.encode_utf16().count()<=max && !text.chars().any(|c|c.is_control() ||
        matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}
fn id(s:&str)->bool {
    !s.is_empty() && s.len()<=180 && s.bytes().all(|c|c.is_ascii_alphanumeric() || b"_.:-".contains(&c))
}

struct Request {
    id:String,
    device:Device,
    parent:Option<String>,
    cursor:Option<String>,
    expires:i64,
    active:Arc<AtomicBool>,
    reply:crossbeam_channel::Sender<Result<Page>>,
}

pub(crate) struct Pending {
    active:Arc<AtomicBool>,
    until:i64,
    rx:crossbeam_channel::Receiver<Result<Page>>,
}

impl Pending {
    pub fn poll(&self)->Option<Result<Page>> {
        match self.rx.try_recv() {
            Ok(value)=>Some(value),
            Err(crossbeam_channel::TryRecvError::Empty) if now()<self.until=>None,
            _=>Some(Err(MISSING.into())),
        }
    }
}
impl Drop for Pending {
    fn drop(&mut self){self.active.store(false,Ordering::Release);}
}

struct Grant {
    device:Device,
    parent:Option<String>,
    revision:String,
    expires:i64,
}

#[derive(Default)]
pub(super) struct Browser {
    pending:Vec<Request>,
    valid:VecDeque<Grant>,
}
impl Browser {
    fn prune(&mut self) {
        let stamp=now();
        self.pending.retain(|r|r.expires>stamp && r.active.load(Ordering::Acquire));
        self.valid.retain(|g|g.expires>stamp);
    }
    pub fn clear(&mut self,device:&str) {
        self.pending.retain(|r|r.device.id!=device);
        self.valid.retain(|g|g.device.id!=device);
    }

    fn ask(&mut self,device:&Device,parent:Option<String>,cursor:Option<String>)->Result<Pending> {
        self.prune();
        guard!(parent.as_ref().is_none_or(|v|id(v)) && cursor.as_ref().is_none_or(|s|valid(s,2048)),400,"invalid_destination_page");
        guard!(self.pending.len()<4,429,"destination_busy");
        let (reply,rx)=crossbeam_channel::bounded(1);
        let active=Arc::new(AtomicBool::new(true));
        let until=now()+30000;
        self.valid.retain(|g|!(g.device.same(device) && g.parent==parent));
        self.pending.push(Request{id:uuid::Uuid::new_v4().to_string(),device:device.clone(),parent,cursor,expires:until,active:active.clone(),reply});
        Ok(Pending{active,until,rx})
    }

    pub fn list(&mut self,device:&Device)->Value {
        self.prune();
        let requests=self.pending.iter().filter(|item|item.device.same(device)).map(|r|{
            json!({"id":r.id,"parentId":r.parent,"cursor":r.cursor})
        }).collect::<Vec<_>>();
        json!({"requests":requests})
    }

    pub fn answer(&mut self,owner:&Device,key:&str,body:&Value)->Result<Value> {
        self.prune();
        let index=self.pending.iter().position(|r|r.id==key && r.device.same(owner)).ok_or(MISSING)?;
        guard!(serde_json::to_vec(body)?.len()<=256<<10,400,"invalid_destination_page");
        if let Some(error)=body.get("error") {
            let reason=match error.as_str(){
                Some("destination_changed")=>"destination_changed",
                Some("destination_unavailable")=>"destination_unavailable",
                Some("destination_missing")=>"destination_missing",
                _=>return Err(BAD.into()),
            };
            guard!(only(body,&["error"]),400,"invalid_destination_page");
            let _=self.pending.remove(index).reply.try_send(Err(Fault(409,reason).into()));
            return Ok(json!({"success":true}));
        }
        let r=&self.pending[index];
        guard!(only(body,&["parentId","name","entries","nextCursor","revision"]) && body.get("parentId").is_some()
            && body.get("nextCursor").is_some() && array(&body["entries"]).len()<=100,400,"invalid_destination_page");
        let page:Page=serde_json::from_value(body.clone()).map_err(|_|BAD)?;
        guard!(page.parent_id==r.parent && valid(&page.name,255) && valid(&page.revision,128)
            && page.next_cursor.as_ref().is_none_or(|s|valid(s,2048) && Some(s)!=r.cursor.as_ref()),400,"invalid_destination_page");
        let mut known=HashSet::new();
        for (row,raw) in page.entries.iter().zip(array(&body["entries"])) {
            guard!(only(raw,&["id","name","kind","size"]) && raw.get("size").is_some()
                && id(&row.id) && known.insert(&row.id) && Some(&row.id)!=page.parent_id.as_ref() && valid(&row.name,255)
                && match row.kind.as_str() {
                    "directory"=>row.size.is_none(),
                    "file"=>row.size.is_none_or(|n|n<=9007199254740991),
                    _=>false
                },400,"invalid_destination_page");
        }
        let r=self.pending.remove(index);
        let grant=Grant{device:r.device,parent:r.parent,revision:page.revision.clone(),expires:now()+600000};
        if !r.active.load(Ordering::Acquire) || r.reply.try_send(Ok(page)).is_err(){return Err(MISSING.into());}
        while self.valid.len()>=64 {self.valid.pop_front();}
        self.valid.push_back(grant);
        Ok(json!({"success":true}))
    }

    pub fn check(&mut self,device:&Device,dest:&Value)->Result<()> {
        self.prune();
        let collection=dest.get("collectionId").ok_or(BAD)?;
        guard!(valid(string(dest,"name"),512) && (collection.is_null() || collection.as_str().is_some_and(id))
            && self.valid.iter().any(|g|g.device.same(device) && g.parent.as_deref()==collection.as_str()
                && g.revision==dest["revision"]),409,"destination_changed");
        Ok(())
    }
}

impl Server {
    pub fn request_page(&self,device:&Device,parent:Option<String>,cursor:Option<String>)->Result<Pending> {
        guard!(self.running(),409,"destination_unavailable");
        self.inner.destinations.lock().map_err(|_|MISSING)?.ask(device,parent,cursor)
    }
}
