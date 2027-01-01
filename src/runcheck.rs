//! Deterministic UI probes. Screenshots use GPUI's own Metal surface in a separate build.
use super::*;
use std::sync::Arc;

pub fn shared_fixture(args: &[String]) -> anyhow::Result<bool> {
    if !args.iter().any(|a| a == "--linked-fixture") { return Ok(false); }
    anyhow::ensure!(cfg!(feature = "visual-checks"), "공유 테스트 전용 빌드가 필요합니다.");
    let test = args.windows(2).find(|p| p[0] == "--reader-check")
        .ok_or_else(|| anyhow::anyhow!("임시 서재 검사 파일이 필요합니다."))?;
    let manifest = PathBuf::from(&test[1]).canonicalize()?;
    let dir = manifest.parent().unwrap_or(&manifest);
    let source = dir.join("catalog");
    anyhow::ensure!(dir.parent() == Some(std::env::temp_dir().canonicalize()?.as_path())
        && dir.file_name().is_some_and(|s| s.to_string_lossy().starts_with("bm-interop-"))
        && profile::source().as_ref() == Some(&source)
        && source.canonicalize()? == source && profile::annotation_source().is_none()
        && profile::root() == dir.join("rust") && !profile::root().is_symlink()
        && !source.join("library.db").is_symlink(), "격리된 임시 서재만 사용할 수 있습니다.");
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        anyhow::ensure!(source.join("library.db").metadata()?.nlink() == 1, "DB 링크는 허용하지 않습니다.");
    }
    Ok(true)
}

const SEQUENCE: &[&str] = &[
    "home",
    "folder",
    "child",
    "all",
    "select",
    "last",
    "first",
    "table",
    "tile",
    "grid",
    "back",
    "again",
    "selectAll",
    "reset",
    "scroll",
    "journal",
    "calendar",
    "dark",
    "search",
    "right",
];

// AppKit pauses the display link of a fully covered window. Test windows stay
// composited without taking keyboard focus or intercepting physical mouse input.
#[cfg(target_os = "macos")]
pub(crate) fn prepare_probe(window: &Window) {
    use objc2_app_kit::{NSFloatingWindowLevel, NSTrackingAreaOptions, NSView};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let handle = HasWindowHandle::window_handle(window).expect("probe window");
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return;
    };
    // SAFETY: GPUI supplies its own live NSView. This callback borrows the window
    // on the main thread and does not retain the view beyond the handle's lifetime.
    let view = unsafe { appkit.ns_view.cast::<NSView>().as_ref() };
    let native = view.window().expect("probe view attached to window");
    native.setIgnoresMouseEvents(true);
    native.setAcceptsMouseMovedEvents(false);
    // GPUI tracks hover even while another app is active. A click-through
    // window can still receive those moves and lose keyboard focus hints.
    let hover = NSTrackingAreaOptions::MouseMoved | NSTrackingAreaOptions::ActiveAlways;
    let areas = view.trackingAreas();
    for i in 0..areas.count() {
        let area = areas.objectAtIndex(i);
        if area.options().contains(hover) {
            view.removeTrackingArea(&area);
        }
    }
    #[cfg(feature = "visual-checks")]
    {
        let remaining = view.trackingAreas();
        assert!((0..remaining.count()).all(|i| !remaining.objectAtIndex(i).options().contains(hover)));
    }
    native.setAlphaValue(0.02);
    native.setLevel(NSFloatingWindowLevel);
}

// An occluded macOS session can stop delivering display callbacks. Only the
// explicit validation build may advance GPUI frames without presenting them.
// Do not enable this path when measuring interactive frame rate.
#[cfg(feature="visual-checks")]
fn drive_probes(cx:&mut App) {
    cx.spawn(async move |cx|{
        loop {
            cx.background_executor().timer(Duration::from_millis(45)).await;
            let live=cx.update(|cx|{
                let windows=cx.windows();
                if windows.is_empty() {return false;}
                for handle in windows {
                    let _=cx.update_window(handle,|_,w,cx|{
                        w.simulate_next_frame(cx);
                        w.draw(cx).clear(cx);
                    });
                }
                true
            });
            if !live {break;}
        }
    }).detach();
}

