//! One selection per loading screen, including the reader and the audio
//! window. Keep just the next still ready while there is no visible loader.
use super::{Collection, Kind, Managed};
use crate::{art::Picture, style};
use anyhow::{Result, ensure};
use gpui::{prelude::*, *};
use image::{AnimationDecoder, Frame, ImageDecoder, codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder}};
use std::{io::Cursor, path::Path, sync::Arc, time::Duration};

const SIDE: u32 = 300;

pub(super) struct Decoded {
    picture: Picture,
    animated: bool,
}

fn still(bytes: &[u8]) -> Result<Decoded> { decode(bytes, true, || true) }

pub(super) fn decode(bytes: &[u8], first_only: bool, active: impl Fn() -> bool) -> Result<Decoded> {
    use image::ImageFormat::*;
    let kind = image::guess_format(bytes)?;
    ensure!(matches!(kind, Gif | Png | Jpeg | WebP), "image format");
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(96 << 20);
    let stream = Cursor::new(bytes);
    let animated = match kind {
        Gif => {
            let mut gif = GifDecoder::new(stream)?;
            gif.set_limits(limits.clone())?;
            Some(gif.into_frames())
        }
        WebP => {
            let mut webp = WebPDecoder::new(stream)?;
            webp.set_limits(limits.clone())?;
            webp.has_animation().then(|| webp.into_frames())
        }
        Png => {
            let mut png = PngDecoder::new(stream)?;
            png.set_limits(limits.clone())?;
            if png.is_apng()? { Some(png.apng()?.into_frames()) } else { None }
        }
        _ => None,
    };
    let moving = animated.is_some();
    let frames = match animated {
        Some(frames) => frames,
        None => {
            let mut reader = image::ImageReader::with_format(Cursor::new(bytes), kind);
            reader.limits(limits);
            let mut bitmap = reader.decode()?;
            if bitmap.width().max(bitmap.height()) > SIDE { bitmap = bitmap.thumbnail(SIDE, SIDE); }
            image::Frames::new(Box::new(std::iter::once(Ok(Frame::new(bitmap.into_rgba8())))))
        }
    };
    let mut decoded = Vec::new();
    let mut pixels = 0u64;
    let mut retained = 0;
    for result in frames {
        ensure!(active(), "cancelled");
        let frame = result?;
        let delay = frame.delay();
        let mut rgba = frame.into_buffer();
        pixels += u64::from(rgba.width()) * u64::from(rgba.height());
        ensure!(pixels <= 128_000_000 && decoded.len() < 600, "animation too large");
        if rgba.width().max(rgba.height()) > SIDE {
            rgba = image::DynamicImage::ImageRgba8(rgba).thumbnail(SIDE, SIDE).into_rgba8();
        }
        retained += rgba.len();
        ensure!(retained <= 64 << 20, "animation too large");
        for pixel in rgba.as_mut().as_chunks_mut::<4>().0 { pixel.swap(0, 2); }
        let delay = if Duration::from(delay) < Duration::from_millis(16) {
            image::Delay::from_numer_denom_ms(16, 1)
        } else { delay };
        decoded.push(Frame::from_parts(rgba, 0, 0, delay));
        if first_only { break; }
    }
    ensure!(!decoded.is_empty(), "empty image");
    Ok(Decoded { picture: Arc::new(RenderImage::new(decoded)), animated: moving })
}

struct Poster {
    source: Managed,
    still: Option<Decoded>,
    ready: bool,
}

impl Poster {
    fn new(source: Managed, cx: &mut Context<Self>) -> Self {
        let input = source.clone();
        let task = cx.background_spawn(async move { input.read().and_then(|bytes| still(&bytes)) });
        cx.spawn(async move |weak, cx| {
            let still = task.await.ok();
            let _ = weak.update(cx, |poster: &mut Self, cx| {
                poster.still = still;
                poster.ready = true;
                cx.notify();
            });
        }).detach();
        cx.on_release(|s, cx| {
            if let Some(frame) = s.still.take() { cx.drop_image(frame.picture, None); }
        }).detach();
        Self { source, still: None, ready: false }
    }
}

