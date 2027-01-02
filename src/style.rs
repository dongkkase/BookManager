use gpui::*;
use gpui::prelude::FluentBuilder;
use crate::Desk;

use crate::appearance::{Theme, palette::TONES};

mod chooser;
pub(crate) use chooser::ColorChooser;
mod lettering;
pub(crate) use lettering::{Lettering, leading, shaped_caption, shaped_height, shaped_paragraph, snapped_height};
pub(crate) mod scroll;
pub(crate) use scroll::SmoothScroll;
mod select;
pub(crate) use select::{SelectEffects, SelectPopup, SelectSearch};
mod selection;
pub(crate) use selection::{Paragraph,Passage,Passages};
mod transition;
pub(crate) use transition::{ButtonHover, MenuFrame, MenuMotion, SelectionHighlight, Visibility, bezier, ease};

#[derive(Clone)]
pub(crate) struct SwitchEffect(std::rc::Rc<std::cell::RefCell<[Visibility; 2]>>);

impl SwitchEffect {
    pub(crate) fn new(on: bool) -> Self {
        Self(std::rc::Rc::new(std::cell::RefCell::new([Visibility::new(on), Visibility::new(on)])))
    }

    pub(crate) fn render(&self, c: Colors, on: bool) -> Div {
        self.sized(c, on, 40., crate::interface::size(24.).max(24.), false)
    }

    pub(crate) fn sized(&self, c: Colors, on: bool, width: f32, height: f32, reduced: bool) -> Div {
        let effect = self.0.clone();
        div().relative().flex_none().w(px(width)).h(px(height)).child(canvas(|_, _, _| (), move |bounds, _, w, cx| {
            let reduced = reduced || cx.try_global::<crate::settings::Motion>().is_some_and(|m| m.reduced(cx));
            let mut curves = effect.borrow_mut();
            let bg = curves[0].frame(on, 180., reduced, w);
            let amount = curves[1].slide(on, 180., reduced, w);
            // A larger minimum button height centers the knob without shortening its travel.
            let x = (height.min(24.) - 16.) * 0.5;
            let y = (height - 16.) * 0.5;
            let knob = Bounds::new(bounds.origin + point(px(x + (width - 16. - 2. * x) * amount), px(y)), size(px(16.), px(16.)));
            w.paint_quad(fill(bounds, rgb(mix(c.edge, c.accent, bg))).corner_radii(px(height.min(width) * 0.5)));
            w.paint_quad(fill(knob, rgb(0xf2f6fc)).corner_radii(px(8.)));
        }).absolute().inset_0())
    }
}

#[derive(Clone, Copy)]
pub struct Colors {
    pub dark: bool,
    pub bg: u32,
    pub panel: u32,
    pub card: u32,
    pub soft: u32,
    pub hover: u32,
    pub ink: u32,
    pub muted: u32,
    pub line: u32,
    pub edge: u32,
    pub accent: u32,
    pub tint: u32,
    pub button: u32,
    pub good: u32,
    pub gold: u32,
    pub danger: u32,
    pub disabled: u32,
    pub paper: u32,
    surface: u8,
    radius: usize,
    pub classic: bool,
    pub backdrop: bool,
}
pub fn mix(a: u32, b: u32, ratio: f32) -> u32 {
    let mut v = 0;
    for shift in [0, 8, 16] {
        let x = ((a >> shift) & 255) as f32;
        let y = ((b >> shift) & 255) as f32;
        v |= ((x + (y - x) * ratio).round() as u32) << shift;
    }
    v
}
impl Colors {
    pub fn new(dark: bool, index: usize) -> Self {
        Self::workspace(Theme { mode: usize::from(dark), accent: index, ..Theme::default() }, dark)
    }