pub(crate) fn startup_case(args:&[String])->bool {
    cfg!(feature="visual-checks") && args.len()==2 && args[0]=="--smoke"
        && matches!(args[1].as_str(),"--boot-motion"|"--boot-reduced"|"--boot-failure"|"--boot-window")
}

pub fn start(win: WindowHandle<Desk>, args: &[String], cx: &mut App) {
    #[cfg(feature="visual-checks")]
    if std::env::var_os("BM_QA_DRAW").as_deref()==Some(std::ffi::OsStr::new("1"))
        && !args.iter().any(|s|s=="--real-benchmark") {drive_probes(cx);}
    #[cfg(target_os = "macos")]
    win.update(cx, |_, w, _| prepare_probe(w)).expect("prepare test window");
    if startup_case(args) {return;}
    if let Some(pair) = args.windows(2).find(|p| p[0] == "--real-benchmark" || p[0] == "--reader-check") {
        actual::start(win, &pair[1], cx);
        return;
    }
    if args.iter().any(|x| x == "--interaction-check") {
        win.update(cx, |_, w, cx| {
            let desk = cx.entity();
            w.on_next_frame(move |w, _| w.on_next_frame(move |w, cx| interact(0, desk, w, cx)));
        })
        .unwrap();
        return;
    }
    let output = args.windows(2).find(|p| p[0] == "--snapshots").map(|p| PathBuf::from(&p[1]));
    if let Some(path) = &output {
        if !cfg!(feature = "visual-checks") {
            eprintln!("Enable --features visual-checks when building for capture");
            std::process::exit(2);
        }
        std::fs::create_dir_all(path).unwrap();
    }
    let disk = args.iter().any(|a| a == "--disk-check");
    let compact = args.iter().any(|a| a == "--compact");
    let smoke = args.iter().any(|f| f == "--smoke");
    win.update(cx, move |s, w, cx| {
        let local = s.lib.local;
        let stages = if disk {
            assert!(local && s.lib.books.len() == 4096 && s.lib.roots.len() == 1);
            vec!["localHome", "root", "small", "second", "return"]
        } else if local {
            vec!["local", "localAll", "localHome"]
        } else if compact {
            vec!["home", "folder", "child", "all", "select", "table", "tile", "grid", "dark", "search", "right"]
        } else if smoke {
            vec!["home", "folder", "child", "all", "last", "first", "select", "search", "back"]
        } else if output.is_some() {
            SEQUENCE.to_vec()
        } else {
            SEQUENCE[..15].to_vec()
        };
        let check = Arc::new(Probe { output, quick: smoke, stages });
        check.step(0, s, w, cx);
    })
    .unwrap();
}
// GPUI rounds the f32 scroll limit to two decimals. In lists millions of pixels tall
// this can move the reported limit by a fraction of a pixel. The Electron check also
// allows a 1 px difference, and both probes require the last item to be visible.
fn bottom_gap(desk: &Desk) -> Pixels {
    let scroll = desk.grid_scroll.0.borrow();
    scroll.base_handle.max_offset().y + scroll.base_handle.offset().y
}

fn last_visible(visible: &std::ops::Range<usize>, count: usize, gap: Pixels) -> bool {
    count > 0 && visible.contains(&(count - 1)) && gap.abs() <= px(1.)
}

#[cfg(feature = "visual-checks")]
fn capture_moving(s: &Desk, cx: &App) -> bool {
    crate::style::scroll::moving(cx) || s.table.wheel.moving() || s.writer_moving(cx) || s.drag_cards_moving() || s.files.selector_moving() || s.metadata_dropdown_moving()
        || s.author_source_moving() || s.layout_choice_moving()
        || s.popup_transition.running() || s.shelf_effects.fading() || s.details_motion.running() || s.sidebar_motion.running()
        || (s.in_studio() || matches!(s.menu, Menu::Search | Menu::Scope | Menu::Target
            | Menu::PickCollection | Menu::NewCollection | Menu::MoveFiles)) && s.bar_hover.running()
        || matches!(s.menu, Menu::Rating(_)) && s.rating.moving()
        || s.browser.route == Route::Dashboard && s.work.folder()
            && (!s.lib.suggestions.is_empty() && s.daily.moving() || s.journey.moving())
}

