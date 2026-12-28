//! Windows asks for a hit target before delivering the corresponding mouse
//! move. GPUI 0.3 consults its previous hover, which can be a different button.
use super::{BUTTON, HEIGHT};
use gpui::WindowControlArea::{self, *};

fn target(width: i32, x: i32, y: i32, dpi: u32) -> Option<WindowControlArea> {
    let scale = dpi as f32 / 96.;
    if !(0..width).contains(&x) || !(0..(HEIGHT * scale).round() as i32).contains(&y) {
        return None;
    }
    // Round each edge, not each button width, at fractional display scales.
    let left = |n: f32| (width as f32 - n * BUTTON * scale).round() as i32;
    Some(if x >= left(1.) { Close }
        else if x >= left(2.) { Max }
        else if x >= left(3.) { Min }
        else { Drag })
}

#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    UI::{
        HiDpi::GetDpiForWindow,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{DefWindowProcW, GWL_STYLE, GetClientRect, GetWindowLongW, HTCAPTION, HTCLIENT,
            HTCLOSE, HTMAXBUTTON, HTMINBUTTON, WM_NCDESTROY, WM_NCHITTEST, WS_MAXIMIZEBOX},
    },
};

#[cfg(windows)]
pub(super) fn install(hwnd: HWND) {
    // SAFETY: The window is live on its UI thread. No Rust pointer is retained.
    // GPUI's original control areas remain available if subclassing fails.
    unsafe { SetWindowSubclass(hwnd, Some(hit_test), 1, 0); }
}

#[cfg(windows)]
unsafe extern "system" fn hit_test(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, id: usize, _: usize) -> LRESULT {
    // SAFETY: The live window and message belong to this thread. Preserve the
    // native resize borders, mouse tracking, double-click and system commands.
    unsafe {
        if msg == WM_NCDESTROY { RemoveWindowSubclass(hwnd, Some(hit_test), id); }
        let original = DefSubclassProc(hwnd, msg, wp, lp);
        if msg != WM_NCHITTEST || !matches!(original as u32, HTCLIENT | HTCAPTION | HTMINBUTTON | HTMAXBUTTON | HTCLOSE) {
            return original;
        }
        // The splash and GPUI full-screen windows have no caption buttons.
        if GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_MAXIMIZEBOX == 0 { return original; }
        let mut p = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
        let mut client = RECT::default();
        if ScreenToClient(hwnd, &mut p) == 0 || GetClientRect(hwnd, &mut client) == 0 {
            return original;
        }
        // A stale caption hit must not replace the side or bottom resize border.
        if !(0..client.right).contains(&p.x) || !(0..client.bottom).contains(&p.y) {
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        let dpi = GetDpiForWindow(hwnd);
        if dpi == 0 { return original; }
        let area = match target(client.right, p.x, p.y, dpi) {
            Some(Drag) => HTCAPTION,
            Some(Min) => HTMINBUTTON,
            Some(Max) => HTMAXBUTTON,
            Some(Close) => HTCLOSE,
            None => HTCLIENT,
        };
        area as LRESULT
    }
}

#[test]
fn caption_targets_follow_the_current_point_at_each_scale() {
    for dpi in [96, 120, 144, 168, 192] {
        let scale = |p: f32| (p * dpi as f32 / 96.).round() as i32;
        let width = scale(1280.);
        for (x, expected) in [(128., Drag), (640., Drag), (1165., Min), (1211., Max), (1257., Close)] {
            assert_eq!(target(width, scale(x), scale(16.), dpi), Some(expected));
        }
        for (x, before, after) in [(1142., Drag, Min), (1188., Min, Max), (1234., Max, Close)] {
            assert_eq!(target(width, scale(x) - 1, scale(16.), dpi), Some(before));
            assert_eq!(target(width, scale(x), scale(16.), dpi), Some(after));
        }
        assert_eq!(target(width, scale(1211.), scale(32.), dpi), None);
        assert_eq!(target(width, scale(1211.), scale(32.) - 1, dpi), Some(Max));
        assert_eq!(target(width, scale(640.), -1, dpi), None);
        assert_eq!(target(width, width, scale(16.), dpi), None);
        assert_eq!(target(width, -1, scale(16.), dpi), None);
    }
}
