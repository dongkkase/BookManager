//! Dashboard section titles and generated jackets for books without cover art.
use super::*;
use std::sync::Arc;
pub(super) use crate::style::shaped_paragraph as paragraph;

// Match the bundled desktop face used for the dashboard headings. The
// large white title over the illustration has a heavier outline.
pub(super) fn heading_weight(weight: f32) -> f32 {
    if cfg!(target_os = "macos") && interface::uses_bundled_face() {
        if weight >= 780. { 600. } else { 400. }
    } else { weight }
}

pub(super) fn title(points: f32, c: Colors, w: &Window) -> Div {
    let size = points * interface::scale();
    let height = leading(size, 1.3);
    if c.classic {
        let face = Lettering { size, weight: 770., spacing: -0.035, ink: c.ink };
        return shaped_caption(face.classic(interface::tr("대시보드"), w), height);
    }
    let face = Lettering { size, weight: heading_weight(770.), spacing: -0.05, ink: c.ink };
    shaped_caption(face.shape(interface::tr("대시보드"), w), height)
}

pub(super) fn control(points: f32, weight: f32, ink: u32) -> Lettering {
    let size = interface::size(points);
    Lettering { size, weight: interface::list_weight(weight), spacing: -0.02 * interface::size(13.) / size, ink }
}

pub(super) fn section(title: &'static str, c: Colors, w: &Window) -> Div {
    let size = 19. * interface::scale();
    if c.classic {
        let face = Lettering { size, weight: 630., spacing: -0.035, ink: c.ink };
        return shaped_caption(face.classic(interface::tr(title), w), leading(size, 1.4));
    }
    let face = Lettering { size, weight: interface::list_weight(630.), spacing: -0.045, ink: c.ink };
    shaped_caption(face.shape(interface::tr(title), w), leading(size, 1.4))
}

pub(super) fn cover(text: String, format: Arc<str>, width: f32, ink: u32, pose: Option<perspective::Projection>) -> impl IntoElement {
    let badge = Lettering { size: (width * 0.12).min(interface::size(11.)), spacing: 0.11, weight: interface::list_weight(600.), ink };
    let title = Lettering { size: (width * 0.19).min(interface::size(23.)), spacing: -0.045, weight: interface::list_weight(680.), ink };
    let caption_height = px(badge.size * 1.5);
    let top = caption_height + px(width * 0.14);
    let line_height = px(title.size * 1.35);
    canvas(move |_, w, _| {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut badge = badge.shape(&format, w);
        let mut lines = title.wrap_lines(&text, px(width), Some(4), w);
        if let Some(pose) = pose {
            pose.caption(&mut badge, caption_height * 0.5);
            for (i, line) in lines.iter_mut().enumerate() {
                pose.caption(line, top + line_height * (i as f32 + 0.5));
            }
        }
        (badge, lines)
    }, move |bounds, (badge, lines), w, cx| {
        let mut origin = bounds.origin;
        let _ = badge.paint(origin, caption_height, TextAlign::Left, None, w, cx);
        origin.y += top;
        for line in lines {
            let _ = line.paint(origin, line_height, TextAlign::Left, None, w, cx);
            origin.y += line_height;
        }
    }).w_full().h(top + line_height * 4.)
}
