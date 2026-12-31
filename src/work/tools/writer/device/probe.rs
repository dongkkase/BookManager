use super::*;

impl Device {
    pub(in crate::work::tools::writer) fn theme_moving(&self) -> bool {
        self.open && self.theme_transition.borrow().running()
    }

    pub(in crate::work::tools::writer) fn report(&self)->serde_json::Value {
        if !self.open {return serde_json::Value::Null;}
        let c=self.camera();
        json!({"view":self.size,"preset":self.preset,"dark":self.dark,"zoom":self.zoom,
            "scale":c.scale,"overflow":c.overflow,"pan":self.position.pan,"height":c.limit,"top":self.position.top,
            "audible":self.sound.count(),
            "edge":[c.edge(self.position,false),c.edge(self.position,true)],
            "tiles":self.pages.as_ref().map(|p|p.pictures.len()),"error":self.error.is_some()})
    }
}

impl Desk {
    pub(in crate::work::tools::writer) fn device_probe(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.studio_mut().device;
        match op {
            "device-on" => self.writer_mode(header::View::Preview, w, cx),
            "device-off" => self.writer_mode(header::View::Edit, w, cx),
            "device-phone"=>{self.menu=Menu::None;self.device_size(1,false,w,cx);}
            "device-presets"=>self.pop(Menu::ToolChoice(ToolChoice::Writer(Choice::Device)),w,cx),
            "device-dark"=>{d.dark = !d.dark;}
            "device-rotate"=>self.device_size(0,true,w,cx),
            "device-input"|"device-cancel"=>{
                for (i,v) in ["816.8","961"].into_iter().enumerate() {
                    let value=if op=="device-cancel" {"420"} else {v};
                    d.fields[i].update(cx,|f,cx|f.set(value,w,cx));
                    d.finish_input(i,op=="device-cancel",w,cx);
                }
            }
            "device-full"=>d.scale(Some(100.),None),
            "device-fit"=>d.scale(None,None),
            "device-page"=>d.camera().scroll(&mut d.position,145.,true),
            "device-end"=>d.camera().enter(&mut d.position,false),
            "device-zoom"|"device-next"|"device-prev"=>{
                let y=if op=="device-next" {80.} else {-80.};
                let at=d.camera().space.map(|size|size*0.5);
                if let Some(forward)=d.move_page(0.,y,at,op=="device-zoom",false) {
                    self.device_move(forward,w,cx);
                }
            }
            _=>panic!("unknown device test")
        }
        cx.notify();
    }
}
