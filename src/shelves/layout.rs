//! Shared geometry for virtual rows, keyboard navigation and drag selection.
use super::*;

pub(super) const PADDING: f32 = 18.;
pub(super) const GROUP_STEP: f32 = 36.;
const GAP: f32 = 16.;
pub(super) const RAIL: f32 = 36.;
const SCROLLBAR: f32 = 10.;

pub(crate) fn row_gap(view: View) -> f32 {
    match view {
        View::Grid => 20.,
        View::Tile => 12.,
        View::Table => 0.,
    }
}

// The list always retains 260px and a one-pixel separator. On a narrow
// window that can leave less than the normal 300px minimum for the panel.
pub(super) fn panel_width(area: f32, manual: Option<f32>) -> f32 {
    let preferred = manual.unwrap_or_else(|| (area * 0.4).min(355.));
    preferred.round().clamp(300., 640.).min((area - 261.).max(0.))
}

// Keep the first row visible in automatic mode. A dragged height is
// independent of the selected item and still leaves 64 px for the list.
pub(super) fn panel_height(area: f32, manual: Option<f32>, content: Option<f32>, first: f32) -> f32 {
    let limit = (area - 65.).clamp(112., 420.);
    if let Some(height) = manual {
        return height.round().clamp(112., limit);
    }
    let preferred = (area * 0.35).round().min(184.).min(content.unwrap_or(184.).ceil());
    preferred.min((area - 1. - first).floor()).clamp(112., limit)
}

// Round each boundary, so a fractional cell width does not move the
// final column several pixels away from the drag-selection coordinates.
pub(super) fn cell_width(cell: f32, column: usize) -> f32 {
    let start = column as f32 * cell;
    ((column + 1) as f32 * cell).round() - start.round()
}

#[derive(Default)]
pub(super) struct Zoom {
    previous: Option<(Route, View, f32)>,
    transition: Option<(Instant, Grid, Grid)>,
    pub(super) anchor: rows::ResizeAnchor,
}

impl Zoom {
    pub(super) fn running(&self) -> bool { self.transition.is_some() }

    // The slider and the stored setting track the pointer immediately. Layout,
    // hit testing and painting all use the same in-between column dimensions.
    pub(super) fn frame(&mut self, key: (Route, View, f32), last: Grid, goal: Grid, now: Instant, reduced: bool) -> Grid {
        let previous = self.previous.replace(key);
        let (route, view, _) = key;
        if reduced || last.cols == 0 || route == Route::Authors
            || previous.is_none_or(|(r, v, _)| r != route || v != view)
            || last.width != goal.width
        {
            self.transition = None;
            return goal;
        }
        let mut current = last;
        if let Some((start, from, to)) = self.transition {
            let progress = now.saturating_duration_since(start).as_secs_f32() / 0.3;
            if progress >= 1. {
                self.transition = None;
                current = to;
            } else {
                let t = style::bezier(progress, [0., 0., 0.58, 1.]);
                current = to.interpolated(from, view, t);
            }
        }
        if previous != Some(key) {
            if !self.running() { self.anchor = rows::ResizeAnchor::zoom(); }
            self.transition = (current.cover != goal.cover || current.step != goal.step || current.cols != goal.cols)
                .then_some((now, current, goal));
        }
        if self.running() { Grid { height: goal.height, origin: goal.origin, ..current } } else { goal }
    }
}

impl Grid {
    fn interpolated(self, from: Grid, view: View, t: f32) -> Grid {
        let blend = |a: f32, b: f32| a + (b - a) * t;
        let mut grid = self;
        grid.cover = blend(from.cover, self.cover);
        grid.step = blend(from.step, self.step).round();
        if view != View::Table {
            let (old, _, _) = from.cell_metrics(view);
            let (new, _, _) = self.cell_metrics(view);
            let room = ((old + GAP) * from.cols as f32).max((new + GAP) * self.cols as f32);
            let cell = blend(old, new);
            grid.cols = ((room + 0.001) / (cell + GAP)).floor().max(1.) as usize;
            if view == View::Tile { grid.tile_width = cell; }
        }
        grid
    }

    pub(crate) fn cell_metrics(self, view: View) -> (f32, f32, f32) {
        match view {
            View::Grid => (self.cover, GAP, PADDING),
            View::Tile => (self.tile_width, GAP, PADDING),
            View::Table => ((self.width - SCROLLBAR).max(1.), 0., 0.),
        }
    }

