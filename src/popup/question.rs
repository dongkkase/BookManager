//! App-modal questions use the same negative default as the original desktop
//! dialog. A cancelled response or a closed window can never mean "Yes".
use crate::interface;
use gpui::{App,Window};

pub(crate) fn yes_no(w:&mut Window,title:&str,message:&str,cx:&mut App)->Option<impl Future<Output=bool>+use<>> {
    question(w, title, message, None, ["아니오", "예"], cx)
}

pub(crate) fn question(w:&mut Window,title:&str,message:&str,detail:Option<&str>,buttons:[&str;2],cx:&mut App)->Option<impl Future<Output=bool>+use<>> {
    let result = choice(w, title, message, detail, &buttons, cx)?;
    Some(async move { result.await == 1 })
}

/// The first entry is always the default and cancel action.
#[cfg(target_os="macos")]
pub(crate) fn choice(w:&mut Window,_title:&str,message:&str,detail:Option<&str>,buttons:&[&str],_cx:&mut App)->Option<impl Future<Output=usize>+use<>> {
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
    let detail = detail.map(NSString::from_str);
    let (decline, choices) = buttons.split_first()?;
    let choices = choices.iter().map(|s| NSString::from_str(interface::tr(s))).collect::<Vec<_>>();
    let no = NSString::from_str(interface::tr(decline));
    Some(async move {
        // Present outside the GPUI update. AppKit can synchronously dispatch
        // focus and resize events when it attaches a sheet.
        if parent.attachedSheet().is_some() || !parent.isVisible() {return 0;}
        let alert=NSAlert::new(main);
        alert.setMessageText(&message);
        if let Some(text) = detail { alert.setInformativeText(&text); }
        let actions = choices.iter().map(|s| alert.addButtonWithTitle(s)).collect::<Vec<_>>();
        let count = actions.len();
        let cancel=alert.addButtonWithTitle(&no);
        // GPUI's stock prompt focuses the last non-cancel button for Space.
        // Here Space, Return and Escape must all decline on the initial focus.
        let sheet=alert.window();
        for button in &actions { button.setKeyEquivalent(&NSString::from_str("")); }
        cancel.setKeyEquivalent(&NSString::from_str("\r"));
        sheet.setInitialFirstResponder(Some(&cancel));
        // Changing the default button's key equivalent to Escape would clear
        // Return. Limit the extra handling to this sheet while it is open.
        let keys=block2::RcBlock::new(move|pointer:NonNull<NSEvent>|{
            // SAFETY: AppKit owns the key-down event during this callback.
            let event=unsafe {pointer.as_ref()};
            if event.windowNumber()!=sheet.windowNumber() {return pointer.as_ptr();}
            let code=event.keyCode();
            let active = sheet.firstResponder().and_then(|view| actions.iter().position(|b| ptr::eq(&*view, Retained::as_ptr(b).cast())));
            if code==53 || matches!(code,36|49|76) {
                if !event.isARepeat() {
                    let selected = active.filter(|_| code != 53).map_or(&cancel, |i| &actions[i]);
                    // SAFETY: The button belongs to the sheet receiving this event on the main thread.
                    unsafe {selected.performClick(None);}
                }
                return ptr::null_mut();
            }
            pointer.as_ptr()
        });
        // SAFETY: The block returns only the unmodified event or null.
        let Some(_keys)=unsafe {NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown,&keys)}
            .map(SheetKeys) else {return 0;};
        let (tx,rx)=async_channel::bounded(1);
        let handler=block2::RcBlock::new(move|response:isize|{
            let index = usize::try_from(response - NSAlertFirstButtonReturn).ok().filter(|&i| i < count);
            let _=tx.try_send(index.map_or(0, |i| i + 1));
        });
        alert.beginSheetModalForWindow_completionHandler(&parent,Some(&handler));
        rx.recv().await.unwrap_or(0)
    })
}

#[cfg(not(target_os="macos"))]
pub(crate) fn choice(w:&mut Window,title:&str,message:&str,detail:Option<&str>,buttons:&[&str],cx:&mut App)->Option<impl Future<Output=usize>+use<>> {
    use gpui::{PromptButton,PromptLevel};
    let (cancel, actions) = buttons.split_first()?;
    let mut answers = vec![PromptButton::cancel(interface::tr(cancel).to_owned())];
    for (i, action) in actions.iter().enumerate() {
        let title = interface::tr(action).to_owned();
        answers.push(if i == 0 { PromptButton::ok(title) } else { PromptButton::new(title) });
    }
    let expanded = detail.map(|text| format!("{message}\n\n{text}"));
    let level = if detail.is_some() { PromptLevel::Warning } else { PromptLevel::Info };
    let result=w.prompt(level,title,Some(expanded.as_deref().unwrap_or(message)),&answers,cx);
    Some(async move {result.await.unwrap_or(0)})
}
