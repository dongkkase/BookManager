use super::*;
use std::{cell::Cell,rc::Rc};

pub(super) type Anchor=Rc<Cell<Option<Bounds<Pixels>>>>;

#[derive(Clone,Copy)]
enum Mode {
    New,
    Move,
    Corner(f32,f32),
    Slider(usize,i16,i16),
}

pub(super) struct Gesture {
    bounds:Bounds<Pixels>,
    mode:Mode,
    before:Recipe,
    start:(f32,f32),
    initial:Area,
    previous:Option<usize>,
}

fn relative(p:Point<Pixels>,bounds:Bounds<Pixels>)->(f32,f32) {
    let axis=|n:Pixels,k:Pixels,f:Pixels|((f32::from(n)-f32::from(k))/f32::from(f).max(1.)).clamp(0.,1.);
    (axis(p.x,bounds.origin.x,bounds.size.width),axis(p.y,bounds.origin.y,bounds.size.height))
}

fn hit(r:Area,(x,y):(f32,f32),tol:(f32,f32))->Option<Mode> {
    for left in [true,false] {
        for top in [true,false] {
            let x0=if left {r.x} else {r.x+r.w};
            let y0=if top {r.y} else {r.y+r.h};
            if (x-x0).abs()<=tol.0 && (y-y0).abs()<=tol.1 {
                return Some(Mode::Corner(2.*r.x+r.w-x0,2.*r.y+r.h-y0));
            }
        }
    }
    (x>=r.x && x<=r.x+r.w && y>=r.y && y<=r.y+r.h).then_some(Mode::Move)
}

impl Editor {
    pub(super) fn slider_pressed(&self, i: usize) -> bool {
        self.pointer.as_ref().is_some_and(|drag| matches!(drag.mode, Mode::Slider(slot, ..) if slot == i))
    }

    fn begin(&mut self,bounds:Bounds<Pixels>,point:Point<Pixels>,slider:Option<(usize,i16,i16)>) {
        if self.editing {return;}
        let start = relative(point, bounds);
        let masks = self.page == Page::Masks && slider.is_none();
        let start = if masks { self.recipe.in_crop(start) } else { start };
        let previous=self.selected;
        let crop = if masks { self.recipe.crop } else { Area::FULL };
        let tol = (6. * crop.w / f32::from(bounds.size.width).max(1.), 6. * crop.h / f32::from(bounds.size.height).max(1.));
        let before=self.recipe.clone();
        let (mode,initial)=if let Some((i,min,max))=slider {
            (Mode::Slider(i,min,max),Area::FULL)
        } else if self.original {return;}
        else if self.page==Page::Crop {
            let crop=self.recipe.crop;
            let mode=match hit(crop,start,tol) {
                Some(Mode::Move) if crop==Area::FULL=>Mode::New,
                Some(v)=>v,
                None=>Mode::New,
            };
            (mode,crop)
        } else if self.page==Page::Masks {
            if let Some((i,mask,mode))=self.recipe.masks.iter().enumerate().rev()
                .find_map(|(i, &mask)| {
                    let area = mask.area;
                    let mode = hit(area, start, tol)?;
                    if Some(i) == previous && matches!(mode, Mode::Corner(..)) { return Some((i, mask, mode)); }
                    let dx = (start.0 - area.x) / area.w - 0.5;
                    let dy = (start.1 - area.y) / area.h - 0.5;
                    let inside = if mask.ellipse { dx * dx + dy * dy <= 0.25 } else { dx.abs().max(dy.abs()) <= 0.5 };
                    inside.then_some((i, mask, Mode::Move))
                }) {
                self.selected=Some(i);
                self.template=mask;
                (mode,mask.area)
            } else {
                if self.recipe.masks.len()>=MAX_MASKS {self.message="한 이미지에 최대 100개 영역을 추가할 수 있습니다.".into();return;}
                self.selected=Some(self.recipe.masks.len());
                let area=Area{x:start.0,y:start.1,w:0.001,h:0.001}.clamp();
                self.recipe.masks.push(Mask{area,..self.template});
                (Mode::New,area)
            }
        } else {return;};
        self.pointer=Some(Gesture{bounds,mode,before,start,initial,previous});
        if slider.is_some() {self.motion(point);}
    }

    fn motion(&mut self,point:Point<Pixels>) {
        let Some(g)=self.pointer.as_ref() else {return;};
        let pos = relative(point, g.bounds);
        let pos = if self.page == Page::Masks && !matches!(g.mode, Mode::Slider(..)) { self.recipe.in_crop(pos) } else { pos };
        let (x,y)=pos;
        let (sx,sy)=g.start;
        let r=g.initial;
        let rect=match g.mode {
            Mode::Slider(i,min,max)=>{
                let n=min+((max-min) as f32*x).round() as i16;
                match i {
                    0..5=>self.recipe.adjust[i]=n,
                    5=>self.recipe.width=n as u32,
                    6=>self.recipe.radius=n as u32,
                    _=>{
                        self.template.strength=n as u8;
                        if let Some(mask)=self.selected.and_then(|i|self.recipe.masks.get_mut(i)) {mask.strength=n as u8;}
                    }
                }
                self.dirty=true;
                return;
            }
            Mode::Move=>Area{x:r.x+x-sx,y:r.y+y-sy,..r}.clamp(),
            Mode::New|Mode::Corner(_,_)=>{
                let origin=if let Mode::Corner(a,b)=g.mode {(a,b)} else {g.start};
                let mut rect=Area::sorted(origin,pos);
                if self.page==Page::Crop && self.ratio()>0. {
                    rect=rect.fit(self.ratio(),self.recipe.transformed());
                } else if self.page == Page::Masks && self.template.ellipse {
                    rect = self.recipe.circle(rect);
                }
                rect.clamp()
            }
        };
        if self.page==Page::Crop {
            self.recipe.crop=g.before.crop;
            self.recipe.size=g.before.size;
            self.recipe.recrop(rect);
        } else if let Some(v)=self.selected.and_then(|i|self.recipe.masks.get_mut(i)) {
            v.area=rect;
            self.dirty=true;
        }
    }