    fn columns(&mut self, view: View, width: f32, size: f32, font: f32) {
        let available = (width - PADDING * 2.).max(1.);
        let desired = match view {
            View::Grid => 72. + size * 0.52 + (size - 75.).max(0.),
            // Text scaling affects row height. Only thumbnail zoom changes the column count.
            View::Tile => (234. + size * 1.8).max(260.),
            View::Table => unreachable!(),
        }.round();
        self.cols = ((available + GAP) / (desired + GAP)).floor().max(1.) as usize;
        let cell = ((available + GAP) / self.cols as f32 - GAP).max(1.);
        let height = if view == View::Tile {
            self.tile_width = cell;
            self.cover = (52. + size * 0.56).round().min(cell * 0.36);
            ((self.cover * 1.5).round() + 18.).max((font * 8.5).ceil())
        } else {
            self.cover = cell.min(desired * 1.16);
            (self.cover * 1.5).round() + (10. + font * 2.9).ceil()
        };
        self.step = height + row_gap(view);
    }

    // An incomplete line never continues across a heading. Avoid walking
    // the entire catalog just to decide whether the scrollbar needs space.
    fn overflows(self, count: usize, groups: &[(usize, String, usize)]) -> bool {
        let room = self.height - PADDING * 2. - groups.len() as f32 * GROUP_STEP;
        if room < count.div_ceil(self.cols) as f32 * self.step {
            return true;
        }
        let mut previous = 0;
        let mut lines = 0;
        for end in groups.iter().map(|g| g.0).chain(std::iter::once(count)) {
            lines += (end - previous).div_ceil(self.cols);
            previous = end;
        }
        lines as f32 * self.step > room
    }

    pub(super) fn arrange(mut self, view: View, size: f32, rail: f32, count: usize,
        groups: &[(usize, String, usize)]) -> Self {
        if view == View::Table {
            self.cols = 1;
            self.step = (36. + size * 0.42).round();
            self.cover = (self.step - 2. * (6. * interface::scale()).round() - 3.) * 0.7;
            return self;
        }
        let width = self.width - if self.height > 40. { rail } else { 0. };
        let font = interface::size(12.);
        // A list starts with a single column until the viewport is measured.
        // At a column breakpoint, keep the gutter if those rows still need it.
        let mut inset = self;
        inset.columns(view, width - SCROLLBAR, size, font);
        if inset.overflows(count, groups) {
            return inset;
        }
        self.columns(view, width, size, font);
        if self.overflows(count, groups) { inset } else { self }
    }
}

#[cfg(test)]
mod tests {
    use super::{Grid, PADDING, RAIL, View, cell_width, panel_height, panel_width};

    fn grid(width: f32, height: f32, count: usize, rail: bool) -> Grid {
        Grid { width, height, ..Grid::default() }.arrange(View::Grid, 75., if rail { RAIL } else { 0. }, count, &[])
    }

    #[test]
    fn fractional_widths_share_one_rounded_boundary() {
        for width in [1056., 976., 896., 640.] {
            let g = grid(width, 280., 8, true);
            let mut end = 0.;
            for i in 0..g.cols {
                end += cell_width(g.cover, i);
                assert_eq!(end, (g.cover * (i + 1) as f32).round());
            }
        }
    }

    #[test]
    fn right_panel_preserves_list_space_and_manual_width() {
        assert_eq!(panel_width(1216., None), 355.);
        assert_eq!(panel_width(815., None), 326.);
        assert_eq!(panel_width(815., Some(355.)), 355.);
        assert_eq!(panel_width(584., None), 300.);
        assert_eq!(panel_width(520., Some(411.)), 259.);
        assert_eq!(panel_width(1150., Some(722.)), 640.);
        assert_eq!(panel_width(170., None), 0.);
    }

    #[test]
    fn panel_reserves_both_wrapped_tools_and_the_first_row() {
        assert_eq!(panel_height(723., None, None, 252.), 184.);
        assert_eq!(panel_height(723., None, Some(170.7), 252.), 171.);
        assert_eq!(panel_height(723., None, Some(177.5), 252.), 178.);
        assert_eq!(panel_height(723., None, Some(199.), 252.), 184.);
        assert_eq!(panel_height(513., None, None, 254.), 180.);
        assert_eq!(panel_height(430., None, None, 254.), 151.);
        assert_eq!(panel_height(430., None, Some(176.), 291.), 138.);
        assert_eq!(panel_height(430., Some(184.), Some(144.), 291.), 184.);
        assert_eq!(panel_height(300., Some(340.), None, 400.), 235.);
        assert_eq!(panel_height(148., None, None, 240.), 112.);
    }

