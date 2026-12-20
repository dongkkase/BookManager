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
    fn begin(&mut self,bounds:Bounds<Pixels>,point:Point<Pixels>,slider:Option<(usize,i16,i16)>) {
        if self.editing {return;}
        let start=relative(point,bounds);
        let previous=self.selected;
        let tol=(10./f32::from(bounds.size.width).max(1.),10./f32::from(bounds.size.height).max(1.));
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
                .find_map(|(i,&mask)|hit(mask.area,start,tol).map(|m|(i,mask,m))) {
                self.selected=Some(i);
                self.template=mask;
                (mode,mask.area)
            } else {
                if self.recipe.masks.len()>=MAX_MASKS {self.message="영역은 최대 100개까지 추가할 수 있습니다.".into();return;}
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
        let pos=relative(point,g.bounds);
        let (x,y)=pos;
        let (sx,sy)=g.start;
        let r=g.initial;
        let rect=match g.mode {
            Mode::Slider(i,min,max)=>{
                let n=min+((max-min) as f32*x).round() as i16;
                self.original=false;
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
                    rect.x=if origin.0>x {origin.0-rect.w} else {origin.0};
                    rect.y=if origin.1>y {origin.1-rect.h} else {origin.1};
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

    fn end(&mut self,cancel:bool) {
        let Some(g)=self.pointer.take() else {return;};
        let small=|r:Area|r.w*f32::from(g.bounds.size.width)<3. || r.h*f32::from(g.bounds.size.height)<3.;
        let too_small=matches!(g.mode,Mode::New|Mode::Corner(_,_)) && if self.page==Page::Crop {
            small(self.recipe.crop)
        } else {self.selected.and_then(|i|self.recipe.masks.get(i)).is_some_and(|m|small(m.area))};
        if cancel || too_small {
            self.recipe=g.before;
            self.selected=g.previous;
            if let Some(v)=self.selected.and_then(|i|self.recipe.masks.get(i)) {self.template = *v;}
        } else {
            if self.page==Page::Crop {self.aspect=self.recipe.size;}
            self.record(g.before);
        }
        self.dirty=true;
    }
}

impl Desk {
    pub(super) fn image_press(&mut self,anchor:&Anchor,pos:Point<Pixels>,slider:Option<(usize,i16,i16)>,w:&mut Window,cx:&mut Context<Self>) {
        if let (Some(v),Some(bounds))=(&mut self.work.imaging,anchor.get()) {
            self.focus.focus(w,cx);
            v.begin(bounds,pos,slider);
            cx.stop_propagation();
            cx.notify();
        }
    }

    pub(super) fn image_move(&mut self,e:&MouseMoveEvent,_:&mut Window,cx:&mut Context<Self>) {
        if let Some(v)=&mut self.work.imaging && v.pointer.is_some() {
            v.motion(e.position);
            cx.stop_propagation();
            cx.notify();
        }
    }

    pub(super) fn image_release(&mut self,_:&MouseUpEvent,w:&mut Window,cx:&mut Context<Self>) {
        if let Some(v)=&mut self.work.imaging && v.pointer.is_some() {
            v.end(false);
            v.sync(None,w,cx);
            cx.stop_propagation();
            cx.notify();
        }
    }

    pub(crate) fn image_key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        if self.menu!=Menu::ImageEditor {return false;}
        let Some(editor)=&mut self.work.imaging else {return true;};
        let key=e.keystroke.key.as_str();
        let mods=e.keystroke.modifiers;
        let cmd=mods.platform || mods.control;
        let focus=editor.fields.iter().position(|f|f.focus_handle(cx).is_focused(w));
        if let Some(i)=focus {
            if editor.fields[i].read(cx).marked_range.is_some() {return true;}
            if matches!(key,"enter"|"escape"|"tab") {
                editor.sync(None,w,cx);
                if key=="tab" && i!=2 {
                    let next=&editor.fields[1-i];
                    next.focus_handle(cx).focus(w,cx);
                    let value=editor.values()[1-i].clone();
                    next.update(cx,|t,cx|t.replace_selection(&value,w,cx));
                } else {self.focus.focus(w,cx);}
            } else {return true;}
        } else if !e.is_held {
            match key {
                "escape" if editor.pointer.is_some()=>{editor.end(true);editor.sync(None,w,cx);}
                "escape"=>self.close_image(w,cx),
                "enter" if cmd=>self.apply_image(w,cx),
                "z" if cmd=>self.image_action(Action::Undo(mods.shift),w,cx),
                "backspace"|"delete" if editor.page==Page::Masks=>self.image_action(Action::Remove,w,cx),
                _=>{}
            }
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}
