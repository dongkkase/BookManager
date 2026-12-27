//! The wall uses an orthographic rotateX(38deg) rotateZ(-32deg) transform.
use super::{COLUMNS, ROWS};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Slot {
    pub column: usize,
    pub row: usize,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Tile {
    pub x: f32,
    pub y: f32,
    pub slot: Slot,
}

pub(super) struct Plane {
    pub width: f32,
    pub height: f32,
    pub tile: f32,
    gap: f32,
}

impl Plane {
    pub fn new(width: f32, height: f32) -> Self {
        let gap = (0.018 * width).clamp(18., 32.);
        let tile = ((width * 1.5).max(height * 1.9) + gap) / COLUMNS as f32 - gap;
        Self { width, height, tile, gap }
    }

    pub fn center_width(&self) -> f32 {
        if self.height <= 580. { self.height * 0.24 }
        else { (self.width * 0.24).clamp(170., 310.).min(self.height * 0.34) }
    }

    pub fn tiles(&self, time: f32) -> impl Iterator<Item = Tile> + '_ {
        let (sin, cos) = (-32f32).to_radians().sin_cos();
        let tilt = 38f32.to_radians().cos();
        let pitch = self.tile * 1.5 + self.gap;
        let distance = pitch * ROWS as f32;
        (0..COLUMNS).flat_map(move |column| {
            let x = (column as f32 - 4.) * (self.tile + self.gap);
            let shift = time * distance / (50. + (column % 3) as f32 * 6.);
            let top = if column.is_multiple_of(2) { -shift } else { shift - distance };
            (0..ROWS * 2).map(move |index| {
                let y = (index as f32 - 3.) * pitch + self.tile * 0.75 + top;
                Tile {
                    x: self.width * 0.5 + x * cos - y * sin,
                    y: self.height * 0.5 + tilt * (x * sin + y * cos),
                    slot: Slot { column, row: index % ROWS },
                }
            })
        }).filter(|item| item.x + self.tile > 0. && item.x - self.tile < self.width
            && item.y + self.tile > 0. && item.y - self.tile < self.height)
    }

    pub fn origin(&self, time: f32, previous: Option<usize>, seed: u32) -> Option<Tile> {
        let visible = |t: &Tile| t.x > 40. && t.x < self.width - 40. && t.y > 40. && t.y < self.height - 40.;
        let mut tiles: Vec<_> = self.tiles(time).filter(visible).collect();
        if tiles.iter().any(|t| Some(t.slot.column) != previous) {
            tiles.retain(|t| Some(t.slot.column) != previous);
        }
        if tiles.is_empty() { None } else { Some(tiles[seed as usize % tiles.len()]) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choose_a_visible_book_from_another_column_at_lift_time() {
        for (width, height) in [(808., 590.), (1440., 875.), (1920., 1169.), (500., 992.)] {
            let wall = Plane::new(width, height);
            for seed in 0..20 {
                let tile = wall.origin(2.25, Some(4), seed).unwrap();
                assert_ne!(tile.slot.column, 4);
                assert!(tile.x > 40. && tile.x < width - 40.);
                assert!(tile.y > 40. && tile.y < height - 40.);
                assert!(wall.tiles(2.25).any(|t| t.slot == tile.slot));
            }
        }
    }

    #[test]
    fn columns_move_in_opposite_directions_and_long_edges_fit_short_windows() {
        let wall = Plane::new(1440., 875.);
        for column in [3, 4] {
            let at = |time| wall.tiles(time).find(|t| t.slot == Slot { column, row: 3 }).unwrap().y;
            assert_eq!(at(1.) < at(0.), column == 4);
        }
        assert_eq!(Plane::new(1280., 560.).center_width(), 560. * 0.24);
    }
}