    #[test]
    fn resizing_tracks_reversals_and_commits_the_same_grid_used_for_hits() {
        use super::{Instant, Route, Zoom};
        use std::time::Duration;
        for view in [View::Grid, View::Tile, View::Table] {
            let small = Grid { width: 987., height: 515., ..Grid::default() }.arrange(view, 10., 36., 140, &[]);
            let large = Grid { width: 987., height: 515., ..Grid::default() }.arrange(view, 100., 36., 140, &[]);
            let now = Instant::now();
            let at = |ms| now + Duration::from_millis(ms);
            let mut zoom = Zoom::default();
            let key = |scale| (Route::Recent, view, scale);
            zoom.frame(key(10.), Grid::default(), small, now, false);
            let start = zoom.frame(key(100.), small, large, now, false);
            assert_eq!(start.cover, small.cover);
            let middle = zoom.frame(key(100.), start, large, at(100), false);
            assert!(small.cover < middle.cover && middle.cover < large.cover);
            let (width, gap, padding) = middle.cell_metrics(view);
            assert!((width + gap) * middle.cols as f32 - gap + 2. * padding <= middle.width + 0.01);
            let turn = zoom.frame(key(10.), middle, small, at(100), false);
            assert_eq!(turn.cover, middle.cover);
            let end = zoom.frame(key(10.), turn, small, at(401), false);
            assert_eq!((end.cover, end.step, end.cols), (small.cover, small.step, small.cols));
            assert!(!zoom.running());
            assert_eq!(zoom.frame(key(100.), end, large, at(500), true).cover, large.cover);
            assert!(!zoom.running());
        }
    }

    #[test]
    fn first_and_last_items_match_five_workspace_sizes() {
        for (window, height, cols, cover, step) in [
            (1440., 538., 9, 112.875, 234.),
            (1280., 378., 7, 125.421875, 253.),
            (1200., 328., 7, 114., 236.),
            (1120., 428., 6, 122.328125, 249.),
            (864., 278., 4, 127.5, 256.),
        ] {
            let g = grid(window - 224., height, 8, true);
            let (cell, gap, left) = g.cell_metrics(View::Grid);
            assert_eq!((g.cols, g.step, gap, left), (cols, step, 16., 18.));
            assert!((cell - cover).abs() < 0.016);
            assert!(left + cols as f32 * (cell + gap) - gap <= g.width - RAIL - PADDING + 0.01);
        }
    }

    #[test]
    fn gutter_tracks_content_and_group_breaks() {
        let one = grid(1216., 538., 8, true);
        let many = grid(1216., 538., 50_000, true);
        assert!(one.cover > many.cover);
        assert!(grid(1216., 538., 8, false).cover > one.cover);
        let groups = [(0, String::new(), 4), (4, String::new(), 4)];
        assert!(one.overflows(8, &groups));
        assert!(!one.overflows(8, &[]));
        assert!(one.overflows(8, &[(3, String::new(), 5)]));
    }

    #[test]
    fn tiles_keep_their_gaps_and_small_windows_always_have_a_column() {
        let tiles = Grid { width: 1216., height: 538., ..Grid::default() }
            .arrange(View::Tile, 75., RAIL, 8, &[]);
        // The scrollbar leaves room for two full-width tiles.
        assert_eq!(tiles.cols, 2);
        assert_eq!(tiles.cover, 94.);
        assert_eq!(tiles.step, 171.);
        assert_eq!(tiles.tile_width, 559.);
        let selected = Grid { width: 1216., height: 551., ..Grid::default() }
            .arrange(View::Tile, 75., RAIL, 8, &[]);
        assert_eq!((selected.cols, selected.tile_width), (2, 559.));
        let tall = Grid { width: 1216., height: 722., ..Grid::default() }
            .arrange(View::Tile, 75., RAIL, 8, &[]);
        assert_eq!(tall.cols, 3);
        let small = grid(22., 90., 10, true);
        assert_eq!((small.cols, small.cover), (1, 1.));
        let mut large = Grid::default();
        large.columns(View::Tile, 1010., 75., 19.);
        assert_eq!((large.cols, large.tile_width, large.step), (2, 479., 174.));
        large.columns(View::Tile, 1010., 75., 12.);
        assert_eq!((large.cols, large.tile_width, large.step), (2, 479., 171.));
        large.columns(View::Grid, 748., 75., 18.);
        assert!(large.step - (large.cover * 1.5).round() >= 83.);
    }
}
