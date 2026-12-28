//! Temporarily fit the main window to the loading artwork. AppKit can call
//! GPUI synchronously on resize, so change the frame outside window updates.
use super::*;
use objc2::{Message, rc::Retained};
use objc2_app_kit::{NSView, NSWindow, NSWindowStyleMask};
use objc2_foundation::{NSRect, NSSize, NSString};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub(crate) fn native_view(w: &Window) -> Option<Retained<NSView>> {
    let RawWindowHandle::AppKit(handle) = HasWindowHandle::window_handle(w).ok()?.as_raw() else { return None; };
    // SAFETY: Retain GPUI's live NSView on the main thread while the handle is borrowed.
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    Some(view.retain())
}

pub(crate) struct MainFrame {
    window: Retained<NSWindow>,
    view: Retained<NSView>,
    frame: NSRect,
    minimum: NSSize,
    style: NSWindowStyleMask,
    title: Retained<NSString>,
}

impl MainFrame {
    pub(crate) fn show_splash(win: WindowHandle<Desk>, focus: bool, cx: &mut AsyncApp) -> Option<Self> {
        let Some((view, window)) = win.update(cx, |_, w, _| {
            let view = native_view(w)?;
            let window = view.window()?;
            Some((view, window))
        }).ok()? else {
            let _ = win.update(cx, |_, w, _| w.activate_window());
            return None;
        };
        let main = Self {
            frame: window.frame(),
            minimum: window.contentMinSize(),
            style: window.styleMask(),
            title: window.title(),
            view,
            window,
        };
        let window = &main.window;
        let mut area = window.screen().map_or(main.frame, |screen| screen.visibleFrame());
        let (x, y, width, height) = centered(area.size.width, area.size.height, 1.);
        area.origin.x += x;
        area.origin.y += y;
        area.size = NSSize::new(width, height);
        window.setContentMinSize(NSSize::default());
        window.setStyleMask(NSWindowStyleMask::Borderless);
        window.setFrame_display(area, false);
        if focus { window.makeKeyAndOrderFront(None); } else { window.orderFront(None); }
        window.makeFirstResponder(Some(&main.view));
        Some(main)
    }

    pub(crate) fn restore(self) {
        // AppKit can drop both key status and the responder when rebuilding the titlebar.
        let was_key = self.window.isVisible() && self.window.isKeyWindow();
        self.window.setStyleMask(self.style);
        crate::titlebar::configure_mac(&self.window);
        self.window.setTitle(&self.title);
        self.window.setContentMinSize(self.minimum);
        self.window.setFrame_display(self.frame, false);
        if was_key { self.window.makeKeyWindow(); }
        self.window.makeFirstResponder(Some(&self.view));
    }
}