// Keep a poster for each visible choice. Only the hovered or keyboard-active
// row can decode an animation. Neither operation consumes a random selection.
#[derive(IntoElement)]
pub(crate) struct Swatch {
    pub(crate) file: Option<Managed>,
    pub(crate) animate: bool,
}

impl RenderOnce for Swatch {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let frame = style::center().size(px(48.)).flex_none().overflow_hidden().rounded(px(5.));
        let picture = match self.file {
            Some(file) => {
                let key = SharedString::from(format!("loading-preview-{}", file.id));
                let poster = w.use_keyed_state(key.clone(), cx, |_, cx| Poster::new(file, cx));
                let preview = poster.read(cx);
                if self.animate && preview.still.as_ref().is_some_and(|s| s.animated) {
                    let motion = SharedString::from(format!("animate-{key}"));
                    let player = w.use_keyed_state(motion, cx, |_, cx| Instance::from_poster(poster, false, cx));
                    return frame.child(player.read(cx).element("preview-animation", cx));
                }
                preview.still.as_ref().map(|still| still.picture.clone())
            }
            None if self.animate => return frame.child(img(style::reader_loading_image())
                .id("preview-default").size_full().object_fit(ObjectFit::Contain)),
            None => {
                static FIRST: std::sync::LazyLock<Option<Decoded>> = std::sync::LazyLock::new(||
                    still(include_bytes!("../../assets/working.gif")).ok());
                FIRST.as_ref().map(|still| still.picture.clone())
            }
        };
        match picture {
            Some(image) => frame.child(img(image).size_full().object_fit(ObjectFit::Contain)),
            None => frame.child(style::icon("Image", 20., 0x8999ab)),
        }
    }
}

struct Deck {
    files: Collection,
    index: usize,
    next: Entity<Poster>,
}

impl Global for Deck {}

pub(crate) fn configured(cx: &App) -> bool { cx.has_global::<Deck>() }

pub(crate) fn configure(files: &Collection, root: &Path, cx: &mut App) {
    if let Some(deck) = cx.try_global::<Deck>() && deck.files == *files
        && deck.next.read(cx).source.root == root { return; }
    let Some(index) = files.choose(false, None) else {
        if cx.has_global::<Deck>() { cx.remove_global::<Deck>(); }
        return;
    };
    let file = files.items[index].file(Kind::Image, root);
    let next = cx.new(|cx| Poster::new(file, cx));
    cx.set_global(Deck { files: files.clone(), index, next });
}

pub(crate) struct Instance {
    poster: Entity<Poster>,
    animated: Option<Picture>,
    reduced: bool,
}

impl Instance {
    fn new(reduced: bool, cx: &mut Context<Self>) -> Self {
        let deck = cx.global::<Deck>();
        let poster = deck.next.clone();
        if let Some(index) = deck.files.choose(false, Some(deck.index)) && index != deck.index {
            let file = deck.files.items[index].file(Kind::Image, &poster.read(cx).source.root);
            let next = cx.new(|cx| Poster::new(file, cx));
            let deck = cx.global_mut::<Deck>();
            deck.index = index;
            deck.next = next;
        }
        Self::from_poster(poster, reduced, cx)
    }

    fn from_poster(poster: Entity<Poster>, reduced: bool, cx: &mut Context<Self>) -> Self {
        let mut loader = Self { poster, animated: None, reduced };
        if loader.poster.read(cx).ready {
            loader.animate(cx);
        } else {
            cx.observe(&loader.poster, |s, _, cx| { s.animate(cx); cx.notify(); }).detach();
        }
        cx.on_release(|s, cx| {
            if let Some(image) = s.animated.take() { cx.drop_image(image, None); }
        }).detach();
        loader
    }

