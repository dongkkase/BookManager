//! Hold the actual library result across several GPUI frames.
use super::*;

#[cfg(target_os="macos")]
fn check_window(w: &Window, loading: bool) {
    use objc2::rc::Retained;
    use objc2_app_kit::{NSWindowButton, NSWindowStyleMask, NSWindowTitleVisibility};
    let view = macos::native_view(w).unwrap();
    let native = view.window().unwrap();
    assert!(native.isVisible());
    assert_eq!(native.isOpaque(), !loading);
    let responder = native.firstResponder().expect("GPUI keyboard focus");
    assert_eq!(Retained::as_ptr(&responder), Retained::as_ptr(&view).cast());
    if loading {
        assert_eq!(native.styleMask(), NSWindowStyleMask::Borderless);
        let area = native.screen().unwrap().visibleFrame();
        let (x, y, width, height) = centered(area.size.width, area.size.height, 1.);
        assert_eq!(native.frame().origin.x, area.origin.x + x);
        assert_eq!(native.frame().origin.y, area.origin.y + y);
        assert_eq!(w.bounds().size, size(px(width as f32), px(height as f32)));
        assert_eq!(w.viewport_size(), w.bounds().size);
    } else {
        assert!(native.styleMask().contains(NSWindowStyleMask::Titled | NSWindowStyleMask::Resizable
            | NSWindowStyleMask::FullSizeContentView | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable));
        assert!(native.titlebarAppearsTransparent());
        assert_eq!(native.titleVisibility(), NSWindowTitleVisibility::Hidden);
        let mut right = 0.;
        for kind in [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton] {
            let button = native.standardWindowButton(kind).expect("traffic light after splash");
            assert!(!button.isHiddenOrHasHiddenAncestor());
            let rect = button.convertRect_toView(button.bounds(), None);
            let y = native.frame().size.height - rect.origin.y - rect.size.height / 2.;
            assert!(rect.origin.x > right && rect.origin.x < 88., "{kind:?} {rect:?}");
            assert!((y - f64::from(crate::titlebar::HEIGHT) / 2.).abs() <= 2., "{kind:?} at {y}");
            right = rect.origin.x + rect.size.width;
            if kind == NSWindowButton::ZoomButton {
                assert_eq!(button.action(), Some(objc2::sel!(zoom:)));
            }
        }
        assert_eq!(native.title().to_string(), "BookManager");
        assert_eq!(native.contentMinSize(), objc2_foundation::NSSize::new(1280., 720. + f64::from(crate::titlebar::HEIGHT)));
    }
}

#[cfg(windows)]
fn check_window(w: &Window, loading: bool) {
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{COMPLEXREGION, GetMonitorInfoW, GetWindowRgnBox, MONITOR_DEFAULTTONEAREST,
            MONITORINFO, MonitorFromWindow},
        UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongW, GetWindowRect, IsWindowVisible, WS_CAPTION,
            WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME},
    };
    let hwnd = windows::handle(w).unwrap();
    let mut rect = RECT::default();
    // SAFETY: The probe only reads the live window on GPUI's foreground thread.
    let (visible, style, region) = unsafe {
        (IsWindowVisible(hwnd), GetWindowLongW(hwnd, GWL_STYLE) as u32, GetWindowRgnBox(hwnd, &mut rect))
    };
    assert_ne!(visible, 0);
    let frame = WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_THICKFRAME;
    if loading {
        assert_eq!(style & (frame | WS_POPUP | WS_CAPTION), WS_POPUP);
        assert_eq!(region, COMPLEXREGION);
        let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: Both structures receive a copy of the current desktop coordinates.
        unsafe {
            assert_ne!(GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut monitor), 0);
            assert_ne!(GetWindowRect(hwnd, &mut rect), 0);
        }
        let area = monitor.rcWork;
        let scale = f64::from(w.scale_factor());
        let (x, y, width, height) = centered(
            f64::from(area.right - area.left), f64::from(area.bottom - area.top), scale,
        );
        assert_eq!((rect.left, rect.top), (area.left + x as i32, area.top + y as i32));
        assert_eq!((rect.right - rect.left, rect.bottom - rect.top), (width as i32, height as i32));
        assert!((f32::from(w.viewport_size().width) - (width / scale) as f32).abs() < 1.);
        assert!((f32::from(w.viewport_size().height) - (height / scale) as f32).abs() < 1.);
    } else {
        assert_eq!(style & (frame | WS_POPUP), frame);
        assert_ne!(region, COMPLEXREGION);
        assert!(w.viewport_size().width > px(WIDTH) && w.viewport_size().height > px(HEIGHT));
    }
}

