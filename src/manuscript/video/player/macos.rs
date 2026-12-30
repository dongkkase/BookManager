use super::{Bounds, ORIGIN, Pixels, Window};
use objc2::{MainThreadOnly, msg_send, rc::{Allocated, Retained}, runtime::{AnyClass, AnyObject}};
use objc2_app_kit::NSView;
use objc2_foundation::{MainThreadMarker, NSBundle, NSPoint, NSRect, NSSize, NSString, NSURL};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub(super) struct Surface {
    clip: Retained<NSView>,
    content: Retained<NSView>,
}

impl Surface {
    pub(super) fn new(w: &Window, html: &str) -> Option<Self> {
        let RawWindowHandle::AppKit(handle) = HasWindowHandle::window_handle(w).ok()?.as_raw() else { return None; };
        let mtm = MainThreadMarker::new()?;
        let bundle = NSBundle::bundleWithPath(&NSString::from_str("/System/Library/Frameworks/WebKit.framework"))?;
        // SAFETY: Only Apple's system bundle is loaded, on the UI thread and only on Play.
        if !unsafe { bundle.load() } { return None; }
        let config = AnyClass::get(c"WKWebViewConfiguration")?;
        let store = AnyClass::get(c"WKWebsiteDataStore")?;
        let web = AnyClass::get(c"WKWebView")?;
        let origin = NSURL::URLWithString(&NSString::from_str(ORIGIN))?;
        let clip = NSView::initWithFrame(NSView::alloc(mtm), NSRect::default());
        clip.setHidden(true);
        clip.setClipsToBounds(true);
        // SAFETY: These are WebKit's public Objective-C signatures. WKWebView is
        // an NSView. The live GPUI parent and both children stay on this thread.
        let content = unsafe {
            let options: Retained<AnyObject> = msg_send![config, new];
            let data: Retained<AnyObject> = msg_send![store, nonPersistentDataStore];
            let _: () = msg_send![&*options, setWebsiteDataStore: &*data];
            let allocated: Allocated<AnyObject> = msg_send![web, alloc];
            let view: Option<Retained<AnyObject>> = msg_send![allocated, initWithFrame: NSRect::default(), configuration: &*options];
            let view = Retained::cast_unchecked::<NSView>(view?);
            let navigation: Option<Retained<AnyObject>> = msg_send![&*view, loadHTMLString: &*NSString::from_str(html), baseURL: &*origin];
            navigation?;
            clip.addSubview(&view);
            handle.ns_view.cast::<NSView>().as_ref().addSubview(&clip);
            view
        };
        Some(Self { clip, content })
    }

    pub(super) fn ready(&self, _: &Window) -> bool { true }

    pub(super) fn hide(&self) { self.clip.setHidden(true); }

    pub(super) fn place(&self, full: Bounds<Pixels>, visible: Bounds<Pixels>, _: &Window) {
        // SAFETY: The parent remains live while GPUI positions its subviews.
        let Some(parent) = (unsafe { self.clip.superview() }) else { return; };
        let bounds = parent.bounds();
        let points = |n: Pixels| f64::from(f32::from(n));
        let h = points(visible.size.height);
        let y = if parent.isFlipped() { points(visible.top()) } else { bounds.size.height - points(visible.bottom()) };
        let frame = NSRect::new(NSPoint::new(bounds.origin.x + points(visible.left()), bounds.origin.y + y),
            NSSize::new(points(visible.size.width), h));
        let inner = NSRect::new(NSPoint::new(points(full.left() - visible.left()), points(visible.bottom() - full.bottom())),
            NSSize::new(points(full.size.width), points(full.size.height)));
        if self.clip.frame() != frame { self.clip.setFrame(frame); }
        if self.content.frame() != inner { self.content.setFrame(inner); }
        if self.clip.isHidden() { self.clip.setHidden(false); }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: This retained view is the WKWebView created on the UI thread.
        unsafe {
            let _: () = msg_send![&*self.content, stopLoading];
            self.clip.removeFromSuperview();
        }
    }
}
