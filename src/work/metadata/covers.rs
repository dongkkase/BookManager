use super::*;
use anyhow::Result;
use crate::work::images::{self,Book,EpubImage,Input};

mod panel;

#[derive(Clone, Copy)]
pub(super) enum Origin { Local, Entry, Search, Automatic }

impl Origin {
    fn selected(self, media: Media) -> Option<&'static str> {
        match (self, media) {
            // Selecting metadata has its own result message, even when it also supplies a cover.
            (Self::Automatic, _) => None,
            (Self::Entry, Media::Book) => Some("EPUB 내부 이미지를 새 표지로 선택했습니다."),
            (Self::Search, Media::Book) => Some("검색 API 표지를 새 EPUB 표지로 선택했습니다."),
            (Self::Local, Media::Book) => Some("로컬 이미지 파일을 새 표지로 선택했습니다."),
            (_, Media::Text) => Some("저장하면 TXT 표지가 교체됩니다."),
            (_, Media::Audio) => Some("저장하면 오디오북 썸네일이 교체됩니다."),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Covers {
    bound:Option<Book>,
    loading:bool,
    pub(super) origin: Option<Origin>,
    generation:u64,
    pub(super) current:Option<(Candidate,Picture)>,
    // A rendered opening page can be viewed but is not a replaceable image.
    document:Option<Picture>,
    notice:String,
    preview_job:Progress,
    pub(super) images:Vec<EpubImage>,
}

impl Covers {
    pub fn busy(&self)->bool {self.loading}

    pub(super) fn summary(&self) -> Option<&Picture> {
        self.current.as_ref().map(|v| &v.1).or(self.document.as_ref())
    }

    pub(super) fn progress(&self) -> Option<&'static str> {
        match self.origin {
            Some(Origin::Entry) => Some("EPUB 표지를 불러오는 중..."),
            Some(Origin::Search) => Some("검색 API 표지를 저장하는 중..."),
            _ => None,
        }
    }

    pub(super) fn release(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        if let Some((_,image))=self.current.take() {cx.drop_image(image,Some(w));}
        if let Some(image)=self.document.take() {cx.drop_image(image,Some(w));}
        self.preview_job.cancel();
        self.images.clear();
        self.generation=self.generation.wrapping_add(1);
        self.loading=false;
        self.origin = None;
        self.notice.clear();
        self.bound=None;
    }
}

pub(super) fn editable(file:&Source)->bool {
    matches!(file.media(),Media::Book|Media::Text|Media::Audio) && tags::supported(&file.path,file.stamp.size).is_none()
}

fn original(book:&Book,external:Option<&Path>,change:&Change, images:&[EpubImage])->Result<Option<Candidate>> {
    book.check()?;
    match change {
        Change::Keep=>{
            if let Some(path)=external && path.is_absolute() && let Ok(asset)=Candidate::local(path) {return Ok(Some(asset));}
            if Media::of(&book.path) == Media::Book {
                return images.iter().find(|image| image.current).map(|image| book.image(image.index, &image.name)).transpose();
            }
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
    let draft = file.meta.as_ref().unwrap();
    let label = draft.cover_label.clone();
    let change=match &draft.change {
        Change::Remove=>Change::Remove,
        Change::Set(v)=>Change::Set(v.clone()),
        Change::Keep=>match chosen {Some(v)=>Change::Set(v),None=>return 0},
    };
    let mut n=0;
    for &j in tree.group(i) {
        let target=&mut q.files[j];
        if j!=i && target.media()==Media::Text {
            let draft = target.meta.as_mut().unwrap();
            draft.change = change.clone();
            draft.cover_label.clone_from(&label);
            n+=1;
        }
    }
    n
}

impl Desk {
    pub(super) fn metadata_artwork_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let next=if self.work.tab==Tab::Metadata {
            self.metadata_active().map(Book::new)
        } else {None};
        let state=&mut self.work.metadata.covers;
        if state.bound==next {return;}
        state.release(w,cx);
        let Some(book)=next else {return;};
        state.bound=Some(book.clone());
        let draft=self.metadata_active().unwrap().meta.as_ref().unwrap();
        let (external,change)=(draft.cover.clone(),draft.change.clone());
        self.load_artwork(None,move |images|original(&book,external.as_deref(),&change,images),w,cx);
    }

    pub(super) fn refresh_artwork(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.work.metadata.covers.release(w,cx);
        self.metadata_artwork_tick(w,cx);
        cx.notify();
    }

    fn load_artwork(&mut self,pending:Option<(String, Origin)>,operation:impl FnOnce(&[EpubImage])->Result<Option<Candidate>>+Send+'static,w:&mut Window,cx:&mut Context<Self>) {
        let state=&mut self.work.metadata.covers;
        let Some(guard)=state.bound.clone() else {return;};
        state.generation=state.generation.wrapping_add(1);
        let request=state.generation;
        state.preview_job.cancel();
        state.preview_job=Progress::default();
        let job=state.preview_job.clone();
        state.loading=true;
        let edit = pending.is_some();
        state.origin = pending.as_ref().map(|(_, origin)| *origin);
        state.notice.clear();
        let book=guard.clone();
        let index_images = state.images.is_empty() && Media::of(&book.path) == Media::Book;
        let opening_page = !edit && Media::of(&book.path) == Media::Book
            && self.metadata_active().and_then(|f| f.meta.as_ref()).is_some_and(|draft| matches!(draft.change, Change::Keep));
        let executor=cx.background_executor().clone();
        let worker=cx.background_spawn(async move {
            if !edit {executor.timer(Duration::from_millis(75)).await;}
            let mut images = None;
            let mut document = None;
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(||->Result<Option<(Candidate,Picture)>>{
                if job.stopped() {return Ok(None);}
                book.check()?;
                if !edit && Media::of(&book.path) == Media::Pdf {
                    document = art::full_cover(&book.path);
                    book.check()?;
                    return Ok(None);
                }
                if index_images {
                    images = Some(book.epub_images(&job)?);
                    if job.stopped() { return Ok(None); }
                }
                let Some(data)=operation(images.as_deref().unwrap_or_default())? else {
                    if opening_page && !job.stopped() {
                        document = art::full_cover(&book.path);
                        book.check()?;
                    }
                    return Ok(None);
                };
                if job.stopped() {return Ok(None);}
                let preview=data.preview()?;
                book.check()?;
                Ok(Some((data,preview)))
            })).unwrap_or_else(|_|Err(anyhow::anyhow!("이미지를 처리하지 못했습니다.")));
            (images, document, result)
        });
        cx.spawn_in(w,async move |view,cx|{
            let (images, document, result)=worker.await;
            let _=view.update_in(cx,|s,w,cx|{
                let state=&mut s.work.metadata.covers;
                if state.generation!=request || state.bound.as_ref()!=Some(&guard) {return;}
                if let Some(images) = images { state.images = images; }
                state.loading=false;
                state.origin = None;
                let q=&mut s.work.queues[2];
                let Some(file)=q.active.and_then(|i|q.files.get_mut(i)).filter(|v|v.path==guard.path && v.stamp==guard.version) else {return;};
                match result {
                    Ok(value)=>{
                        if let (Some((label, origin)), Some((candidate, _))) = (pending, &value) {
                            if let Some(message) = origin.selected(file.media()) {
                                s.work.metadata.status = message.to_owned();
                            }
                            let draft = file.meta.as_mut().unwrap();
                            draft.change = Change::Set(candidate.clone());
                            draft.cover_label = label;
                        }
                        if let Some((_,old))=state.current.take() {cx.drop_image(old,Some(w));}
                        state.current=value;
                        if let Some(old)=state.document.take() {cx.drop_image(old,Some(w));}
                        state.document=document;
                    }
                    Err(e) => {
                        state.notice = e.to_string();
                        if edit {
                            s.work.metadata.status.clone_from(&state.notice);
                            s.message(e.to_string(), cx);
                        }
                    }
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(super) fn import_artwork(&mut self,input:Input,origin:Origin,w:&mut Window,cx:&mut Context<Self>) {
        if self.metadata_active().is_none_or(|v|!editable(v)) || self.work_busy() {return;}
        if !matches!(origin, Origin::Local) || self.keys.page_focus(w) != Some("meta-art-select".into()) {
            self.focus.focus(w,cx);
        }
        self.menu=Menu::None;
        self.metadata_artwork_tick(w,cx);
        let label = match &input {
            Input::Path(path) => path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            Input::Address(_) | Input::Bytes(_) => String::new(),
        };
        self.load_artwork(Some((label, origin)),move |_|input.load().map(Some),w,cx);
    }

    fn choose_artwork(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated {return;}
        let Some(book)=self.work.metadata.covers.bound.clone() else {return;};
        let request = crate::popup::cover_file(Media::of(&book.path) == Media::Audio, None, w, cx);
        cx.spawn_in(w, async move |view, cx| {
            let result = request.await;
            let _ = view.update_in(cx, |s, w, cx| {
                if s.work.metadata.covers.bound.as_ref() != Some(&book) || s.work.tab != Tab::Metadata
                    || s.menu != Menu::None || s.work_busy() { return; }
                match result {
                    Ok(Some(path)) => s.import_artwork(Input::Path(path), Origin::Local, w, cx),
                    Ok(None) => {}
                    Err(error) => {
                        s.work.metadata.status = error.to_string();
                        s.message(error.to_string(), cx);
                    }
                }
            });
        }).detach();
    }

    pub(super) fn paste_artwork(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated {return;}
        match images::paste(cx) {
            Ok(input)=>self.import_artwork(input,Origin::Local,w,cx),
            Err(e)=>self.message(e.to_string(),cx),
        }
    }

    pub(super) fn change_artwork(&mut self,change:Change,w:&mut Window,cx:&mut Context<Self>) {
        let q=&mut self.work.queues[2];
        if let Some(f)=q.active.and_then(|i|q.files.get_mut(i)) {
            let status = match (f.media(), &change) {
                (Media::Book, Change::Keep) => Some("EPUB 표지 변경을 취소했습니다."),
                (Media::Text, Change::Remove) => Some("저장하면 TXT 표지가 삭제됩니다."),
                (Media::Text, Change::Keep) => Some("TXT 표지 변경을 취소했습니다."),
                (Media::Audio, Change::Remove) => Some("저장하면 원본 임베디드 표지로 복원됩니다."),
                (Media::Audio, Change::Keep) => Some("오디오북 썸네일 변경을 취소했습니다."),
                _ => None,
            };
            if let Some(message) = status { self.work.metadata.status = message.to_owned(); }
            let draft = f.meta.as_mut().unwrap();
            draft.change = change;
            draft.cover_label.clear();
            self.work.metadata.cover_anchor.focus(w, cx);
            self.refresh_artwork(w,cx);
        }
    }

    pub(super) fn series_artwork(&mut self)->usize {
        let state=&self.work.metadata;
        let selected=state.covers.current.as_ref().map(|p|p.0.clone());
        spread(&mut self.work.queues[2],&state.tree,selected)
    }

    pub(super) fn epub_image_choices(&self, file: &Source) -> Option<(Vec<String>, usize)> {
        if !editable(file) { return None; }
        let name = file.meta.as_ref().and_then(|draft| match &draft.change {
            Change::Set(asset) => asset.entry(),
            _ => None,
        });
        let state = &self.work.metadata.covers;
        if state.images.is_empty() || state.loading { return None; }
        let selected = state.images.iter().position(|item| Some(item.name.as_str()) == name).map_or(0, |i| i + 1);
        let labels = std::iter::once(interface::tr("EPUB 내부 이미지 선택").to_owned())
            .chain(state.images.iter().map(EpubImage::caption)).collect();
        Some((labels, selected))
    }

    pub(super) fn choose_picture(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let state = &self.work.metadata.covers;
        let Some(book) = state.bound.clone() else { return; };
        let Some(image) = state.images.get(i).cloned() else { return; };
        self.close_metadata_dropdown(cx);
        let label = image.name.rsplit('/').next().unwrap_or_default().to_owned();
        self.load_artwork(Some((label, Origin::Entry)), move |_| book.epub_image(&image).map(Some), w, cx);
    }

    fn export_current(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let state = &self.work.metadata.covers;
        if let (Some(book), Some((asset, _))) = (&state.bound, &state.current) {
            let bound = book.path.clone();
            self.export_artwork(&book.path, asset.clone(), true, w, cx, move |s, result, cx| {
                let message = match result {
                    Ok(()) => "오디오북 썸네일을 저장했습니다.".to_owned(),
                    Err(e) => format!("{} {}", interface::tr("오디오북 썸네일 저장에 실패했습니다."), interface::tr(&e.to_string())),
                };
                if s.metadata_active().is_some_and(|file| file.path == bound) {
                    s.work.metadata.status.clone_from(&message);
                }
                s.message(message, cx);
            });
        }
    }
}