    pub fn workspace(theme: Theme, dark: bool) -> Self {
        let tone = TONES.get(theme.accent).unwrap_or(&TONES[0]);
        let accent = tone.accent[usize::from(dark)];
        let classic = theme.style == 1;
        let [bg, panel, card, soft, hover, ink, muted, line, edge] = match (dark, classic) {
            (false, false) => [0xffffff, 0xf8fafb, 0xffffff, 0xf5f6fa, 0xebeef5, 0x17242c, 0x546573, 0xdae3e6, 0xb8c5cc],
            (false, true) => [0xf7f2e8, 0xefe9dc, 0xfffdf6, 0xf5f0e6, 0xe9e0ce, 0x302b24, 0x695e51, 0xdfd6c5, 0xbfb29e],
            (true, false) => [0x101519, 0x151d22, 0x192025, 0x151c21, 0x232f36, 0xf0f5f6, 0xa5b5bf, 0x2d3940, 0x43535e],
            (true, true) => [0x1c1917, 0x221f1c, 0x2b2723, 0x26221e, 0x38332d, 0xfbf4e6, 0xc6bba9, 0x463e35, 0x6b6052],
        };
        let dim = f32::from(50u8.saturating_sub(theme.brightness)) * if dark { 0.015 } else { 0.0022 };
        let lift = f32::from(theme.brightness.saturating_sub(50)) * 0.0024;
        let shade = |base| mix(mix(base, 0, dim), 0xffffff, lift);
        let border = |base| if dark { mix(base, 0xffffff, lift) } else { mix(base, 0, dim) };
        let backdrop = theme.backdrop();
        let paper = if theme.background == 0 {
            mix(bg, accent, f32::from(92u8.saturating_sub(theme.opacity)) / 100.)
        } else { bg };
        Self {
            dark, classic, backdrop, paper, accent, ink, muted, radius: theme.radius,
            surface: if backdrop { ((u16::from(theme.opacity) * 255 + 50) / 100) as u8 } else { 255 },
            bg: shade(bg), panel: shade(panel), card: shade(card), soft: shade(soft),
            hover: border(hover), edge: border(edge), line: border(line),
            tint: tone.tint[usize::from(dark)],
            button: if dark { 0x0f1b24 } else { 0xffffff },
            good: if dark { 0x66e2bf } else { 0x087057 },
            gold: if dark { 0xffc16d } else { 0x8c510c },
            danger: if dark { 0xff9eac } else { 0xb3263b },
            disabled: if dark { 0x7e909c } else { 0x778590 },
        }
    }

    // Keep accent captions and icons on the same side of the contrast range
    // throughout the transition, including light accents on dark themes.
    pub(crate) fn primary_fill(self, hover: f32) -> u32 {
        mix(self.accent, self.ink, 0.14 * hover)
    }

    pub fn surface(self, color: u32) -> Rgba { rgba((color << 8) | u32::from(self.surface)) }

    pub fn scrim(self) -> Rgba {
        rgba(if self.dark { 0x020a107d } else { 0x0b1a284f })
    }


    pub fn caption(self) -> u32 {
        if self.backdrop { mix(self.muted, self.ink, 0.48) } else { self.muted }
    }

    pub fn round(self, normal: f32) -> Pixels {
        px(match self.radius { 0 => 0., 2 => 12., 3 => 22., _ => normal })
    }

    pub fn card_radius(self) -> Pixels {
        self.card_radius_or(16.)
    }

    pub fn card_radius_or(self, default: f32) -> Pixels {
        px(match self.radius { 0 => 0., 2 => 20., 3 => 26., _ => default })
    }

    // The renderer uses Gaussian sigma. CSS box-shadow specifies twice that value.
    pub fn floating_shadow(self) -> Vec<BoxShadow> {
        let mut layers = shadow(if self.dark { 0x00000066 } else { 0x10223222 }, 14., 27.);
        layers.extend(shadow(if self.dark { 0x00000022 } else { 0x1022320a }, 2., 5.));
        layers
    }

    pub(crate) fn card_shadow(self) -> Vec<BoxShadow> {
        if self.dark { return shadow(0x00000011, 4., 9.); }
        let mut layers = if self.classic { shadow(0x6758390b, 2., 0.5) } else { shadow(0x0e253007, 6., 12.) };
        layers.extend(if self.classic { shadow(0x6758390a, 6., 8.) } else { shadow(0x0e253005, 1., 2.) });
        layers
    }

    pub fn heading(self, text: impl crate::interface::Caption, size: f32, weight: f32) -> Div {
        label(text, size, weight, self.ink).when(self.classic, classic_title)
    }
}

pub fn classic_title(title: Div) -> Div {
    title.font_family(classic_family())
}

