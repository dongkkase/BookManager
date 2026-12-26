//! BookManager's optional CPU backend for GPUI's existing macOS window.
//! The OS still composites the window. Drawing the scene needs no Metal device.
use crate::metal_renderer::{Context, MetalRenderer};
use anyhow::Result;
use core_graphics::{
    base::kCGImageAlphaPremultipliedLast,
    color_space::{CGColorSpace, kCGColorSpaceSRGB},
    data_provider::CGDataProvider,
    image::CGImage,
};
use foreign_types::ForeignType;
use gpui::{DevicePixels, PlatformAtlas, Scene, Size};
use image::RgbaImage;
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_quartz_core::{CALayer, CAMetalLayer, CATransaction};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

mod atlas;
mod canvas;
mod paint;
mod sprites;
mod paths;

static SOFTWARE: AtomicBool = AtomicBool::new(false);

/// Applied once, before creating the first GPUI window.
pub fn set_software_rendering(enabled: bool) {
    SOFTWARE.store(enabled, Ordering::Release);
}

pub fn software_rendering() -> bool {
    SOFTWARE.load(Ordering::Acquire)
}

pub enum Renderer {
    Metal(Box<MetalRenderer>, Arc<dyn PlatformAtlas>),
    Cpu(Box<Surface>, Arc<dyn PlatformAtlas>),
}

impl Renderer {
    pub fn new(context: Context, transparent: bool, display_p3: bool) -> Result<Self> {
        if !software_rendering() {
            match MetalRenderer::new(context, transparent, display_p3) {
                Ok(hardware) => {
                    let atlas = hardware.sprite_atlas().clone();
                    return Ok(Self::Metal(Box::new(hardware), atlas));
                }
                Err(error) => {
                    log::warn!("Metal initialization failed, using CPU drawing: {error}");
                    set_software_rendering(true);
                }
            }
        }
        let surface = Surface::new(transparent);
        let atlas = surface.atlas.clone();
        Ok(Self::Cpu(Box::new(surface), atlas))
    }

    pub fn layer(&self) -> Option<&CAMetalLayer> {
        match self {
            Self::Metal(metal, _) => metal.layer(),
            Self::Cpu(..) => None,
        }
    }

    pub fn layer_ptr(&self) -> *mut CALayer {
        match self {
            Self::Metal(metal, _) => metal.layer_ptr().cast(),
            Self::Cpu(surface, _) => Retained::as_ptr(&surface.layer).cast_mut(),
        }
    }

    pub fn sprite_atlas(&self) -> &Arc<dyn PlatformAtlas> {
        match self {
            Self::Metal(_, atlas) | Self::Cpu(_, atlas) => atlas,
        }
    }

    pub fn presents_with_transaction(&self) -> bool {
        match self {
            Self::Metal(metal, _) => metal.presents_with_transaction(),
            Self::Cpu(surface, _) => surface.in_transaction,
        }
    }

    pub fn set_presents_with_transaction(&mut self, value: bool) {
        match self {
            Self::Metal(metal, _) => metal.set_presents_with_transaction(value),
            Self::Cpu(surface, _) => surface.in_transaction = value,
        }
    }

    pub fn update_drawable_size(&mut self, size: Size<DevicePixels>) {
        match self {
            Self::Metal(metal, _) => metal.update_drawable_size(size),
            Self::Cpu(surface, _) => surface.size = size,
        }
    }

    pub fn update_transparency(&mut self, transparent: bool) {
        match self {
            Self::Metal(metal, _) => metal.update_transparency(transparent),
            Self::Cpu(surface, _) => surface.layer.setOpaque(!transparent),
        }
    }

    pub fn destroy(&self) {
        match self {
            Self::Metal(metal, _) => metal.destroy(),
            // SAFETY: Clearing a layer's contents is valid during teardown.
            Self::Cpu(surface, _) => unsafe { surface.layer.setContents(None) },
        }
    }

    pub fn draw(&mut self, scene: &Scene) {
        match self {
            Self::Metal(metal, _) => metal.draw(scene),
            Self::Cpu(surface, _) => surface.present(scene),
        }
    }

    #[cfg(any(test, feature = "bench-support", feature = "test-support"))]
    pub fn render_to_image(&mut self, scene: &Scene) -> Result<RgbaImage> {
        match self {
            Self::Metal(metal, _) => metal.render_to_image(scene),
            Self::Cpu(surface, _) => surface.raster(scene),
        }
    }
}

pub struct Surface {
    layer: Retained<CALayer>,
    size: Size<DevicePixels>,
    atlas: Arc<atlas::CpuAtlas>,
    color_space: CGColorSpace,
    in_transaction: bool,
}

impl Surface {
    fn new(transparent: bool) -> Self {
        let layer = CALayer::new();
        layer.setOpaque(!transparent);
        // SAFETY: This system color-space name is an immutable CoreGraphics constant.
        let color_space = CGColorSpace::create_with_name(unsafe { kCGColorSpaceSRGB })
            .unwrap_or_else(CGColorSpace::create_device_rgb);
        Self {
            layer, color_space, size: Size::default(),
            atlas: Arc::default(), in_transaction: false,
        }
    }

    fn raster(&self, scene: &Scene) -> Result<RgbaImage> {
        let mut frame = canvas::Canvas::new(self.size)?;
        self.atlas.paint(&mut frame, scene);
        Ok(frame.pixels)
    }

    fn present(&self, scene: &Scene) {
        let Ok(frame) = self.raster(scene) else { return; };
        let (width, height) = (frame.width() as usize, frame.height() as usize);
        let provider = CGDataProvider::from_buffer(Arc::new(frame.into_raw()));
        let image = CGImage::new(width, height, 8, 32, width * 4, &self.color_space,
            kCGImageAlphaPremultipliedLast, &provider, false, 0);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        // SAFETY: CALayer accepts and retains CGImage as its contents. The image
        // retains the data provider, which exclusively owns this immutable frame.
        unsafe { self.layer.setContents(Some(&*image.as_ptr().cast::<AnyObject>())); }
        CATransaction::commit();
    }
}