#[cfg(target_os = "macos")]
async fn check_caption_zoom(win: WindowHandle<Desk>, cx: &mut AsyncApp) {
    let window = win.update(cx, |_, w, _| macos::native_view(w).unwrap().window().unwrap()).unwrap();
    let original = window.frame();
    let available = window.screen().unwrap().visibleFrame();
    // A small display may leave no room to zoom the fixture.
    if window.isZoomed() || original.size.width >= available.size.width || original.size.height >= available.size.height {
        return;
    }
    for zoom in [true, false] {
        cx.update_window(win.into(), |_, w, cx| {
            w.draw(cx).clear(cx);
            // Exercise the label and the lower part of the blank strip.
            // Probe windows ignore hardware clicks. Dispatch only the second
            // press so no real mouse drag is started on the user's desktop.
            let x = w.viewport_size().width / if zoom { 2. } else { 4. };
            let position = point(x, px(if zoom { 16. } else { 28. }));
            let button = MouseButton::Left;
            let modifiers = Modifiers::default();
            w.simulate_mouse_move(position, cx);
            w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                position, button, modifiers, click_count: 2, first_mouse: false,
            }), cx);
            w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                position, button, modifiers, click_count: 2,
            }), cx);
        }).unwrap();
        for _ in 0..50 {
            cx.background_executor().timer(Duration::from_millis(40)).await;
            if window.isZoomed() == zoom && (window.frame() != original) == zoom { break; }
        }
        assert_eq!(window.isZoomed(), zoom);
        assert_eq!(window.frame() != original, zoom);
    }
}

#[cfg(windows)]
fn check_caption_targets(win: WindowHandle<Desk>, cx: &mut AsyncApp) {
    use windows_sys::Win32::{
        Foundation::{POINT, RECT},
        Graphics::Gdi::ClientToScreen,
        UI::WindowsAndMessaging::{GetClientRect, GetWindowRect, HTCAPTION, HTCLIENT, HTCLOSE,
            HTMAXBUTTON, HTMINBUTTON, HTTOP, IsZoomed, SendMessageW, WM_NCHITTEST, WM_NCLBUTTONDBLCLK},
    };
    let (hwnd, scale) = cx.update_window(win.into(), |_, w, cx| {
        // Start outside the caption. The OS queries the next point before mouse move.
        w.simulate_mouse_move(point(px(150.), px(50.)), cx);
        (windows::handle(w).unwrap(), w.scale_factor())
    }).unwrap();
    // SAFETY: Send only to the live test window on its UI thread, outside
    // win.update since hit testing and resizing call back into GPUI.
    unsafe {
        let bounds = || {
            let mut r = RECT::default();
            assert_ne!(GetWindowRect(hwnd, &mut r), 0);
            (r.left, r.top, r.right, r.bottom)
        };
        let check = |x: f32, y: f32, expected: u32| {
            let mut p = POINT { x: (x * scale).round() as i32, y: (y * scale).round() as i32 };
            assert_ne!(ClientToScreen(hwnd, &mut p), 0);
            let coords = ((p.x & 0xffff) | (p.y << 16)) as isize;
            let hit = SendMessageW(hwnd, WM_NCHITTEST, 0, coords) as u32;
            assert_eq!(hit, expected, "caption hit at {x}, {y}");
            coords
        };
        let original = bounds();
        let was_maximized = IsZoomed(hwnd) != 0;
        for maximized in [was_maximized, !was_maximized] {
            let mut client = RECT::default();
            assert_ne!(GetClientRect(hwnd, &mut client), 0);
            let width = client.right as f32 / scale;
            check(width - 69., 16., HTMAXBUTTON);
            check(width - 115., 16., HTMINBUTTON);
            check(width - 23., 16., HTCLOSE);
            if !maximized { check(width / 2., 1., HTTOP); }
            cx.update_window(win.into(), |_, w, cx| w.simulate_mouse_move(point(px(width - 69.), px(16.)), cx)).unwrap();
            check(width / 2., 50., HTCLIENT);
            check(width / 4., 16., HTCAPTION);
            let title = check(width / 2., 16., HTCAPTION);
            SendMessageW(hwnd, WM_NCLBUTTONDBLCLK, HTCAPTION as usize, title);
            assert_eq!(IsZoomed(hwnd) != 0, !maximized);
        }
        assert_eq!(bounds(), original);
    }
}

