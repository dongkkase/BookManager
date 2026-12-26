use super::*;

#[derive(Default)]
pub(super) struct Preview {
    pub content:Option<(Candidate,Picture)>,
    pub busy:bool,
    pub notice:String,
    pub arrived:Option<Instant>,
    signal:Progress,
}

impl Preview {
    pub fn clear(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.signal.cancel();
        if let Some((_,picture))=self.content.take() {cx.drop_image(picture,Some(w));}
        *self=Self::default();
    }

    pub fn fade(&self)->f32 {
        self.arrived.map_or(1.,|instant|(instant.elapsed().as_secs_f32()/0.2).clamp(0.,1.))
    }
}

pub(super) fn existing(book:&Book,cover:Option<&Path>)->Result<Option<Candidate>> {
    book.check()?;
    if let Some(path)=cover.filter(|p|p.is_absolute()) && let Ok(external)=Candidate::local(path) {
        return Ok(Some(external));
    }
    let pic=book.embedded()?;
    if pic.is_some() || !matches!(Media::of(&book.path),Media::Book|Media::Pdf) {return Ok(pic);}
    let Some(rendered)=art::full_cover(&book.path) else {return Ok(None);};
    let size=rendered.size(0);
    let (x,y):(u32,u32)=(size.width.into(),size.height.into());
    let mut pixels=rendered.as_bytes(0).context("그림을 확인하세요.")?.to_vec();
    for p in pixels.as_chunks_mut::<4>().0 {p.swap(0,2);}
    let data=image::RgbaImage::from_raw(x,y,pixels).context("표지 크기를 확인하세요.")?;
    Ok(Some(Candidate::new(&artwork::encode(data.into(),image::ImageFormat::Png,93)?)?))
}

impl Editor {
    pub(super) fn preview(&self,new:bool)->&Preview {if new {&self.new} else {&self.old}}

    fn preview_mut(&mut self,new:bool)->&mut Preview {if new {&mut self.new} else {&mut self.old}}
}

impl Desk {
    pub(super) fn load_tool_image(&mut self,new:bool,chosen:bool,
        operation:impl FnOnce(&AtomicBool)->Result<Option<Candidate>>+Send+'static,w:&mut Window,cx:&mut Context<Self>) {
        let editor=&mut self.work.tools.covers;
        let Some(scope)=editor.scope.clone() else {return;};
        let Some(book)=editor.current.clone() else {return;};
        let preview=editor.preview_mut(new);
        preview.signal.cancel();
        preview.signal=Progress::default();
        preview.busy=true;
        preview.notice.clear();
        let progress=preview.signal.clone();
        let guard=progress.clone();
        let executor=cx.background_executor().clone();
        let worker=cx.background_spawn(async move {
            if !chosen {executor.timer(Duration::from_millis(80)).await;}
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(||->Result<Option<(Candidate,Picture)>>{
                if progress.stopped() {return Ok(None);}
                if !new {book.check()?;}
                let Some(asset)=operation(progress.flag())? else {return Ok(None);};
                if progress.stopped() {return Ok(None);}
                let image=asset.preview()?;
                if !new {book.check()?;}
                Ok(Some((asset,image)))
            })).unwrap_or_else(|_|Err(anyhow::anyhow!("표지를 읽지 못했습니다.")))
        });
        cx.spawn_in(w,async move |view,cx|{
            let result=worker.await;
            let _=view.update_in(cx,|s,w,cx|{
                if guard.stopped() {return;}
                let editor=&mut s.work.tools.covers;
                editor.preview_mut(new).busy=false;
                match result {
                    Ok(Some(pair))=>{
                        if chosen {
                            if editor.scope.as_ref()!=Some(&scope) {return;}
                            editor.candidates.insert(scope,pair.0.clone());
                            editor.recount(&s.work.queues[SLOT]);
                        }
                        let preview=editor.preview_mut(new);
                        if let Some((_,old))=preview.content.replace(pair) {cx.drop_image(old,Some(w));}
                        if chosen && !cx.global::<settings::Motion>().reduced(cx) {preview.arrived=Some(Instant::now());}
                    }
                    Ok(None)=>{}
                    Err(error)=>editor.preview_mut(new).notice=error.to_string(),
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
        self.focus.focus(w,cx);
        self.load_tool_image(true,true,move |_|input.load().map(Some),w,cx);
    }

    pub(super) fn choose_tool_image(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated {return;}
        let Some(scope)=self.work.tools.covers.scope.clone() else {self.message("책을 먼저 선택하세요.",cx);return;};
        let request=cx.prompt_for_paths(PathPromptOptions{files:true,directories:false,multiple:false,prompt:Some("표지 이미지 선택".into())});
        cx.spawn_in(w,async move |view,cx|{
            if let Ok(Ok(Some(paths)))=request.await && let Some(path)=paths.into_iter().next() {
                let _=view.update_in(cx,|s,w,cx|{
                    if s.work.tools.covers.scope.as_ref()==Some(&scope) && s.menu==Menu::None && !s.work_busy() {
                        s.import_tool_image(Input::Path(path),w,cx);
                    }
                });
            }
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
        if let Some(scope)=editor.scope.as_ref() {editor.candidates.remove(scope);}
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
            s.load_tool_image(true,true,move |_|Ok(Some(asset)),w,cx);
        });
    }

    pub(super) fn export_tool_image(&mut self,new:bool,w:&mut Window,cx:&mut Context<Self>) {
        if let Some((asset,_))=&self.work.tools.covers.preview(new).content {
            self.export_artwork(asset.clone(),w,cx);
        }
    }

    pub(super) fn tool_gallery(&mut self,page:usize,w:&mut Window,cx:&mut Context<Self>) {
        let editor=&mut self.work.tools.covers;
        let Some(book)=editor.current.clone() else {return;};
        if !matches!(Media::of(&book.path),Media::Comic|Media::Book) {return;}
        editor.gallery.release(w,cx);
        editor.gallery_job.cancel();
        editor.gallery_job=Progress::default();
        editor.fetching=true;
        editor.cursor=0;
        let job=editor.gallery_job.clone();
        self.pop(Menu::ArtGallery,w,cx);
        let worker=cx.background_spawn(async move {let data=book.slice(page,&job);(data,job)});
        cx.spawn(async move |view,cx|{
            let (result,guard)=worker.await;
            let _=view.update(cx,|s,cx|{
                if guard.stopped() || s.menu!=Menu::ArtGallery {return;}
                let editor=&mut s.work.tools.covers;
                editor.fetching=false;
                match result {
                    Ok(gallery)=>editor.gallery=gallery,
                    Err(e)=>{s.menu=Menu::None;s.message(e.to_string(),cx);}
                }
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn gallery_choice(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        let editor=&self.work.tools.covers;
        let Some(book)=editor.current.clone() else {return;};
        let Some(item)=editor.gallery.items.get(i).filter(|v|v.preview.is_some()) else {return;};
        let (index,name)=(item.index,item.name.clone());
        self.dismiss_tool_menu(w,cx);
        self.load_tool_image(true,true,move |_|book.image(index,&name).map(Some),w,cx);
    }
}
