//! Letter spacing and keep-all wrapping on the generated book jacket.
//! The title below the jacket remains an ordinary UI label.
use super::*;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

impl Lettering {
    fn title(self, text: &str, width: Pixels, w: &Window) -> Vec<ShapedLine> {
        let mut result = Vec::new();
        let mut rest = text.trim();
        while !rest.is_empty() {
            let line = self.shape(rest, w);
            let Some(fit) = line.index_for_x(width) else {
                result.push(line);
                break;
            };
            if result.len() == 3 {
                let room = width - self.shape("…", w).width;
                let end = boundary(rest, line.index_for_x(room).unwrap_or(fit));
                result.push(self.shape(&format!("{}…", rest[..end].trim_end()), w));
                break;
            }
            let end = wrap(rest, fit);
            result.push(self.shape(rest[..end].trim_end(), w));
            rest = rest[end..].trim_start();
        }
        result
    }
}

fn boundary(text: &str, fit: usize) -> usize {
    text.grapheme_indices(true).take_while(|(i, _)| *i <= fit).last().map_or(0, |(i, _)| i)
}

fn wrap(text: &str, fit: usize) -> usize {
    // Prefer a space or a hyphen. Only split an unbroken word if it
    // cannot fit on an empty line, as with overflow-wrap: anywhere.
    let end = boundary(text, fit);
    if text[end..].starts_with(char::is_whitespace) { return end; }
    text[..end].rmatch_indices([' ', '-', '‐']).next().map(|(i, ch)| i + ch.len())
        .unwrap_or_else(|| if end > 0 { end } else { text.graphemes(true).next().map_or(0, str::len) })
}

pub(super) fn cover(text: String, format: Arc<str>, width: f32, ink: u32) -> impl IntoElement {
    let badge = Lettering { size: (width * 0.12).min(interface::size(11.)), spacing: 0.11, weight: 600., ink };
    let title = Lettering { size: (width * 0.19).min(interface::size(23.)), spacing: -0.045, weight: 680., ink };
    let caption_height = px(badge.size * 1.5);
    let top = caption_height + px(width * 0.14);
    let line_height = px(title.size * 1.35);
    canvas(move |_, w, _| {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        (badge.shape(&format, w), title.title(&text, px(width), w))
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

#[cfg(test)]
mod tests {
    use super::wrap;

    #[test]
    fn keep_cover_words_together_and_split_long_names_at_graphemes() {
        let title = "데미안 (오디오북) 01";
        assert_eq!(&title[..wrap(title, "데미안 (오디".len())], "데미안 ");
        assert_eq!(wrap("저녁 산책", "저녁".len()), "저녁".len());
        assert_eq!(wrap("gigafile-1217-abc", 12), "gigafile-".len());
        assert_eq!(wrap("제목이아주긴소설", "제목이아주긴".len()), "제목이아주긴".len());
        assert_eq!(wrap("e\u{301}té", 1), "e\u{301}".len());
    }
}
