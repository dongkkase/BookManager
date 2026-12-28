//! Measured UI captions and line wrapping with CSS letter spacing.
use gpui::*;
use crate::interface;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

// Blink stores the computed line height in 1/64th-pixel layout units.
pub(crate) fn leading(size: f32, ratio: f32) -> f32 {
    (size * ratio * 64.).floor() / 64.
}

// GPUI snaps fixed heights to device pixels. Round successive edges so
// fractional line heights do not accumulate into extra lines of scrolling.
pub(crate) fn snapped_height(edge: &mut f32, height: f32, scale: f32) -> f32 {
    let top = (*edge * scale).round();
    *edge += height;
    ((*edge * scale).round() - top) / scale
}

#[derive(Clone, Copy)]
pub(crate) struct Lettering {
    pub(crate) size: f32,
    pub(crate) weight: f32,
    pub(crate) spacing: f32,
    pub(crate) ink: u32,
}

pub(crate) fn shaped_caption(line: ShapedLine, height: f32) -> Div {
    let width = line.width;
    let height = px(height);
    div().flex_none().w(width).h(height).child(canvas(|_, _, _| (), move |bounds, _, w, cx| {
        let _ = line.paint(bounds.origin, height, TextAlign::Left, None, w, cx);
    }).size_full())
}

impl Lettering {
    // AppAppearance.css computes the spacing once on .app-container.
    // Smaller keycaps and larger headings inherit that same pixel value.
    pub(crate) fn workspace(points: f32, weight: f32, ink: u32) -> Self {
        let size = interface::size(points);
        Self { size, weight, ink, spacing: -0.018 * interface::size(13.) / size }
    }

    pub(crate) fn space_input(line: ShapedLine) -> ShapedLine {
        Self::space(line, None, px(-0.018 * interface::size(13.)))
    }

    pub(crate) fn shape(self, text: &str, w: &Window) -> ShapedLine {
        self.shape_with(text, interface::ui_font(self.weight), Some(interface::ui_font(400.)), w)
    }

    pub(crate) fn system(self, text: &str, w: &Window) -> ShapedLine {
        let mut face = font(".SystemUIFont");
        face.weight = FontWeight(self.weight);
        self.shape_with(text, face, None, w)
    }

    fn shape_with(self, text: &str, face: Font, regular: Option<Font>, w: &Window) -> ShapedLine {
        let run = TextRun {
            len: text.len(), font: face, color: rgb(self.ink).into(),
            background_color: None, underline: None, strikethrough: None,
        };
        // The default CSS face has only the regular cut. Chromium emboldens
        // it without changing advances. Keep those widths for the native
        // medium face, but use a custom UI family's own metrics.
        let text: SharedString = text.to_owned().into();
        let measure = regular.filter(|f| f.family != run.font.family).map(|regular| {
            let regular_run = TextRun { font: regular, ..run.clone() };
            w.text_system().shape_line(text.clone(), px(self.size), &[regular_run], None)
        });
        let line = w.text_system().shape_line(text, px(self.size), &[run], None);
        Self::space(line, measure.as_ref(), px(self.size * self.spacing))
    }

    fn space(mut line: ShapedLine, measure: Option<&ShapedLine>, step: Pixels) -> ShapedLine {
        if line.text.is_empty() { return line; }
        let metrics = measure.filter(|layout| {
            layout.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| g.index))
                .eq(line.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| g.index)))
        }).unwrap_or(&line);
        let mut origins = metrics.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| g.position.x));
        // GPUI shares shaped layouts across elements. Keep its cache intact,
        // and space clusters in paint order without moving combining marks.
        let clusters: Vec<_> = line.text.grapheme_indices(true).map(|(i, _)| i).collect();
        let mut previous = None;
        let mut offset = px(0.);
        let runs = line.runs.iter().map(|run| {
            let glyphs = run.glyphs.iter().cloned().map(|mut glyph| {
                let cluster = clusters.partition_point(|&start| start <= glyph.index);
                if previous.is_some_and(|p| p != cluster) { offset += step; }
                previous = Some(cluster);
                glyph.position.x = origins.next().unwrap_or(glyph.position.x) + offset;
                glyph
            }).collect();
            ShapedRun { font_id: run.font_id, glyphs }
        }).collect();
        *line = Arc::new(LineLayout {
            font_size: line.font_size, width: metrics.width + offset + step,
            ascent: line.ascent, descent: line.descent, runs, len: line.len(),
        });
        line
    }
}

