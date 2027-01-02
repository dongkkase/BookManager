use super::*;

#[derive(Default)]
pub(super) struct Preview {
    pub content:Option<(Candidate,Artwork)>,
    pub busy:bool,
    pub notice:String,
    pub arrival: arrival::Arrival,
    signal:Progress,
    first: Option<Origin>,
    loading_first: bool,
}

impl Preview {
    pub(super) fn automatic(&self) -> bool { self.first.is_some() || self.loading_first }

    // A manual group choice can be decoding while the previous file's
    // suggestion is still visible. Changing rows only retires the latter.
    pub(super) fn clear_suggestion(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        if !self.automatic() { return; }
        if self.busy && !self.loading_first {
            self.first = None;
            if let Some((_, picture)) = self.content.take() { picture.release(w, cx); }
        } else {
            self.clear(w, cx);
        }
    }

    pub fn clear(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.signal.cancel();
        self.arrival.clear(w, cx);
        if let Some((_,picture))=self.content.take() {picture.release(w, cx);}
        *self=Self::default();
    }

}

pub(super) fn normalized_image(asset: Candidate) -> Result<Candidate> {
    let (w, h) = asset.dimensions();
    ensure!(asset.size() <= 16 << 20 && u64::from(w) * u64::from(h) <= 64_000_000,
        "16 MiB와 6,400만 픽셀 이하인 이미지를 선택하세요.");
    if matches!(asset.format(), image::ImageFormat::Jpeg | image::ImageFormat::Png) { return Ok(asset); }
    let data = asset.render(image::ImageFormat::Png)?;
    ensure!(data.len() <= 16 << 20, "16 MiB와 6,400만 픽셀 이하인 이미지를 선택하세요.");
    Candidate::new(&data)
}

pub(super) fn existing(book:&Book,cover:Option<&Path>)->Result<Option<Candidate>> {
    book.check()?;
    let media = Media::of(&book.path);
    if matches!(media, Media::Pdf | Media::Text | Media::Audio)
        && let Some(path) = cover.filter(|p| p.is_absolute()) && let Ok(external) = Candidate::local(path) {
        return Ok(Some(external));
    }
    let pic=book.embedded()?;
    if pic.is_some() || media != Media::Pdf { return Ok(pic); }
    let Some(rendered)=art::full_cover(&book.path) else {return Ok(None);};
    let size=rendered.size(0);
    let (x,y):(u32,u32)=(size.width.into(),size.height.into());
    let mut pixels=rendered.as_bytes(0).context("그림을 확인하세요.")?.to_vec();
    for p in pixels.as_chunks_mut::<4>().0 {p.swap(0,2);}
    let data=image::RgbaImage::from_raw(x,y,pixels).context("표지 크기를 확인하세요.")?;
    Ok(Some(Candidate::new(&artwork::encode(data.into(),image::ImageFormat::Png,93)?)?))
}

impl Editor {
    pub(super) fn current_origin(&self) -> Option<&Origin> {
        self.new.first.as_ref().or_else(|| self.scope.as_ref().and_then(|scope| self.origins.get(scope)))
    }

    pub(super) fn preview(&self,new:bool)->&Preview {if new {&self.new} else {&self.old}}

    fn preview_mut(&mut self,new:bool)->&mut Preview {if new {&mut self.new} else {&mut self.old}}
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Load { Original, Restore, Choose, First }

impl Desk {
    pub(super) fn preview_first_image(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let t = &self.work.tools.covers;
        let Some(book) = t.current.clone() else { return; };
        if t.new.busy || t.new.content.is_some() || t.group_selected || t.report.is_some()
            || !matches!(Media::of(&book.path), Media::Comic | Media::Book)
            || t.scope.as_ref().is_none_or(|scope| t.candidates.contains_key(scope)) { return; }
        self.prepare_cover_preview(Load::First, false, move |job| {
            Ok(book.first_image(job)?.map(|(name, image)| (image, Some(Origin::Archive(book.path, name)))))
        }, w, cx);
    }

    pub(super) fn load_tool_image(&mut self,new:bool,origin:Option<Origin>,
        operation:impl FnOnce(&AtomicBool)->Result<Option<Candidate>>+Send+'static,w:&mut Window,cx:&mut Context<Self>) {
        let animate = matches!(origin, Some(Origin::Local | Origin::Web(_)));
        self.preview_operation(new, origin, animate, operation, w, cx);
    }

