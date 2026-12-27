use super::*;

#[derive(Default)]
pub(super) struct Preview {
    pub id:String,
    pub picture:Option<Picture>,
    pub font:Option<gpui::SharedString>,
    pub size:Option<(u32,u32)>,
    pub warning:String,
    pub sound:Option<AudioSample>,
    pub sample:Sample,
    pub gain:f32,
    pub loading:bool,
}

enum Loaded {
    Image(Picture,u32,u32),
    Font(gpui::SharedString),
}

impl Desk {
    pub(in crate::work::tools::writer) fn show_writer_asset(&mut self,id:&str,w:&mut Window,cx:&mut Context<Self>) {
        let silent=self.automated;
        let t=self.studio_mut();
        let Some(s)=&t.session else {return;};
        let Some(asset)=s.project().asset(id) else {return;};
        let Some(bytes)=s.work.book.resources.get(id).cloned() else {return;};
        t.resources.close(w,cx);
        let serial=t.resources.serial;
        let p=t.resources.preview.insert(Preview{id:id.to_owned(),gain:1.,loading:true,..Default::default()});
        if asset.kind=="audio" {
            match AudioSample::load(bytes,silent) {
                Ok(track)=>p.sound=Some(track),
                Err(e)=>{p.warning=e.to_string();p.loading=false;}
            }
            if let Some(changes)=p.sound.as_ref().map(|s|s.changes.clone()) {
                cx.spawn(async move|view,cx|while changes.recv().await.is_ok() {
                    let keep=view.update(cx,|d,cx|{
                        if d.menu!=Menu::Writer || d.studio().dialog!=Dialog::Asset {return false;}
                        let library=&mut d.studio_mut().resources;
                        if library.serial!=serial {return false;}
                        let Some(p)=library.preview.as_mut() else {return false;};
                        let Some(track)=p.sound.as_ref() else {return false;};
                        let next=track.read();
                        if p.sample!=next {
                            p.loading=!next.ready && next.error.is_none();
                            p.warning=next.error.clone().unwrap_or_default();
                            p.sample=next;
                            cx.notify();
                        }
                        true
                    }).unwrap_or(false);
                    if !keep {break;}
                }).detach();
            }
        } else {
            let font=asset.kind=="font";
            let system=cx.text_system().clone();
            let job=cx.background_spawn(async move {
                if font {
                    crate::manuscript::register_font(&bytes,&system).map(Loaded::Font).context("글꼴 미리보기를 표시할 수 없습니다.")
                }else{
                    picture(&bytes,900,560).map(|(pic,w,h)|Loaded::Image(pic,w,h))
                }
            });
            cx.spawn_in(w,async move|view,cx|{
                let result=job.await;
                let _=view.update_in(cx,|d,_,cx|{
                    let library=&mut d.studio_mut().resources;
                    if library.serial!=serial {return;}
                    let Some(p)=library.preview.as_mut() else {return;};
                    p.loading=false;
                    match result {
                        Ok(Loaded::Font(name))=>p.font=Some(name),
                        Ok(Loaded::Image(image,w,h))=>{p.picture=Some(image);p.size=Some((w,h));}
                        Err(e)=>p.warning=e.to_string(),
                    }
                    cx.notify();
                });
            }).detach();
        }
        self.writer_prompt(Dialog::Asset,w,cx);
    }

    pub(in crate::work::tools::writer) fn control_asset(&mut self,action:Action,cx:&mut Context<Self>) {
        let Some(p)=self.studio_mut().resources.preview.as_mut() else {return;};
        if let Some(track)=&p.sound {
            if let Action::Volume(v)=action {p.gain=v.clamp(0.,1.);}
            track.control(action);
        }
        cx.notify();
    }

    pub(in crate::work::tools::writer) fn insert_writer_preview(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let id=self.studio().resources.preview.as_ref().map(|p|p.id.clone());
        self.close_writer_prompt(w,cx);
        if let Some(id)=id {self.use_writer_asset(&id,w,cx);}
    }

    pub(in crate::work::tools::writer) fn use_writer_asset(&mut self,id:&str,w:&mut Window,cx:&mut Context<Self>) {
        self.writer_mode(header::View::Edit, w, cx);
        if self.studio().mode() != header::View::Edit { return; }
        let Some(asset)=self.studio().session.as_ref().and_then(|s|s.project().asset(id)) else {return;};
        if asset.kind=="font" {
            self.set_book("font",&format!("font-{id}"),w,cx);
            self.writer_sync(w,cx);
        } else {
            self.writer_edit(w,cx,|s,range|s.insert_assets(range.start,&[id.to_owned()]));
        }
        if self.studio().compact {self.studio_mut().left=None;}
        self.studio().body.focus_handle(cx).focus(w,cx);
        cx.notify();
    }
}