    pub(super) fn end(&mut self,cancel:bool) {
        let Some(g)=self.pointer.take() else {return;};
        let small=|r:Area|r.w*f32::from(g.bounds.size.width)<3. || r.h*f32::from(g.bounds.size.height)<3.;
        let too_small=matches!(g.mode,Mode::New|Mode::Corner(_,_)) && if self.page==Page::Crop {
            small(self.recipe.crop)
        } else {self.selected.and_then(|i|self.recipe.masks.get(i)).is_some_and(|m|small(m.area.relative_to(g.before.crop)))};
        if cancel || too_small {
            self.recipe=g.before;
            self.selected=g.previous;
            if let Some(v)=self.selected.and_then(|i|self.recipe.masks.get(i)) {self.template = *v;}
        } else {
            self.record(g.before);
        }
        self.dirty=true;
    }
}

impl Desk {
    pub(super) fn image_press(&mut self,anchor:&Anchor,pos:Point<Pixels>,slider:Option<(usize,i16,i16)>,w:&mut Window,cx:&mut Context<Self>) {
        if let (Some(v),Some(bounds))=(&mut self.work.imaging,anchor.get()) {
            v.commit_active(w, cx);
            self.focus.focus(w,cx);
            v.nav.focus = slider.map(|(i, _, _)| Control::Slider(i));
            v.nav.after_field = None;
            v.nav.ring = false;
            v.begin(bounds,pos,slider);
            cx.stop_propagation();
            cx.notify();
        }
    }

    pub(super) fn image_move(&mut self,e:&MouseMoveEvent,w:&mut Window,cx:&mut Context<Self>) {
        if let Some(v)=&mut self.work.imaging && v.pointer.is_some() {
            v.motion(e.position);
            v.sync(None, w, cx);
            cx.stop_propagation();
            cx.notify();
        }
    }

    pub(super) fn image_release(&mut self,e:&MouseUpEvent,w:&mut Window,cx:&mut Context<Self>) {
        if let Some(v)=&mut self.work.imaging && v.pointer.is_some() {
            if let Some(g) = &v.pointer {
                let mut pos = relative(e.position, g.bounds);
                if v.page == Page::Masks && !matches!(g.mode, Mode::Slider(..)) { pos = v.recipe.in_crop(pos); }
                if pos != g.start { v.motion(e.position); }
            }
            v.end(false);
            v.sync(None,w,cx);
            cx.stop_propagation();
            cx.notify();
        }
    }

}

#[cfg(feature = "visual-checks")]
impl Desk {
    pub(in crate::work) fn picture_gesture(&self, mode: &str) -> Vec<PlatformInput> {
        assert!(self.automated && self.menu == Menu::ImageEditor);
        let v = self.work.imaging.as_ref().unwrap();
        let area = v.stage.get().expect("preview geometry");
        let at = |x: f32, y: f32| area.origin + point(area.size.width * x, area.size.height * y);
        let (start, end) = match mode {
            "strength" => {
                let track = v.nav.stops.borrow().iter().find(|(key, _)| *key == Control::Slider(7))
                    .and_then(|(_, bounds)| bounds.get()).expect("mask strength");
                let x = point(track.left() + track.size.width * 0.25, track.center().y);
                (x, x)
            }
            "crop" => (at(0.1, 0.25), at(0.9, 0.75)),
            "mask" => (at(0.25, 0.20), at(0.75, 0.8)),
            "move" => (at(0.5, 0.5), at(0.6, 0.6)),
            "corner" => (at(0.75, 0.8), at(0.8, 0.9)),
            "remove" => {
                let Some(mask) = v.selected.and_then(|i| v.recipe.masks.get(i)) else { return Vec::new(); };
                let mask = mask.area.projected(v.recipe.crop);
                let x = at(mask.x + mask.w, mask.y) - point(px(9.), px(9.));
                (x, x)
            }
            _ => panic!("unknown editor gesture"),
        };
        let modifiers = Modifiers::default();
        let button = MouseButton::Left;
        vec![
            PlatformInput::MouseDown(MouseDownEvent { position: start, button, click_count: 1, first_mouse: false, modifiers }),
            PlatformInput::MouseMove(MouseMoveEvent { position: end, pressed_button: Some(button), modifiers }),
            PlatformInput::MouseUp(MouseUpEvent { position: end, button, click_count: 1, modifiers }),
        ]
    }
}
