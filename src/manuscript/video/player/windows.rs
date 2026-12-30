//! WebView2 runs on GPUI's OLE UI thread. Environment and controller creation
//! are asynchronous so switching chapters never waits for a browser process.
use super::{Bounds, ORIGIN, Pixels, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{cell::{Cell, OnceCell}, rc::Rc, time::Instant};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{Foundation::{HWND, RECT, E_FAIL}, UI::{Shell::SHCreateMemStream, WindowsAndMessaging::*}},
    core::{HSTRING, Interface, PWSTR, Result, w},
};

#[cfg(target_env = "gnu")]
mod loader;

struct Host {
    clip: HWND,
    controller: OnceCell<ICoreWebView2Controller>,
    failed: Cell<bool>,
    started: Instant,
    rects: Cell<Option<(RECT, RECT)>>,
}

pub(super) struct Surface(Rc<Host>);

fn configure(environment: &ICoreWebView2Environment, controller: &ICoreWebView2Controller, html: &str) -> Result<()> {
    // SAFETY: The controller, environment and all callbacks are used only on
    // the creating STA. No browser messages or host objects are exposed.
    unsafe {
        controller.SetIsVisible(false)?;
        let web = controller.CoreWebView2()?;
        let settings = web.Settings()?;
        settings.SetAreHostObjectsAllowed(false)?;
        settings.SetIsWebMessageEnabled(false)?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        settings.SetAreDefaultScriptDialogsEnabled(false)?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetIsStatusBarEnabled(false)?;
        settings.SetIsZoomControlEnabled(false)?;

        let mut token = 0;
        web.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(|_, e| {
            if let Some(e) = e { e.SetHandled(true)?; }
            Ok(())
        })), &mut token)?;
        web.add_PermissionRequested(&PermissionRequestedEventHandler::create(Box::new(|_, e| {
            if let Some(e) = e { e.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?; }
            Ok(())
        })), &mut token)?;
        web.cast::<ICoreWebView2_4>()?.add_DownloadStarting(&DownloadStartingEventHandler::create(Box::new(|_, e| {
            if let Some(e) = e { e.SetCancel(true)?; }
            Ok(())
        })), &mut token)?;
        let opened = Cell::new(false);
        web.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, e| {
            if let Some(e) = e {
                let mut uri = PWSTR::null();
                e.Uri(&mut uri)?;
                let requested = take_pwstr(uri);
                e.SetCancel(requested != ORIGIN || opened.replace(true))?;
            }
            Ok(())
        })), &mut token)?;

        // Serve the wrapper from memory. Only its sandboxed frame uses the network.
        let origin = HSTRING::from(ORIGIN);
        let stream = SHCreateMemStream(Some(html.as_bytes())).ok_or(E_FAIL)?;
        let response = environment.CreateWebResourceResponse(&stream, 200, w!("OK"),
            w!("Content-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\n"))?;
        web.AddWebResourceRequestedFilter(&origin, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT)?;
        web.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move |_, e| {
            if let Some(e) = e { e.SetResponse(&response)?; }
            Ok(())
        })), &mut token)?;
        web.Navigate(&origin)
    }
}

fn controller(host: &Rc<Host>, environment: ICoreWebView2Environment, html: String) -> Result<()> {
    let weak = Rc::downgrade(host);
    let api = environment.cast::<ICoreWebView2Environment10>()?;
    let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |status, created| {
        let Some(control) = created else {
            if let Some(host) = weak.upgrade() { host.failed.set(true); }
            return Ok(());
        };
        if let Some(host) = weak.upgrade() {
            if status.is_ok() && configure(&environment, &control, &html).is_ok() {
                let _ = host.controller.set(control);
                return Ok(());
            }
            host.failed.set(true);
        }
        // SAFETY: Late or failed controller creation on the same STA.
        unsafe { control.Close() }
    }));
    // SAFETY: A live child HWND and a private, non-persistent browser session.
    unsafe {
        let options = api.CreateCoreWebView2ControllerOptions()?;
        options.SetIsInPrivateModeEnabled(true)?;
        api.CreateCoreWebView2ControllerWithOptions(host.clip, &options, &done)
    }
}

