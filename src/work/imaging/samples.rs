use super::*;
use image::{RgbaImage, imageops};
use recipe::FILTERS;

pub(super) struct Samples(Vec<Picture>);

// Match the CSS filter applied to the small preset swatches. The large
// preview and saved output both use the full adjustment recipe.
fn filter(image: &mut RgbaImage, settings: [i16; 6]) {
    let [brightness, contrast, saturation, warmth, _, _] = settings.map(f32::from);
    let brightness = 1. + brightness / 100.;
    let contrast = 2_f32.powf(contrast / 50.);
    let amount = 1. + saturation / 100.;
    let sepia = warmth.max(0.) / 200.;
    let (sin, cos) = warmth.min(0.).to_radians().sin_cos();
    let clip = |v: f32| v.clamp(0., 255.);
    for pixel in image.pixels_mut() {
        let [r, g, b, _] = pixel.0.map(|v| clip((clip(v as f32 * brightness) - 127.5) * contrast + 127.5));
        let gray = 0.213 * r + 0.715 * g + 0.072 * b;
        let [r, g, b] = [r, g, b].map(|v| clip(gray + amount * (v - gray)));
        let values = if warmth > 0. {
            let brown = [0.393*r + 0.769*g + 0.189*b, 0.349*r + 0.686*g + 0.168*b, 0.272*r + 0.534*g + 0.131*b];
            std::array::from_fn(|i| [r, g, b][i] * (1. - sepia) + brown[i] * sepia)
        } else {
            let gray = 0.213 * r + 0.715 * g + 0.072 * b;
            let delta = [b - gray, 0.143*r + 0.14*g - 0.283*b, gray - r];
            std::array::from_fn::<_, 3, _>(|i| gray + cos * ([r, g, b][i] - gray) + sin * delta[i])
        };
        pixel.0[..3].copy_from_slice(&values.map(|v| clip(v).round() as u8));
    }
}

impl Samples {
    pub fn new(source: &RgbaImage) -> Self {
        let (width, height) = source.dimensions();
        let (x, y, w, h) = Area::FULL.fit(1.625, (width, height)).pixels((width, height));
        let small = render::preview(imageops::crop_imm(source, x, y, w, h).to_image(), 192);
        Self(FILTERS.iter().enumerate().map(|(i, (_, recipe))| {
            let mut thumb = small.clone();
            if i != 0 { filter(&mut thumb, *recipe); }
            art::texture(thumb)
        }).collect())
    }

    pub fn release(self, w: &mut Window, cx: &mut Context<Desk>) {
        for image in self.0 { cx.drop_image(image, Some(w)); }
    }

    pub fn sample(&self, index: usize, frame: bool) -> Div {
        let node = div().w_full().h(px(64.)).relative().flex_none().overflow_hidden();
        let pic = img(self.0[if frame { 0 } else { index }].clone()).size_full().min_w_0().min_h_0().object_fit(ObjectFit::Cover);
        if !frame { return node.rounded(px(3.)).child(pic); }
        let node = node.bg(rgb(0xffffff));
        let node = match index {
            1 => node.p(px(7.)),
            2 => node.rounded(px(18.)),
            3 => node.p(px(3.)),
            4 => node.border_2().border_color(rgb(0xdddddd)).p(px(5.))
                .child(div().absolute().inset(px(3.)).border_2().border_color(rgb(0xdddddd))),
            5 => node.p(px(7.)).shadow(vec![BoxShadow { color: rgba(0x00000099).into(), inset: true,
                offset: point(px(3.), px(3.)), blur_radius: px(9.), spread_radius: px(0.) }]),
            6 | 7 => node.p(px(6.)).child(canvas(|_, _, _| (), move |bounds, _, window, _| {
                let color = rgb(if index == 6 { 0x222222 } else { 0xffffff });
                let width = f32::from(bounds.size.width) - 6.;
                let height = f32::from(bounds.size.height) - 6.;
                for (horizontal, span) in [(true, width), (false, height)] {
                    let count = (span / 12.).round().max(1.) as usize;
                    for i in 0..=count {
                        let start = span * i as f32 / count as f32;
                        for far in [false, true] {
                            let offset = if horizontal { point(px(start), px(if far { height } else { 0. })) }
                                else { point(px(if far { width } else { 0. }), px(start)) };
                            let dot = Bounds::new(bounds.origin + offset, size(px(6.), px(6.)));
                            window.paint_quad(fill(dot, color).corner_radii(px(3.)));
                        }
                    }
                }
            }).absolute().inset_0()),
            _ => node,
        };
        node.child(pic)
    }
}
