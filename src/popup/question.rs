//! Destructive questions start on Cancel. The scan mode chooser starts on the
//! first action. Closing a sheet or pressing Escape always returns zero.
use crate::interface;
use gpui::{App,Window};

pub(crate) fn yes_no(w:&mut Window,title:&str,message:&str,cx:&mut App)->Option<impl Future<Output=bool>+use<>> {
    question(w, title, message, None, ["아니오", "예"], cx)
}

pub(crate) fn question(w:&mut Window,title:&str,message:&str,detail:Option<&str>,buttons:[&str;2],cx:&mut App)->Option<impl Future<Output=bool>+use<>> {
    let result = choice(w, title, message, detail, &buttons, cx)?;
    Some(async move { result.await == 1 })
}

#[derive(Clone, Copy, PartialEq)]
enum Order {
    CancelDefault,
    PrimaryDefault,
    DenyFirst,
}

/// Device approval keeps the denial button first and treats every non-answer as denial.
pub(crate) fn approval(w: &mut Window, title: &str, message: &str, detail: &str, buttons: [&str; 2], cx: &mut App) -> Option<impl Future<Output=bool>+use<>> {
    let result = platform_choice(w, title, message, Some(detail), &buttons, Order::DenyFirst, cx)?;
    Some(async move { result.await == 1 })
}

/// Index zero always means cancel, regardless of the platform's button order.
pub(crate) fn choice(w:&mut Window,title:&str,message:&str,detail:Option<&str>,buttons:&[&str],cx:&mut App)->Option<impl Future<Output=usize>+use<>> {
    platform_choice(w,title,message,detail,buttons,Order::CancelDefault,cx)
}

pub(crate) fn primary_choice(w:&mut Window,title:&str,message:&str,buttons:&[&str],cx:&mut App)->Option<impl Future<Output=usize>+use<>> {
    platform_choice(w,title,message,None,buttons,Order::PrimaryDefault,cx)
}

#[cfg(target_os = "macos")]
pub(super) fn parent_window(w: &Window) -> Option<objc2::rc::Retained<objc2_app_kit::NSWindow>> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let RawWindowHandle::AppKit(handle) = HasWindowHandle::window_handle(w).ok()?.as_raw() else { return None; };
    // SAFETY: The view is borrowed only while GPUI's live window is borrowed
    // on the main thread. The async task retains the parent, not this pointer.
    unsafe { handle.ns_view.cast::<objc2_app_kit::NSView>().as_ref() }.window()
}

#[cfg(all(feature = "visual-checks", target_os = "macos"))]
pub(crate) fn sheet_attached(w: &Window) -> bool {
    parent_window(w).is_some_and(|parent| parent.attachedSheet().is_some())
}

#[cfg(target_os="macos")]
fn platform_choice(w:&mut Window,_title:&str,message:&str,detail:Option<&str>,buttons:&[&str],order:Order,_cx:&mut App)->Option<impl Future<Output=usize>+use<>> {
    use objc2::{MainThreadMarker,rc::Retained,runtime::AnyObject};
    use objc2_app_kit::{NSAlert,NSAlertFirstButtonReturn,NSEvent,NSEventMask,NSWindow};
    use std::ptr::{self,NonNull};
    use objc2_foundation::NSString;

    struct SheetKeys(Retained<AnyObject>);
    impl Drop for SheetKeys {
        fn drop(&mut self) {
            // SAFETY: This token came from AppKit and is removed exactly once,
            // including when the foreground task is cancelled.
            unsafe {NSEvent::removeMonitor(&self.0);}
        }
    }

    // A remote device can withdraw its request while AppKit is waiting.
    // A replacement sheet may already belong to a different request.
    struct PendingSheet<'a> {
        parent: &'a NSWindow,
        sheet: Retained<NSWindow>,
        waiting: bool,
    }
    impl Drop for PendingSheet<'_> {
        fn drop(&mut self) {
            if self.waiting && self.parent.attachedSheet().is_some_and(|s| ptr::eq(&*s, &*self.sheet)) {
                self.parent.endSheet_returnCode(&self.sheet, 0);
            }
        }
    }

    let primary = order == Order::PrimaryDefault;
    let deny_first = order == Order::DenyFirst;
    let main=MainThreadMarker::new()?;
    let parent = parent_window(w)?;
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
        let first = deny_first.then(|| alert.addButtonWithTitle(&no));
        let actions = choices.iter().map(|s| alert.addButtonWithTitle(s)).collect::<Vec<_>>();
        let count = actions.len();
        let cancel = first.unwrap_or_else(|| alert.addButtonWithTitle(&no));
        let sheet=alert.window();
        let initial=if primary {actions.first().unwrap_or(&cancel)} else {&cancel};
        for button in &actions { button.setKeyEquivalent(&NSString::from_str("")); }
        initial.setKeyEquivalent(&NSString::from_str("\r"));
        sheet.setInitialFirstResponder(Some(initial));
        // Changing the default button's key equivalent to Escape would clear
        // Return. Limit the extra handling to this sheet while it is open.
        let keys=block2::RcBlock::new(move|pointer:NonNull<NSEvent>|{
            // SAFETY: AppKit owns the key-down event during this callback.
            let event=unsafe {pointer.as_ref()};
            if event.windowNumber()!=sheet.windowNumber() {return pointer.as_ptr();}
            let code=event.keyCode();
            if code==53 || matches!(code,36|49|76) {
                if !event.isARepeat() {
                    let active=sheet.firstResponder().and_then(|view|actions.iter().chain([&cancel])
                        .find(|b|ptr::eq(&*view,Retained::as_ptr(b).cast())));
                    let initial=if primary {actions.first().unwrap_or(&cancel)} else {&cancel};
                    let selected=if code==53 {&cancel} else {active.unwrap_or(initial)};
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
            let answer = match usize::try_from(response - NSAlertFirstButtonReturn) {
                Ok(i) if deny_first && i <= count => i,
                Ok(i) if i < count => i + 1,
                _ => 0,
            };
            let _ = tx.try_send(answer);
        });
        alert.beginSheetModalForWindow_completionHandler(&parent,Some(&handler));
        let mut pending = PendingSheet { parent: &parent, sheet: alert.window(), waiting: true };
        let result = rx.recv().await.unwrap_or(0);
        pending.waiting = false;
        result
    })
}

#[cfg(not(target_os="macos"))]
fn platform_choice(w:&mut Window,title:&str,message:&str,detail:Option<&str>,buttons:&[&str],order:Order,cx:&mut App)->Option<impl Future<Output=usize>+use<>> {
    use gpui::{PromptButton,PromptLevel};
    let primary = order == Order::PrimaryDefault;
    let (cancel, actions) = buttons.split_first()?;
    let mut answers = vec![PromptButton::cancel(interface::tr(cancel).to_owned())];
    for (i, action) in actions.iter().enumerate() {
        let title = interface::tr(action).to_owned();
        answers.push(if i == 0 && order != Order::DenyFirst { PromptButton::ok(title) } else { PromptButton::new(title) });
    }
    // TaskDialog focuses its first button. Preserve the cancel role for Esc.
    if primary { answers.rotate_left(1); }
    let count=answers.len();
    let expanded = detail.map(|text| format!("{message}\n\n{text}"));
    let level = if detail.is_some() && order != Order::DenyFirst { PromptLevel::Warning } else { PromptLevel::Info };
    let result=w.prompt(level,title,Some(expanded.as_deref().unwrap_or(message)),&answers,cx);
    Some(async move {
        match result.await {
            Ok(i) if i<count => if primary { (i+1)%count } else { i },
            _=>0,
        }
    })
}
