use super::*;
use super::files::{Entry,Shelf};
use std::collections::HashMap;
use tokio::sync::Semaphore;

const EXPIRED:Fault=Fault(409,"reader_expired");

#[derive(Default)]
pub(super) struct Readers(Mutex<HashMap<String,Ticket>>);
struct Ticket {
    item:Arc<Book>,
    until:i64,
}
struct Book {
    device:Device,
    entry:Entry,
    version:String,
    active:Arc<AtomicBool>,
    slots:Arc<Semaphore>,
}

impl Drop for Ticket {
    fn drop(&mut self) {self.item.active.store(false,Ordering::Release);}
}

impl Readers {
    pub fn close_device(&self,id:&str) {
        if let Ok(mut books)=self.0.lock(){books.retain(|_,b|b.item.device.id!=id);}
    }
    fn get(&self,key:&str,device:&Device,close:bool)->Result<Option<Arc<Book>>> {
        let mut items=self.0.lock().map_err(|_|EXPIRED)?;
        let now=now();
        items.retain(|_,b|b.until>now);
        if close && !items.contains_key(key) {return Ok(None);}
        let ticket=items.get_mut(key).filter(|t|t.item.device.same(device)).ok_or(EXPIRED)?;
        if close {items.remove(key);return Ok(None);}
        ticket.until=now+600000;
        Ok(Some(ticket.item.clone()))
    }
}

impl Session {
    pub(super) fn begin_reader(&self,shelf:&Shelf,device:&Device,entry:Entry)->Result<Value> {
        guard!(entry.meta.is_file(),400,"invalid_library_path");
        guard!(entry.meta.len()<=files::MAX_BYTES,413,"transfer_hard_limit");
        let _file=entry.open(shelf)?;
        entry.verify(&self.shelf()?)?;
        let version=self.catalog.sign(&serde_json::to_vec(&(&entry.root.permission["approvalId"],&entry.relative,&entry.rev))?);
        let mut items=self.catalog.readers.0.lock().map_err(|_|EXPIRED)?;
        self.authorized(device)?;
        let now=now();
        items.retain(|_,b|b.until>now);
        guard!(items.len()<32 && items.values().filter(|i|i.item.device.id==device.id).count()<4,429,"too_many_readers");
        let id=uuid::Uuid::new_v4().to_string();
        let info=json!({"id":id,"name":entry.path.file_name().unwrap_or_default().to_string_lossy(),
            "size":entry.meta.len(),"format":files::kind(&entry.path),"sourceVersion":version});
        let item=Arc::new(Book{entry,version,device:device.clone(),active:Arc::new(AtomicBool::new(true)),slots:Arc::new(Semaphore::new(4))});
        items.insert(id,Ticket{item,until:now+600000});
        Ok(info)
    }

    pub(super) fn reader(self:&Arc<Self>,req:&Query,device:&Device,key:&str,action:&str)->Result<Reply> {
        guard!(pair::uuid4(key),404,"not_found");
        let sessions=&self.catalog.readers;
        if req.method()=="POST" && action=="close" {
            sessions.get(key,device,true)?;
            return Ok(wire::json(200,json!({"success":true})));
        }
        guard!(req.method()=="GET" && action=="content",404,"not_found");
        let book=sessions.get(key,device,false)?.ok_or(EXPIRED)?;
        let shelf=self.shelf()?;
        book.entry.verify(&shelf)?;
        let file=book.entry.open(&shelf)?;
        let permit=book.slots.clone().try_acquire_owned().map_err(|_|Fault(429,"too_many_transfers"))?;
        let server=self.clone();
        let key=key.to_owned();
        stream::Transfer{file,permit,size:book.entry.meta.len(),version:book.version.clone(),
            active:book.active.clone(),mime:"application/octet-stream".into()}.response(req,move|f|{
                server.authorized(&book.device)?;
                let ticket=server.catalog.readers.get(&key,&book.device,false)?.ok_or(EXPIRED)?;
                guard!(Arc::ptr_eq(&ticket,&book),409,"reader_expired");
                book.entry.verify(&server.shelf()?)?;
                guard!(book.entry.rev==files::revision(&book.entry.path,&f.metadata()?)?,409,"source_changed");
                Ok(())
            })
    }
}
