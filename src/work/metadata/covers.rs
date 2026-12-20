use super::*;
use anyhow::Result;
use crate::work::images::{self,Book,Gallery,Input};

mod panel;

#[derive(Default)]
pub(super) struct Covers {
    bound:Option<Book>,
    loading:bool,
    pub(super) choosing:bool,
    generation:u64,
    current:Option<(Candidate,Picture)>,
    notice:String,
    pending:Progress,
    preview_job:Progress,
    gallery:Gallery,
    cursor:usize,
    fetching:bool,
}

impl Covers {
    pub fn busy(&self)->bool {self.loading || self.fetching}

    fn release(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        if let Some((_,image))=self.current.take() {cx.drop_image(image,Some(w));}
        self.pending.cancel();
        self.preview_job.cancel();
        self.gallery.release(w,cx);
        self.generation=self.generation.wrapping_add(1);
        self.loading=false;
        self.choosing=false;
        self.fetching=false;
        self.notice.clear();
        self.bound=None;
    }
}

pub(super) fn editable(file:&Source)->bool {
    matches!(file.media(),Media::Book|Media::Text|Media::Audio) && tags::supported(&file.path,file.stamp.size).is_none()
}

fn original(book:&Book,external:Option<&Path>,change:&Change)->Result<Option<Candidate>> {
    book.check()?;
    match change {
        Change::Keep=>{
            if let Some(path)=external && path.is_absolute() && let Ok(asset)=Candidate::local(path) {return Ok(Some(asset));}
            book.embedded()
        }
        Change::Remove if Media::of(&book.path)==Media::Audio=>book.embedded(),
        Change::Remove=>Ok(None),
        Change::Set(image)=>Ok(Some(image.clone())),
    }
}

pub(super) fn spread(q:&mut Queue,tree:&tree::Tree,chosen:Option<Candidate>)->usize {
    let Some(i)=q.active else {return 0;};
    let Some(file)=q.files.get(i).filter(|v|v.media()==Media::Text) else {return 0;};
    let change=match &file.meta.as_ref().unwrap().change {
        Change::Remove=>Change::Remove,
        Change::Set(v)=>Change::Set(v.clone()),
        Change::Keep=>match chosen {Some(v)=>Change::Set(v),None=>return 0},
    };
    let mut n=0;
    for &j in tree.group(i) {
        let target=&mut q.files[j];
        if j!=i && target.media()==Media::Text {
            target.meta.as_mut().unwrap().change=change.clone();
            n+=1;
        }
    }
    n
}

