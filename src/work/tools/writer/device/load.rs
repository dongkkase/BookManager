use super::*;
use leaf::{Size,Source};

impl Editor {
    fn preview_target(&mut self, inline: bool) -> &mut Device {
        if inline { &mut self.press.proof } else { &mut self.device }
    }
}

impl Desk {
    pub(in crate::work::tools::writer) fn comparison_tick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let d = &mut self.studio_mut().press.proof;
        let area = d.bounds.get().size;
        if area.width < px(1.) || area.height < px(1.) { return; }
        d.size = [area.width, area.height].map(|n| f32::from(n).round().clamp(120., 3840.) as u16);
        d.open = true;
        self.preview_tick(true, w, cx);
    }

    pub(in crate::work::tools::writer) fn device_tick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.preview_tick(false, w, cx);
    }

    fn preview_tick(&mut self, inline: bool, w: &mut Window, cx: &mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&t.session else {return;};
        let d = if inline { &mut t.press.proof } else { &mut t.device };
        if !d.open || t.leaving {return;}
        let field=d.fields.iter().position(|f|f.focus_handle(cx).is_focused(w));
        if field!=d.typing {
            if let Some(old)=d.typing {d.finish_input(old,false,w,cx);}
            d.typing=field;
        }
        if d.busy {return;}
        let key=Request{project:s.work.id.clone(),revision:s.project().revision,
            chapter:s.current().id.clone(),screen:d.size,dark:d.dark};
        if d.current.as_ref()!=Some(&key) {
            d.unload(w,cx);
            d.position=d.positions.get(&key.chapter).copied().unwrap_or_default();
            let book=s.work.book.clone();
            let i=s.i;
            let serial=d.serial;
            d.current=Some(key.clone());
            d.busy=true;
            let prepare=cx.background_spawn(async move {
                let [width,height]=key.screen;
                let screen = book.screen(i)?;
                let files: HashMap<_, _> = screen.resources.iter().cloned().collect();
                let doc = screen.open(width, height, key.dark)?;
                let sound = audio::Timeline::new(&doc, &files);
                let offsets=doc.scroll_offsets();
                ensure!(offsets.len()>=2,"표시할 본문이 없습니다.");
                Ok::<_,anyhow::Error>(Pages{source:Arc::new(Mutex::new(doc)),offsets,pictures:HashMap::new(),sound})
            });
            cx.spawn_in(w,async move |view,cx|{
                let result=prepare.await;
                let _=view.update_in(cx,|s,_,cx|{
                    let d = s.studio_mut().preview_target(inline);
                    if d.serial!=serial {return;}
                    d.busy=false;
                    match result {
                        Ok(p)=>{
                            d.pages=Some(p);
                            let camera=d.camera();
                            if let Some(forward)=d.entry.take() {camera.enter(&mut d.position,forward);}
                            camera.clamp(&mut d.position);
                        }
                        Err(e)=>{d.error=Some(e.to_string());d.entry=None;}
                    }
                    cx.notify();
                });
            }).detach();
            return;
        }
        if d.error.is_some() {return;}
        d.camera().clamp(&mut d.position);
        let Some(p)=d.pages.as_ref() else {return;};
        let visible=d.visible(p);
        let count=p.offsets.len()-1;
        let keep=visible.start.saturating_sub(1)..(visible.end+1).min(count);
        let next=visible.chain(keep.clone()).find(|i|!p.pictures.contains_key(i));
        let Some(p)=d.pages.as_mut() else {return;};
        p.pictures.retain(|i,tile|{
            if keep.contains(i) {return true;}
            cx.drop_image(tile.clone(),Some(w));
            false
        });
        let Some(index)=next else {return;};
        let source=p.source.clone();
        let [width,height]=d.size.map(f32::from);
        let scale=(2200./width.max(height)).min(1.75).min((3_000_000./(width*height)).sqrt());
        let raster=Size{w:width*scale,h:height*scale};
        let serial=d.serial;
        d.busy=true;
        let render=cx.background_spawn(async move {
            let mut doc=source.lock().map_err(|_|anyhow::anyhow!("화면을 다시 열어 주세요."))?;
            doc.render(index,raster).map(crate::reader::texture)
        });
        cx.spawn_in(w,async move|view,cx|{
            let result=render.await;
            let _=view.update_in(cx,|s,_,cx|{
                let d = s.studio_mut().preview_target(inline);
                if d.serial!=serial {return;}
                d.busy=false;
                let Some(p)=&mut d.pages else {return;};
                match result {
                    Ok(image)=>{p.pictures.insert(index,image);}
                    Err(e)=>d.error=Some(e.to_string()),
                }
                cx.notify();
            });
        }).detach();
    }
}
