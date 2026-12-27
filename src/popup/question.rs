//! App-modal questions use the same negative default as the original desktop
//! dialog. A cancelled response or a closed window can never mean "Yes".
use crate::interface;
use gpui::{App,Window};

#[cfg(target_os="macos")]
pub(crate) fn yes_no(w:&mut Window,_title:&str,message:&str,_cx:&mut App)->Option<impl Future<Output=bool>+use<>> {
    use objc2::{MainThreadMarker,rc::Retained,runtime::AnyObject};
    use objc2_app_kit::{NSAlert,NSAlertFirstButtonReturn,NSEvent,NSEventMask,NSView};
    use std::ptr::{self,NonNull};
    use objc2_foundation::NSString;
    use raw_window_handle::{HasWindowHandle,RawWindowHandle};

    struct SheetKeys(Retained<AnyObject>);
    impl Drop for SheetKeys {
        fn drop(&mut self) {
            // SAFETY: This token came from AppKit and is removed exactly once,
            // including when the foreground task is cancelled.
            unsafe {NSEvent::removeMonitor(&self.0);}
        }
    }

    let main=MainThreadMarker::new()?;
    let RawWindowHandle::AppKit(handle)=HasWindowHandle::window_handle(w).ok()?.as_raw() else {return None;};
    // SAFETY: The view is borrowed only while GPUI's live window is borrowed
    // on the main thread. The async task retains the parent, not this pointer.
    let parent=unsafe {handle.ns_view.cast::<NSView>().as_ref()}.window()?;
    let message=NSString::from_str(message);
    let yes=NSString::from_str(interface::tr("예"));
    let no=NSString::from_str(interface::tr("아니오"));
    Some(async move {
        // Present outside the GPUI update. AppKit can synchronously dispatch
        // focus and resize events when it attaches a sheet.
        if parent.attachedSheet().is_some() || !parent.isVisible() {return false;}
        let alert=NSAlert::new(main);
        alert.setMessageText(&message);
        let accept=alert.addButtonWithTitle(&yes);
        let cancel=alert.addButtonWithTitle(&no);
        // GPUI's stock prompt focuses the last non-cancel button for Space.
        // Here Space, Return and Escape must all decline on the initial focus.
        let sheet=alert.window();
        accept.setKeyEquivalent(&NSString::from_str(""));
        cancel.setKeyEquivalent(&NSString::from_str("\r"));
        sheet.setInitialFirstResponder(Some(&cancel));
        // Changing the default button's key equivalent to Escape would clear
        // Return. Limit the extra handling to this sheet while it is open.
        let keys=block2::RcBlock::new(move|pointer:NonNull<NSEvent>|{
            // SAFETY: AppKit owns the key-down event during this callback.
            let event=unsafe {pointer.as_ref()};
            if event.windowNumber()!=sheet.windowNumber() {return pointer.as_ptr();}
            let code=event.keyCode();
            let on_yes=sheet.firstResponder().is_some_and(|view|ptr::eq(&*view,Retained::as_ptr(&accept).cast()));
            if code==53 || (matches!(code,36|49|76) && !on_yes) {
                if !event.isARepeat() {
                    // SAFETY: Activate this alert's own decline button on the
                    // main thread, just as if the user had clicked it.
                    unsafe {cancel.performClick(None);}
                }
                return ptr::null_mut();
            }
            pointer.as_ptr()
        });
        // SAFETY: The block returns only the unmodified event or null.
        let Some(_keys)=unsafe {NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown,&keys)}
            .map(SheetKeys) else {return false;};
        let (tx,rx)=async_channel::bounded(1);
        let handler=block2::RcBlock::new(move|response:isize|{
            let _=tx.try_send(response==NSAlertFirstButtonReturn);
        });
        alert.beginSheetModalForWindow_completionHandler(&parent,Some(&handler));
        rx.recv().await.unwrap_or(false)
    })
}

#[cfg(not(target_os="macos"))]
pub(crate) fn yes_no(w:&mut Window,title:&str,message:&str,cx:&mut App)->Option<impl Future<Output=bool>+use<>> {
    use gpui::{PromptButton,PromptLevel};
    let answers=[PromptButton::cancel(interface::tr("아니오")),PromptButton::ok(interface::tr("예"))];
    let result=w.prompt(PromptLevel::Info,title,Some(message),&answers,cx);
    Some(async move {result.await.ok()==Some(1)})
}
