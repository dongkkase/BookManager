//! Keep the original preview available during scrolling and zoom changes.
//! Downsample from its in-memory pixels on a worker once a row is visible.
use super::{raster, Picture};
use crate::Desk;
use gpui::{App, AppContext, Context, ImageId, Window};
use image::{ImageBuffer, Rgba, imageops};
use std::{cell::RefCell, collections::{HashMap, HashSet}};

const LIMIT: usize = 32;
const BYTES: usize = 16 * 1024 * 1024;
const WORKERS: usize = 3;

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct Target(ImageId, u32, u32);

impl Target {
    fn new(image: &Picture, width: f32, height: f32, density: f32, contain: bool) -> Option<Self> {
        let (a, b) = raster::dimensions(image);
        if a == 0 || b == 0 || a.saturating_mul(b) > 16_000_000 || width <= 0. || height <= 0. { return None; }
        let (x, y) = (width / a as f32, height / b as f32);
        let fit = if contain { x.min(y) } else { x.max(y) } * density;
        if !(fit > 0. && fit < 1.) { return None; }
        let w = (a as f32 * fit).ceil() as u32;
        let h = (b as f32 * fit).ceil() as u32;
        (w < a && h < b && w * h <= 1_000_000).then_some(Self(image.id, w, h))
    }

    fn resize(self, source: &Picture) -> Option<Picture> {
        let (a, b) = raster::dimensions(source);
        let data = ImageBuffer::<Rgba<u8>, _>::from_raw(a, b, source.as_bytes(0)?)?;
        Some(raster::texture(imageops::resize(&data, self.1, self.2, imageops::FilterType::Triangle)))
    }
}

#[derive(Default)]
struct Frame {
    density: f32,
    bytes: usize,
    visible: HashSet<Target>,
    waiting: Vec<(Target, Picture)>,
    busy: HashSet<Target>,
    ready: HashMap<Target, Option<Picture>>,
}

#[derive(Default)]
pub(crate) struct Thumbnails(RefCell<Frame>);

impl Thumbnails {
    pub(crate) fn begin(&mut self, w: &mut Window, cx: &mut App) {
        let frame = self.0.get_mut();
        frame.ready.retain(|key, picture| {
            if frame.visible.contains(key) { return true; }
            if let Some(image) = picture.take() { cx.drop_image(image, Some(w)); }
            false
        });
        frame.density = w.scale_factor();
        frame.visible.clear();
        frame.waiting.clear();
        frame.bytes = 0;
    }

    pub(crate) fn fit(&self, image: Picture, width: f32, height: f32, contain: bool) -> Picture {
        let mut frame = self.0.borrow_mut();
        let Some(key) = Target::new(&image, width, height, frame.density, contain) else { return image; };
        if !frame.visible.contains(&key) {
            let bytes = key.1 as usize * key.2 as usize * 4;
            if frame.visible.len() == LIMIT || frame.bytes + bytes > BYTES { return image; }
            frame.visible.insert(key);
            frame.bytes += bytes;
            if !frame.ready.contains_key(&key) && !frame.busy.contains(&key) {
                frame.waiting.push((key, image.clone()));
            }
        }
        frame.ready.get(&key).and_then(Clone::clone).unwrap_or(image)
    }
}

impl Desk {
    // Virtual rows are produced during layout, after the rest of the view.
    pub(crate) fn resize_thumbnails(&mut self, cx: &mut Context<Self>) {
        let frame = self.thumbnails.0.get_mut();
        let count = frame.waiting.len().min(WORKERS - frame.busy.len());
        for (target, image) in frame.waiting.drain(..count) {
            frame.busy.insert(target);
            let task = cx.background_spawn(async move { target.resize(&image) });
            cx.spawn(async move |this, cx| {
                let result = task.await;
                let _ = this.update(cx, |desk, cx| {
                    let frame = desk.thumbnails.0.get_mut();
                    frame.busy.remove(&target);
                    if frame.visible.contains(&target) {
                        frame.ready.insert(target, result);
                        cx.notify();
                    } else if !frame.waiting.is_empty() {
                        desk.resize_thumbnails(cx);
                    }
                });
            }).detach();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Target, Thumbnails, LIMIT, raster};
    use image::{RgbaImage, Rgba};

    #[test]
    fn smooth_previews_preserve_aspect_ratio_density_and_original_for_zoom() {
        let source = raster::texture(RgbaImage::from_fn(240, 120, |x, _| {
            Rgba([if x % 2 == 0 { 255 } else { 0 }, 22, 64, 255])
        }));
        let cover = Target::new(&source, 30., 45., 2., false).unwrap();
        assert_eq!((cover.1, cover.2), (180, 90));
        let fit = Target::new(&source, 30., 45., 1., true).unwrap();
        assert_eq!((fit.1, fit.2), (30, 15));
        assert!(Target::new(&source, 100., 120., 1., false).is_none());
        let smaller = fit.resize(&source).unwrap();
        assert_eq!(raster::dimensions(&source), (240, 120));
        let pixel = &smaller.as_bytes(0).unwrap()[44..48];
        assert!((126..=129).contains(&pixel[0]));
        assert_eq!(&pixel[1..], &[22, 64, 255]);
        let mut cache = Thumbnails::default();
        cache.0.get_mut().density = 1.;
        for size in 1..=80 {
            cache.fit(source.clone(), size as f32, 50., true);
        }
        assert_eq!(cache.0.get_mut().waiting.len(), LIMIT);
    }
}