pub(crate) fn classic_family() -> &'static str {
    let language = crate::interface::current();
    if cfg!(target_os = "macos") {
        if language == crate::interface::language("ja") { "Yu Mincho" }
        else if language == crate::interface::language("en") { "Iowan Old Style" }
        else { "AppleMyungjo" }
    } else if cfg!(target_os = "windows") { "Batang" } else { "Noto Serif CJK KR" }
}

thread_local! {
    static CHROME: std::cell::Cell<Colors> = std::cell::Cell::new(Colors::new(false, 0));
    static FRAME: std::cell::Cell<Colors> = std::cell::Cell::new(Colors::new(false, 0));
}

// Match the two settings shared with the original viewer. Never propagate
// wallpaper, workspace brightness or corner choices to the reading surface.
pub(crate) fn sync_chrome(c: Colors, index: usize, cx: &mut App) {
    let frame = FRAME.replace(c);
    let previous = chrome();
    if previous.dark != c.dark || previous.accent != c.accent || previous.tint != c.tint {
        CHROME.set(Colors::new(c.dark, index));
        cx.refresh_windows();
    } else if frame.panel != c.panel || frame.line != c.line || frame.ink != c.ink || frame.muted != c.muted {
        cx.refresh_windows();
    }
}

pub(crate) fn chrome() -> Colors { CHROME.get() }
pub(crate) fn frame_colors() -> Colors { FRAME.get() }

#[cfg(test)]
#[::core::prelude::v1::test]
fn primary_button_contrast_is_preserved_throughout_hover_and_press() {
    let luminance = |rgb: u32| {
        let channel = |shift: u32| {
            let v = f64::from((rgb >> shift) & 255) / 255.;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    };
    for (accent, tone) in TONES.iter().enumerate() {
        for dark in [false, true] {
            for style in [0, 1] {
                let c = Colors::workspace(Theme { style, accent, ..Theme::default() }, dark);
                let ink = luminance(c.button);
                let fills = (0..=20).map(|step| c.primary_fill(step as f32 / 20.))
                    .chain([mix(c.accent, c.ink, 0.22)]);
                for fill in fills {
                    let bg = luminance(fill);
                    let ratio = (ink.max(bg) + 0.05) / (ink.min(bg) + 0.05);
                    assert!(ratio >= 4.5, "{} dark={dark} style={style} ratio={ratio}", tone.key);
                }
            }
        }
    }
}

pub(crate) fn outline_ring(color: u32, radius: f32) -> BoxShadow {
    BoxShadow {
        color: rgb(color).into(), offset: Default::default(),
        blur_radius: px(0.), spread_radius: px(radius), inset: false,
    }
}

pub(crate) fn choice_ring(c: Colors, selected: bool, focused: bool) -> Vec<BoxShadow> {
    if focused {
        // GPUI draws the last shadow on top, including inside transparent controls.
        vec![outline_ring(c.accent, 4.), outline_ring(c.card, 2.)]
    } else if selected {
        vec![outline_ring(c.accent, 1.)]
    } else {
        Vec::new()
    }
}

pub fn row() -> Div {
    div().flex().flex_row().items_center().min_w_0()
}
pub fn col() -> Div {
    div().flex().flex_col().min_w_0().min_h_0()
}
pub fn center() -> Div {
    row().justify_center()
}

pub(crate) fn reader_loading_image() -> std::sync::Arc<gpui::Image> {
    use std::sync::{Arc, LazyLock};
    static GIF: LazyLock<Arc<gpui::Image>> = LazyLock::new(|| {
        Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Gif, include_bytes!("../assets/working.gif").to_vec()))
    });
    GIF.clone()
}

pub(crate) fn pending_stripes() -> impl IntoElement {
    canvas(|_, _, _| (), |r, _, w, _| {
        let mut stripes = PathBuilder::fill();
        let mut x = r.left();
        while x < r.right() + px(2.) {
            stripes.move_to(point(x, r.top()));
            stripes.line_to(point(x + px(8.5), r.top()));
            stripes.line_to(point(x + px(6.7), r.bottom()));
            stripes.line_to(point(x - px(1.8), r.bottom()));
            stripes.close();
            x += px(13.8);
        }
        if let Ok(path) = stripes.build() { w.paint_path(path, rgba(0xffffffaf)); }
    }).size_full().bg(rgba(0xffffff26))
}

