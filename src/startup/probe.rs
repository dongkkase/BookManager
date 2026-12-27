//! Hold the actual library result across several GPUI frames.
use super::*;

#[cfg(target_os="macos")]
fn check_window(w: &Window, loading: bool) {
    use objc2::rc::Retained;
    use objc2_app_kit::NSWindowStyleMask;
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
        assert!(native.styleMask().contains(NSWindowStyleMask::Titled | NSWindowStyleMask::Resizable));
        assert_eq!(native.title().to_string(), "BookManager");
        assert_eq!(native.contentMinSize(), objc2_foundation::NSSize::new(790., 570.));
    }
}

#[cfg(windows)]
fn check_window(w: &Window, loading: bool) {
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{COMPLEXREGION, GetMonitorInfoW, GetWindowRgnBox, MONITOR_DEFAULTTONEAREST,
            MONITORINFO, MonitorFromWindow},
        UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongW, GetWindowRect, IsWindowVisible, WS_CAPTION,
            WS_POPUP, WS_THICKFRAME},
    };
    let hwnd = windows::handle(w).unwrap();
    let mut rect = RECT::default();
    // SAFETY: The probe only reads the live window on GPUI's foreground thread.
    let (visible, style, region) = unsafe {
        (IsWindowVisible(hwnd), GetWindowLongW(hwnd, GWL_STYLE) as u32, GetWindowRgnBox(hwnd, &mut rect))
    };
    assert_ne!(visible, 0);
    let frame = WS_CAPTION | WS_THICKFRAME;
    if loading {
        assert_eq!(style & (frame | WS_POPUP), WS_POPUP);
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
        assert_eq!(w.viewport_size(), _main_size);
    }).unwrap();
    report(win,cx,"visible");
    cx.update(|cx|cx.quit());
}
