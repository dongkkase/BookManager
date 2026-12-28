//! Generated jackets for books without cover art.
use super::*;
use std::sync::Arc;
pub(super) use crate::style::shaped_paragraph as paragraph;

pub(super) fn cover(text: String, format: Arc<str>, width: f32, ink: u32, pose: Option<perspective::Projection>) -> impl IntoElement {
    let badge = Lettering { size: (width * 0.12).min(interface::size(11.)), spacing: 0.11, weight: 600., ink };
    let title = Lettering { size: (width * 0.19).min(interface::size(23.)), spacing: -0.045, weight: 680., ink };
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
