use super::*;
use crate::import::Identity;

#[derive(Clone,PartialEq)]
pub(super) struct Target {
    pub path:PathBuf,
    pub stamp:Identity,
    pub index:usize,
}

#[derive(Default)]
pub(super) struct Preview {
    target:Option<Target>,
    pub image:Option<Picture>,
    shadow: Option<Picture>,
    shared_cover: bool,
    pub loading:bool,
    pub rendered_size: std::rc::Rc<std::cell::Cell<[f32; 2]>>,
    #[cfg(feature = "visual-checks")]
    pub filtered: std::cell::Cell<bool>,
    task:Option<Task<()>>,
    signal:Progress,
    reading: Arc<std::sync::Mutex<()>>,
}

impl Preview {
    fn assign(&mut self,target:Option<Target>,w:&mut Window,cx:&mut Context<Desk>)->bool {
        if self.target==target {return false;}
        self.signal.cancel();
        self.signal=Progress::default();
        self.task=None;
        self.target=target;
        self.loading=self.target.is_some();
        if let Some(old)=self.image.take() {cx.drop_image(old,Some(w));}
        if let Some(old) = self.shadow.take() { cx.drop_image(old, Some(w)); }
        self.loading
    }
}

const PAD: u32 = 16;

// Only a transparent image needs a shadow texture. Generate it from a small
// alpha mask on the same worker as the preview, never during resize or paint.
fn shadow_mask(raster: &image::RgbaImage) -> Option<image::RgbaImage> {
    let (w, h) = raster.dimensions();
    if w == 0 || h == 0 || raster.pixels().all(|p| p[3] == 255) { return None; }
    let scale = 180. / w.max(h) as f32;
    let (sx, sy) = ((w as f32 * scale).round().max(1.) as u32, (h as f32 * scale).round().max(1.) as u32);
    let sample = image::imageops::thumbnail(raster, sx, sy);
    let mut alpha = image::GrayImage::new(sx + PAD * 2, sy + PAD * 2);
    for (x, y, pixel) in sample.enumerate_pixels() {
        alpha.put_pixel(x + PAD, y + PAD, image::Luma([pixel[3]]));
    }
    let soft = image::imageops::fast_blur(&alpha, 4.5);
    Some(image::RgbaImage::from_fn(soft.width(), soft.height(), |x, y| {
        let opacity = (soft.get_pixel(x, y)[0] as u16 * 38 + 127) / 255;
        image::Rgba([20, 36, 58, opacity as u8])
    }))
}

impl Desk {
    pub(super) fn archive_picture(&self, slot: usize) -> Option<impl IntoElement + use<>> {
        let preview = self.archive_preview(slot);
        let source = preview.image.as_ref()?;
        // The cover and first page can share a decode, but their captions
        // and available heights differ. Fit each slot to its own pixel size.
        let view = &self.work.previews[slot];
        let [width, height] = view.rendered_size.get();
        let image = self.thumbnails.fit(source.clone(), width, height, true);
        let natural = source.size(0);
        let mask = preview.shadow.clone();
        #[cfg(feature = "visual-checks")]
        view.filtered.set(image.id != source.id);
        Some(canvas(|_, _, _| (), move |bounds, _, w, _| {
            if bounds.is_empty() { return; }
            let fit = ObjectFit::Contain.get_bounds(bounds, natural);
            let corners = Corners::all(px(3.));
            if let Some(mask) = mask {
                let padding = fit.size.width.max(fit.size.height) * (PAD as f32 / 180.);
                let shadow = fit.dilate(padding) + point(px(1.), px(3.));
                let _ = w.paint_image(shadow, shadow, Default::default(), mask, 0, false);
            } else {
                let shadow = BoxShadow {
                    color: rgba(0x14243a26).into(), offset: point(px(1.), px(3.)),
                    blur_radius: px(10.), spread_radius: px(0.), inset: false,
                };
                w.paint_drop_shadows(fit, corners, &[shadow]);
            }
            let _ = w.paint_image(fit, fit, corners, image, 0, false);
        }).size_full())
    }
}