impl Desk {
    pub(super) fn metadata_artwork_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let next=if self.work.tab==Tab::Metadata {
            self.metadata_active().filter(|v|matches!(v.media(),Media::Book|Media::Text|Media::Audio)).map(Book::new)
        } else {None};
        let state=&mut self.work.metadata.covers;
        if self.menu!=Menu::MetaPictures && (!state.gallery.items.is_empty() || state.fetching) {
            state.gallery.release(w,cx);
            state.pending.cancel();
            state.fetching=false;
        }
        if state.bound==next {return;}
        state.release(w,cx);
        let Some(book)=next else {return;};
        state.bound=Some(book.clone());
        let draft=self.metadata_active().unwrap().meta.as_ref().unwrap();
        let (external,change)=(draft.cover.clone(),draft.change.clone());
        self.load_artwork(false,move ||original(&book,external.as_deref(),&change),w,cx);
    }

    pub(super) fn refresh_artwork(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.work.metadata.covers.release(w,cx);
        self.metadata_artwork_tick(w,cx);
        cx.notify();
    }

    fn load_artwork(&mut self,edit:bool,operation:impl FnOnce()->Result<Option<Candidate>>+Send+'static,w:&mut Window,cx:&mut Context<Self>) {
        let state=&mut self.work.metadata.covers;
        let Some(guard)=state.bound.clone() else {return;};
        state.generation=state.generation.wrapping_add(1);
        let request=state.generation;
        state.preview_job.cancel();
        state.preview_job=Progress::default();
        let job=state.preview_job.clone();
        state.loading=true;
        state.choosing=edit;
        state.notice.clear();
        let book=guard.clone();
        let executor=cx.background_executor().clone();
        let worker=cx.background_spawn(async move {
            if !edit {executor.timer(Duration::from_millis(75)).await;}
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(||->Result<Option<(Candidate,Picture)>>{
                if job.stopped() {return Ok(None);}
                book.check()?;
                let Some(data)=operation()? else {return Ok(None);};
                if job.stopped() {return Ok(None);}
                let preview=data.preview()?;
                book.check()?;
                Ok(Some((data,preview)))
            })).unwrap_or_else(|_|Err(anyhow::anyhow!("이미지를 처리하지 못했습니다.")))
        });
        cx.spawn_in(w,async move |view,cx|{
            let result=worker.await;
            let _=view.update_in(cx,|s,w,cx|{
                let state=&mut s.work.metadata.covers;
                if state.generation!=request || state.bound.as_ref()!=Some(&guard) {return;}
                state.loading=false;
                state.choosing=false;
                let q=&mut s.work.queues[2];
                let Some(file)=q.active.and_then(|i|q.files.get_mut(i)).filter(|v|v.path==guard.path && v.stamp==guard.version) else {return;};
                match result {
                    Ok(value)=>{
                        if edit && let Some((candidate,_))=&value {file.meta.as_mut().unwrap().change=Change::Set(candidate.clone());}
                        if let Some((_,old))=state.current.take() {cx.drop_image(old,Some(w));}
                        state.current=value;
                    }
                    Err(e)=>state.notice=e.to_string(),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(super) fn import_artwork(&mut self,input:Input,w:&mut Window,cx:&mut Context<Self>) {
        if self.metadata_active().is_none_or(|v|!editable(v)) || self.work_busy() {return;}
        self.focus.focus(w,cx);
        self.menu=Menu::None;
        self.metadata_artwork_tick(w,cx);
        self.load_artwork(true,move ||input.load().map(Some),w,cx);
    }

    fn choose_artwork(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated {return;}
        let Some(book)=self.work.metadata.covers.bound.clone() else {return;};
        let request=cx.prompt_for_paths(PathPromptOptions{files:true,directories:false,multiple:false,prompt:Some("표지 이미지 선택".into())});
        cx.spawn_in(w,async move |view,cx|{
            if let Ok(Ok(Some(paths)))=request.await && let Some(path)=paths.into_iter().next() {
                let _=view.update_in(cx,|s,w,cx|{
                    if s.work.metadata.covers.bound.as_ref()==Some(&book) {s.import_artwork(Input::Path(path),w,cx);}
                });
            }
        }).detach();
    }

    pub(super) fn paste_artwork(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated {return;}
        match images::paste(cx) {
            Ok(input)=>self.import_artwork(input,w,cx),
            Err(e)=>self.message(e.to_string(),cx),
        }
    }

    pub(super) fn change_artwork(&mut self,change:Change,w:&mut Window,cx:&mut Context<Self>) {
        let q=&mut self.work.queues[2];
        if let Some(f)=q.active.and_then(|i|q.files.get_mut(i)) {
            f.meta.as_mut().unwrap().change=change;
            self.refresh_artwork(w,cx);
        }
    }

    pub(super) fn series_artwork(&mut self)->usize {
        let state=&self.work.metadata;
        let selected=state.covers.current.as_ref().map(|p|p.0.clone());
        spread(&mut self.work.queues[2],&state.tree,selected)
    }

    pub(super) fn picture_page(&mut self,at:usize,w:&mut Window,cx:&mut Context<Self>) {
        let state=&mut self.work.metadata.covers;
        let Some(book)=state.bound.clone() else {return;};
        if Media::of(&book.path)!=Media::Book {return;}
        state.pending.cancel();
        state.pending=Progress::default();
        let job=state.pending.clone();
        state.cursor=0;
        state.gallery.release(w,cx);
        state.fetching=true;
        self.menu=Menu::MetaPictures;
        self.focus.focus(w,cx);
        let worker=cx.background_spawn(async move {let page=book.slice(at,&job);(page,job)});
        cx.spawn(async move |view,cx|{
            let (page,job)=worker.await;
            let _=view.update(cx,|s,cx|{
                if job.stopped() || s.menu!=Menu::MetaPictures {return;}
                let state=&mut s.work.metadata.covers;
                state.fetching=false;
                match page {
                    Ok(page)=>state.gallery=page,
                    Err(e)=>{s.menu=Menu::None;s.message(e.to_string(),cx);}
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(super) fn choose_picture(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        let state=&self.work.metadata.covers;
        let Some(book)=state.bound.clone() else {return;};
        if let Some(entry)=state.gallery.items.get(i).filter(|e|e.preview.is_some()) {
            let (index,name)=(entry.index,entry.name.clone());
            self.menu=Menu::None;
            self.focus.focus(w,cx);
            self.load_artwork(true,move ||book.image(index,&name).map(Some),w,cx);
        }
    }

    fn export_current(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if let Some((asset,_))=&self.work.metadata.covers.current {
            self.export_artwork(asset.clone(),w,cx);
        }
    }
}
