use gpui::*;
use crate::Desk;

pub const ACCENTS: [(&str, u32, u32); 8] = [
    ("블루", 0x155bce, 0x92baff),
    ("인디고", 0x5940cc, 0xb8a7ff),
    ("민트", 0x047763, 0x65d9be),
    ("로즈", 0xb82d5f, 0xff90b8),
    ("오렌지", 0xa24c0e, 0xffb673),
    ("포레스트", 0x36743e, 0x92d697),
    ("플럼", 0x8c3895, 0xe3a0e9),
    ("슬레이트", 0x486074, 0xb4c9df),
];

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
        let (_, light, night) = ACCENTS[index];
        if dark {
            Self {
                dark,
                bg: 0x101519,
                panel: 0x151d22,
                card: 0x192025,
                soft: 0x1a2329,
                hover: 0x232f36,
                ink: 0xf0f5f6,
                muted: 0xa5b5bf,
                line: 0x2d3940,
                edge: 0x43535e,
                accent: night,
                tint: mix(0x101519, night, 0.16),
                button: 0x0f1b24,
                good: 0x66e2bf,
                gold: 0xffc16d,
            }
        } else {
            Self {
                dark,
                bg: 0xffffff,
                panel: 0xf8fafb,
                card: 0xffffff,
                soft: 0xf2f6f7,
                hover: 0xebeef5,
                ink: 0x17242c,
                muted: 0x506475,
                line: 0xd9e3e8,
                edge: 0xb8c5cc,
                accent: light,
                tint: mix(0xffffff, light, 0.105),
                button: 0xffffff,
                good: 0x087057,
                gold: 0x965006,
            }
        }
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
        .bg(rgb(c.card))
        .border_1()
        .border_color(rgb(c.line))
        .rounded(px(16.))
        .shadow(shadow(0x142b3b08, 3., 10.))
}
pub fn click(
    node: Div,
    id: impl Into<ElementId>,
    cx: &Context<Desk>,
    action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static,
) -> Stateful<Div> {
    node.id(id).cursor_pointer().on_click(cx.listener(move |desk, _, window, cx| {
        cx.stop_propagation();
        action(desk, window, cx);
        cx.notify();
    }))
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
    center().size(px(30.)).flex_none().rounded(px(7.)).child(icon(name, 15., c.muted))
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
    node.tooltip(move|_,cx|cx.new(|_|Explanation(content.clone(),c)).into())
}

pub fn caption_width(w:&Window, key:&str, size:f32, weight:f32)->f32 {
    let text=crate::interface::tr(key);
    let run=TextRun{len:text.len(),font:crate::interface::ui_font(weight),color:rgb(0).into(),
        background_color:None,underline:None,strikethrough:None};
    let shaped=w.text_system().shape_line(text.to_owned().into(),px(crate::interface::size(size)),&[run],None);
    f32::from(shaped.width).ceil()
}
pub fn outline(c: Colors) -> Div {
    center()
        .flex_none()
        .gap(px(7.))
        .rounded(px(7.))
        .border_1()
        .border_color(rgb(c.line))
        .bg(rgb(c.card))
        .px(px(10.))
        .h(px(30.))
}
pub fn chip(name: &'static str, text: &str, c: Colors) -> Div {
    center()
        .flex_none()
        .rounded(px(7.))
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
