//! Register a native drop destination over the upload box. GPUI itself
//! continues to own window-level file drops and all drawing.
use crate::{work::ImageInput,Desk};
use async_channel::Sender;
use gpui::{Bounds,Context,Element,Pixels,Styled,Window,canvas};
use std::rc::Rc;

#[cfg(target_os="macos")]
#[path="image_drop/macos.rs"]
mod platform;

#[cfg(windows)]
#[path="image_drop/windows.rs"]
mod platform;

#[cfg(not(any(target_os="macos",windows)))]
mod platform {
    use super::*;
    pub(super) struct Destination;
    impl Destination {
        pub(super) fn new(_w:&Window,_tx:Sender<Option<ImageInput>>)->Option<Self> {None}
        pub(super) fn place(&self,_b:Bounds<Pixels>,_scale:f32) {}
    }
}

pub(crate) struct Zone(Rc<platform::Destination>,async_channel::Receiver<Option<ImageInput>>);

impl Zone {
    pub(crate) fn attach(w:&mut Window,cx:&mut Context<Desk>,
        receive:fn(&mut Desk,Option<ImageInput>,&mut Window,&mut Context<Desk>))->Option<Self> {
        let (send,rx)=async_channel::bounded(1);
        let zone=Rc::new(platform::Destination::new(w,send)?);
        let current=Rc::downgrade(&zone);
        let pending=rx.clone();
        cx.spawn_in(w,async move |view,cx|{
            while let Ok(input)=rx.recv().await {
                if current.upgrade().is_none() {break;}
                if view.update_in(cx,|desk,w,cx|receive(desk,input,w,cx)).is_err() {break;}
            }
        }).detach();
        Some(Self(zone,pending))
    }

    // The OS can finish the drop before GPUI handles it on the main thread.
    pub(crate) fn pending(&self)->bool { !self.1.is_empty() }

    #[cfg(all(feature="visual-checks",target_os="macos"))]
    pub(crate) fn exercise(&self,html:&str) {self.0.exercise(html);}

    pub(crate) fn layer(&self)->impl Element+use<> {
        let current=Rc::downgrade(&self.0);
        canvas(|_,_,_|{},move |bounds,_,w,_|{
            if let Some(zone)=current.upgrade() {
                zone.place(bounds.intersect(&w.content_mask().bounds),w.scale_factor());
            }
        }).absolute().size_full()
    }
}