pub(crate) fn process_stop_button(text: &'static str, t: f32, c: Colors, w: &Window) -> Div {
    let fill = rgba((mix(0x121820, 0xa32235, t) << 8) | (92. + 163. * t) as u32);
    let border = rgba((mix(0xffffff, 0xffb6bf, t) << 8) | (84. + 171. * t) as u32);
    center().relative().gap(px(7.)).px(px(15.)).py(px(6.)).min_h(px(34.))
        .rounded(c.round(8.)).border_1().border_color(border).bg(fill)
        .child(center().size(px(12.)).child(div().size(px(10.)).rounded(px(1.5)).bg(rgb(0xffffff))))
        .child(shaped_caption(Lettering::workspace(12., 580., 0xffffff).shape(crate::interface::tr(text), w),
            leading(crate::interface::size(12.), 1.25)))
}

// Native checkboxes and range controls brighten in opposite states in dark mode.
pub(crate) fn control_accent(c: Colors, hover: bool, pressed: bool) -> Hsla {
    let accent = Hsla::from(rgb(c.accent));
    let step = if c.dark { 0.11 } else { -0.11 };
    let change = if pressed { -step } else if hover { step } else { 0. };
    Hsla { l: (accent.l + change).clamp(0., 1.), ..accent }
}

pub(crate) struct RangeColors {
    pub accent: Hsla,
    pub background: u32,
    pub rim: u32,
    pub filled_rim: u32,
}

pub(crate) fn range_colors(c: Colors, hover: bool, down: bool) -> RangeColors {
    let state = if down { 2 } else if hover { 1 } else { 0 };
    let accent = control_accent(c, hover, down);
    let (background, rim, filled_rim) = if c.dark {
        let rim = [0x858585, 0xacacac, 0x6e6e6e][state];
        (0x3b3b3b, rim, rim)
    } else {
        let bg = [0xefefef, 0xe5e5e5, 0xf5f5f5][state];
        let edge = [0x757575, 0x4d4d4d, 0x8d8d8d][state];
        (bg, mix(bg, edge, 0.5), mix(u32::from(accent.to_rgb()) >> 8, edge, 0.5))
    };
    RangeColors { accent, background, rim, filled_rim }
}

fn paint_slider(area: Bounds<Pixels>, fraction: f32, inset: f32, c: Colors, hover: bool, down: bool, w: &mut Window) {
    let RangeColors { accent, background, rim, filled_rim } = range_colors(c, hover, down);
    let center = area.center();
    let x = px(inset) + (area.size.width - px(inset * 2.)).max(px(0.)) * fraction;
    let rail = Bounds::new(point(area.left(), center.y - px(4.)), size(area.size.width, px(8.)));
    let filled = Bounds::new(rail.origin, size(x, rail.size.height));
    w.paint_quad(fill(rail, rgb(background)).corner_radii(px(4.)).border_widths(px(1.)).border_color(rgb(rim)));
    w.paint_quad(fill(filled, accent).corner_radii(px(4.).min(x * 0.5)).border_widths(px(1.)).border_color(rgb(filled_rim)));
}

pub(crate) fn native_slider(
    c: Colors, fraction: f32, pressed: bool, thumb_id: impl Into<ElementId>,
    on_track: impl FnOnce(Bounds<Pixels>) + 'static,
) -> Div {
    inset_slider(c, fraction, pressed, thumb_id, 0., on_track)
}

