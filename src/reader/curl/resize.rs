//! Prepare a page at the turn resolution. Use the same triangle filter as
//! the static page, retaining only a single row of float samples per worker.
use super::{Leaf, Raster, parallel};
use rayon::prelude::*;
use std::ops::Range;

struct Axis {
    taps: Vec<(usize, Range<usize>)>,
    weights: Vec<f32>,
}

impl Axis {
    fn new(source: usize, target: usize) -> Self {
        let step = source as f32 / target as f32;
        let radius = step.max(1.);
        let mut weights = Vec::with_capacity(2 * source.max(target) + target);
        let mut taps = Vec::with_capacity(target);
        for i in 0..target {
            let center = (i as f32 + 0.5) * step;
            let low = (center - radius).floor() as usize;
            let high = ((center + radius).ceil() as usize).min(source);
            let start = weights.len();
            let mut first = low;
            let mut sum = 0.;
            for j in low..high {
                let weight = 1. - ((j as f32 - (center - 0.5)) / radius).abs();
                if weight > 0. {
                    sum += weight;
                    weights.push(weight);
                } else if start == weights.len() {
                    first += 1;
                }
            }
            for weight in &mut weights[start..] { *weight /= sum; }
            taps.push((first, start..weights.len()));
        }
        Self { taps, weights }
    }

    #[inline]
    fn samples(&self, i: usize) -> (usize, &[f32]) {
        let (start, weights) = &self.taps[i];
        (*start, &self.weights[weights.clone()])
    }
}

impl Leaf<'_> {
    /// Resample a ready BGRA page without changing channel order, alpha or
    /// the original page cache. Both axes use pixel centers and clipped edges.
    pub fn resample(self, width: u32, height: u32) -> Option<Raster> {
        let valid = |n| (1..=4096).contains(&n);
        if ![self.width, self.height, width, height].into_iter().all(valid)
            || width * height > 4_000_000
            || self.pixels.len() != (self.width * self.height * 4) as usize {
            return None;
        }
        if (self.width, self.height) == (width, height) {
            return Some(Raster { width, height, pixels: self.pixels.to_vec() });
        }
        let stride = self.width as usize;
        let x_axis = Axis::new(stride, width as usize);
        let y_axis = Axis::new(self.height as usize, height as usize);
        let src = self.pixels.as_chunks::<4>().0;
        let mut pixels = vec![0; (width * height * 4) as usize];
        parallel(|| {
            pixels.par_chunks_exact_mut(width as usize * 4).with_min_len(16).enumerate()
                .for_each_init(|| vec![[0f32; 4]; stride], |line, (y, row)| {
                    let (first, weights) = y_axis.samples(y);
                    line.fill([0.; 4]);
                    for (i, &weight) in weights.iter().enumerate() {
                        let start = (first + i) * stride;
                        for (v, p) in line.iter_mut().zip(&src[start..start + stride]) {
                            for c in 0..4 { v[c] += p[c] as f32 * weight; }
                        }
                    }
                    for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let (left, weights) = x_axis.samples(x);
                        let mut sum = [0.; 4];
                        for (v, &weight) in line[left..left + weights.len()].iter().zip(weights) {
                            for c in 0..4 { sum[c] += v[c] * weight; }
                        }
                        *pixel = sum.map(|v| v.round() as u8);
                    }
                });
        });
        Some(Raster { width, height, pixels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{RgbaImage, imageops};

    #[test]
    fn scaled_textures_match_the_original_triangle_filter_in_all_channels() {
        for (sw, sh, w, h) in [
            (1, 1, 7, 13), (1, 7, 4, 1), (4, 6, 4, 6), (13, 9, 1, 1),
            (49, 80, 52, 97), (16, 12, 8, 6), (393, 317, 241, 257),
            (1003, 1486, 711, 920), (4032, 93, 103, 27), (368, 514, 368, 273),
        ] {
            let source = RgbaImage::from_fn(sw, sh, |x, y| image::Rgba([
                x.wrapping_mul(79) as u8, (3 * y + 17 * x) as u8,
                ((x ^ y) * 13) as u8, (x + 43 * y) as u8,
            ]));
            let leaf = Leaf {width: sw, height: sh, pixels: source.as_raw()};
            let actual = leaf.resample(w, h).unwrap();
            let reference = imageops::resize(&source, w, h, imageops::FilterType::Triangle);
            assert_eq!((actual.width, actual.height), reference.dimensions());
            assert!(actual.pixels == *reference.as_raw(), "{sw}x{sh} -> {w}x{h}");
        }
    }

    #[test]
    fn refuses_unbounded_or_incomplete_images() {
        let white = [255; 16];
        let leaf = Leaf { width: 2, height: 2, pixels: &white };
        assert!(leaf.resample(0, 3).is_none());
        assert!(leaf.resample(u32::MAX, u32::MAX).is_none());
        assert!(leaf.resample(4096, 4096).is_none());
        assert!(Leaf { width: 3, ..leaf }.resample(1, 1).is_none());
    }
}
