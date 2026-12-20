//! Pinned sources serve a single explicit range. Revalidate authorization,
//! identity and the open handle during streaming, including the final block.
use super::*;
use futures_util::{stream,TryStreamExt};
use http_body_util::{BodyExt,StreamBody};
use hyper::body::{Bytes,Frame};
use std::{fs::File,io,time::{Duration,Instant}};
use tokio::{io::{AsyncReadExt,AsyncSeekExt},sync::OwnedSemaphorePermit};

pub(super) struct Transfer {
    pub file:File,
    pub size:u64,
    pub version:String,
    pub mime:String,
    pub active:Arc<AtomicBool>,
    pub permit:OwnedSemaphorePermit,
}

fn region(range:Option<&str>,size:u64)->Result<(u64,u64)> {
    let Some(raw)=range else{return Ok((0,size));};
    let invalid=Fault(416,"invalid_range");
    let Some((a,b))=raw.strip_prefix("bytes=").and_then(|s|s.split_once('-')) else{return Err(invalid.into());};
    let parse=|s:&str|s.bytes().all(|b|b.is_ascii_digit()).then(||s.parse::<u64>().ok()).flatten();
    if let Some(start)=parse(a) && start<size && let Some(end)=if b.is_empty(){Some(size-1)}else{parse(b)}
        && start<=end && end<size {return Ok((start,end-start+1));}
    Err(invalid.into())
}

impl Transfer {
    pub fn response(self,req:&Query,check:impl Fn(&File)->Result<()>+Send+Sync+'static)->Result<Reply> {
        let range=wire::header(req,"range");
        let (offset,length)=region(range,self.size)?;
        let mut res=wire::reply(if range.is_some(){206}else{200},&self.mime,"");
        wire::set(&mut res,"accept-ranges","bytes");
        wire::set(&mut res,"etag",&format!("\"{}\"",self.version));
        wire::set(&mut res,"content-length",&length.to_string());
        if range.is_some() {
            wire::set(&mut res,"content-range",&format!("bytes {offset}-{}/{}",offset+length-1,self.size));
        }
        let handle=self.file.try_clone()?;
        check(&handle)?;
        if length==0 {return Ok(res);}
        let validate=Arc::new(move||check(&handle));
        let still_active=self.active;
        let state=(tokio::fs::File::from_std(self.file),length,Instant::now(),self.permit);
        let stages=stream::try_unfold(state,move|(mut file,left,mut at,permit)|{
            let check=validate.clone();
            let live=still_active.clone();
            async move {
                if left==0 {return Ok::<_,io::Error>(None);}
                if !live.load(Ordering::Acquire){return Err(io::ErrorKind::PermissionDenied.into());}
                if left==length && offset!=0 {file.seek(io::SeekFrom::Start(offset)).await?;}
                let mut data=vec![0;left.min(65536) as usize];
                let n=file.read(&mut data).await?;
                if n==0 {return Err(io::ErrorKind::UnexpectedEof.into());}
                let next=left-n as u64;
                if next==0 || at.elapsed()>=Duration::from_secs(1) {
                    if !tokio::task::spawn_blocking(move||check().is_ok()).await.unwrap_or(false){
                        return Err(io::ErrorKind::PermissionDenied.into());
                    }
                    at=Instant::now();
                }
                if !live.load(Ordering::Acquire){return Err(io::ErrorKind::PermissionDenied.into());}
                data.truncate(n);
                Ok(Some((Bytes::from(data),(file,next,at,permit))))
            }
        });
        *res.body_mut()=StreamBody::new(stages.map_ok(Frame::data)).boxed_unsync();
        Ok(res)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reader_rejects_suffix_multiple_or_truncated_ranges()->Result<()> {
        assert_eq!(region(None,0)?,(0,0));
        assert_eq!(region(Some("bytes=1-"),5)?,(1,4));
        assert_eq!(region(Some("bytes=2-2"),5)?,(2,1));
        for s in ["bytes=-2","bytes=0-9","bytes=0-2,4-","bytes=4-1","bytes=5-","bytes=+1-"] {
            assert!(region(Some(s),5).is_err());
        }
        Ok(())
    }
}