// Some range inputs have horizontal CSS padding. The rail stays full width.
pub(crate) fn inset_slider(
    c: Colors, fraction: f32, pressed: bool, thumb_id: impl Into<ElementId>, padding: f32,
    on_track: impl FnOnce(Bounds<Pixels>) + 'static,
) -> Div {
    let inset = 7.5 + padding;
    let bar = canvas(move |area, w, _| {
        let mut travel = area;
        travel.origin.x += px(inset);
        travel.size.width = (travel.size.width - px(inset * 2.)).max(px(0.));
        on_track(travel);
        w.insert_hitbox(area, HitboxBehavior::Normal)
    }, move |area, hit, w, _| {
        // A stationary pointer still highlights the range when a key moves
        // the thumb. Hit testing excludes controls behind a modal.
        let hover = hit.is_hovered(w) || (w.last_input_was_keyboard() && hit.should_handle_scroll(w));
        paint_slider(area, fraction, inset, c, hover, pressed, w);
    });
    // Pressing the rail moves the thumb into its hover state, even if
    // the value label changes width. A direct press has its own color.
    let thumb = div().absolute().top(px(0.5)).left(relative(fraction)).ml(px(padding - inset * 2. * fraction))
        .size(px(15.)).rounded_full().bg(control_accent(c, pressed, false))
        .child(canvas(move |bounds, w, _| w.insert_hitbox(bounds, HitboxBehavior::Normal), move |bounds, hit, w, _| {
            if !pressed && w.last_input_was_keyboard() && hit.should_handle_scroll(w) {
                w.paint_quad(fill(bounds, control_accent(c, true, false)).corner_radii(px(7.5)));
            }
        }).size_full())
        .id(thumb_id)
        .hover(move |node| node.bg(control_accent(c, true, false)))
        .active(move |node| node.bg(control_accent(c, false, true)));
    center().relative().h(px(16.)).child(bar.size_full()).child(thumb)
}

pub(crate) fn group_checkbox(side: f32, checked: usize, total: usize, c: Colors) -> Stateful<Div> {
    native_checkbox(side, checked > 0 && checked == total, c).when(checked > 0 && checked < total, |n| {
        let color = if c.dark { 0x858585 } else { 0x767676 };
        n.child(div().w(px(side * 0.6)).h(px(side * 0.16)).rounded(px(1.)).bg(rgb(color)))
    })
}

pub(crate) fn native_checkbox(side: f32, selected: bool, c: Colors) -> Stateful<Div> {
    let paper = if c.dark { 0x3b3b3b } else { 0xffffff };
    let check = center().size(px(side)).flex_none().border_1().rounded(px(3.)).id("checkbox");
    if selected {
        let accent = control_accent(c, false, false);
        let hover = control_accent(c, true, false);
        let pressed = control_accent(c, true, true);
        check.bg(accent).border_color(accent)
            .group_hover("checkbox-label", move |n| n.bg(hover).border_color(hover))
            .group_active("checkbox-label", move |n| n.bg(pressed).border_color(pressed))
            .child(canvas(|_, _, _| (), move |bounds, _, w, _| {
                let center = bounds.center();
                let mut mark = PathBuilder::stroke(px(side / 6.));
                mark.move_to(center + point(px(-0.3 * side), px(0.)));
                mark.line_to(center + point(px(-0.1 * side), px(0.2 * side)));
                mark.line_to(center + point(px(0.3 * side), px(-0.3 * side)));
                if let Ok(path) = mark.build() { w.paint_path(path, rgb(paper)); }
            }).size_full())
    } else {
        let (normal, hover, pressed) = if c.dark {
            (0x858585, 0xacacac, 0x6e6e6e)
        } else {
            (0x767676, 0x4f4f4f, 0x8d8d8d)
        };
        check.bg(rgb(paper)).border_color(rgb(normal))
            .group_hover("checkbox-label", move |n| n.border_color(rgb(hover)))
            .group_active("checkbox-label", move |n| n.border_color(rgb(pressed)))
    }
}

// Size the thumb against the complete scroll area. Its transparent
// border belongs to the hit target and travels with it.
pub(crate) fn document_thumb(viewport: f32, limit: f64, progress: f32) -> (f32, f32) {
    let viewport = viewport.max(1.);
    let total = f64::from(viewport) + limit.round();
    let height = (f64::from(viewport).powi(2) / total).round() as f32;
    let height = height.max(10.).min(viewport);
    ((viewport - height) * progress, height)
}

