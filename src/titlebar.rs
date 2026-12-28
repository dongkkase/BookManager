//! Keep saved sizes and document coordinates relative to the workspace. The
//! transparent system frame adds one caption to the GPUI surface, except in
//! full screen or while the borderless startup artwork is showing.
use gpui::{prelude::*, *};
use crate::style::{Colors, center, col, explain, mix, row};

#[cfg(any(windows, test))]
mod windows;

pub(crate) const HEIGHT: f32 = 32.;
pub(crate) const NAME: &str = "BookManager";
const CUSTOM: bool = cfg!(any(target_os = "macos", windows));
const BUTTON: f32 = 46.;

pub(crate) fn options(mut options: WindowOptions) -> WindowOptions {
    if !CUSTOM { return options; }
    // Our caption extends past AppKit's title area. Give the whole strip
    // one handler so AppKit doesn't also defer or replay the first click.
    #[cfg(target_os = "macos")]
    { options.app_owns_titlebar_drag = true; }
    options.titlebar = Some(TitlebarOptions {
        appears_transparent: true,
        traffic_light_position: Some(point(px(12.), px(9.))),
        ..Default::default()
    });
    // Maximized and fullscreen requests also carry the normal restore size.
    if let Some(WindowBounds::Windowed(bounds) | WindowBounds::Maximized(bounds) | WindowBounds::Fullscreen(bounds))
        = &mut options.window_bounds {
        bounds.size.height += px(HEIGHT);
    }
    if let Some(min) = &mut options.window_min_size {
        min.height += px(HEIGHT);
    }
    options
}

pub(crate) fn height(w: &Window) -> Pixels {
    if CUSTOM && !w.is_fullscreen() { px(HEIGHT) } else { px(0.) }
}

pub(crate) fn viewport(w: &Window) -> Size<Pixels> {
    let mut size = w.viewport_size();
    size.height = (size.height - height(w)).max(px(0.));
    size
}

impl crate::Desk {
    // Absolute children are local to the workspace. GPUI hit tests, scroll
    // bounds and anchored() targets use unmodified window coordinates.
    pub(crate) fn content_bounds(&self, mut bounds: Bounds<Pixels>) -> Bounds<Pixels> {
        bounds.origin.y -= self.titlebar;
        bounds
    }

    pub(crate) fn room_around(&self, button: Bounds<Pixels>) -> (Pixels, Pixels) {
        let local = self.content_bounds(button);
        (local.top(), px(self.height) - local.bottom())
    }

    pub(crate) fn popup_margin(&self, margin: f32) -> Edges<Pixels> {
        Edges { top: self.titlebar + px(margin), ..Edges::all(px(margin)) }
    }
}

