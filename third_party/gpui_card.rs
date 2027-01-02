//! GPUI snaps each primitive to device pixels before submitting the scene.
//! Apply card motion after snapping so the entire jacket moves as one, without
//! changing the layout, pointer targets or cached atlas tiles.
use gpui::{
    BorderStyle, Bounds, ContentMask, Div, Hsla, MonochromeSprite, PolychromeSprite,
    Quad, ScaledPixels, Scene, Shadow, SubpixelSprite, canvas, fill, hsla, prelude::*,
};
use std::borrow::Cow;

// Like gpui_backdrop, use the transparent color of a zero-width dashed
// border. The two tags delimit draw order even when another layer (e.g.
// a popup) later paints in exactly the same rectangle.
const BEGIN: f32 = 0.125;
const END: f32 = 0.25;
const SLIDE: f32 = 0.375;
const RANGE: f32 = 16.;

pub fn animate(container: Div, lift: f32, light: f32, contents: impl FnOnce(Div) -> Div) -> Div {
    if lift == 0. && light == 0. { return contents(container); }
    marked(container, BEGIN, -lift, light, contents)
}

// The library rail lays out covers on device pixels and passes just the
// fractional remainder. Its edge fades stay fixed in the viewport.
pub fn slide(container: Div, dx: f32, contents: impl FnOnce(Div) -> Div) -> Div {
    if dx == 0. { return contents(container); }
    marked(container, SLIDE, dx, 0., contents)
}

fn marked(container: Div, begin: f32, offset: f32, light: f32, contents: impl FnOnce(Div) -> Div) -> Div {
    let tag = |kind| canvas(|_, _, _| (), move |bounds, _, window, _| {
        let mut q = fill(bounds, hsla(0., 0., 0., f32::EPSILON));
        q.border_style = BorderStyle::Dashed;
        let movement = offset * window.scale_factor() / RANGE;
        q.border_color = hsla(kind, if begin == SLIDE { movement + 0.5 } else { movement }, light, 0.);
        window.paint_quad(q);
    }).absolute().inset_0();
    contents(container.child(tag(begin))).child(tag(END))
}

fn tag(quad: &Quad, kind: f32) -> bool {
    quad.border_style == BorderStyle::Dashed && quad.border_widths == Default::default()
        && quad.border_color.a == 0. && quad.border_color.h == kind
}

pub(crate) struct Instances<'a> {
    pub quads: Cow<'a, [Quad]>,
    pub shadows: Cow<'a, [Shadow]>,
    pub monochrome_sprites: Cow<'a, [MonochromeSprite]>,
    pub subpixel_sprites: Cow<'a, [SubpixelSprite]>,
    pub polychrome_sprites: Cow<'a, [PolychromeSprite]>,
}

type Rect = Bounds<ScaledPixels>;

impl<'a> Instances<'a> {
    pub fn new(scene: &'a Scene) -> Self {
        let mut out = Self {
            quads: Cow::Borrowed(&scene.quads),
            shadows: Cow::Borrowed(&scene.shadows),
            monochrome_sprites: Cow::Borrowed(&scene.monochrome_sprites),
            subpixel_sprites: Cow::Borrowed(&scene.subpixel_sprites),
            polychrome_sprites: Cow::Borrowed(&scene.polychrome_sprites),
        };
        for (i, begin) in scene.quads.iter().enumerate() {
            let sliding = tag(begin, SLIDE);
            if !sliding && !tag(begin, BEGIN) { continue; }
            let area = begin.bounds;
            let Some((j, end)) = scene.quads.iter().enumerate().skip(i + 1)
                .find(|(_, q)| q.bounds == area && tag(q, END)) else { continue; };
            let (dx, dy) = if sliding { ((begin.border_color.s - 0.5) * RANGE, 0.) }
                else { (0., -begin.border_color.s * RANGE) };
            let gain = begin.border_color.l * 0.08;
            let brighten = |color: Hsla| {
                if color.a == 0. || gain == 0. { return color; }
                let mut rgb = color.to_rgb();
                for channel in [&mut rgb.r, &mut rgb.g, &mut rgb.b] {
                    *channel = (*channel * (1. + gain)).min(1.);
                }
                rgb.into()
            };
            let shift = |bounds: &mut Rect, mask: &mut ContentMask<ScaledPixels>| {
                bounds.origin.x.0 += dx;
                bounds.origin.y.0 += dy;
                // A local clipping frame follows its image. Keep the scroll
                // viewport and other ancestor masks in their original place.
                if !sliding && mask.bounds.size.width <= area.size.width && mask.bounds.size.height <= area.size.height
                    && area.contains(&mask.bounds.center()) {
                    mask.bounds.origin.y.0 += dy;
                }
            };
            for q in &mut out.quads.to_mut()[i + 1..j] {
                if !area.contains(&q.bounds.center()) || tag(q, BEGIN) || tag(q, SLIDE) || tag(q, END) { continue; }
                shift(&mut q.bounds, &mut q.content_mask);
                q.border_color = brighten(q.border_color);
                if let Some(color) = q.background.as_solid() {
                    q.background = brighten(color).into();
                }
            }
            // At equal order GPUI draws shadows before quads and sprites
            // after quads. Non-overlapping cells may share the same order.
            if dx != 0. || dy != 0. {
                for shadow in out.shadows.to_mut() {
                    if shadow.order > begin.order && shadow.order <= end.order && area.contains(&shadow.bounds.center()) {
                        shift(&mut shadow.bounds, &mut shadow.content_mask);
                        shadow.shape_bounds.origin.x.0 += dx;
                        shadow.shape_bounds.origin.y.0 += dy;
                    }
                }
            }
            let inside = |order, bounds: Rect| (begin.order..end.order).contains(&order) && area.contains(&bounds.center());
            for s in out.polychrome_sprites.to_mut() {
                if !inside(s.order, s.bounds) { continue; }
                shift(&mut s.bounds, &mut s.content_mask);
                // GPUI initializes this reserved word to zero. Both shaders
                // read it as the extra RGB gain, leaving opacity untouched.
                s.pad = gain.to_bits();
            }
            for s in out.monochrome_sprites.to_mut() {
                if !inside(s.order, s.bounds) { continue; }
                shift(&mut s.bounds, &mut s.content_mask);
                s.color = brighten(s.color);
            }
            for s in out.subpixel_sprites.to_mut() {
                if !inside(s.order, s.bounds) { continue; }
                shift(&mut s.bounds, &mut s.content_mask);
                s.color = brighten(s.color);
            }
        }
        out
    }
}