pub fn grow() -> Div {
    div().flex_1().min_w_0()
}
pub(crate) fn text_style(size: f32, weight: f32, color: u32) -> Div {
    let size=crate::interface::size(size);
    div()
        .font(crate::interface::ui_font(weight))
        .text_size(px(size))
        .line_height(px((size * 1.44).round()))
        .text_color(rgb(color))
        .whitespace_nowrap()
}
pub fn label(text: impl crate::interface::Caption, size: f32, weight: f32, color: u32) -> Div {
    text_style(size, weight, color).child(text.caption())
}
pub fn line(text: impl crate::interface::Caption, size: f32, weight: f32, color: u32) -> Div {
    label(text, size, weight, color).min_w_0().truncate()
}
/// Keep the filter before the dialog and after all background content.
pub(crate) fn backdrop(tint: Rgba, sigma: f32) -> impl IntoElement {
    blur_layer(tint, sigma, true)
}

// A cover preview's backdrop stops at the workspace. Sampling the blank
// strip reserved for the native caption leaves a bright rim on dark shelves.
pub(crate) fn content_backdrop(tint: Rgba, sigma: f32) -> impl IntoElement {
    blur_layer(tint, sigma, false)
}

fn blur_layer(tint: Rgba, sigma: f32, extend: bool) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, _, window, _| {
        let workspace = Bounds::new(point(px(0.), crate::titlebar::height(window)), crate::titlebar::viewport(window));
        let bounds = if extend && bounds == workspace { Bounds::new(Point::default(), window.viewport_size()) } else { bounds };
        #[cfg(target_os = "macos")]
        gpui_platform_apple::backdrop::paint(bounds, tint, sigma, window);
        #[cfg(target_os = "windows")]
        gpui_renderer_d3d11::backdrop::paint(bounds, tint, sigma, window);
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let _ = sigma;
            window.paint_quad(fill(bounds, tint));
        }
    }).absolute().inset_0()
}

#[cfg(target_os = "macos")]
fn mac_rgb(color: &objc2_app_kit::NSColor) -> Option<u32> {
    let rgb = color.colorUsingColorSpace(&objc2_app_kit::NSColorSpace::sRGBColorSpace())?;
    let byte = |v: f64| (v.clamp(0., 1.) * 255.).round() as u32;
    Some(byte(rgb.redComponent()) << 16 | byte(rgb.greenComponent()) << 8 | byte(rgb.blueComponent()))
}

// Original EPUB pages live in an independent light document in the viewer.
#[cfg(target_os = "macos")]
pub(crate) fn document_selection() -> Option<(u32, u32)> {
    use objc2_app_kit::{NSAppearance, NSAppearanceNameAqua, NSColor};
    // AppKit provides the immutable name of the Aqua appearance.
    let appearance = NSAppearance::appearanceNamed(unsafe { NSAppearanceNameAqua })?;
    let colors = std::cell::Cell::new(None);
    appearance.performAsCurrentDrawingAppearance(&block2::StackBlock::new(|| {
        colors.set(mac_rgb(&NSColor::selectedTextBackgroundColor()).zip(mac_rgb(&NSColor::selectedTextColor())));
    }));
    colors.get()
}

#[cfg(windows)]
pub(crate) fn document_selection() -> Option<(u32, u32)> {
    use windows_sys::Win32::Graphics::Gdi::{COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, GetSysColor};
    // Both indices are system colors. COLORREF stores red in the low byte.
    let color = |index| unsafe { GetSysColor(index) }.swap_bytes() >> 8;
    Some((color(COLOR_HIGHLIGHT), color(COLOR_HIGHLIGHTTEXT)))
}

#[cfg(not(any(target_os = "macos", windows)))]
pub(crate) fn document_selection() -> Option<(u32, u32)> { None }

pub(crate) fn summary_marker(open: bool, line: f32, color: u32) -> impl IntoElement {
    let side = crate::interface::size(12.) * 0.66;
    canvas(|_, _, _| (), move |bounds, _, w, _| {
        let mut shape = PathBuilder::fill();
        let vertices = if open { [(0., 0.1), (1., 0.1), (0.5, 1.)] } else { [(0., 0.), (0.87, 0.5), (0., 1.)] };
        let [a, b, d] = vertices.map(|(x, y)| bounds.origin + point(px(side * x), px(side * y)));
        shape.move_to(a);
        shape.line_to(b);
        shape.line_to(d);
        shape.close();
        if let Ok(path) = shape.build() { w.paint_path(path, rgb(color)); }
    }).absolute().left_0().top(px((line - side) * 0.5)).size(px(side))
}

