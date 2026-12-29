//! Marks are painted on the page worker, below the glyphs. They must not
//! change line breaks, selection offsets or the unmarked page in the cache.
use super::{Color, Fonts, Glyph, Layout, Page, Paint, Painter, Pixmap, Raster, Rect, Size, Transform, vertical};
use std::borrow::Cow;
use crate::{TextMark, TextPaint};

fn background(pix: &mut Pixmap, rect: Rect, horizontal: bool, optimized: bool, scale: f32, tint: TextPaint, ink: u32) {
    let mut paint = Paint::default();
    let color = match tint {
        TextPaint::Search if optimized => Color::from_rgba8(52, 152, 219, 184),
        TextPaint::Search => Color::from_rgba8(255, 212, 91, 255),
        TextPaint::Highlight(rgba) => {
            let [r, g, b, a] = rgba.to_be_bytes();
            Color::from_rgba8(r, g, b, a)
        }
        TextPaint::Underline(custom) | TextPaint::Strike(custom) => {
            let thickness = ((if horizontal { rect.h } else { rect.w }) * 0.072).max(1. / scale);
            let at = if matches!(tint, TextPaint::Strike(_)) { 0.5 } else { 0.96 };
            let line = if horizontal {
                Rect { y: rect.y + (rect.h - thickness) * at, h: thickness, ..rect }
            } else {
                Rect { x: rect.x + (rect.w - thickness) * at, w: thickness, ..rect }
            };
            super::rectangle(pix, line, custom.unwrap_or(ink), scale);
            return;
        }
    };
    paint.set_color(color);
    let (px, py) = if optimized && horizontal { (1., rect.h * 0.14) } else { (0., 0.) };
    let Some(area) = tiny_skia::Rect::from_xywh((rect.x - px) * scale, (rect.y - py) * scale,
        (rect.w + px * 2.) * scale, (rect.h + py * 2.) * scale) else { return; };
    if !optimized {
        pix.fill_rect(area, &paint, Transform::identity(), None);
        return;
    }
    let r = (2. * scale).min(area.width() / 2.).min(area.height() / 2.);
    let (x, y, right, bottom) = (area.left(), area.top(), area.right(), area.bottom());
    let mut path = tiny_skia::PathBuilder::new();
    path.move_to(x + r, y);
    path.line_to(right - r, y);
    path.quad_to(right, y, right, y + r);
    path.line_to(right, bottom - r);
    path.quad_to(right, bottom, right - r, bottom);
    path.line_to(x + r, bottom);
    path.quad_to(x, bottom, x, bottom - r);
    path.line_to(x, y + r);
    path.quad_to(x, y, x + r, y);
    path.close();
    if let Some(path) = path.finish() {
        pix.fill_path(&path, &paint, tiny_skia::FillRule::Winding, Transform::identity(), None);
    }
}

impl Page {
    pub(super) fn selection_layer(&self, layout: Layout, bounds: Size, paper: u32, ink: u32,
        painter: &mut Painter, fonts: &Fonts) -> Option<Raster> {
        let (w, h) = bounds.raster();
        let scale = (w as f32 / layout.width).min(h as f32 / layout.height);
        let mut pix = Pixmap::new(w, h)?;
        pix.fill(super::color(paper));
        for glyph in &self.glyphs {
            painter.paint(fonts, &mut pix, &Glyph { ink, ..*glyph }, scale);
        }
        Some(Raster::from_rgba(w, h, pix.take()))
    }

    pub(super) fn marked_glyphs(&self, pix: &mut Pixmap, scale: f32, optimized: bool,
        marks: &[TextMark]) -> Cow<'_, [Glyph]> {
        if marks.is_empty() { return Cow::Borrowed(&self.glyphs); }
        let mut glyphs = self.glyphs.clone();
        let mut line: Option<(usize, Rect, bool, u32)> = None;
        for g in &mut glyphs {
            let offset = g.offset as usize;
            let n = marks.partition_point(|mark| mark.bytes.end <= offset);
            let Some(mark) = marks.get(n).filter(|mark| mark.bytes.contains(&offset)) else { continue; };
            if mark.paint == TextPaint::Search { g.ink = if optimized { 0xffffff } else { 0x171717 }; }
            let horizontal = g.flags & (vertical::SIDEWAYS | vertical::UPRIGHT) == 0;
            let b = g.bounds();
            if let Some((index, a, normal, ink)) = &mut line {
                // Combine a whole line before blending, including combining marks.
                let adjoining = if horizontal {
                    (a.y - b.y).abs() < b.h * 0.32 && b.x <= a.x + a.w + b.h * 0.45 && b.x + b.w >= a.x
                } else {
                    (a.x - b.x).abs() < b.w * 0.32 && b.y <= a.y + a.h + b.w * 0.45 && b.y + b.h >= a.y
                };
                if *index == n && horizontal == *normal && adjoining {
                    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                    *a = Rect { x, y, w: (a.x + a.w).max(b.x + b.w) - x, h: (a.y + a.h).max(b.y + b.h) - y };
                    continue;
                }
                background(pix, *a, *normal, optimized, scale, marks[*index].paint, *ink);
            }
            line = Some((n, b, horizontal, g.ink));
        }
        if let Some((index, rect, horizontal, ink)) = line {
            background(pix, rect, horizontal, optimized, scale, marks[index].paint, ink);
        }
        Cow::Owned(glyphs)
    }
}