    pub(crate) fn start<T: 'static>(reduced: bool, cx: &mut Context<T>) -> Option<Entity<Self>> {
        if !cx.has_global::<Deck>() { return None; }
        let image = cx.new(|cx| Self::new(reduced, cx));
        cx.observe(&image, |_, _, cx| cx.notify()).detach();
        Some(image)
    }

    fn animate(&mut self, cx: &mut Context<Self>) {
        let poster = self.poster.read(cx);
        if self.reduced || !poster.still.as_ref().is_some_and(|p| p.animated) { return; }
        let input = poster.source.clone();
        cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(Duration::from_millis(80)).await;
            let owner = AnyWeakEntity::from(weak.clone());
            if !owner.is_upgradable() { return; }
            let result = cx.background_spawn(async move {
                input.read().and_then(|bytes| decode(&bytes, false, || owner.is_upgradable()))
            }).await;
            if let Ok(image) = result {
                let _ = weak.update(cx, |s, cx| {
                    s.animated = Some(image.picture);
                    cx.notify();
                });
            }
        }).detach();
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn probe(&self, cx: &App) -> (String, usize) {
        (self.poster.read(cx).source.id.clone(), self.picture(cx).map_or(0, |pic| pic.frame_count()))
    }

    fn picture(&self, cx: &App) -> Option<Picture> {
        self.animated.clone().or_else(|| self.poster.read(cx).still.as_ref().map(|s| s.picture.clone()))
    }

    pub(crate) fn element(&self, id: &'static str, cx: &App) -> AnyElement {
        if let Some(pic) = self.picture(cx) {
            img(pic).id(id).size_full().object_fit(ObjectFit::Contain).into_any_element()
        } else if !self.reduced && self.poster.read(cx).ready {
            img(style::reader_loading_image()).id(id).size_full().into_any_element()
        } else {
            style::center().size_full().child(style::icon("Image", 32., 0x8999ab)).into_any_element()
        }
    }
}

#[derive(IntoElement)]
pub(crate) struct Indicator(pub &'static str);

impl RenderOnce for Indicator {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        if !cx.has_global::<Deck>() {
            return img(style::reader_loading_image()).id(self.0).size_full().into_any_element();
        }
        let loader = w.use_keyed_state(self.0, cx, |_, cx| Instance::new(false, cx));
        loader.read(cx).element(self.0, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::{decode, still};
    use image::{ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;

    #[test]
    fn still_keeps_aspect_transparency_and_native_color_channels() {
        for format in [ImageFormat::Png, ImageFormat::WebP] {
            let pixels = RgbaImage::from_pixel(600, 300, Rgba([30, 20, 10, 128]));
            let mut data = Cursor::new(Vec::new());
            pixels.write_to(&mut data, format).unwrap();
            let frame = still(data.get_ref()).unwrap();
            assert!(!frame.animated);
            let size = frame.picture.size(0);
            assert_eq!((size.width.0, size.height.0), (300, 150));
            assert_eq!(&frame.picture.as_bytes(0).unwrap()[..4], &[10, 20, 30, 128]);
        }
    }

    #[test]
    fn preview_matches_the_first_frame_and_disposed_loaders_stop_decoding() {
        let gif = include_bytes!("../../assets/working.gif");
        let preview = still(gif).unwrap();
        let animation = decode(gif, false, || true).unwrap();
        assert!(preview.animated && animation.animated);
        assert_eq!(preview.picture.frame_count(), 1);
        assert!(animation.picture.frame_count() > 1);
        assert_eq!(preview.picture.as_bytes(0), animation.picture.as_bytes(0));
        let frames = std::cell::Cell::new(0);
        let cancelled = decode(gif, false, || {
            frames.set(frames.get() + 1);
            frames.get() < 2
        });
        assert!(cancelled.is_err());
        assert_eq!(frames.get(), 2);
    }
}
