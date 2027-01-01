use super::*;
use motion::{Part, Pt, p, pulse};

fn draw(w: &mut Window, path: PathBuilder, color: Rgba) {
    if color.a > 0. && let Ok(path) = path.build() { w.paint_path(path, color); }
}

fn outlined(w: &mut Window, fill: Rgba, edge: Rgba, shape: impl Fn(&mut PathBuilder)) {
    let mut surface = PathBuilder::fill();
    shape(&mut surface);
    draw(w, surface, fill);
    let mut line = PathBuilder::stroke(px(1.05));
    shape(&mut line);
    draw(w, line, edge);
}

impl Part {
    fn transform(self, path: &mut PathBuilder) {
        path.translate(self.pivot * -1.);
        path.scale(self.scale);
        path.rotate(self.angle);
        path.translate(self.position);
    }
}

impl Panels {
    pub(super) fn paint(self, w: &mut Window, bounds: Rect, face: Face, pose: &Pose) {
        let ink = if self.c.dark { 0x08121c } else { 0x0f2036 };
        let neutral = self.button == BarButton::Metadata("save", 0);
        let radius = f32::from(self.radius().min(bounds.size.height * 0.5));
        if let Some(wings) = pose.wings {
            if self.t > 0.073 && self.t < 0.422 {
                let burst = Rect::new(bounds.origin + pose.drift, bounds.size);
                let seam = pose.body.map(point(px(face.split), bounds.size.height * 0.5));
                self.burst(w, burst, ink, (seam.x - px(6.)).min(burst.center().x));
            }
            self.pieces(w, bounds, face, pose, wings, radius);
        }
        if let Some(seed) = &pose.seed {
            let r = seed.bounds.size.height * 0.5;
            let corner = r + (px(radius).min(r) - r) * seed.round;
            let reveal = smooth(self.t, 0.787, 0.854);
            let color = if neutral {
                mix(self.c.accent, self.c.tint, smooth(self.t, 0.605, 0.687))
            } else { self.c.accent };
            let bg = mix(color, face.bg, reveal);
            let edge = if neutral { self.c.line } else { bg };
            w.paint_quad(fill(seed.bounds, rgb(bg).alpha(seed.alpha)).corner_radii(corner)
                .border_widths(px(reveal)).border_color(rgb(edge).alpha(reveal)));
            let ring = pulse(self.t, 0.408, 0.464, 0.468, 0.565);
            if ring > 0. {
                let r = 13. * (0.17 + 0.92 * smooth(self.t, 0.402, 0.57));
                let circle = Rect::from_corners(bounds.center() - p(r, r), bounds.center() + p(r, r));
                w.paint_quad(gpui::outline(circle, rgb(self.c.accent).alpha(0.58 * ring), BorderStyle::default())
                    .corner_radii(px(r)).border_widths(px(1.1)));
            }
        }
        let glint = pulse(self.t, 0.095, 0.175, 0.238, 0.407);
        if glint > 0. {
            let drift = smooth(self.t, 0.128, 0.425);
            let width = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            for (x, y, r, angle) in [(face.split + 3., -8., 4.7, 19.), (width - 5., 0., 4., 27.),
                (-1., h + 4., 3.6, 17.), (width / 2. + 2., h + 6., 3.1, 32.)] {
                let offset = p(x - width / 2., y - h / 2.) * (0.92 + 0.51 * drift);
                star(w, bounds.center() + pose.drift + offset, r * glint, angle + 7. * drift, ink);
            }
        }
        let shine = pulse(self.t, 0.728, 0.812, 0.866, 0.973);
        if shine > 0. {
            let rect = pose.seed.as_ref().map_or(bounds, |s| s.bounds);
            star(w, rect.origin + p(2., 0.6), 5.4 * shine, 12., ink);
            star(w, rect.bottom_right() - p(0., 3.), 3.9 * shine, 27., ink);
        }
    }

