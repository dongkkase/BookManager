//! CSS letter spacing for single-line UI captions and generated book titles.
use gpui::*;
use crate::interface;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy)]
pub(crate) struct Lettering {
    pub(crate) size: f32,
    pub(crate) weight: f32,
    pub(crate) spacing: f32,
    pub(crate) ink: u32,
}

impl Lettering {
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
        let mut line = w.text_system().shape_line(text.clone(), px(self.size), &[run], None);
        let metrics = measure.as_ref().filter(|layout| {
            layout.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| g.index))
                .eq(line.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| g.index)))
        }).unwrap_or(&line);
        let mut origins = metrics.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| g.position.x));
        // GPUI shares shaped layouts across elements. Keep its cache intact,
        // and space clusters in paint order without moving combining marks.
        let clusters: Vec<_> = text.grapheme_indices(true).map(|(i, _)| i).collect();
        let mut previous = None;
        let mut offset = px(0.);
        let step = px(self.size * self.spacing);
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
