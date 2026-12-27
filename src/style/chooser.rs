//! A system palette belongs to the field that opened it. A different document,
//! popup or editor must never receive its delayed notifications.
use super::*;
use std::rc::Rc;

pub(crate) struct ColorChooser {
    owner: Box<dyn Fn(&Desk) -> bool>,
    id: Rc<()>,
    _task: Task<()>,
}

impl ColorChooser {
    pub(crate) fn active(&self, desk: &Desk) -> bool { (self.owner)(desk) }
}

impl Desk {
    pub(crate) fn pick_color(
        &mut self,
        seed: u32,
        owner: impl Fn(&Desk) -> bool + 'static,
        apply: impl Fn(&mut Desk, u32, &mut Window, &mut Context<Self>) + 'static,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.automated && !(cfg!(all(feature = "visual-checks", target_os = "macos"))
            && std::env::var_os("BM_TEST_COLOR_PANEL").is_some()) { return false; }
        let Some(open) = native::picker(seed, w, cx) else { return false; };
        self.color_chooser = None;
        let id = Rc::new(());
        let token = Rc::downgrade(&id);
        let task = cx.spawn_in(w, async move |view, cx| {
            if token.strong_count() == 0 { return; }
            let Some(mut panel) = open.await else { return; };
            while let Some(color) = panel.changed().await {
                if !view.update_in(cx, |desk, window, cx| {
                    let Some(p) = &desk.color_chooser else { return false; };
                    if !token.ptr_eq(&Rc::downgrade(&p.id)) || !p.active(desk) { return false; }
                    apply(desk, color, window, cx);
                    cx.notify();
                    true
                }).unwrap_or(false) { break; }
            }
        });
        self.color_chooser = Some(ColorChooser { owner: Box::new(owner), id, _task: task });
        true
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::*;
    use block2::RcBlock;
    use objc2::{MainThreadMarker, rc::Retained, runtime::ProtocolObject};
    use objc2_app_kit::{NSColor, NSColorPanel, NSColorPanelColorDidChangeNotification, NSColorSpace, NSWindowWillCloseNotification};
    use objc2_foundation::{NSNotification, NSNotificationCenter, NSObjectProtocol};

    pub(super) struct Panel {
        panel: Retained<NSColorPanel>,
        observers: [Retained<ProtocolObject<dyn NSObjectProtocol>>; 2],
        updates: async_channel::Receiver<()>,
        last: u32,
    }

    pub(super) fn picker(seed: u32, _: &mut Window, _: &mut Context<Desk>) -> Option<impl Future<Output = Option<Panel>> + use<>> {
        let main = MainThreadMarker::new()?;
        Some(async move {
            let panel = NSColorPanel::sharedColorPanel(main);
            panel.setShowsAlpha(false);
            panel.setContinuous(true);
            let component = |shift: u32| ((seed >> shift) & 255) as f64 / 255.;
            panel.setColor(&NSColor::colorWithSRGBRed_green_blue_alpha(component(16), component(8), component(0), 1.));
            let center = NSNotificationCenter::defaultCenter();
            let (tx, updates) = async_channel::bounded(1);
            // SAFETY: AppKit owns these notification names for the lifetime of the process.
            let events = unsafe { [(NSColorPanelColorDidChangeNotification, false), (NSWindowWillCloseNotification, true)] };
            let observers = events.map(|(name, close)| {
                let tx = tx.clone();
                let callback = RcBlock::new(move |_: std::ptr::NonNull<NSNotification>| {
                    if close { tx.close(); } else { let _ = tx.try_send(()); }
                });
                // SAFETY: NotificationCenter copies the block. It holds only a thread-safe
                // sender and never accesses AppKit or re-enters GPUI in the callback.
                unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), Some(&panel), None, &callback) }
            });
            panel.makeKeyAndOrderFront(None);
            Some(Panel { panel, observers, updates, last: seed })
        })
    }

    impl Panel {
        pub(super) async fn changed(&mut self) -> Option<u32> {
            while self.updates.recv().await.is_ok() {
                let Some(rgb) = self.panel.color().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()) else { continue; };
                let byte = |v: f64| (v.clamp(0., 1.) * 255.).round() as u32;
                let value = byte(rgb.redComponent()) << 16 | byte(rgb.greenComponent()) << 8 | byte(rgb.blueComponent());
                if value != self.last {
                    self.last = value;
                    return Some(value);
                }
            }
            None
        }
    }

    impl Drop for Panel {
        fn drop(&mut self) {
            let center = NSNotificationCenter::defaultCenter();
            for token in &self.observers {
                // SAFETY: Each retained registration is removed exactly once from its center.
                unsafe { center.removeObserver((**token).as_ref()); }
            }
            if self.panel.isVisible() { self.panel.orderOut(None); }
        }
    }
}

#[cfg(windows)]
mod native {
    use super::*;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::Controls::Dialogs::{ChooseColorW, CHOOSECOLORW, CC_RGBINIT, CC_FULLOPEN};

    pub(super) struct Panel(Option<u32>);

    pub(super) fn picker(seed: u32, w: &mut Window, cx: &mut Context<Desk>) -> Option<impl Future<Output = Option<Panel>> + use<>> {
        let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(w).ok()?.as_raw() else { return None; };
        let owner = handle.hwnd.get();
        Some(cx.background_spawn(async move {
            let mut custom = [0xffffff; 16];
            let mut picker = CHOOSECOLORW {
                lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
                hwndOwner: owner as *mut _,
                rgbResult: seed.swap_bytes() >> 8,
                lpCustColors: custom.as_mut_ptr(),
                Flags: CC_RGBINIT | CC_FULLOPEN,
                ..Default::default()
            };
            // SAFETY: The dialog is owned by the calling window. The 16 COLORREFs
            // and the CHOOSECOLORW remain live throughout the synchronous call.
            (unsafe { ChooseColorW(&mut picker) } != 0).then(|| Panel(Some(picker.rgbResult.swap_bytes() >> 8)))
        }))
    }

    impl Panel {
        pub(super) async fn changed(&mut self) -> Option<u32> { self.0.take() }
    }
}
