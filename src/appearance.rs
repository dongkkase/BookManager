//! Legacy workspace palette. Only the app chrome follows these settings.
use super::*;

mod keys;
mod model;
pub(crate) mod palette;
mod patterns;
#[cfg(feature = "visual-checks")]
mod probe;
mod view;

pub(crate) use model::{Slider, Theme};
use model::{MODES, RADII, STYLES};
use palette::{BACKGROUNDS, PICKS, TONES, WORLD};
use patterns::Paint;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
enum Control {
    Anchor,
    Reset,
    Close,
    Mode,
    #[default]
    Accent,
    Style,
    Group(usize),
    Background,
    Slide(Slider),
    ResetPattern,
    Radius,
}

// Each radio group keeps its own caption while the pointer crosses gaps between choices.
#[derive(Default)]
struct Captions {
    accent: Option<usize>,
    background: Option<usize>,
    radius: Option<usize>,
}

impl Captions {
    fn set(&mut self, control: Control, index: Option<usize>) {
        match control {
            Control::Accent => self.accent = index,
            Control::Background => self.background = index,
            Control::Radius => self.radius = index,
            _ => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Preview {
    theme: Theme,
    dark: bool,
    cells: [[u16; 2]; 2],
}

#[derive(Default)]
pub(crate) struct State {
    current: Theme,
    saved: Theme,
    saving: bool,
    delay: Option<Task<()>>,
    error: bool,
    world: bool,
    focus: Control,
    captions: Captions,
    keyboard: bool,
    pub scroll: ScrollHandle,
    reveal: std::rc::Rc<std::cell::Cell<bool>>,
    hint_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    #[cfg(feature = "visual-checks")]
    targets: probe::Targets,
    wallpaper: Option<(Paint, Picture)>,
    previews: Option<(Preview, Vec<Picture>)>,
    drawing: bool,
    drawing_previews: bool,
}

impl Desk {
    pub(crate) fn appearance_writing(&self) -> bool {
        self.appearance.saving || self.appearance.delay.is_some()
    }

    pub(crate) fn appearance_waiting(&self) -> bool {
        self.appearance_writing() || self.appearance.drawing || self.appearance.drawing_previews
    }

    pub(crate) fn restore_appearance(&mut self, theme: Theme, w: &Window) {
        if self.appearance_writing() { return; }
        self.appearance.saved = theme;
        self.appearance.current = theme;
        self.apply_theme(w);
    }

    fn apply_theme(&mut self, w: &Window) {
        let theme = self.appearance.current;
        let system = matches!(w.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
        self.accent = theme.accent;
        self.c = Colors::workspace(theme, theme.is_dark(system));
    }

    pub(crate) fn system_appearance(&mut self, w: &Window, cx: &mut Context<Self>) {
        if self.appearance.current.mode == 2 {
            self.apply_theme(w);
            cx.notify();
        }
    }

    pub(crate) fn toggle_appearance(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let next = Theme { mode: usize::from(!self.c.dark), ..self.appearance.current };
        self.change_appearance(next, false, w, cx);
    }

    fn change_appearance(&mut self, next: Theme, preview: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.appearance.current == next { return; }
        self.appearance.current = next;
        self.appearance.error = false;
        self.apply_theme(w);
        if preview {
            self.appearance.delay = Some(cx.spawn_in(w, async |desk, cx| {
                cx.background_executor().timer(Duration::from_millis(300)).await;
                let _ = desk.update_in(cx, |s, w, cx| s.flush_appearance(w, cx));
            }));
        } else {
            self.flush_appearance(w, cx);
        }
        cx.notify();
    }

    pub(crate) fn flush_appearance(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.appearance.delay = None;
        let old = self.appearance.saved;
        let submitted = self.appearance.current;
        if self.appearance.saving || old == submitted { return; }
        if let Some(link) = self.lib.shared.clone() {
            self.appearance.saving = true;
            let task = cx.background_spawn(async move { link.apply_appearance(old, submitted) });
            cx.spawn_in(w, async move |desk, cx| {
                let saved = task.await;
                let _ = desk.update_in(cx, |s, w, cx| s.appearance_result(submitted, saved, w, cx));
            }).detach();
        } else {
            let saved = self.workspace.apply_appearance(submitted);
            self.appearance_result(submitted, saved, w, cx);
        }
    }

    fn appearance_result(&mut self, submitted: Theme, result: anyhow::Result<Theme>, w: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.appearance;
        state.saving = false;
        match result {
            Ok(saved) => {
                state.current = state.current.pending(submitted, saved);
                state.saved = saved;
                if self.lib.shared.is_some() && let Some(snapshot) = self.lib.snapshot.as_mut() {
                    snapshot.display.appearance = saved;
                }
                if state.delay.is_none() { self.flush_appearance(w, cx); }
            }
            Err(_) => {
                state.delay = None;
                state.error = true;
                state.current = state.saved;
                self.message(interface::tr("화면 꾸미기를 저장하지 못했습니다. F5로 다시 확인하세요."), cx);
            }
        }
        self.apply_theme(w);
        cx.notify();
    }

    // Bound the number of in-flight rasters to one of each kind. A new request
    // during a drag replaces the target, never queues dozens of full-size images.
    pub(crate) fn wallpaper(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Option<Picture> {
        let theme = self.appearance.current;
        let dark = self.c.dark;
        let preview = (self.menu == Menu::Palette).then(|| Preview {
            theme: Theme { accent: theme.accent, style: theme.style, brightness: theme.brightness, ..Theme::default() },
            dark,
            cells: self.preview_sizes(w),
        });
        let state = &mut self.appearance;
        if let Some((key, _)) = state.previews.as_ref()
            && Some(*key) != preview
            && let Some((_, images)) = state.previews.take()
        {
            for image in images { cx.drop_image(image, Some(w)); }
        }
        if let Some(preview) = preview && state.previews.is_none() && !state.drawing_previews {
            state.drawing_previews = true;
            let task = cx.background_spawn(async move {
                (0..BACKGROUNDS.len()).map(|i| {
                    let cell = preview.cells[usize::from(i >= WORLD)];
                    Paint::preview(preview.theme, preview.dark, i, cell).texture()
                }).collect()
            });
            cx.spawn_in(w, async move |desk, cx| {
                let images = task.await;
                let _ = desk.update_in(cx, |s, _, cx| {
                    s.appearance.drawing_previews = false;
                    s.appearance.previews = Some((preview, images));
                    cx.notify();
                });
            }).detach();
        }
        if theme.glow == 0 && (theme.background == 0 || theme.density == Some(0)) {
            if let Some((_, image)) = state.wallpaper.take() { cx.drop_image(image, Some(w)); }
            return None;
        }
        let paint = Paint::new(Theme { radius: 1, brightness: 50, ..theme }, dark, self.width, self.height, w.scale_factor());
        if !state.drawing && state.wallpaper.as_ref().is_none_or(|(key, _)| *key != paint) {
            state.drawing = true;
            let task = cx.background_spawn(async move { paint.texture() });
            cx.spawn_in(w, async move |desk, cx| {
                let image = task.await;
                let _ = desk.update_in(cx, |s, w, cx| {
                    let state = &mut s.appearance;
                    state.drawing = false;
                    if let Some((_, old)) = state.wallpaper.replace((paint, image)) {
                        cx.drop_image(old, Some(w));
                    }
                    cx.notify();
                });
            }).detach();
        }
        state.wallpaper.as_ref().map(|(_, image)| image.clone())
    }
}
