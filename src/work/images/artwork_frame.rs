use super::*;

// CSS drop-shadow follows the non-transparent pixels. Prepare a small alpha
// plane on the decode worker, never a full resolution blur per rendered frame.
pub(in crate::work) struct Artwork {
    pub picture: Picture,
    shade: Option<(Picture, f32, f32)>,
}

impl Artwork {
    pub fn new(picture: Picture) -> Self {
        Self { shade: silhouette(&picture), picture }
    }

    pub fn frame(&self, width: f32, height: f32, small: bool) -> Div {
        let mut frame = div().relative().flex_none().w(px(width)).h(px(height));
        let (offset, radius) = if small { (2., 3.) } else { (3., 5.) };
        if let Some((shade, x_pad, y_pad)) = &self.shade {
            let (x, y) = (width * x_pad, height * y_pad);
            frame = frame.child(img(shade.clone()).absolute().left(px(-x)).top(px(offset - y))
                .w(px(width + x * 2.)).h(px(height + y * 2.)).opacity(if small { 0.74 } else { 1. }));
        } else {
            frame = frame.rounded(px(4.)).shadow(shadow(if small { 0x08152c25 } else { 0x08152c32 }, offset, radius * 2.));
        }
        frame.child(img(self.picture.clone()).size_full().rounded(px(if small { 3. } else { 4. })).object_fit(ObjectFit::Contain))
    }

    pub fn release(self, w: &mut Window, cx: &mut Context<Desk>) {
        if let Some((shade, _, _)) = self.shade { cx.drop_image(shade, Some(w)); }
        cx.drop_image(self.picture, Some(w));
    }
}

fn silhouette(picture: &Picture) -> Option<(Picture, f32, f32)> {
    let bytes = picture.as_bytes(0)?;
    if bytes.as_chunks::<4>().0.iter().all(|p| p[3] == 255) { return None; }
    let size = picture.size(0);
    let (w, h) = (u32::from(size.width), u32::from(size.height));
    if w == 0 || h == 0 { return None; }
    let (width, height) = ((w * 112 / w.max(h)).max(1), (h * 112 / w.max(h)).max(1));
    const PAD: u32 = 9;
    let mut alpha = image::GrayImage::new(width + PAD * 2, height + PAD * 2);
    for y in 0..height {
        for x in 0..width {
            let index = (y * h / height * w + x * w / width) as usize;
            alpha.put_pixel(x + PAD, y + PAD, image::Luma([bytes[index * 4 + 3]]));
        }
    }
    let blurred = image::imageops::blur(&alpha, 2.8);
    let mask = image::RgbaImage::from_fn(blurred.width(), blurred.height(), |x, y| {
        let value = u16::from(blurred.get_pixel(x, y).0[0]) * 50 / 255;
        image::Rgba([8, 21, 44, value as u8])
    });
    Some((art::texture(mask), PAD as f32 / width as f32, PAD as f32 / height as f32))
}