struct Probe {
    output: Option<PathBuf>,
    quick: bool,
    stages: Vec<&'static str>,
}
impl Probe {
    // The benchmark records the first painted frame. Renderer comparisons need the
    // same final image on both devices, including covers loaded after first paint.
    #[cfg(feature = "visual-checks")]
    fn capture(self: Arc<Self>, i: usize, since: Instant, s: &mut Desk, w: &mut Window, cx: &mut Context<Desk>) {
        let name = self.stages[i];
        if !s.loads.is_empty() || actual::dashboard_pending(s) || capture_moving(s, cx) {
            assert!(since.elapsed() < Duration::from_secs(10), "waiting for {name} to settle");
            cx.notify();
            cx.on_next_frame(w, move |s, w, cx| self.capture(i, since, s, w, cx));
            return;
        }
        let output = self.output.as_ref().unwrap();
        w.render_to_image().expect("capture surface").save(output.join(format!("{name}.png"))).expect("write capture");
        self.step(i + 1, s, w, cx);
    }

    fn step(self: Arc<Self>, i: usize, s: &mut Desk, w: &mut Window, cx: &mut Context<Desk>) {
        let Some(&name) = self.stages.get(i) else {
            println!("DONE");
            cx.quit();
            return;
        };
        s.painted = false;
        let start = Instant::now();
        match name {
            "home" | "local" => {}
            "root" | "return" => s.go(Route::Folder(s.lib.roots[0]), w, cx),
            "small" | "second" => {
                let dir = if name == "small" { "가을 문고" } else { "다락 문고" };
                let id = s.lib.folders.iter().position(|f| f.name == dir).expect("fixture folder");
                s.go(Route::Folder(id), w, cx);
            }
            "folder" => s.go(Route::Folder(0), w, cx),
            "child" => s.go(Route::Folder(2), w, cx),
            "all" | "again" | "localAll" => s.go(Route::All, w, cx),
            "select" | "reset" => s.choose(0, false, false, w, cx),
            "last" => s.jump_to(s.browser.entries.len() - 1, w, cx),
            "first" => s.jump_to(0, w, cx),
            "table" => s.set_view(View::Table, w, cx),
            "tile" => s.set_view(View::Tile, w, cx),
            "grid" => s.set_view(View::Grid, w, cx),
            "back" | "localHome" => s.go(Route::Dashboard, w, cx),
            "selectAll" => s.browser.all(&s.lib),
            "scroll" => {
                cx.on_next_frame(w, move |s, w, cx| {
                    let now = Instant::now();
                    self.scroll(i, (start, now), Vec::with_capacity(120), s, w, cx);
                });
                return;
            }
            "journal" => {
                s.go(Route::Dashboard, w, cx);
                s.home_scroll.set_offset(point(px(0.), px(-867.)));
            }
            "calendar" => s.home_scroll.scroll_to_bottom(),
            "dark" => {
                s.c = Colors::new(true, 0);
                s.go(Route::Dashboard, w, cx);
            }
            "search" => {
                s.c = Colors::new(false, 0);
                s.go(Route::All, w, cx);
                s.apply_search("별의 항해자".into(), w, cx);
            }
            "right" => {
                s.toggle_right();
                s.choose(0, false, false, w, cx);
            }
            _ => unreachable!(),
        }
        cx.notify();
        cx.on_next_frame(w, move |s, w, cx| self.ready(i, start, None, s, w, cx));
    }
    fn scroll(
        self: Arc<Self>,
        i: usize,
        timing: (Instant, Instant),
        mut intervals: Vec<f64>,
        s: &mut Desk,
        w: &mut Window,
        cx: &mut Context<Desk>,
    ) {
        let (start, origin) = timing;
        let scroll = s.grid_scroll.0.borrow().base_handle.clone();
        let step = intervals.len() + 1;
        if step > 120 {
            let sweep = serde_json::json!({
                "intervals":intervals,"duration":origin.elapsed().as_secs_f64()*1000.,
                "offset":-f32::from(scroll.offset().y)
            });
            self.ready(i, start, Some(sweep), s, w, cx);
            return;
        }
        let before = Instant::now();
        scroll.set_offset(point(px(0.), px(-78. * step as f32)));
        s.painted = false;
        cx.notify();
        cx.on_next_frame(w, move |s, w, cx| {
            intervals.push(before.elapsed().as_secs_f64() * 1000.);
            self.scroll(i, timing, intervals, s, w, cx);
        });
    }
    fn ready(
        self: Arc<Self>,
        i: usize,
        start: Instant,
        sweep: Option<serde_json::Value>,
        s: &mut Desk,
        w: &mut Window,
        cx: &mut Context<Desk>,
    ) {
        let name = self.stages[i];
        let n = s.browser.entries.len();
        let visible = s.visible.clone();
        let current = s.browser.route;
        let matched = s.painted
            && match name {
                "home" | "back" | "journal" | "calendar" | "dark" => {
                    current == Route::Dashboard
                        && s.lib.books.len() == library::COUNT
                        && s.home_scroll.bounds().size.height > px(0.)
                }
                "folder" => current == Route::Folder(0) && n == 3 && visible.contains(&0),
                "child" => current == Route::Folder(2) && n == 11692 && visible.contains(&0),
                "all" | "again" => current == Route::All && n == library::COUNT && visible.contains(&0),
                "select" | "reset" => s.browser.selection.active == Some(0) && s.browser.selection.indices.len() == 1,
                "scroll" => {
                    visible.contains(&369) && f32::from(s.grid_scroll.0.borrow().base_handle.offset().y) == -9360.
                }
                "last" => last_visible(&visible, n, bottom_gap(s)),
                "first" => {
                    // A numbered jump aligns the first card, past the grid's top padding.
                    let rows = s.shelf_rows();
                    visible.contains(&0) && (rows.offset(&s.grid_scroll.0.borrow().base_handle) - rows.top(0)).abs() <= 1.
                }
                "table" => s.browser.view == View::Table && visible.contains(&0),
                "tile" => s.browser.view == View::Tile && visible.contains(&0),
                "grid" => s.browser.view == View::Grid && visible.contains(&0),
                "selectAll" => s.browser.selection.indices.len() == library::COUNT,
                "search" | "right" => n > 0 && n < library::COUNT && s.browser.entries[0] == Entry::Book(0),
                "root" | "return" => n == 4 && visible.contains(&0),
                "small" | "second" => n == 1024 && visible.contains(&0),
                "local" | "localAll" | "localHome" => s.lib.local && s.loads.is_empty(),
                _ => false,
            };
        if !matched {
            if start.elapsed().as_secs() > 10 {
                eprintln!("Failed at {name} {n} {visible:?}, {:?}", s.grid_scroll.0.borrow().base_handle.offset());
                std::process::exit(2);
            }
            cx.notify();
            cx.on_next_frame(w, move |s, w, cx| self.ready(i, start, sweep, s, w, cx));
            return;
        }
        let ready = start.elapsed().as_secs_f64() * 1000.;
        if self.quick && name == "last" {
            eprintln!("Last row verified, bottom gap {:.2}px", f32::from(bottom_gap(s)));
        }
        cx.on_next_frame(w,move|_,w,cx|cx.on_next_frame(w,move|s,w,cx|{
            let elapsed=start.elapsed().as_secs_f64()*1000.;
            let data=serde_json::json!({
                "stage":name,"sweep":sweep,"ms":elapsed,"ready":ready,"rows":if current==Route::Dashboard {0} else {s.visible.len()},
                "viewport":[s.width,s.height],"dpr":w.scale_factor(),"count":if current==Route::Dashboard {s.lib.books.len()} else {n},
                "range":[s.visible.start,s.visible.end]
            });
            println!("BM {data}");
            let delay=if self.quick {45} else if self.output.is_some() {190} else {850};
            cx.spawn_in(w,async move|view,cx|{
                cx.background_executor().timer(Duration::from_millis(delay)).await;
                let _=view.update_in(cx,|s,w,cx|{
                    #[cfg(feature="visual-checks")]
                    if self.output.is_some() {
                        self.capture(i, Instant::now(), s, w, cx);
                        return;
                    }
                    self.step(i+1,s,w,cx);
                });
            }).detach();
        }));
    }
}