fn report(win:WindowHandle<Desk>,cx:&mut AsyncApp,phase:&str) {
    let count=cx.update(|cx|cx.windows().len());
    win.update(cx,|desk,_,cx|{
        let mode = if cfg!(windows) { TextRenderingMode::Grayscale } else { TextRenderingMode::PlatformDefault };
        assert_eq!(cx.text_rendering_mode(), mode, "text rendering during {phase}");
        println!("STARTUP {phase} {} {} {} {} {} {} {} {}",desk.startup_stage(),count,desk.pending,
            desk.menu==Menu::None,interface::current(),interface::scale(),cx.global::<settings::Motion>().reduced(cx),graphics::using_cpu());
    }).unwrap();
}

#[cfg(any(target_os = "macos", windows))]
fn sample(image: &image::RgbaImage, x: f32, y: f32, color: u32) {
    let (width, height) = image.dimensions();
    let pixel = image.get_pixel((x * width as f32 / WIDTH) as u32, (y * height as f32 / HEIGHT) as u32);
    let [_, r, g, b] = color.to_be_bytes();
    assert!(pixel.0.into_iter().zip([r, g, b, 255]).all(|(a, b)| a.abs_diff(b) <= 2),
        "startup pixel {x}, {y} was {pixel:?}");
}

pub(crate) async fn wait_for_splash(win:WindowHandle<Desk>,cx:&mut AsyncApp) {
    cx.background_executor().timer(Duration::from_millis(260)).await;
    report(win,cx,"loading");
    #[cfg(any(target_os = "macos", windows))]
    win.update(cx, |desk, w, _| {
        check_window(w, true);
        let splash = desk.splash.as_ref().unwrap();
        assert!(splash.artwork.is_some());
        let image = w.render_to_image().expect("startup frame");
        let (width, height) = image.dimensions();
        for x in [0, width - 1] {
            for y in [0, height - 1] {
                assert_eq!(image.get_pixel(x, y)[3], 0, "startup corner {x}, {y}");
            }
        }
        sample(&image, 35., 20., PAPER);
        sample(&image, 59., 66., 0x272421);
        sample(&image, 48., 84., 0xd04b26);
        // The demo has no measured import or database scan.
        sample(&image, 350., 325., PAPER);
    }).unwrap();
    #[cfg(any(target_os = "macos", windows))]
    for (progress, edge) in [
        (Progress::Copying { done: 1024, total: 4096 }, 194.),
        (Progress::Books { done: 7500, total: 10000, live: true }, 506.),
    ] {
        win.update(cx, |desk, _, cx| {
            desk.splash.as_mut().unwrap().progress = progress;
            cx.notify();
        }).unwrap();
        cx.update_window(win.into(), |_, w, cx| {
            w.draw(cx).clear(cx);
            let image = w.render_to_image().expect("startup progress");
            sample(&image, edge - 8., 325., ORANGE);
            sample(&image, edge + 8., 325., RULE);
            if let Some(dir) = std::env::var_os("BM_GPUI_PICTURES") {
                image.save(PathBuf::from(dir).join("startup.png")).expect("write startup frame");
            }
        }).unwrap();
    }
}

pub(crate) async fn finish(win:WindowHandle<Desk>,_main_size:Size<Pixels>,cx:&mut AsyncApp) {
    report(win,cx,"loaded");
    for _ in 0..30 {
        cx.background_executor().timer(Duration::from_millis(50)).await;
        if win.update(cx,|s,_,_|s.startup_stage()!=3).unwrap() {break;}
    }
    #[cfg(any(target_os = "macos", windows))]
    win.update(cx, |_, w, _| {
        check_window(w, false);
        #[cfg(target_os="macos")]
        assert_eq!(crate::titlebar::viewport(w), _main_size);
    }).unwrap();
    #[cfg(target_os = "macos")]
    check_caption_zoom(win, cx).await;
    #[cfg(windows)]
    check_caption_targets(win, cx);
    report(win,cx,"visible");
    cx.update(|cx|cx.quit());
}
