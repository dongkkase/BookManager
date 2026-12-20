use super::*;

#[derive(Default)]
pub(super) struct Thumbs {
    pub images:HashMap<usize,Option<Picture>>,
    fetching:HashSet<usize>,
    pub stop:Arc<AtomicBool>,
}

impl Drop for Thumbs {
    fn drop(&mut self) {self.stop.store(true,Ordering::Release);}
}

impl Explorer {
    pub(super) fn discard(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        if let Some(mut v)=self.session.take() {
            if let Some((img,_))=v.image.take() {cx.drop_image(img,Some(w));}
            for picture in v.thumbs.images.drain().filter_map(|(_,image)|image) {
                cx.drop_image(picture,Some(w));
            }
            if let Some(image)=v.assist.preview.take() {cx.drop_image(image,Some(w));}
        }
    }
}

impl Desk {
    pub(super) fn discover_images(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.work.metadata.explorer;
        let Some(v)=d.session.as_mut() else {return;};
        if v.auto || v.visible.is_empty() || self.automated && v.source!=Provider::Library {return;}
        let top=((-f32::from(v.scroll.offset().y)/116.).max(0.) as usize).saturating_sub(2);
        let visible=v.visible.iter().skip(top).take(13).copied().collect::<HashSet<_>>();
        v.thumbs.images.retain(|index,image|{
            if visible.contains(index) {return true;}
            if let Some(old)=image.take() {cx.drop_image(old,Some(w));}
            false
        });
        for &index in v.visible.iter().skip(top).take(13) {
            if v.thumbs.fetching.len()>=2 {break;}
            if v.thumbs.images.contains_key(&index) || v.thumbs.fetching.contains(&index) {continue;}
            let hit=&v.results.items[index];
            let local=get(&hit.fields,"_thumbnail");
            if hit.provider==Provider::Library {
                if !Path::new(local).is_absolute() {continue;}
            } else if hit.covers.is_empty() || v.current()==Some(index) {continue;}
            let hit=hit.clone();
            let stop=v.thumbs.stop.clone();
            v.thumbs.fetching.insert(index);
            cx.spawn(async move |view,cx|{
                cx.background_executor().timer(Duration::from_millis(90)).await;
                if stop.load(Ordering::Acquire) {return;}
                let token=stop.clone();
                let picture=cx.background_spawn(async move {
                    if hit.provider==Provider::Library {
                        art::thumbnail(Path::new(get(&hit.fields,"_thumbnail")))
                    } else {api::thumbnail(&hit,&token).map(|(image,_)|image)}
                }).await;
                let _=view.update(cx,|s,cx|{
                    let Some(v)=s.work.metadata.explorer.session.as_mut() else {return;};
                    if !Arc::ptr_eq(&stop,&v.thumbs.stop) {return;}
                    v.thumbs.fetching.remove(&index);
                    v.thumbs.images.insert(index,picture);
                    cx.notify();
                });
            }).detach();
        }
    }
}
