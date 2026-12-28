//! Keep GPUI's HWND, renderer and input handlers while the library opens.
//! Frame changes can synchronously send WM_SIZE, so run them outside GPUI updates.
use super::{AsyncApp, Desk, RADIUS, WIDTH, Window, WindowHandle, centered};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::{
        Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute},
        Gdi::{CreateRoundRectRgn, DeleteObject, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST,
            MONITORINFO, MonitorFromWindow, SetWindowRgn},
    },
    UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongW, GetWindowRect, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOZORDER, SetWindowLongW, SetWindowPos, WS_OVERLAPPEDWINDOW, WS_POPUP},
};

pub(crate) fn handle(w: &Window) -> Option<HWND> {
    let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(w).ok()?.as_raw() else { return None; };
    Some(handle.hwnd.get() as HWND)
}

fn cloak(hwnd: HWND, hidden: bool) {
    let value = i32::from(hidden);
    // SAFETY: DWM reads a BOOL from the stack for the duration of this call.
    unsafe {
        DwmSetWindowAttribute(hwnd, DWMWA_CLOAK as u32, (&raw const value).cast(), size_of::<i32>() as u32);
    }
}

const FRAME: u32 = WS_OVERLAPPEDWINDOW | WS_POPUP;
const POSITION: u32 = SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOZORDER;

pub(crate) struct MainFrame {
    hwnd: HWND,
    rect: RECT,
    style: u32,
}

impl MainFrame {
    pub(crate) fn cloak(w: &Window) {
        if let Some(hwnd) = handle(w) { cloak(hwnd, true); }
    }

    pub(crate) fn show_splash(win: WindowHandle<Desk>, _focus: bool, cx: &mut AsyncApp) -> Option<Self> {
        let (hwnd, scale) = win.update(cx, |_, w, _| Some((handle(w)?, f64::from(w.scale_factor())))).ok()??;
        let main = Self::resize(hwnd, scale);
        cloak(hwnd, false);
        main
    }

    fn resize(hwnd: HWND, scale: f64) -> Option<Self> {
        let mut rect = RECT::default();
        let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: The main window is live on its owning thread. The monitor work
        // area and window rectangle are both in physical desktop coordinates.
        unsafe {
            let display = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if GetWindowRect(hwnd, &mut rect) == 0 || GetMonitorInfoW(display, &mut monitor) == 0 {
                return None;
            }
            let area = monitor.rcWork;
            let (x, y, width, height) = centered(
                f64::from(area.right - area.left), f64::from(area.bottom - area.top), scale,
            );
            let (width, height) = (width as i32, height as i32);
            let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
            let main = Self { hwnd, rect, style };
            let borderless = (style & !FRAME) | WS_POPUP;
            if SetWindowLongW(hwnd, GWL_STYLE, borderless as i32) == 0 { return None; }
            if SetWindowPos(hwnd, null_mut(), area.left + x as i32, area.top + y as i32, width, height, POSITION) == 0 {
                main.restore();
                return None;
            }
            // The non-composited swap chain ignores alpha. Clip its corners too.
            let diameter = (2. * RADIUS * width as f32 / WIDTH).round() as i32;
            let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, diameter, diameter);
            if !region.is_null() && SetWindowRgn(hwnd, region, 1) == 0 {
                // USER32 takes ownership only when SetWindowRgn succeeds.
                DeleteObject(region);
            }
            Some(main)
        }
    }

    pub(crate) fn restore(self) {
        let Self { hwnd, rect, style } = self;
        // SAFETY: Called after a successful update of this same live window.
        // Preserve any visibility changes since launch, including hide-to-tray.
        unsafe {
            let current = GetWindowLongW(hwnd, GWL_STYLE) as u32;
            SetWindowLongW(hwnd, GWL_STYLE, ((current & !FRAME) | (style & FRAME)) as i32);
            SetWindowPos(hwnd, null_mut(), rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top, POSITION);
            SetWindowRgn(hwnd, null_mut(), 1);
        }
    }
}
