use gpui::*;
use gpui::prelude::FluentBuilder;
use crate::Desk;

use crate::appearance::{Theme, palette::TONES};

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

    pub fn surface(self, color: u32) -> Rgba { rgba((color << 8) | u32::from(self.surface)) }

    pub fn inactive(self) -> Self { Self { muted: self.disabled, ..self } }

    pub fn caption(self) -> u32 {
        if self.backdrop { mix(self.muted, self.ink, 0.48) } else { self.muted }
    }

    pub fn round(self, normal: f32) -> Pixels {
        px(match self.radius { 0 => 0., 2 => 12., 3 => 22., _ => normal })
    }

    pub fn card_radius(self) -> Pixels {
        px(match self.radius { 0 => 0., 2 => 20., 3 => 26., _ => 16. })
    }

    pub fn heading(self, text: impl crate::interface::Caption, size: f32, weight: f32) -> Div {
        label(text, size, weight, self.ink).when(self.classic, |title| {
            title.font_family(if cfg!(target_os = "macos") { "AppleMyungjo" }
                else if cfg!(target_os = "windows") { "Batang" } else { "Noto Serif CJK KR" })
        })
    }
}

thread_local! {
    static CHROME: std::cell::Cell<Colors> = std::cell::Cell::new(Colors::new(false, 0));
}

// Match the two settings shared with the original viewer. Never propagate
// wallpaper, workspace brightness or corner choices to the reading surface.
pub(crate) fn sync_chrome(c: Colors, index: usize, cx: &mut App) {
    let previous = chrome();
    if previous.dark != c.dark || previous.accent != c.accent || previous.tint != c.tint {
        CHROME.set(Colors::new(c.dark, index));
        cx.refresh_windows();
    }
}

pub(crate) fn chrome() -> Colors { CHROME.get() }

pub fn focus_color(c: Colors, focused: bool) -> Rgba {
    if focused { rgb(c.accent) } else { rgba(0) }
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
pub fn grow() -> Div {
    div().flex_1().min_w_0()
}
pub fn label(text: impl crate::interface::Caption, size: f32, weight: f32, color: u32) -> Div {
    let size=crate::interface::size(size);
    div()
        .font(crate::interface::ui_font(weight))
        .text_size(px(size))
        .line_height(px((size * 1.44).round()))
        .text_color(rgb(color))
        .whitespace_nowrap()
        .child(text.caption())
}
pub fn line(text: impl crate::interface::Caption, size: f32, weight: f32, color: u32) -> Div {
    label(text, size, weight, color).min_w_0().truncate()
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
        .shadow(if c.classic { shadow(0x6758390b, 2., 4.) } else { shadow(0x142b3b08, 3., 10.) })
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
pub fn square(name: &'static str, c: Colors) -> Div {
    center().size(px(30.)).flex_none().rounded(c.round(7.)).child(icon(name, 15., c.muted))
}

struct Explanation(SharedString, Colors);

impl Render for Explanation {
    fn render(&mut self, w:&mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let c=self.1;
        col().max_w((w.viewport_size().width-px(32.)).min(px(590.))).gap(px(3.))
            .px(px(10.)).py(px(6.)).rounded(px(7.)).border_1().border_color(rgb(c.line))
            .bg(rgb(c.card)).shadow(shadow(0x10213d24,4.,10.))
            .children(self.0.lines().map(|text|line(text.to_owned(),12.,560.,c.ink)))
    }
}

pub(crate) fn explanation(text:String,c:Colors,cx:&mut App)->AnyView{
    cx.new(|_|Explanation(text.into(),c)).into()
}

pub fn explain(node:Stateful<Div>, text:impl crate::interface::Caption, c:Colors)->Stateful<Div> {
    let content=text.caption();
    crate::keyboard::describe(&content);
    node.tooltip(move|_,cx|cx.new(|_|Explanation(content.clone(),c)).into())
}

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
        .rounded(c.round(7.))
        .border_1()
        .border_color(rgb(c.line))
        .bg(rgb(c.card))
        .px(px(10.))
        .h(px(30.))
}
pub fn chip(name: &'static str, text: &str, c: Colors) -> Div {
    center()
        .flex_none()
        .rounded(c.round(7.))
        .px(px(9.))
        .h(px(30.))
        .gap(px(5.))
        .bg(rgb(c.tint))
        .child(icon(name, 14., c.accent))
        .child(label(crate::interface::tr(text).to_owned(), 12., 620., c.accent))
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
        .child(img(data).w(px(w)).h(px(h)).object_fit(ObjectFit::Cover).rounded(px(radius)))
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
