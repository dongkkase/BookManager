use super::*;
use crate::style::mix;

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub compact: bool,
    pub short: bool,
    pub narrow: bool,
    pub outer: f32,
    pub gap: f32,
    pub padding: f32,
    pub sidebar: f32,
    pub label: f32,
    pub control: f32,
    pub form: f32,
}

impl Layout {
    pub fn new(desk: &Desk) -> Self { Self::for_size(desk.width, desk.height) }

    fn for_size(width: f32, height: f32) -> Self {
        let compact = width <= 1240. || height <= 790.;
        let short = height <= 700.;
        let narrow = width <= 1120.;
        let outer = if compact { 12. } else { 24. };
        let gap = if compact { 9. } else { 14. };
        let padding = if compact { 10. } else { 16. };
        let small = interface::size(12.);
        let sidebar = if narrow { 213. } else { (width * 0.2).max(18. * small).clamp(243., 356.) };
        let label = Self::label_width(width, small);
        let control = interface::size(28.).max(28.);
        // The scroll gutter belongs to the form, outside both columns.
        let form = width - 2. * (outer + padding + 1.) - sidebar - gap - 10.;
        Self { compact, short, narrow, outer, gap, padding, sidebar, label, control, form }
    }

    pub fn label_width(width: f32, font_size: f32) -> f32 {
        let em = if interface::current() == interface::language("ko") { 7. } else { 8.5 };
        (em * font_size).max(if width <= 1120. { 85. } else { (width * 0.077).clamp(94., 146.) })
    }

    pub fn bottom(self) -> f32 { if self.compact { 10. } else { 14. } }

    pub fn action(self) -> f32 { self.control.max(34.) }

    pub fn field(self) -> f32 { if self.short { self.control } else { self.control.max(36.) } }

    pub fn input_width(self) -> f32 { ((self.form - self.label - 54. - 18.) * 0.5).max(1.) }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tone { Neutral, Tonal, Primary, Danger }

pub(super) fn button_size() -> f32 {
    (interface::size(12.) + interface::size(13.)) * 0.5
}

pub(super) fn dialog_caption(title: impl interface::Caption, weight: f32, ink: u32) -> Div {
    let size = button_size();
    label(title, 12., weight, ink).text_size(px(size)).line_height(px((size * 1.28).max(14.)))
}

pub(super) fn button_line(title: impl interface::Caption, weight: f32, ink: u32, w: &Window) -> ShapedLine {
    style::Lettering::workspace_at_size(button_size(), weight, ink).shape_weighted(&title.caption(), w)
}

pub(super) fn shortcut_line(key: &str, weight: f32, ink: u32, w: &Window) -> ShapedLine {
    let size = (interface::size(10.) + interface::size(11.)) * 0.5;
    // MetadataWorkspace.css resets the inherited letter spacing on kbd.
    style::Lettering { size, weight, ink, spacing: 0. }.shape_weighted(key, w)
}

pub(super) fn shortcut(line: ShapedLine, ink: u32, bg: u32, dialog: bool) -> Div {
    let height = if dialog { interface::size(12.) } else { f32::from(line.font_size) * 1.1 };
    center().flex_none().child(style::shaped_caption(line, height))
        .min_w(px(17.)).border_1().rounded(px(4.))
        .border_color(rgb(mix(bg, ink, 0.27))).px(px(4.)).py(px(2.))
}

fn action_frame(layout: Layout, c: Colors, tone: Tone, over: f32) -> (Div, u32, u32) {
    let (ink, bg, edge) = match tone {
        Tone::Danger => (c.danger, mix(c.card,c.danger,over*0.09), c.line),
        Tone::Neutral => (mix(c.ink,c.accent,over), mix(c.card,c.hover,over), c.line),
        Tone::Tonal => (c.accent, mix(c.tint,c.hover,over), mix(c.tint,c.hover,over)),
        Tone::Primary => (c.button, mix(c.accent,c.ink,over*0.14), mix(c.accent,c.ink,over*0.14)),
    };
    let face = center().h(px(layout.action())).flex_none().gap(px(6.)).rounded(px(8.)).border_1()
        .px(px(if layout.compact { 8. } else { 11. })).border_color(rgb(edge)).bg(rgb(bg))
        .shadow(shadow(0x27364408, 1., 2.));
    (face, ink, bg)
}

pub(super) fn action_at(layout: Layout, c: Colors, tone: Tone,
    (symbol, title, key): (&'static str, &'static str, &str), over: f32, w: &Window) -> Div {
    let (face, ink, bg) = action_frame(layout, c, tone, over);
    face.when(!symbol.is_empty(), |n| n.child(icon(symbol, 15., ink)))
        .child(style::shaped_caption(button_line(title, 560., ink, w), button_size() * 1.25))
        .when(!key.is_empty(), |n| n.child(shortcut(shortcut_line(key, 560., ink, w), ink, bg, false)))
}

pub(super) fn save_button(layout: Layout, c: Colors, tone: Tone, title: String, key: &'static str, effect: comic_button::Effect, w: &Window) -> Div {
    let (face, ink, bg) = action_frame(layout, c, tone, effect.over);
    let title = button_line(title, 560., ink, w);
    let key = shortcut_line(key, 560., ink, w);
    let keycap = shortcut(key.clone(), ink, bg, false);
    let style = comic_button::Face { ink, bg, split: if layout.compact { 27. } else { 30. } };
    effect.face(face, style::shaped_caption(title.clone(), button_size() * 1.25), Some(keycap), style,
        move |_| (title, Some(key)))
}

pub(super) fn check(checked: bool, c: Colors) -> Div {
    center().flex_none().group("checkbox-label").child(style::native_checkbox(interface::size(15.), checked, c))
}

#[cfg(test)]
mod tests {
    use super::{Layout, interface};

    #[test]
    fn wide_short_and_compact_metadata_columns_follow_the_same_breakpoints() {
        interface::with_language(0, || {
            let full = Layout::for_size(1440., 875.);
            assert_eq!((full.sidebar, full.form, full.field()), (288., 1046., 36.));
            let wide = Layout::for_size(1920., 1141.);
            assert_eq!((wide.sidebar, wide.form, wide.label), (356., 1458., 146.));
            let compact = Layout::for_size(1180., 760.);
            assert_eq!((compact.sidebar, compact.form, compact.label), (243., 872., 94.));
            let small = Layout::for_size(808., 590.);
            assert_eq!((small.sidebar, small.form, small.label, small.field()), (213., 530., 85., 28.));
        });
    }
}