#[cfg(feature = "visual-checks")]
pub(crate) fn resize_workspace(w: &mut Window, width: f32, height: f32) {
    w.resize(size(px(width), px(height) + crate::titlebar::height(w)));
}

pub(crate) fn click_at(x: f32, y: f32, count: usize, modifiers: Modifiers, w: &mut Window, cx: &mut App) {
    let position = point(px(x), px(y));
    w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, modifiers, ..Default::default() }), cx);
    w.dispatch_event(
        PlatformInput::MouseDown(MouseDownEvent {
            position,
            button: MouseButton::Left,
            modifiers,
            click_count: count,
            first_mouse: false,
        }),
        cx,
    );
    w.dispatch_event(
        PlatformInput::MouseUp(MouseUpEvent { position, button: MouseButton::Left, modifiers, click_count: count }),
        cx,
    );
}

// A scroll finishes in an on_next_frame callback. Wait for the resulting
// layout to publish its visible range before dispatching the next input.
fn after_scroll(i: usize, desk: Entity<Desk>, w: &mut Window, cx: &mut App) {
    if crate::style::scroll::moving(cx) {
        w.on_next_frame(move |w, cx| after_scroll(i, desk, w, cx));
    } else {
        w.on_next_frame(move |w, cx| interact(i, desk, w, cx));
    }
}

