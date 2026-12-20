//! Bound the bitmap cache and discard work that no longer belongs to the visible list.
use super::*;
use crate::import::{Identity,identity};

const CAPACITY:usize=160;
#[derive(Clone,PartialEq,Eq,Default)]
struct Stamp(Option<Identity>,Option<Identity>);

#[derive(Default)]
pub struct Cache {
    requested:HashSet<usize>,
    stamps:HashMap<usize,Stamp>,
    order:VecDeque<usize>,
    checking:bool,
}

impl Cache {
    pub fn begin(&mut self) {self.requested.clear();}

    fn keep(&mut self,id:usize,stamp:Stamp)->Option<usize> {
        self.stamps.insert(id,stamp);
        self.order.push_back(id);
        if self.order.len()<=CAPACITY {return None;}
        let slot=self.order.iter().position(|i|!self.requested.contains(i)).unwrap_or(0);
        let stale=self.order.remove(slot)?;
        self.stamps.remove(&stale);
        Some(stale)
    }
}

struct Source {
    saved:Option<PathBuf>,
    file:Option<PathBuf>,
    overridden:bool,
    size:u64,
    mtime:i64,
}

impl Source {
    fn new(lib:&Library,id:usize)->Self {
        let b=&lib.books[id];
        let saved=lib.snapshot.as_ref().and_then(|s|s.cover(id));
        let file=if art::native_cover_format(&b.format) {lib.path(id)} else {None};
        Self {saved,file,overridden:lib.overridden_covers.contains(&id),size:b.size,mtime:b.modified}
    }

    fn stamp(&self)->Stamp {
        Stamp(self.saved.as_ref().and_then(|p|identity(p).ok().flatten()),
            self.file.as_ref().and_then(|p|identity(p).ok().flatten()))
    }

    fn load(&self)->(Stamp,Option<Picture>) {
        let before=self.stamp();
        let changed=!self.overridden && self.file.is_some() && before.1.as_ref().is_some_and(|entry|
            (self.size>0 && entry.size!=self.size) || (self.mtime>0 && entry.modified_seconds()!=self.mtime));
        let cached=||self.saved.as_deref().and_then(art::thumbnail);
        let native=||self.file.as_deref().and_then(art::local_cover);
        let image=if changed {native()} else {cached().or_else(native)};
        let after=self.stamp();
        let stable=after==before;
        (before,if stable {image}else{None})
    }
}

impl Desk {
    pub fn loaded_covers(&self,entry:Entry) -> Vec<usize> {
        entry.cover_candidates(&self.lib).into_iter().filter(|&id|self.has_picture(id)).take(3).collect()
    }

    pub fn request_entry_covers(&mut self,entry:Entry,w:&mut Window,cx:&mut Context<Self>) {
        if let Entry::Author(id)=entry {self.request_author(id,w,cx);return;}
        if !self.lib.local {return;}
        if let Some(id) = entry.book(&self.lib) {
            self.request_cover(id,w,cx);
            return;
        }
        let mut remaining = 3;
        for id in entry.cover_candidates(&self.lib) {
            if self.pictures.get(&id).is_some_and(Option::is_none)
                || !self.cover_candidate(id) { continue; }
            self.request_cover(id,w,cx);
            remaining -= 1;
            if remaining == 0 {break;}
        }
    }

    pub fn request_cover(&mut self,id:usize,window:&mut Window,cx:&mut Context<Self>) {
        if !self.lib.local {return;}
        let concurrency=if self.lib.snapshot.is_some() {10} else {3};
        if self.cover_cache.requested.len()>=CAPACITY || !self.cover_cache.requested.insert(id)
            || self.loads.len()>=concurrency || self.loads.contains(&id) || self.pictures.contains_key(&id) {
            return;
        }
        let source=Source::new(&self.lib,id);
        if source.saved.is_none() && source.file.is_none() {return;}
        self.loads.insert(id);
        let generation=self.generation;
        let task=cx.background_spawn(async move {source.load()});
        cx.spawn_in(window,async move |view,cx|{
            let (stamp,image)=task.await;
            let _=view.update_in(cx,|s,w,cx|{
                if s.generation!=generation {return;}
                s.loads.remove(&id);
                if s.cover_cache.requested.contains(&id) {
                    s.pictures.insert(id,image);
                    if let Some(old)=s.cover_cache.keep(id,stamp)
                        && let Some(Some(image))=s.pictures.remove(&old) {cx.drop_image(image,Some(w));}
                }
                cx.notify();
            });
        }).detach();
    }

    pub fn recheck_covers(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.cover_cache.checking || self.pending || !w.is_window_active() || self.menu!=Menu::None {return;}
        let batch=self.cover_cache.requested.iter().filter_map(|&i|{
            let stamp=self.cover_cache.stamps.get(&i)?.clone();
            Some((i,Source::new(&self.lib,i),stamp))
        }).collect::<Vec<_>>();
        if batch.is_empty() {return;}
        let generation=self.generation;
        self.cover_cache.checking=true;
        let task=cx.background_spawn(async move {
            batch.into_iter().filter_map(|(i,source,old)|(source.stamp()!=old).then_some((i,old))).collect::<Vec<_>>()
        });
        cx.spawn_in(w,async move |desk,cx|{
            let changed=task.await;
            let _=desk.update_in(cx,|s,w,cx|{
                if s.generation!=generation {return;}
                s.cover_cache.checking=false;
                if s.menu==Menu::Cover {return;}
                for (i,stamp) in changed {
                    if s.cover_cache.stamps.get(&i)!=Some(&stamp) {continue;}
                    s.cover_cache.stamps.remove(&i);
                    s.cover_cache.order.retain(|&id|id!=i);
                    if let Some(Some(im))=s.pictures.remove(&i) {cx.drop_image(im,Some(w));}
                    cx.notify();
                }
            });
        }).detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{Cache,Stamp,Source,CAPACITY};
    use std::fs;

    #[test]
    fn evicts_an_inactive_entry_and_detects_replacement_even_at_the_same_path() {
        let mut cache=Cache::default();
        for i in 0..CAPACITY {cache.keep(i,Stamp::default());}
        cache.requested.insert(0);
        assert_eq!(cache.keep(CAPACITY,Stamp::default()),Some(1));
        assert!(cache.stamps.contains_key(&0));
        let dir=tempfile::tempdir().unwrap();
        let file=dir.path().join("a.cbz");
        fs::write(&file,b"example").unwrap();
        let source=Source{saved:None,file:Some(file.clone()),overridden:false,size:7,mtime:0};
        let first=source.stamp();
        fs::write(&file,b"new example").unwrap();
        assert!(source.stamp()!=first);
        assert!(source.load().1.is_none());
    }
}