    fn pieces(self, w: &mut Window, bounds: Rect, face: Face, pose: &Pose, wings: [Part; 2], radius: f32) {
        let ink = if self.c.dark { 0x08121c } else { 0x0f2036 };
        let neutral = self.button == BarButton::Metadata("save", 0);
        let edge = if neutral && self.c.dark { self.c.muted } else { ink };
        let tone = if neutral { mix(face.bg, self.c.tint, pose.detail) } else { mix(face.bg, ink, 0.18 * pose.detail) };
        let marks = if neutral { self.c.accent } else { self.c.button };
        let width = f32::from(bounds.size.width);
        let h = f32::from(bounds.size.height);
        let mid = h * 0.5;
        let split = face.split;
        let wing = split + 8.;
        let depth = (mid - interface::size(10.) + 0.5).clamp(3., 7.8);
        let panel = |w: &mut Window, part: Part, color, shape: &dyn Fn(&mut PathBuilder)| {
            if part.alpha <= 0. { return; }
            let mut shadow = PathBuilder::fill();
            shape(&mut shadow);
            shadow.translate(p(0.3, 1.4));
            part.transform(&mut shadow);
            draw(w, shadow, rgb(ink).alpha(pose.detail * part.alpha));
            outlined(w, rgb(color).alpha(part.alpha), rgb(edge).alpha(pose.detail * part.alpha), |path| {
                shape(path);
                part.transform(path);
            });
        };
        // Both sides of the lightning cut share their vertices.
        let seam = |path: &mut PathBuilder| {
            path.move_to(p(split + 6., 0.));
            path.line_to(p(split - 1.6, mid - 2.));
            path.line_to(p(split + 1.6, mid - 2.));
            path.line_to(p(split - 6., h));
        };
        panel(w, pose.icon, tone, &|path| {
            seam(path);
            path.line_to(p(radius, h));
            path.curve_to(p(0., h - radius), p(0., h));
            path.line_to(p(0., radius));
            path.curve_to(p(radius, 0.), p(0., 0.));
            path.close();
        });
        let mut dots = PathBuilder::fill();
        for row in 0..6 {
            for col in 0..8 {
                let r = 0.9 - 0.075 * col as f32 - 0.1 * row as f32;
                let x = 2.6 + 2.3 * col as f32 + 1.15 * (row % 2) as f32;
                let y = 2.5 + 2.3 * row as f32;
                let outside = radius > 0. && (radius - x).max(0.).hypot((radius - y).max(0.)) > radius - r;
                if r < 0.19 || outside { continue; }
                dots.move_to(p(x - r, h - y));
                dots.curve_to(p(x + r, h - y), p(x, h - y - 2. * r));
                dots.curve_to(p(x - r, h - y), p(x, h - y + 2. * r));
                dots.close();
            }
        }
        pose.icon.transform(&mut dots);
        draw(w, dots, rgb(marks).alpha(0.52 * pose.detail * pose.icon.alpha));
        for (sign, part) in [(-1., wings[0]), (1., wings[1])] {
            let y = if sign < 0. { 0. } else { h };
            panel(w, part, tone, &|path| {
                path.move_to(p(wing, y));
                path.line_to(p(width - radius, y));
                path.curve_to(p(width, y - sign * depth), p(width, y));
                path.close();
            });
            let mut speed = PathBuilder::fill();
            for (start, dy) in [(0.11, 0.14), (0.35, 0.32), (0.54, 0.51)] {
                speed.move_to(p(wing + (width - wing) * start, y - sign * (depth * dy - 0.5)));
                speed.line_to(p(width - radius - 1., y - sign * depth * dy));
                speed.line_to(p(width - radius - 1., y - sign * (depth * dy + 0.9)));
                speed.close();
            }
            part.transform(&mut speed);
            draw(w, speed, rgb(marks).alpha(0.65 * pose.detail * part.alpha));
        }
        panel(w, pose.body, face.bg, &|path| {
            seam(path);
            path.line_to(p(wing, h));
            path.line_to(p(width, h - depth));
            path.line_to(p(width, depth));
            path.line_to(p(wing, 0.));
            path.close();
        });
    }

    fn burst(self, w: &mut Window, bounds: Rect, ink: u32, focus: Pixels) {
        let t = self.t;
        let ray = if self.covered || self.c.dark { 0xe3efff } else { ink };
        let mut lines = PathBuilder::fill();
        let reach = 0.885 + 0.355 * smooth(t, 0.08, 0.25);
        let width = f32::from(bounds.size.width) / 2.;
        for side in [-1., 1.] {
            if !self.covered && matches!(self.button, BarButton::Metadata("save", i) if (i == 0) == (side > 0.)) {
                continue;
            }
            for (y, dx, dy) in [(-15., 15., -11.), (-10., 10., -5.), (-5., 18., -2.), (9., 12., 3.), (15., 16., 9.)] {
                let x = side * (width + 10.);
                lines.move_to(p(x, y));
                lines.line_to(p(x + side * dx, y + dy - 1.25));
                lines.line_to(p(x + side * dx, y + dy + 1.25));
                lines.close();
            }
        }
        lines.scale(reach);
        lines.translate(bounds.center());
        draw(w, lines, rgb(ray).alpha(pulse(t, 0.073, 0.148, 0.17, 0.25)));
        let mut trails = PathBuilder::fill();
        for (angle, length) in [(-164_f32, 16.), (-157., 25.), (-151., 12.), (-130., 11.), (-67., 12.),
            (-55., 20.), (-47., 10.), (-23., 15.), (10., 14.), (19., 26.), (25., 16.), (50., 10.),
            (118., 17.), (132., 23.), (142., 12.), (160., 17.)] {
            let (sin, cos) = angle.to_radians().sin_cos();
            let reach = 20. + 15. * cos.abs();
            let start = p(cos, sin * 0.62) * reach;
            let end = start + p(cos, sin) * length;
            let side = p(-sin, cos) * if length > 17. { 0.875 } else { 0.55 };
            trails.add_polygon(&[start, end - side, end + side], true);
        }
        trails.scale(0.72 + 0.67 * smooth(t, 0.128, 0.425));
        let center = point(focus, bounds.center().y);
        trails.translate(center);
        draw(w, trails, rgb(ray).alpha(pulse(t, 0.12, 0.223, 0.26, 0.419)));
        let flash = pulse(t, 0.103, 0.205, 0.248, 0.422);
        let opacity = (flash * 2.7).min(1.);
        outlined(w, rgb(0xffda53).alpha(opacity), rgb(ink).alpha(opacity), |path| {
            let spikes = [17., 10., 14., 12., 19., 11., 17., 12., 14., 17., 11., 15.];
            for i in 0..24 {
                let radius = if i % 2 == 0 { spikes[i / 2] } else { 5.4 };
                let (sin, cos) = (i as f32 * 15. - 19. + 55. * t).to_radians().sin_cos();
                let vertex = p(1.25 * cos, sin) * radius;
                if i == 0 { path.move_to(vertex); } else { path.line_to(vertex); }
            }
            path.close();
            path.scale(0.04 + 0.96 * flash);
            path.translate(center);
        });
    }
}