fn interact(i: usize, desk: Entity<Desk>, w: &mut Window, cx: &mut App) {
    let click = |x, y, w: &mut Window, cx: &mut App| click_at(x, y, 1, Modifiers::default(), w, cx);
    let top = f32::from(crate::titlebar::height(w));
    let key = |name: &'static str, w: &mut Window, cx: &mut App| {
        w.dispatch_keystroke(Keystroke::parse(name).unwrap(), cx);
    };
    let s = desk.read(cx);
    let b = &s.browser;
    let bounds = s.tree_scroll.0.borrow().base_handle.bounds();
    let tree_click = |count, w: &mut Window, cx: &mut App| {
        click_at(f32::from(bounds.left()) + 78., f32::from(bounds.top()) + 14.,
            count, Modifiers::default(), w, cx);
    };
    println!(
        "CHECK {i} {:?} {} {:?} {:?} selected={} visible={:?}",
        b.route,
        b.entries.len(),
        b.view,
        s.menu,
        b.selection.indices.len(),
        s.visible
    );
    match i {
        0 => {
            assert_eq!(b.route, Route::Dashboard);
            click(58., top + 452., w, cx);
        }
        1 => {
            assert_eq!(b.route, Route::Folder(0));
            click_at(294., top + 240., 2, Modifiers::default(), w, cx);
        }
        2 => {
            assert_eq!(b.route, Route::Folder(2));
            click(293., top + 277., w, cx);
        }
        3 => {
            assert_eq!(b.selection.active, Some(0));
            assert!(!s.lifting(), "click left the file handle pressed");
            click_at(550., top + 265., 1, Modifiers { shift: true, ..Default::default() }, w, cx);
        }
        4 => {
            assert_eq!(b.selection.indices.len(), 3);
            assert!(!s.lifting(), "shift click left the marquee pressed");
            key("cmd-a", w, cx);
        }
        5 => {
            assert_eq!(b.selection.indices.len(), 11692);
            key("escape", w, cx);
        }
        6 => {
            assert_eq!(b.selection.indices.len(), 0);
            key("1", w, cx);
        }
        7 => {
            assert_eq!(b.view, View::Table);
            let p = s.control_center(keyboard::Area::Toolbar, ("view", 2usize));
            click(f32::from(p.x), f32::from(p.y), w, cx);
        }
        8 => {
            assert_eq!(b.view, View::Tile);
            key("3", w, cx);
        }
        9 => {
            assert_eq!(b.view, View::Grid);
            click(54., top + 105., w, cx);
        }
        10 => {
            assert_eq!(b.route, Route::Dashboard);
            // The owned-book count is a read-only statistic on the dashboard.
            click(387., top + 493., w, cx);
            assert_eq!(desk.read(cx).browser.route, Route::Dashboard);
            key("cmd-f", w, cx);
        }
        11 => {
            assert_eq!(b.route, Route::All);
            assert_eq!(b.entries.len(), library::COUNT);
            assert!(s.search.focus_handle(cx).is_focused(w));
            key("escape", w, cx);
            let p = desk.read(cx).control_center(keyboard::Area::ShelfStatus, "last-item");
            w.on_next_frame(move |w, cx| click(f32::from(p.x), f32::from(p.y), w, cx));
        }
        12 => {
            assert!(last_visible(&s.visible, b.entries.len(), bottom_gap(s)),
                "range {:?}, bottom gap {:?}, target {}", s.visible, bottom_gap(s), s.grid_offset);
            key("cmd-f", w, cx);
        }
        13 => {
            assert!(s.search.focus_handle(cx).is_focused(w));
            key("별", w, cx);
            key("의", w, cx);
            key("space", w, cx);
            key("항", w, cx);
            key("해", w, cx);
            key("자", w, cx);
        }
        14 => {
            assert_eq!(s.search.read(cx).content.as_ref(), "별의 항해자");
            key("enter", w, cx);
        }
        15 => {
            assert_eq!(b.entries, vec![Entry::Book(0)]);
            assert!(s.search.focus_handle(cx).is_focused(w));
            let p = s.control_center(keyboard::Area::Toolbar, "search-clear");
            click(f32::from(p.x), f32::from(p.y), w, cx);
        }
        16 => {
            assert_eq!(b.entries.len(), library::COUNT);
            let p = s.control_center(keyboard::Area::Toolbar, "filters");
            click(f32::from(p.x), f32::from(p.y), w, cx);
        }
        17 => {
            assert_eq!(s.menu, Menu::Filter);
            let p = s.control_center(keyboard::Area::Options, ("filter-status", 1usize));
            click(f32::from(p.x), f32::from(p.y), w, cx);
        }
        18 => {
            assert_eq!(b.filter, Filter::Unread);
            assert!(!b.entries.is_empty() && b.entries.len() < library::COUNT);
            assert_eq!(s.menu, Menu::Filter);
            let p = s.control_center(keyboard::Area::Options, "filter-reset");
            click(f32::from(p.x), f32::from(p.y), w, cx);
        }
        19 => {
            assert!(!b.filter_on());
            let p = s.control_center(keyboard::Area::Header, ("toolbar", 2usize));
            click(f32::from(p.x), f32::from(p.y), w, cx);
        }
        20 => {
            assert!(s.c.dark);
            let p = s.control_center(keyboard::Area::Header, "panel");
            click(f32::from(p.x), f32::from(p.y), w, cx);
        }
        21 => {
            assert!(!s.sidebar_open);
            let p = s.control_center(keyboard::Area::Header, "panel");
            click(f32::from(p.x), f32::from(p.y), w, cx);
        }
        22 => {
            assert!(s.sidebar_open);
            let p = s.control_center(keyboard::Area::Toolbar, "detail");
            click(f32::from(p.x), f32::from(p.y), w, cx);
        }
        23 => {
            assert!(!s.detail);
            key(if cfg!(target_os = "macos") { "cmd-k" } else { "ctrl-k" }, w, cx);
        }
        24 => {
            assert_eq!(s.menu, Menu::Commands);
            key("escape", w, cx);
        }
        25 => {
            assert_eq!(s.menu, Menu::None);
            key("cmd-l", w, cx);
        }
        26 => {
            assert_eq!(s.menu, Menu::Address);
            assert!(s.address.focus_handle(cx).is_focused(w));
            key("escape", w, cx);
        }
        27 => {
            assert_eq!(s.menu, Menu::Address);
            assert!(!s.navigation.address.showing);
            assert!(s.address.focus_handle(cx).is_focused(w));
            let focus = s.focus.clone();
            key("tab", w, cx);
            focus.focus(w, cx);
            key("cmd-i", w, cx);
        }
        28 => {
            assert_eq!(b.selection.indices.len(), b.entries.len());
            key("cmd-i", w, cx);
        }
        29 => {
            assert!(b.selection.indices.is_empty());
            s.tree_focus.clone().focus(w,cx);
        }
        30 => {
            assert!(s.tree_focus.is_focused(w));
            key("home", w,cx);
        }
        31 => {
            assert_eq!(s.tree_cursor,Some(Route::Folder(0)));
            assert_eq!(b.route,Route::All);
            key("end", w,cx);
        }
        32 => {
            assert_eq!(s.tree_cursor, Some(Route::Folder(*s.lib.roots.last().unwrap())));
            key("up", w, cx);
        }
        33 => {
            assert_eq!(s.tree_cursor, Some(Route::Folder(s.lib.roots[s.lib.roots.len()-2])));
            assert_eq!(b.route, Route::All);
            key("cmd-a", w, cx);
        }
        34 => {
            assert!(b.selection.indices.is_empty());
            key("home", w, cx);
        }
        35 => {
            assert_eq!(s.tree_cursor, Some(Route::Folder(0)));
            assert!(b.expanded.contains(&0));
            key("left", w, cx);
        }
        36 => {
            assert!(!b.expanded.contains(&0));
            assert_eq!(b.route, Route::All);
            tree_click(1, w, cx);
        }
        37 => {
            assert_eq!(b.route, Route::Folder(0));
            assert!(!b.expanded.contains(&0));
            tree_click(2, w, cx);
        }
        38 => {
            assert!(b.expanded.contains(&0));
            assert!(s.tree_focus.is_focused(w));
            key("right", w, cx);
        }
        39 => {
            assert_eq!(s.tree_cursor, Some(Route::Folder(s.lib.folders[0].children[0])));
            assert_eq!(b.route, Route::Folder(0));
            key("delete", w, cx);
        }
        40 => {
            assert_eq!(s.menu, Menu::None);
            assert!(s.status.is_none());
            key("backspace", w, cx);
        }
        41 => {
            assert_eq!(b.route, Route::Folder(0));
            assert!(s.status.is_none());
            key("enter", w, cx);
        }
        42 => {
            assert_eq!(b.route, Route::Folder(s.lib.folders[0].children[0]));
            key("left", w, cx);
        }
        43 => {
            assert_eq!(s.tree_cursor, Some(Route::Folder(0)));
            key("space", w, cx);
        }
        44 => {
            assert_eq!(b.route, Route::Folder(0));
            assert!(b.expanded.contains(&0));
            tree_click(2, w, cx);
        }
        45 => {
            assert!(!b.expanded.contains(&0));
            assert_eq!(s.tree_cursor, Some(Route::Folder(0)));
            desk.update(cx, |s, cx| {
                let child = s.lib.folders[0].children[0];
                s.lib.folders[child].name = "가로로 넓은 폴더 이름 ".repeat(8);
                s.expand_directory(0, true, w, cx);
            });
        }
        46 => {
            let scroll = s.tree_scroll.0.borrow();
            assert!(scroll.base_handle.max_offset().x > px(250.), "tree {:?}, viewport {:?}, content {:?}",
                s.directories.widest, bounds.size, scroll.last_item_size);
            drop(scroll);
            let position = point(bounds.left() + px(7.), bounds.bottom() + px(4.));
            let button = MouseButton::Left;
            let modifiers = Modifiers::default();
            w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx);
            w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                position, button, modifiers, click_count: 1, first_mouse: false,
            }), cx);
            assert!(matches!(desk.read(cx).drag, Some(Drag::Horizontal(shell::Strip::Tree, ..))));
            let position = point(bounds.right() - px(3.), position.y);
            w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent {
                position, pressed_button: Some(button), ..Default::default()
            }), cx);
            w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { position, button, modifiers, click_count: 1 }), cx);
        }
        47 => {
            let handle = s.tree_scroll.0.borrow().base_handle.clone();
            assert!(handle.offset().x < px(-250.));
            assert!((handle.max_offset().x + handle.offset().x).abs() < px(1.));
            assert_eq!(b.route, Route::Folder(0));
            key("left", w, cx);
        }
        48 => {
            assert!(!b.expanded.contains(&0));
            let handle = s.tree_scroll.0.borrow().base_handle.clone();
            assert_eq!(handle.offset().x, px(0.));
            assert_eq!(handle.max_offset().x, px(0.));
            println!("DONE");
            cx.quit();
            return;
        }
        _ => unreachable!(),
    }
    w.on_next_frame(move |w, cx| after_scroll(i + 1, desk, w, cx));
}

#[cfg(test)]
mod checks {
    use super::last_visible;
    use gpui::px;

    #[test]
    fn last_book_requires_visibility_and_a_subpixel_scroll_match() {
        let actual = 3_329_964_f32;
        let rounded = (actual * 100.).round() / 100.;
        let end = 128_619..128_640;
        assert_eq!(rounded - actual, 0.25);
        assert!(last_visible(&end, 128_640, px(rounded - actual)));
        assert!(!last_visible(&end, 128_640, px(2.)));
        assert!(!last_visible(&(128_610..128_639), 128_640, px(0.)));
        assert!(!last_visible(&(0..0), 0, px(0.)));
    }
}

#[cfg(feature="visual-checks")]
mod input_keys;
mod actual;
