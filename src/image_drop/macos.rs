use super::*;
use crate::work::image_address;
use objc2::{define_class,msg_send,rc::Retained,runtime::ProtocolObject,DefinedClass,MainThreadOnly};
use objc2_app_kit::{NSDragOperation,NSDraggingDestination,NSDraggingInfo,NSPasteboard,NSPasteboardTypeFileURL,
    NSPasteboardTypeHTML,NSPasteboardTypePNG,NSPasteboardTypeString,NSPasteboardTypeURL,NSView};
use objc2_foundation::{MainThreadMarker,NSArray,NSObjectProtocol,NSPoint,NSRect,NSSize,NSString};
use raw_window_handle::{HasWindowHandle,RawWindowHandle};

fn receive(board:&NSPasteboard)->Option<ImageInput> {
    if board.pasteboardItems()?.len()!=1 {return None;}
    let text=|kind:&NSString,max:usize|board.stringForType(kind)
        .filter(|s|s.len()<=max).map(|s|s.to_string());
    // SAFETY: These are immutable AppKit pasteboard constants. Only an
    // explicit file representation may address a local item.
    unsafe {
        if let Some(value)=text(NSPasteboardTypeFileURL,16<<10) {
            let file=url::Url::parse(&value).ok()?;
            if file.scheme()!="file" || file.host_str().is_some_and(|v|v!="localhost") {return None;}
            return Some(ImageInput::Path(file.to_file_path().ok()?));
        }
        for kind in [NSPasteboardTypePNG,&NSString::from_str("public.jpeg"),&NSString::from_str("org.webmproject.webp"),
                &NSString::from_str("com.compuserve.gif"),&NSString::from_str("com.microsoft.bmp")] {
            if let Some(data)=board.dataForType(kind) {
                if data.len()>16<<20 {return None;}
                if !data.is_empty() {return Some(ImageInput::Bytes(data.to_vec()));}
            }
        }
        for kind in [NSPasteboardTypeHTML,NSPasteboardTypeURL,NSPasteboardTypeString] {
            if let Some(value)=text(kind,128<<10) && let Some(image)=image_address(&value) {return Some(image);}
        }
    }
    None
}

define_class!(
    // SAFETY: The view is constructed, placed and detached on AppKit's main
    // thread. Drag callbacks only copy a bounded representation to a channel.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Sender<Option<ImageInput>>]
    struct BookManagerImageDestination;

    unsafe impl NSObjectProtocol for BookManagerImageDestination {}
    unsafe impl NSDraggingDestination for BookManagerImageDestination {
        #[unsafe(method(draggingEntered:))]
        fn entered(&self,sender:&ProtocolObject<dyn NSDraggingInfo>)->NSDragOperation {
            let mask=sender.draggingSourceOperationMask();
            if mask.contains(NSDragOperation::Copy) {NSDragOperation::Copy}
            else {mask & NSDragOperation::Link}
        }

        #[unsafe(method(draggingUpdated:))]
        fn updated(&self,sender:&ProtocolObject<dyn NSDraggingInfo>)->NSDragOperation {
            self.draggingEntered(sender)
        }

        #[unsafe(method(prepareForDragOperation:))]
        fn prepare(&self,_sender:&ProtocolObject<dyn NSDraggingInfo>)->bool {
            !self.ivars().is_closed()
        }

        #[unsafe(method(performDragOperation:))]
        fn perform(&self,sender:&ProtocolObject<dyn NSDraggingInfo>)->bool {
            self.submit(&sender.draggingPasteboard())
        }
    }
);

impl BookManagerImageDestination {
    fn submit(&self,board:&NSPasteboard)->bool {
        let image=receive(board);
        let valid=image.is_some();
        self.ivars().try_send(image).is_ok() && valid
    }
}

pub(super) struct Destination(Retained<BookManagerImageDestination>);

impl Destination {
    pub(super) fn new(w:&Window,tx:Sender<Option<ImageInput>>)->Option<Self> {
        let mtm=MainThreadMarker::new()?;
        let RawWindowHandle::AppKit(handle)=HasWindowHandle::window_handle(w).ok()?.as_raw() else {return None;};
        // SAFETY: GPUI holds a live parent view for the borrowed window.
        let parent=unsafe{handle.ns_view.cast::<NSView>().as_ref()};
        let target=BookManagerImageDestination::alloc(mtm).set_ivars(tx);
        // SAFETY: Use NSView's designated initializer and immutable type names.
        let view:Retained<BookManagerImageDestination>=unsafe{msg_send![super(target),initWithFrame:NSRect::default()]};
        let types=unsafe{NSArray::from_slice(&[NSPasteboardTypeFileURL,NSPasteboardTypePNG,NSPasteboardTypeURL,
            NSPasteboardTypeHTML,NSPasteboardTypeString,&NSString::from_str("public.jpeg"),
            &NSString::from_str("org.webmproject.webp"),&NSString::from_str("com.compuserve.gif"),
            &NSString::from_str("com.microsoft.bmp")])};
        view.registerForDraggedTypes(&types);
        view.setHidden(true);
        parent.addSubview(&view);
        Some(Self(view))
    }

    #[cfg(feature="visual-checks")]
    pub(crate) fn exercise(&self,html:&str) {
        assert!(!self.0.isHidden() && self.0.frame().size.width>0.);
        let board=NSPasteboard::pasteboardWithUniqueName();
        board.clearContents();
        // SAFETY: The type constant is immutable. This board is unique to the probe.
        assert!(board.setString_forType(&NSString::from_str(html),unsafe{NSPasteboardTypeHTML}));
        assert!(self.0.submit(&board));
        board.clearContents();
    }

    pub(super) fn place(&self,b:Bounds<Pixels>,_scale:f32) {
        // SAFETY: GPUI is painting the live parent on the main thread.
        // The child is detached only when this zone is dropped.
        let Some(parent)=(unsafe{self.0.superview()}) else {return;};
        if f32::from(b.size.width)<=0. || f32::from(b.size.height)<=0. {self.0.setHidden(true);return;}
        let bounds=parent.bounds();
        let top=f64::from(f32::from(b.origin.y));
        let h=f64::from(f32::from(b.size.height));
        let x=bounds.origin.x+f64::from(f32::from(b.origin.x));
        let y=bounds.origin.y+if parent.isFlipped() {top} else {bounds.size.height-top-h};
        let frame=NSRect::new(NSPoint::new(x,y),NSSize::new(f64::from(f32::from(b.size.width)),h));
        if self.0.frame()!=frame {self.0.setFrame(frame);}
        if self.0.isHidden() {self.0.setHidden(false);}
    }
}

impl Drop for Destination {
    fn drop(&mut self) {
        self.0.unregisterDraggedTypes();
        self.0.removeFromSuperview();
    }
}