impl Surface {
    pub(super) fn new(w: &Window, html: &str) -> Option<Self> {
        let RawWindowHandle::Win32(raw) = HasWindowHandle::window_handle(w).ok()?.as_raw() else { return None; };
        let parent = HWND(raw.hwnd.get() as *mut _);
        let profile = crate::profile::root().join("media").join("profile");
        crate::profile::ensure_private(&profile).ok()?;
        let profile = HSTRING::from(profile.as_os_str());
        // SAFETY: The UI thread owns the parent HWND. Only the visible portion
        // of the player is exposed by this initially hidden clipping child.
        let clip = unsafe {
            CreateWindowExW(WS_EX_NOPARENTNOTIFY, w!("STATIC"), None, WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                0, 0, 0, 0, Some(parent), None, None, None).ok()?
        };
        let host = Rc::new(Host { clip, controller: OnceCell::new(), failed: Cell::new(false),
            started: Instant::now(), rects: Cell::new(None) });
        let weak = Rc::downgrade(&host);
        let content = html.to_owned();
        let done = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |status, created| {
            let Some(host) = weak.upgrade() else { return Ok(()); };
            if status.is_err() || created.is_none_or(|env| controller(&host, env, content).is_err()) {
                host.failed.set(true);
            }
            Ok(())
        }));
        #[cfg(target_env = "gnu")]
        loader::start(&profile, &done)?;
        #[cfg(not(target_env = "gnu"))]
        // SAFETY: MSVC links Microsoft's static loader. WebView2 retains the callback.
        unsafe { CreateCoreWebView2EnvironmentWithOptions(
                windows::core::PCWSTR::null(), &profile, None::<&ICoreWebView2EnvironmentOptions>, &done,
            ).ok()?; }
        Some(Self(host))
    }

    pub(super) fn ready(&self, w: &Window) -> bool {
        if self.0.failed.get() { return false; }
        if self.0.controller.get().is_none() {
            if self.0.started.elapsed().as_secs() >= 15 { return false; }
            w.request_animation_frame();
        }
        true
    }

    pub(super) fn hide(&self) {
        if self.0.rects.take().is_none() { return; }
        // SAFETY: Both objects belong to this surface on the UI thread.
        unsafe {
            if let Some(c) = self.0.controller.get() { let _ = c.SetIsVisible(false); }
            let _ = ShowWindow(self.0.clip, SW_HIDE);
        }
    }

    pub(super) fn place(&self, full: Bounds<Pixels>, visible: Bounds<Pixels>, w: &Window) {
        let Some(control) = self.0.controller.get() else { return; };
        let px = |n: Pixels| (f32::from(n) * w.scale_factor()).round() as i32;
        let outer = RECT { left: px(visible.left()), top: px(visible.top()), right: px(visible.right()), bottom: px(visible.bottom()) };
        let inner = RECT { left: px(full.left()) - outer.left, top: px(full.top()) - outer.top,
            right: px(full.right()) - outer.left, bottom: px(full.bottom()) - outer.top };
        if self.0.rects.replace(Some((outer, inner))) == Some((outer, inner)) { return; }
        // SAFETY: Use device pixels relative to the parent and clipped child,
        // respectively. Moving the surface must never steal keyboard focus.
        let result = unsafe {
            SetWindowPos(self.0.clip, None, outer.left, outer.top, outer.right - outer.left, outer.bottom - outer.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOZORDER)
                .and_then(|_| control.SetBounds(inner))
                .and_then(|_| control.NotifyParentWindowPositionChanged())
                .and_then(|_| control.SetIsVisible(true))
        };
        if result.is_err() { self.0.failed.set(true); w.request_animation_frame(); }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        // SAFETY: Close the controller on its apartment before releasing its HWND.
        unsafe {
            if let Some(control) = self.controller.take() { let _ = control.Close(); }
            let _ = DestroyWindow(self.clip);
        }
    }
}