pub(crate) fn init(w: &mut Window, title: &str) {
    w.set_window_title(title);
    #[cfg(windows)]
    if let Some(hwnd) = crate::startup::native_handle(w) {
        windows::install(hwnd);
    }
    #[cfg(target_os = "macos")]
    if let Some(window) = crate::startup::native_view(w).and_then(|view| view.window()) {
        configure_mac(&window);
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn configure_mac(window: &objc2_app_kit::NSWindow) {
    use objc2_app_kit::{NSWindowButton, NSWindowTitleVisibility};
    window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
    window.setTitlebarAppearsTransparent(true);
    // Keep AppKit's accessible traffic lights. Green zooms and restores the
    // window, independently of the viewer's full-screen command.
    if let Some(zoom) = window.standardWindowButton(NSWindowButton::ZoomButton) {
        // SAFETY: The owning window implements zoom:. performZoom: would
        // press this same button again, recursively dispatching its action.
        unsafe {
            zoom.setTarget(Some(window));
            zoom.setAction(Some(objc2::sel!(zoom:)));
        }
    }
}

pub(crate) fn frame(w: &Window, body: impl IntoElement) -> Div {
    if height(w) == px(0.) { return div().size_full().child(body); }
    let c = crate::style::frame_colors();
    let ink = if w.is_window_active() { c.ink } else { c.muted };
    let background = mix(c.panel, c.accent, if c.dark { 0.08 } else { 0.09 });
    // Give the caption identical clearances on both sides. The Windows drag
    // region and the three native hit targets must be disjoint.
    let controls = if cfg!(windows) { 3. * BUTTON } else { 0. };
    let margin = if cfg!(windows) { 8. } else { 88. };
    let caption = center().flex_1().h_full().pl(px(controls + margin)).pr(px(margin))
        .window_control_area(WindowControlArea::Drag)
        .child(div().min_w_0().truncate().font(crate::interface::ui_font(600.))
            .text_size(px(crate::interface::size(13.).min(17.))).line_height(px(20.))
            .text_color(rgb(ink)).child(NAME));
    #[cfg(target_os = "macos")]
    let caption = caption.on_mouse_down(MouseButton::Left, |event, w, _| {
        // AppKit needs the original mouse-down event to start a native drag.
        if event.click_count == 2 {
            w.zoom_window();
        } else {
            w.start_window_move();
        }
    });
    let bar = row().id("window-caption").role(gpui::Role::TitleBar).aria_label(NAME)
        .w_full().h(px(HEIGHT)).flex_none().bg(rgb(background))
        .border_b_1().border_color(rgb(c.line)).child(caption)
        .when(cfg!(windows), |bar| {
            let max = w.is_maximized();
            bar.child(button(WindowControlArea::Min, false, c, ink))
                .child(button(WindowControlArea::Max, max, c, ink))
                .child(button(WindowControlArea::Close, false, c, ink))
        });
    // The backdrop filter samples the whole window. Paint the title last,
    // with its shadow overlapping the workspace so GPUI preserves that order.
    col().size_full().relative().pt(px(HEIGHT))
        .child(div().relative().w_full().flex_1().min_h_0().overflow_hidden().child(body))
        .child(bar.absolute().top_0().left_0().shadow(crate::style::shadow(0x0000000a, 1., 2.)))
}

fn button(area: WindowControlArea, restore: bool, c: Colors, ink: u32) -> Stateful<Div> {
    use WindowControlArea::*;
    let (id, label) = match area {
        Min => ("window-min", "창 최소화"),
        Max => ("window-max", if restore { "창 크기 복원" } else { "창 최대화" }),
        Close => ("window-close", "창 닫기"),
        Drag => unreachable!(),
    };
    // GPUI routes non-client clicks to Windows (including Snap Layouts and
    // WM_CLOSE). An extra click handler would toggle maximize twice.
    let button = center().id(id).role(gpui::Role::Button).relative().flex_none().w(px(BUTTON)).h_full()
        .window_control_area(area).aria_label(crate::interface::tr(label).to_owned())
        .text_color(rgb(ink))
        .hover(move |s| if area == Close { s.bg(rgb(0xc42b1c)).text_color(rgb(0xffffff)) }
            else { s.bg(rgb(mix(c.panel, c.ink, 0.12))) })
        .active(move |s| if area == Close { s.bg(rgb(0xa52418)).text_color(rgb(0xffffff)) }
            else { s.bg(rgb(mix(c.panel, c.ink, 0.18))) })
        .child(canvas(|_, _, _| (), move |bounds, _, w, _| {
            let at = |x, y| bounds.origin + point(px(x), px(y));
            let mut shape = PathBuilder::stroke(px(1.));
            match area {
                Min => {
                    shape.move_to(at(0., 5.5));
                    shape.line_to(at(10., 5.5));
                }
                Max => {
                    let d = if restore { 2. } else { 0. };
                    shape.move_to(at(0.5, 0.5 + d));
                    shape.line_to(at(9.5 - d, 0.5 + d));
                    shape.line_to(at(9.5 - d, 9.5));
                    shape.line_to(at(0.5, 9.5));
                    shape.close();
                    if restore {
                        shape.move_to(at(2.5, 2.5));
                        shape.line_to(at(2.5, 0.5));
                        shape.line_to(at(9.5, 0.5));
                        shape.line_to(at(9.5, 7.5));
                        shape.line_to(at(7.5, 7.5));
                    }
                }
                Close => {
                    shape.move_to(at(0., 0.));
                    shape.line_to(at(10., 10.));
                    shape.move_to(at(10., 0.));
                    shape.line_to(at(0., 10.));
                }
                Drag => unreachable!(),
            }
            if let Ok(path) = shape.build() { w.paint_path(path, w.text_style().color); }
        }).size(px(10.)));
    #[cfg(windows)]
    let button = button.on_a11y_action(AccessibleAction::Click, move |_, w, _| {
        // Screen readers invoke the accessible element directly, bypassing
        // non-client mouse events. Use the OS close path for unsaved work.
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            PostMessageW, SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE, SC_RESTORE, WM_SYSCOMMAND,
        };
        let command = match area {
            Min => SC_MINIMIZE,
            Max if w.is_maximized() => SC_RESTORE,
            Max => SC_MAXIMIZE,
            Close => SC_CLOSE,
            Drag => return,
        };
        if let Some(hwnd) = crate::startup::native_handle(w) {
            // SAFETY: Queue a standard command without pointers for this live window.
            unsafe { PostMessageW(hwnd, WM_SYSCOMMAND, command as usize, 0); }
        }
    });
    explain(button, label, c)
}

#[cfg(all(test, any(target_os = "macos", windows)))]
#[::core::prelude::v1::test]
fn caption_preserves_the_requested_mode_and_workspace_on_restore() {
    let workspace = Bounds::new(point(px(-1350.), px(40.)), size(px(1280.), px(800.)));
    let outer = Bounds::new(workspace.origin, size(px(1280.), px(832.)));
    for mode in [WindowBounds::Windowed, WindowBounds::Maximized, WindowBounds::Fullscreen] {
        let configured = options(WindowOptions {
            window_bounds: Some(mode(workspace)),
            window_min_size: Some(size(px(720.), px(480.))),
            ..Default::default()
        });
        assert_eq!(configured.window_bounds, Some(mode(outer)));
        assert_eq!(configured.window_min_size, Some(size(px(720.), px(512.))));
        assert!(configured.titlebar.unwrap().appears_transparent);
        assert!(configured.is_movable && configured.is_minimizable && configured.is_resizable);
        assert_eq!(configured.app_owns_titlebar_drag, cfg!(target_os = "macos"));
    }
}