pub(crate) fn disclosure_ring(c: Colors) -> impl IntoElement {
    visible_ring(workspace_focus_color(c), 3., 1.)
}

pub(crate) fn native_ring(c: Colors, radius: f32, outset: f32) -> impl IntoElement {
    visible_ring(workspace_focus_color(c), radius, outset)
}

fn workspace_focus_color(c: Colors) -> u32 {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua};
        // The app's day/night setting can differ from the system appearance.
        // AppKit provides both immutable appearance names.
        let name = unsafe { if c.dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } };
        if let Some(appearance) = NSAppearance::appearanceNamed(name) {
            let color = std::cell::Cell::new(c.accent);
            appearance.performAsCurrentDrawingAppearance(&block2::RcBlock::new(|| {
                color.set(native_focus_color(c.card, c.accent));
            }));
            return color.get();
        }
    }
    native_focus_color(c.card, c.accent)
}

pub(crate) fn native_focus_color(paper: u32, fallback: u32) -> u32 {
    // The browser draws the native summary or dialog outline over its card.
    #[cfg(target_os = "macos")]
    if let Some(color) = mac_rgb(&objc2_app_kit::NSColor::keyboardFocusIndicatorColor()) {
        return mix(paper, color, 0.65);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = paper;
    fallback
}

// GPUI quads need the CSS radius limit for pill-shaped focus outlines.
pub(crate) fn paint_focus(w: &mut Window, frame: Bounds<Pixels>, color: u32, border: f32, radius: f32) {
    let radius = px(radius).min(frame.size.width.min(frame.size.height) * 0.5);
    w.paint_quad(gpui::outline(frame, rgb(color), BorderStyle::default())
        .border_widths(px(border)).corner_radii(radius));
}

// The control decides whether its keyboard focus is still visible.
pub(crate) fn visible_ring(color: u32, radius: f32, outset: f32) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, _, w, _| {
        paint_focus(w, bounds, color, 2., radius);
    }).absolute().inset(px(-outset))
}

pub fn icon(name: &'static str, size: f32, color: u32) -> Svg {
    svg().path(name).size(px(size)).flex_none().text_color(rgb(color))
}
pub fn rule(color: u32, h: f32) -> Div {
    div().w(px(1.)).h(px(h)).flex_none().bg(rgb(color))
}
pub fn hairline(color: u32) -> Div {
    div().w_full().h(px(1.)).flex_none().bg(rgb(color))
}
pub(crate) fn dropdown_shadow() -> Vec<BoxShadow> {
    let mut layers = shadow(0x060e241c, 12., 16.);
    layers.extend(shadow(0x12183015, 2., 4.));
    layers
}

pub(crate) fn dialog_shadow() -> Vec<BoxShadow> {
    let mut layers = shadow(0x08152c26, 16., 30.);
    layers.extend(shadow(0x08152c12, 3., 6.));
    layers
}

// CSS outer shadows stop at the border. A transparent cover or a fading
// page would otherwise show GPUI's filled shadow through the image.
pub(crate) fn paint_outer_shadows(w: &mut Window, frame: Bounds<Pixels>, image: Bounds<Pixels>,
    corners: Corners<Pixels>, shadows: &[BoxShadow]) {
    let outer = w.content_mask().bounds.union(&image);
    for bounds in [
        Bounds::from_corners(outer.origin, point(outer.right(), image.top())),
        Bounds::from_corners(point(outer.left(), image.bottom()), outer.bottom_right()),
        Bounds::from_corners(point(outer.left(), image.top()), image.bottom_left()),
        Bounds::from_corners(image.top_right(), point(outer.right(), image.bottom())),
    ] {
        if bounds.is_empty() { continue; }
        w.with_content_mask(Some(ContentMask { bounds }), |w| {
            w.paint_drop_shadows(frame, corners, shadows);
        });
    }
}

// CSS box-shadow blur is twice the Gaussian standard deviation used by GPUI.
pub(crate) fn css_shadow(color: u32, y: f32, blur: f32) -> Vec<BoxShadow> {
    shadow(color, y, blur * 0.5)
}