    fn preview_operation(&mut self, new: bool, origin: Option<Origin>, animate: bool,
        operation: impl FnOnce(&AtomicBool) -> Result<Option<Candidate>> + Send + 'static, w: &mut Window, cx: &mut Context<Self>) {
        let load = if origin.is_some() { Load::Choose } else if new { Load::Restore } else { Load::Original };
        self.prepare_cover_preview(load, animate, move |job| {
            Ok(operation(job.flag())?.map(|image| (image, origin)))
        }, w, cx);
    }

    fn prepare_cover_preview(&mut self, load: Load, animate: bool,
        operation: impl FnOnce(&Progress) -> Result<Option<(Candidate, Option<Origin>)>> + Send + 'static,
        w: &mut Window, cx: &mut Context<Self>) {
        let editor=&mut self.work.tools.covers;
        let new = load != Load::Original;
        let chosen = matches!(load, Load::Choose | Load::First);
        if chosen && editor.report.is_some() { return; }
        let Some(scope)=editor.scope.clone() else {return;};
        let Some(book)=editor.current.clone() else {return;};
        let preview=editor.preview_mut(new);
        preview.arrival.clear(w, cx);
        preview.signal.cancel();
        preview.signal=Progress::default();
        preview.busy=true;
        preview.loading_first = load == Load::First;
        preview.notice.clear();
        let progress=preview.signal.clone();
        let guard=progress.clone();
        let executor=cx.background_executor().clone();
        let worker=cx.background_spawn(async move {
            if !chosen {executor.timer(Duration::from_millis(80)).await;}
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<_> {
                if progress.stopped() {return Ok(None);}
                if !new {book.check()?;}
                let Some((asset, origin)) = operation(&progress)? else { return Ok(None); };
                if progress.stopped() {return Ok(None);}
                let asset = if chosen { normalized_image(asset)? } else { asset };
                let image = Artwork::new(asset.preview()?);
                if !new {book.check()?;}
                Ok(Some(((asset,image), origin)))
            })).unwrap_or_else(|_|Err(anyhow::anyhow!("표지를 읽지 못했습니다.")))
        });
        cx.spawn_in(w,async move |view,cx|{
            let result=worker.await;
            let _=view.update_in(cx,|s,w,cx|{
                if guard.stopped() {return;}
                let editor=&mut s.work.tools.covers;
                let preview = editor.preview_mut(new);
                preview.busy = false;
                preview.loading_first = false;
                match result {
                    Ok(Some((pair, origin)))=>{
                        if let Some(origin) = origin {
                            if editor.scope.as_ref()!=Some(&scope) {return;}
                            if load == Load::First && editor.by_group {
                                // Keep the active book editable without assigning its
                                // first page to every checked volume in this folder.
                                editor.new.first = Some(origin);
                            } else {
                                editor.new.first = None;
                                editor.origins.insert(scope.clone(), origin);
                                editor.candidates.insert(scope,pair.0.clone());
                                editor.recount(&s.work.queues[SLOT]);
                            }
                        }
                        let previous = editor.preview_mut(new).content.replace(pair);
                        if new && animate && !cx.global::<settings::Motion>().reduced(cx) {
                            editor.new.arrival.start(&editor.anchors, previous, w);
                        } else if let Some((_, old)) = previous { old.release(w, cx); }
                    }
                    Ok(None)=>{}
                    Err(_) if load == Load::First => {}
                    Err(error) if chosen => {
                        let text = error.to_string();
                        s.message(interface::tr(&text).to_owned(), cx);
                    }
                    Err(error)=>editor.preview_mut(new).notice=interface::tr(&error.to_string()).to_owned(),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(in crate::work::tools) fn import_tool_image(&mut self,input:Input,w:&mut Window,cx:&mut Context<Self>) {
        self.cover_tool_tick(w,cx);
        if self.work.tools.covers.scope.is_none() {self.message("표지를 바꿀 책을 먼저 추가하세요.",cx);return;}
        if let Input::Address(url)=input {
            self.offer_remote_cover(&url,w,cx);
            return;
        }
        self.art_tab(0, w, cx);
        self.focus.focus(w,cx);
        self.load_tool_image(true,Some(Origin::Local),move |_|input.load().map(Some),w,cx);
    }

    pub(super) fn choose_tool_image(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated {return;}
        let Some(scope)=self.work.tools.covers.scope.clone() else {self.message("책을 먼저 선택하세요.",cx);return;};
        let request = crate::popup::cover_file(false, None, w, cx);
        cx.spawn_in(w, async move |view, cx| {
            let result = request.await;
            let _ = view.update_in(cx, |s, w, cx| {
                if s.work.tab != Tab::Tools || s.work.tools.current != Tool::Cover
                    || s.work.tools.covers.scope.as_ref() != Some(&scope) || s.menu != Menu::None || s.work_busy() { return; }
                match result {
                    Ok(Some(path)) => s.import_tool_image(Input::Path(path), w, cx),
                    Ok(None) => {}
                    Err(error) => s.message(error.to_string(), cx),
                }
            });
        }).detach();
    }

    pub(super) fn tool_paste(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated {return;}
        match images::paste(cx) {
            Ok(input)=>self.import_tool_image(input,w,cx),
            Err(e)=>{
                if let Some(input)=cx.read_from_clipboard().and_then(|item|item.text()).and_then(|t|images::web::clipboard(&t)) {
                    self.import_tool_image(input,w,cx);
                } else {self.message(e.to_string(),cx);}
            }
        }
    }

    pub(super) fn clear_tool_image(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let editor=&mut self.work.tools.covers;
        if let Some(scope)=editor.scope.as_ref() {editor.candidates.remove(scope);editor.origins.remove(scope);}
        editor.new.clear(w,cx);
        editor.recount(&self.work.queues[SLOT]);
        self.focus.focus(w,cx);
        cx.notify();
    }

    pub(super) fn edit_tool_image(&mut self,new:bool,w:&mut Window,cx:&mut Context<Self>) {
        let state=&self.work.tools.covers;
        if state.new.busy || state.preview(new).busy {return;}
        let Some((image,_))=&state.preview(new).content else {return;};
        let (target,book)=(state.scope.clone(),state.current.clone());
        self.edit_picture(image.clone(),false,w,cx,move |s,asset,w,cx|{
            let editor=&s.work.tools.covers;
            if editor.current!=book || editor.scope!=target {s.message("편집 중 대상이 바뀌었습니다.",cx);return;}
            let origin = editor.current_origin().cloned().unwrap_or_default();
            s.preview_operation(true, Some(origin), false, move |_| Ok(Some(asset)), w, cx);
        });
    }

    pub(super) fn export_tool_image(&mut self,new:bool,w:&mut Window,cx:&mut Context<Self>) {
        let editor = &self.work.tools.covers;
        if let (Some(book), Some((asset, _))) = (&editor.current, &editor.preview(new).content) {
            self.export_artwork(&book.path, asset.clone(), false, w, cx, |s, result, cx| {
                if let Err(error) = result {
                    s.message(interface::translated!("표지 내보내기 실패 · {}", interface::tr(&error.to_string())), cx);
                }
            });
        }
    }

    pub(super) fn art_tab(&mut self, tab: usize, w: &mut Window, cx: &mut Context<Self>) {
        let t = &mut self.work.tools.covers;
        if t.report.is_some() { return; }
        t.archive = tab == 2;
        t.sources.set_offset(Point::default());
        if t.archive {
            t.transfer.zone = None;
            t.search.suspend(w, cx);
            self.tool_gallery(0, w, cx);
            self.preview_first_image(w, cx);
        } else { t.switch_search(tab == 1, w, cx); }
        cx.notify();
    }

    pub(super) fn tool_gallery(&mut self, page: usize, w: &mut Window, cx: &mut Context<Self>) {
        let editor = &mut self.work.tools.covers;
        let Some(book) = editor.current.clone() else { return; };
        editor.archive = true;
        editor.gallery.release(w, cx);
        editor.gallery_job.cancel();
        editor.gallery_error.clear();
        editor.gallery_scroll.set_offset(Point::default());
        editor.fetching = false;
        if !matches!(Media::of(&book.path), Media::Comic | Media::Book) { return; }
        editor.gallery_job = Progress::default();
        editor.fetching = true;
        let job = editor.gallery_job.clone();
        let signal = job.clone();
        let worker = cx.background_spawn(async move { book.slice(page, &job) });
        cx.spawn(async move |view, cx| {
            let result = worker.await;
            let _ = view.update(cx, |s, cx| {
                let t = &mut s.work.tools.covers;
                if signal.stopped() || !t.archive { return; }
                t.fetching = false;
                match result {
                    Ok(gallery) => t.gallery = gallery,
                    Err(e) => t.gallery_error = e.to_string(),
                }
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn gallery_choice(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let t = &self.work.tools.covers;
        if !t.archive || t.report.is_some() { return; }
        let Some(book) = t.current.clone() else { return; };
        let Some(item) = t.gallery.items.get(i) else { return; };
        let (index, name) = (item.index, item.name.clone());
        let origin = Origin::Archive(book.path.clone(), name.clone());
        self.load_tool_image(true, Some(origin), move |_| book.image(index, &name).map(Some), w, cx);
    }
}