impl Lettering {
    // The available width of a flex item is known only after its siblings
    // have been laid out. Truncate the shaped text at a grapheme boundary.
    pub(crate) fn ellipsis(self, text: String, height: f32) -> Div {
        div().min_w_0().h(px(height)).overflow_hidden()
            .child(canvas(|_, _, _| (), move |bounds, _, w, cx| {
                if bounds.size.width <= px(0.) || text.is_empty() { return; }
                let line = self.shape(&text, w);
                let line = if line.width <= bounds.size.width {
                    line
                } else {
                    let room = (bounds.size.width - self.shape("…", w).width).max(px(0.));
                    let end = boundary(&text, line.index_for_x(room).unwrap_or(text.len()));
                    self.shape(&format!("{}…", text[..end].trim_end()), w)
                };
                let _ = line.paint(bounds.origin, bounds.size.height, TextAlign::Left, None, w, cx);
            }).size_full())
    }

    pub(crate) fn wrap_lines(self, text: &str, width: Pixels, max: Option<usize>, w: &Window) -> Vec<ShapedLine> {
        self.measured_lines(text, width, max, wrap, w)
    }

    pub(crate) fn normal_lines(self, text: &str, width: Pixels, max: Option<usize>, w: &Window) -> Vec<ShapedLine> {
        self.measured_lines(text, width, max, normal_break, w)
    }

    fn measured_lines(self, text: &str, width: Pixels, max: Option<usize>, split: fn(&str, usize) -> usize, w: &Window) -> Vec<ShapedLine> {
        let mut result = Vec::new();
        let mut rest = text.trim();
        while !rest.is_empty() {
            let line = self.shape(rest, w);
            let Some(fit) = line.index_for_x(width) else {
                result.push(line);
                break;
            };
            if max == Some(result.len() + 1) {
                let room = width - self.shape("…", w).width;
                let end = boundary(rest, line.index_for_x(room).unwrap_or(fit));
                result.push(self.shape(&format!("{}…", rest[..end].trim_end()), w));
                break;
            }
            let end = split(rest, fit);
            result.push(self.shape(rest[..end].trim_end(), w));
            rest = rest[end..].trim_start();
        }
        result
    }
}

pub(crate) fn shaped_paragraph(lines: Vec<ShapedLine>, width: f32, leading: f32) -> Div {
    let step = px(leading);
    let height = step * lines.len() as f32;
    div().w_full().max_w(px(width.max(1.))).flex_none().h(height)
        .child(canvas(|_, _, _| (), move |bounds, _, w, cx| {
            let mut origin = bounds.origin;
            for line in lines {
                let _ = line.paint(origin, step, TextAlign::Left, None, w, cx);
                origin.y += step;
            }
        }).size_full())
}

fn boundary(text: &str, fit: usize) -> usize {
    text.grapheme_indices(true).take_while(|(i, _)| *i <= fit).last().map_or(0, |(i, _)| i)
}

fn wrap(text: &str, fit: usize) -> usize {
    // word-break: keep-all still allows a break after CJK punctuation.
    // Split an unbroken word only when it would overflow an empty line.
    let end = boundary(text, fit);
    if text[end..].starts_with(char::is_whitespace) { return end; }
    text[..end].rmatch_indices([' ', '-', '‐', '、', '。', '，', '！', '？']).next().map(|(i, ch)| i + ch.len())
        .unwrap_or_else(|| if end > 0 { end } else { text.graphemes(true).next().map_or(0, str::len) })
}

fn normal_break(text: &str, fit: usize) -> usize {
    let end = boundary(text, fit);
    if text[end..].starts_with(char::is_whitespace) { return end; }
    unicode_linebreak::linebreaks(text).take_while(|(index, _)| *index <= end)
        .last().map_or_else(|| wrap(text, fit), |(index, _)| index)
}

#[cfg(test)]
mod tests {
    use super::{normal_break, wrap};

    #[test]
    fn viewer_descriptions_wrap_at_cjk_boundaries_and_keep_words_and_punctuation_together() {
        let text = "책의 글꼴을 바꿉니다.";
        assert_eq!(&text[..normal_break(text, "책의 글".len())], "책의 글");
        assert_eq!(normal_break("Keep the spacing", 10), "Keep the ".len());
        assert_eq!(normal_break("あいう。", "あいう".len()), "あい".len());
    }

    #[test]
    fn keep_cover_words_together_and_split_long_names_at_graphemes() {
        let title = "데미안 (오디오북) 01";
        assert_eq!(&title[..wrap(title, "데미안 (오디".len())], "데미안 ");
        assert_eq!(wrap("저녁 산책", "저녁".len()), "저녁".len());
        assert_eq!(wrap("gigafile-1217-abc", 12), "gigafile-".len());
        assert_eq!(wrap("なったら、GitHub", "なったら、Gi".len()), "なったら、".len());
        assert_eq!(wrap("うれしいです。新しい機能", "うれしいです。新".len()), "うれしいです。".len());
        assert_eq!(wrap("제목이아주긴소설", "제목이아주긴".len()), "제목이아주긴".len());
        assert_eq!(wrap("e\u{301}té", 1), "e\u{301}".len());
    }
}