pub fn shadow(color: u32, y: f32, radius: f32) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: rgba(color).into(),
        offset: point(px(0.), px(y)),
        blur_radius: px(radius),
        spread_radius: px(0.),
        inset: false,
    }]
}
pub fn card(c: Colors) -> Div {
    col()
        .flex_none()
        .bg(c.surface(c.card))
        .border_1()
        .border_color(rgb(c.line))
        .rounded(c.card_radius())
        .shadow(c.card_shadow())
}
pub fn click(
    node: Div,
    id: impl Into<ElementId>,
    cx: &Context<Desk>,
    action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static,
) -> Stateful<Div> {
    crate::keyboard::click(node,id.into(),cx,action)
}
pub fn button(
    node: Div,
    id: impl Into<ElementId>,
    c: Colors,
    cx: &Context<Desk>,
    action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static,
) -> Stateful<Div> {
    click(node, id, cx, action).hover(move |s| s.bg(rgb(c.hover))).active(move |s| s.bg(rgb(c.tint)))
}

pub(crate) fn primary_button(
    node: Div,
    id: impl Into<ElementId>,
    c: Colors,
    cx: &Context<Desk>,
    action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static,
) -> Stateful<Div> {
    click(node.bg(rgb(c.accent)), id, cx, action)
        .hover(move |s| s.bg(rgb(c.primary_fill(1.))))
        .active(move |s| s.bg(rgb(mix(c.accent, c.ink, 0.22))))
}
pub fn header_hit() -> f32 { crate::interface::size(28.).max(30.) }

pub(crate) fn workspace_header_height() -> f32 { (crate::interface::size(34.) + 12.).max(56.) }

pub(crate) fn footer_hit() -> f32 { crate::interface::size(24.).max(24.) }

pub fn square(name: &'static str, c: Colors) -> Div {
    center().size(px(30.)).flex_none().rounded(c.round(8.)).child(icon(name, 16., c.muted))
}

mod tooltip;
pub(crate) use tooltip::{explain,explanation,placed_tooltip,title_hint};

pub fn caption_width(w:&Window, key:&str, size:f32, weight:f32)->f32 {
    plain_width(w,crate::interface::tr(key),size,weight)
}

pub fn plain_width(w:&Window,text:&str,size:f32,weight:f32)->f32 {
    let run=TextRun{len:text.len(),font:crate::interface::ui_font(weight),color:rgb(0).into(),
        background_color:None,underline:None,strikethrough:None};
    let shaped=w.text_system().shape_line(text.to_owned().into(),px(crate::interface::size(size)),&[run],None);
    f32::from(shaped.width).ceil()
}
pub fn outline(c: Colors) -> Div {
    center()
        .flex_none()
        .gap(px(7.))
        .rounded(c.round(8.))
        .border_1()
        .border_color(rgb(c.line))
        .bg(rgb(c.card))
        .px(px(10.))
        .h(px(30.))
}
pub fn chip(name: &'static str, text: &str, c: Colors) -> Div {
    center()
        .flex_none()
        .rounded(c.round(8.))
        .px(px(9.))
        .h(px(30.))
        .gap(px(5.))
        .bg(rgb(c.tint))
        .child(icon(name, 14., c.accent))
        .child(label(crate::interface::tr(text).to_owned(), 12., 580., c.accent))
}
pub fn dot(size: f32, color: u32) -> Div {
    div().size(px(size)).rounded_full().flex_none().bg(rgb(color))
}
pub fn cover_photo(data: crate::art::Picture, w: f32, h: f32, radius: f32) -> Div {
    div()
        .flex_none()
        .w(px(w))
        .h(px(h))
        .overflow_hidden()
        .rounded(px(radius))
        .child(img(data).size_full().aspect_ratio(w / h.max(1.)).object_fit(ObjectFit::Cover).rounded(px(radius)))
}
pub fn percentage(pct: u8, width: f32, h: f32, bar: u32, track: u32) -> Div {
    div()
        .w(px(width))
        .h(px(h))
        .rounded_full()
        .bg(rgba(track))
        .overflow_hidden()
        .child(div().h_full().rounded_full().w(px(width * pct as f32 / 100.)).bg(rgb(bar)))
}