fn read(target:&Target,p:&Progress)->anyhow::Result<(Picture, Option<Picture>)> {
    let check=||crate::publication::replace::check(&target.path,&target.stamp);
    check()?;
    let mut archive=container::Archive::open(&target.path,p)?;
    let data=archive.read(target.index,bitmap::MAX_BYTES)?;
    anyhow::ensure!(!p.stopped());
    let image=bitmap::decode(&data)?;
    check()?;
    anyhow::ensure!(!p.stopped());
    let raster = leaf::thumbnail::fit_cover(image, (600, 860)).into_rgba8();
    let shadow = shadow_mask(&raster).map(art::texture);
    Ok((art::texture(raster), shadow))
}

impl Desk {
    pub(super) fn archive_preview(&self, slot: usize) -> &Preview {
        let preview = &self.work.previews[slot];
        if preview.shared_cover { &self.work.previews[0] } else { preview }
    }

    pub(super) fn work_preview(&mut self,slot:usize,next:Option<Target>,w:&mut Window,cx:&mut Context<Self>) {
        let shared = slot == 1 && next.is_some() && next == self.work.previews[0].target;
        let preview = &mut self.work.previews[slot];
        preview.shared_cover = shared;
        if !preview.assign(if shared { None } else { next }, w, cx) {return;}
        let target=preview.target.clone().unwrap();
        let progress=preview.signal.clone();
        let reading=preview.reading.clone();
        preview.task=Some(cx.spawn(async move |view,cx|{
            cx.background_executor().timer(Duration::from_millis(85)).await;
            if progress.stopped() {return;}
            let request=target.clone();
            let image=cx.background_spawn(async move {
                let _guard = reading.lock().unwrap_or_else(|e| e.into_inner());
                if progress.stopped() { return None; }
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(||read(&request,&progress))).ok()?.ok()
            }).await;
            let _=view.update(cx,|s,cx|{
                let current=&mut s.work.previews[slot];
                if current.target.as_ref()!=Some(&target) {return;}
                if let Some((pixels, shadow)) = image {
                    current.image = Some(pixels);
                    current.shadow = shadow;
                }
                current.loading=false;
                cx.notify();
            });
        }));
    }

    // A cancelled blocking read can still own an archive handle. Wait for
    // those handles on the job worker before renaming or replacing a file.
    pub(super) fn retire_previews(&mut self, w: &mut Window, cx: &mut Context<Self>)
        -> impl FnOnce(&Progress) -> anyhow::Result<()> + Send + use<> {
        self.clear_previews(w,cx);
        let pending = self.work.previews.each_ref().map(|v| v.reading.clone());
        move |p| {
            for read in pending {
                drop(read.lock().unwrap_or_else(|e| e.into_inner()));
                anyhow::ensure!(!p.stopped(), "작업 중단");
            }
            Ok(())
        }
    }

    pub(super) fn clear_previews(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        for v in &mut self.work.previews {
            v.shared_cover = false;
            v.assign(None,w,cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PAD, shadow_mask};

    #[test]
    fn cover_shadow_keeps_transparency_and_skips_opaque_textures() {
        let mut data = image::RgbaImage::from_pixel(360, 180, image::Rgba([255; 4]));
        assert!(shadow_mask(&data).is_none());
        for (_, _, pixel) in data.enumerate_pixels_mut().take(90 * 360) { pixel[3] = 0; }
        let mask = shadow_mask(&data).unwrap();
        assert_eq!(mask.dimensions(), (180 + PAD * 2, 90 + PAD * 2));
        assert_eq!(mask[(PAD + 90, PAD + 10)][3], 0);
        assert_eq!(mask[(PAD + 90, PAD + 67)][3], 38);
        assert!((1..38).contains(&mask[(PAD + 90, PAD + 45)][3]));
        assert!(mask[(PAD + 90, PAD + 91)][3] > 0);
    }
}