fn star(w: &mut Window, at: Pt, radius: f32, angle: f32, ink: u32) {
    outlined(w, rgb(0xffda53), rgb(ink), |path| {
        path.move_to(p(0., -1.));
        path.curve_to(p(0.8, 0.), p(0.13, -0.17));
        path.curve_to(p(0., 1.), p(0.13, 0.13));
        path.curve_to(p(-0.8, 0.), p(-0.13, 0.13));
        path.curve_to(p(0., -1.), p(-0.13, -0.17));
        path.close();
        path.scale(radius);
        path.rotate(angle);
        path.translate(at);
    });
}

pub(super) fn legend(w: &mut Window, cx: &App, pose: &Pose, children: &[Rect], symbol: &'static str,
    face: Face, (title, key): (ShapedLine, Option<ShapedLine>)) {
    let [icon, text, .., drawing] = children else { return; };
    let (left, right) = if key.is_some() { (-3.2, 3.2) } else { (-5.7, 6.4) };
    let at = pose.icon.map(icon.center() - drawing.origin + p(left * pose.spread, 0.));
    let scale = w.scale_factor();
    let transform = TransformationMatrix::unit().translate(at.scale(scale))
        .rotate(radians(pose.icon.angle.to_radians()))
        .scale(size(pose.icon.scale, pose.icon.scale))
        .translate(icon.center().scale(-scale));
    let _ = w.paint_svg(*icon, symbol.into(), None, transform, rgb(face.ink).alpha(pose.icon.alpha).into(), cx);
    let body = pose.body;
    let offset = p(right * pose.spread, 0.) - drawing.origin;
    let label = |w: &mut Window, line: &ShapedLine, rect: Rect| {
        let left = rect.center() + offset - point(line.width * 0.5, px(0.));
        let baseline = (line.ascent - line.descent) * (0.5 * body.scale);
        let color = rgb(face.ink).alpha(body.alpha).into();
        // Keep the shaped advances and fallback fonts. Reuse a small set of
        // glyph sizes in the atlas while subpixel positions move continuously.
        let font_size = (line.font_size * body.scale * 2.).round() * 0.5;
        for run in &line.runs {
            for glyph in &run.glyphs {
                let at = body.map(left + glyph.position) + point(px(0.), baseline);
                let _ = w.paint_glyph(at, run.font_id, glyph.id, font_size, color);
            }
        }
    };
    label(w, &title, *text);
    if let Some(key) = key {
        let rect = children[2];
        let x = f32::from(rect.left() + offset.x);
        let y = f32::from(rect.top() + offset.y);
        let r = f32::from(rect.right() + offset.x);
        let b = f32::from(rect.bottom() + offset.y);
        let mut rim = PathBuilder::stroke(px(1.));
        rim.move_to(p(x + 4., y));
        rim.line_to(p(r - 4., y));
        rim.curve_to(p(r, y + 4.), p(r, y));
        rim.line_to(p(r, b - 4.));
        rim.curve_to(p(r - 4., b), p(r, b));
        rim.line_to(p(x + 4., b));
        rim.curve_to(p(x, b - 4.), p(x, b));
        rim.line_to(p(x, y + 4.));
        rim.curve_to(p(x + 4., y), p(x, y));
        rim.close();
        body.transform(&mut rim);
        draw(w, rim, rgb(face.ink).alpha(0.27 * body.alpha));
        label(w, &key, rect);
    }
}
