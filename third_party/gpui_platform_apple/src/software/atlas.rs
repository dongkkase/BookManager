//! Retain just the source bitmap for each live tile. No device pages or readback.
use super::canvas::Canvas;
use anyhow::{Result, ensure};
use gpui::{AtlasBackend, AtlasInvalidationFlag, AtlasKey, AtlasState, AtlasTextureId, AtlasTextureKind,
    AtlasTile, Bounds, DevicePixels, PlatformAtlas, Scene, Size, TileId};
use parking_lot::Mutex;
use std::{borrow::Cow, collections::HashMap};

pub(super) struct CpuAtlas {
    state: Mutex<AtlasState<Bitmaps>>,
    invalidated: AtlasInvalidationFlag,
}

impl Default for CpuAtlas {
    fn default() -> Self {
        let state = AtlasState::default();
        Self {
            invalidated: state.glyphs_invalidated_flag(),
            state: Mutex::new(state),
        }
    }
}

impl CpuAtlas {
    pub(super) fn paint(&self, frame: &mut Canvas, scene: &Scene) {
        frame.draw(scene, &self.state.lock().backend.live);
    }
}

impl PlatformAtlas for CpuAtlas {
    fn get_or_insert_with<'a>(
        &self, key: AtlasKey,
        build: &mut dyn FnMut() -> Result<Option<(Size<DevicePixels>, Cow<'a, [u8]>)>>,
    ) -> Result<Option<AtlasTile>> {
        self.state.lock().get_or_insert_with(key, build)
    }

    fn remove(&self, key: &AtlasKey) {
        self.state.lock().remove(key);
    }

    fn remove_where(&self, predicate: &mut dyn FnMut(&AtlasKey) -> bool) {
        self.state.lock().remove_where(predicate);
    }

    fn texture_bytes(&self, id: AtlasTextureId) -> usize {
        self.state.lock().texture_bytes(id)
    }

    fn take_glyphs_invalidated(&self) -> bool {
        self.invalidated.take()
    }

    #[cfg(any(feature = "test-support", feature = "bench-support"))]
    fn contains(&self, key: &AtlasKey) -> bool {
        self.state.lock().contains(key)
    }
}

pub(super) struct Bitmap {
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub data: Vec<u8>,
}

#[derive(Default)]
struct Bitmaps {
    live: HashMap<AtlasTextureId, Bitmap>,
    next: u32,
}

impl AtlasBackend for Bitmaps {
    fn insert(&mut self, kind: AtlasTextureKind, _: bool, size: Size<DevicePixels>, bytes: &[u8]) -> Result<AtlasTile> {
        let (width, height) = (usize::try_from(size.width.0)?, usize::try_from(size.height.0)?);
        let stride = match kind {
            AtlasTextureKind::Monochrome => 1,
            AtlasTextureKind::Polychrome => 4,
            AtlasTextureKind::Subpixel => 3,
        };
        ensure!(width > 0 && height > 0 && width <= bytes.len() / stride / height,
            "Invalid GPUI software tile");
        let len = stride * width * height;
        let mut data = Vec::new();
        data.try_reserve_exact(len)?;
        data.extend_from_slice(&bytes[..len]);
        let id = loop {
            self.next = self.next.wrapping_add(1);
            let id = AtlasTextureId { index: self.next, kind };
            if !self.live.contains_key(&id) { break id; }
        };
        self.live.insert(id, Bitmap { width, height, stride, data });
        Ok(AtlasTile {
            texture_id: id, tile_id: TileId(id.index), padding: 0,
            bounds: Bounds { origin: Default::default(), size },
        })
    }

    fn remove(&mut self, tile: AtlasTile) {
        self.live.remove(&tile.texture_id);
    }

    fn texture_bytes(&self, id: AtlasTextureId) -> usize {
        self.live.get(&id).map_or(0, |b| b.data.len())
    }
}
