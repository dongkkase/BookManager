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

    pub fn action(self) -> f32 { self.control.max(34.) }

    pub fn field(self) -> f32 { if self.short { self.control } else { self.control.max(36.) } }

    pub fn input_width(self) -> f32 { ((self.form - self.label - 54. - 18.) * 0.5).max(1.) }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tone { Neutral, Tonal, Primary, Danger }

pub(super) fn action(layout: Layout, c: Colors, tone: Tone, symbol: &'static str, title: impl interface::Caption, key: &str) -> Div {
    action_at(layout,c,tone,symbol,title,key,0.)
}

pub(super) fn action_at(layout: Layout, c: Colors, tone: Tone, symbol: &'static str, title: impl interface::Caption, key: &str, over: f32) -> Div {
    let (ink, bg, edge) = match tone {
        Tone::Danger => (c.danger, mix(c.card,c.danger,over*0.09), c.line),
        Tone::Neutral => (mix(c.ink,c.accent,over), mix(c.card,c.hover,over), c.line),
        Tone::Tonal => (c.accent, mix(c.tint,c.hover,over), mix(c.tint,c.hover,over)),
        Tone::Primary => (c.button, mix(c.accent,c.ink,over*0.14), mix(c.accent,c.ink,over*0.14)),
    };
    center().h(px(layout.action())).flex_none().gap(px(6.)).rounded(px(8.)).border_1()
        .px(px(if layout.compact { 8. } else { 11. })).border_color(rgb(edge)).bg(rgb(bg))
        .shadow(shadow(0x27364408, 1., 2.))
        .when(!symbol.is_empty(), |n| n.child(icon(symbol, 15., ink)))
        .child(label(title, 12.5, 560., ink))
        .when(!key.is_empty(), |n| n.child(label(key.to_owned(), 10.5, 560., ink)
            .line_height(px(interface::size(12.))).border_1().rounded(px(4.))
            .border_color(rgb(mix(bg, ink, 0.3))).px(px(4.)).py(px(2.))))
}

pub(super) fn check(checked: bool, c: Colors) -> Div {
    center().size(px(interface::size(15.))).flex_none().rounded(px(2.)).border_1()
        .border_color(rgb(if checked { c.accent } else { c.muted })).bg(rgb(if checked { c.accent } else { c.card }))
        .when(checked, |n| n.child(icon("Check", 13., c.button)))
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
