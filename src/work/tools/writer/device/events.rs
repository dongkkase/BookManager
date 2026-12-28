use super::*;

impl Device {
    pub(super) fn move_page(&mut self,x:f32,y:f32,pointer:[f32;2],zoom:bool,ignore:bool)->Option<bool> {
        let now=Instant::now();
        let ready=self.pages.is_some() && self.error.is_none() && self.entry.is_none();
        let camera=self.camera();
        if zoom {
            if !ignore && ready && x.abs()<=y.abs() {
                let current=camera.scale*100.;
                let scale=self.zooming.zoom(y,current,5.,now);
                if scale!=current {self.scale(Some(scale),Some(pointer));}
            }
            return None;
        }
        self.zooming=Gesture::default();
        if !ready {
            self.turning.turn(y,false,now);
            return None;
        }
        self.position.pan[0]+=x;
        camera.clamp(&mut self.position);
        if ignore || x.abs()>y.abs() {return None;}
        let forward=y>0.;
        let boundary=camera.edge(self.position,forward);
        if self.turning.turn(y,boundary,now) {return Some(forward);}
        let inside=camera.inside(self.position,pointer);
        camera.scroll(&mut self.position,y,inside);
        None
    }
}

impl Desk {
    pub(in crate::work::tools::writer) fn writer_device(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.commit_source(w, cx);
        let t=self.studio_mut();
        if t.session.as_ref().is_none_or(|s|s.composing) || t.css.read(cx).composing() {return;}
        if t.device.open {
            t.device.close(w,cx);
            t.body.focus_handle(cx).focus(w,cx);
        } else {
            if t.press.source.is_some() {t.press.close(w,cx);}
            t.device.open=true;
            t.device.sync(w,cx);
            self.focus.focus(w,cx);
        }
        cx.notify();
    }

    pub(in crate::work::tools::writer) fn device_choose(&mut self,index:usize,enter:Option<bool>,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&t.session else {return;};
        if s.i!=index && index<s.project().chapters.len() {
            t.device.unload(w,cx);
            t.device.entry=enter;
            self.writer_choose(index,w,cx);
        }
        self.focus.focus(w,cx);
        cx.notify();
    }

    pub(in crate::work::tools::writer) fn device_move(&mut self,forward:bool,w:&mut Window,cx:&mut Context<Self>) {
        let Some(s)=&self.studio().session else {return;};
        if let Some(i)=s.i.checked_add_signed(if forward {1} else {-1}) {
            self.device_choose(i,Some(forward),w,cx);
        }
    }

    pub(super) fn device_size(&mut self,preset:usize,rotate:bool,w:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.studio_mut().device;
        if let Some(index)=d.typing {d.finish_input(index,false,w,cx);}
        if rotate {d.size.swap(0,1);}
        else {
            d.preset = preset;
            if preset != 0 { d.size = SIZES[preset].1; }
        }
        d.sync(w,cx);
        self.focus.focus(w,cx);
        cx.notify();
    }

    pub(super) fn device_scroll(&mut self,e:&ScrollEvent,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu!=Menu::None {return;}
        let d=&mut self.studio_mut().device;
        if d.typing.is_some() {return;}
        let v=e.delta.pixel_delta(px(32.));
        let from=e.position-d.bounds.get().origin;
        let next=d.move_page(-f32::from(v.x),-f32::from(v.y),[from.x.into(),from.y.into()],
            e.modifiers.platform || e.modifiers.control,e.modifiers.shift || e.modifiers.alt);
        if let Some(forward)=next {self.device_move(forward,w,cx);}
        cx.stop_propagation();
        cx.notify();
    }

    pub(in crate::work::tools::writer) fn device_keys(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let d=&mut self.studio_mut().device;
        let key=e.keystroke.key.as_str();
        if let Some(i)=d.fields.iter().position(|f|f.focus_handle(cx).is_focused(w)) {
            if d.fields[i].read(cx).marked_range.is_some() {return true;}
            if matches!(key, "up" | "down") {
                let value = dimension(&d.fields[i].read(cx).content, d.size[i]);
                let next = (if key == "up" { value + 1 } else { value - 1 }).clamp(240, 3840);
                d.fields[i].update(cx, |f, cx| f.set(&next.to_string(), w, cx));
                cx.stop_propagation();
                return true;
            }
            if !matches!(key,"escape"|"enter"|"tab") {return true;}
            d.finish_input(i,key=="escape",w,cx);
            if key=="tab" {
                d.fields[1-i].focus_handle(cx).focus(w,cx);
                d.typing=Some(1-i);
            } else {self.focus.focus(w,cx);}
        } else {
            match key {
                "escape"=>self.writer_device(w,cx),
                "home"|"end"=>d.camera().enter(&mut d.position,key=="home"),
                "left"|"right" if !e.is_held=>self.device_move(key=="right",w,cx),
                "up"|"down"|"pageup"|"pagedown"|"space"=>{
                    let camera=d.camera();
                    let forward=matches!(key,"down"|"pagedown") || key=="space" && !e.keystroke.modifiers.shift;
                    let delta=if matches!(key,"up"|"down") {44.} else {camera.size[1].min(camera.space[1])*0.88};
                    camera.scroll(&mut d.position,if forward {delta} else {-delta},true);
                }
                _=>return true,
            }
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}
