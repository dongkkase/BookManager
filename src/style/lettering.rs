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

// A fallback face can extend below the default baseline even when the
// requested font is the same for every character in the field or button.
pub(crate) fn shaped_height(line: &ShapedLine, w: &Window) -> f32 {
    let mut ascent = line.ascent.round();
    let mut descent = line.descent.round();
    for run in &line.runs {
        let top = w.text_system().ascent(run.font_id, line.font_size);
        let bottom = w.text_system().descent(run.font_id, line.font_size).abs();
        if top > line.ascent { ascent = ascent.max(top.ceil()); }
        if bottom > line.descent { descent = descent.max(bottom.ceil()); }
    }
    f32::from(ascent + descent)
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
        Self::workspace_at_size(interface::size(points), weight, ink)
    }

    pub(crate) fn workspace_at_size(size: f32, weight: f32, ink: u32) -> Self {
        Self { size, weight, ink, spacing: -0.018 * interface::size(13.) / size }
    }

    pub(crate) fn listing(points: f32, weight: f32, ink: u32) -> Self {
        Self::workspace(points, interface::list_weight(weight), ink)
    }

    // CSS letter spacing suppresses optional ligatures. Otherwise a single
    // "fi" glyph loses a spacing step and the caret cannot reach its middle.
    pub(crate) fn spaced_font(mut face: Font) -> Font {
        static FEATURES: std::sync::LazyLock<FontFeatures> = std::sync::LazyLock::new(|| {
            FontFeatures(Arc::new(vec![("liga".into(), 0), ("clig".into(), 0)]))
        });
        face.features = FEATURES.clone();
        face
    }

    pub(crate) fn space_input(line: ShapedLine) -> ShapedLine {
        let line = Self::space(line, None, px(-0.018 * interface::size(13.)));
        Self::localize_field(line)
    }

    // Both the inactive caption and the editable line need the same Korean
    // space advances for horizontal scrolling and mouse hit testing.
    pub(crate) fn localize_field(mut line: ShapedLine) -> ShapedLine {
        if interface::current() == 0 && interface::uses_bundled_face() && line.text.contains([' ', '·']) {
            let metrics = paragraph_metrics(&line.text, "ko");
            apply_metrics(&mut line, metrics, px(-0.018 * interface::size(13.)));
        }
        line
    }

    pub(crate) fn shape(self, text: &str, w: &Window) -> ShapedLine {
        self.shape_with(text, interface::ui_font(self.weight), Some(interface::ui_font(400.)), w)
    }

    // For surfaces using the variable UI face, the weight changes the advance.
    pub(crate) fn shape_weighted(self, text: &str, w: &Window) -> ShapedLine {
        self.shape_with(text, interface::ui_font(self.weight), None, w)
    }

    // ToolbarDropdown uses the variable face at weight 450. Its menu
    // takes the max-content width, including locale-specific advances.
    pub(super) fn option_width(text: &str, w: &Window) -> Pixels {
        static FACE: std::sync::LazyLock<Option<rustybuzz::Face<'static>>> = std::sync::LazyLock::new(|| viewer_face(450.));
        let locale = interface::LANGUAGES[interface::current()].0;
        if interface::uses_bundled_face() && let Some(face) = FACE.as_ref()
            && let Some((layout, units)) = font_metrics(text, locale, face) {
            let width: i32 = layout.glyph_positions().iter().map(|g| g.x_advance).sum();
            return px(width as f32 * 13. / units);
        }
        Self { size: 13., weight: 450., ink: 0, spacing: 0. }.shape_weighted(text, w).width
    }

    pub(crate) fn system(self, text: &str, w: &Window) -> ShapedLine {
        let mut face = font(".SystemUIFont");
        face.weight = FontWeight(self.weight);
        self.shape_with(text, face, None, w)
    }

    pub(crate) fn shape_with(self, text: &str, face: Font, regular: Option<Font>, w: &Window) -> ShapedLine {
        let spaced = |face| if self.spacing != 0. { Self::spaced_font(face) } else { face };
        let run = TextRun {
            len: text.len(), font: spaced(face), color: rgb(self.ink).into(),
            background_color: None, underline: None, strikethrough: None,
        };
        // The default CSS face has only the regular cut. Chromium emboldens
        // it without changing advances. Keep those widths for the native
        // medium face, but use a custom UI family's own metrics.
        let text: SharedString = text.to_owned().into();
        let measure = regular.filter(|f| f.family != run.font.family).map(|regular| {
            let regular_run = TextRun { font: spaced(regular), ..run.clone() };
            w.text_system().shape_line(text.clone(), px(self.size), &[regular_run], None)
        });
        let line = w.text_system().shape_line(text, px(self.size), &[run], None);
        Self::space(line, measure.as_ref(), px(self.size * self.spacing))
    }

    pub(crate) fn space(mut line: ShapedLine, measure: Option<&ShapedLine>, step: Pixels) -> ShapedLine {
        if line.text.is_empty() { return line; }
        let metrics = measure.filter(|layout| {
            layout.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| g.index))
                .eq(line.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| g.index)))
        }).unwrap_or(&line);
        *line = Self::spaced_layout(&line, &line.text, metrics, step);
        line
    }

    pub(crate) fn spaced_layout(line: &LineLayout, text: &str, metrics: &LineLayout, step: Pixels) -> Arc<LineLayout> {
        let mut origins = metrics.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| g.position.x));
        // GPUI shares shaped layouts across elements. Keep its cache intact,
        // and space clusters in paint order without moving combining marks.
        let clusters: Vec<_> = text.grapheme_indices(true).map(|(i, _)| i).collect();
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
        Arc::new(LineLayout {
            font_size: line.font_size, width: metrics.width + offset + step,
            ascent: line.ascent, descent: line.descent, runs, len: line.len,
        })
    }
}

impl Lettering {
    // The available width of a flex item is known only after its siblings
    // have been laid out. Truncate the shaped text at a grapheme boundary.
    pub(crate) fn ellipsis(self, text: String, height: f32) -> Div {
        self.aligned(text, height, TextAlign::Left)
    }

    pub(crate) fn truncate(self, text: &str, width: Pixels, w: &Window) -> ShapedLine {
        let line = self.shape(text, w);
        // Layout snaps both edges of an intrinsically sized caption. A
        // subpixel difference must not replace a fitting word with an ellipsis.
        if line.width < width + px(1.) { return line; }
        let room = (width - self.shape("…", w).width).max(px(0.));
        let end = boundary(text, line.index_for_x(room).unwrap_or(text.len()));
        self.shape(&format!("{}…", text[..end].trim_end()), w)
    }

    // CSS ellipsis keeps the first grapheme, even if the breadcrumb is
    // narrower than that grapheme and its trailing ellipsis together.
    pub(crate) fn breadcrumb(self, text: String, w: &Window) -> Div {
        let full = self.shape(&text, w);
        div().w(full.width).min_w_0().h(px(leading(self.size, 1.44))).overflow_hidden()
            .child(canvas(|_, _, _| (), move |bounds, _, w, cx| {
                let width = bounds.size.width;
                if width <= px(0.) || text.is_empty() { return; }
                let mut line = self.truncate(&text, width, w);
                if line.text.as_ref() == "…" && let Some(first) = text.graphemes(true).next() {
                    line = if first.len() == text.len() { full.clone() }
                        else { self.shape(&format!("{first}…"), w) };
                }
                let _ = line.paint(bounds.origin, bounds.size.height, TextAlign::Left, None, w, cx);
            }).size_full())
    }

    pub(crate) fn aligned(self, text: String, height: f32, align: TextAlign) -> Div {
        div().min_w_0().h(px(height)).overflow_hidden()
            .child(canvas(|_, _, _| (), move |bounds, _, w, cx| {
                if bounds.size.width <= px(0.) || text.is_empty() { return; }
                let line = self.truncate(&text, bounds.size.width, w);
                let _ = line.paint(bounds.origin, bounds.size.height, align, Some(bounds.size.width), w, cx);
            }).size_full())
    }

    pub(crate) fn wrap_lines(self, text: &str, width: Pixels, max: Option<usize>, w: &Window) -> Vec<ShapedLine> {
        Self::measured_lines(text, width, px(0.), max, wrap, |s| self.shape(s, w))
    }

    pub(crate) fn shortcut_lines(self, text: &str, width: Pixels, w: &Window) -> Vec<ShapedLine> {
        Self::measured_lines(text, width, px(0.), None, shortcut_break, |s| self.shape(s, w))
    }

    pub(crate) fn wrap_with_font(self, text: &str, width: Pixels, max: Option<usize>, face: Font, w: &Window) -> Vec<ShapedLine> {
        let face = Self::spaced_font(face);
        Self::measured_lines(text, width, px(0.), max, wrap, |s| self.shape_with(s, face.clone(), None, w))
    }

    pub(crate) fn viewer_heading(self, text: &str, width: Pixels, w: &Window) -> ShapedLine {
        let mut line = self.shape_weighted(text, w);
        if interface::uses_bundled_face() {
            let locale = interface::LANGUAGES[interface::current()].0;
            apply_metrics(&mut line, heading_metrics(text, locale), px(self.size * self.spacing));
        }
        if line.width > width { self.truncate(text, width, w) } else { line }
    }

    pub(crate) fn viewer_toast_lines(self, text: &str, width: Pixels, w: &Window) -> Vec<ShapedLine> {
        let face = interface::ui_font(self.weight);
        let locale = interface::LANGUAGES[interface::current()].0;
        Self::measured_lines(text, width, px(0.), None, wrap, |s| {
            let mut line = self.shape_with(s, face.clone(), None, w);
            if interface::uses_bundled_face() {
                apply_metrics(&mut line, toast_metrics(s, locale), px(0.));
            }
            line
        })
    }

    // Keep mixed Latin and CJK titles in the same serif stack when measuring
    // line breaks and drawing the result.
    fn classic_face(self) -> Font {
        let mut face = font(super::classic_family());
        if cfg!(target_os = "macos") {
            face = font("Iowan Old Style");
            face.fallbacks = Some(FontFallbacks::from_fonts(vec![
                "AppleMyungjo".into(), "Yu Mincho".into(), "Batang".into(),
            ]));
        }
        face.weight = FontWeight(self.weight);
        face
    }

    pub(crate) fn classic(self, text: &str, w: &Window) -> ShapedLine {
        self.shape_with(text, self.classic_face(), None, w)
    }

    pub(crate) fn classic_lines(self, text: &str, width: Pixels, max: Option<usize>, w: &Window) -> Vec<ShapedLine> {
        let face = self.classic_face();
        Self::measured_lines(text, width, px(0.), max, normal_break, |s| self.shape_with(s, face.clone(), None, w))
    }

    pub(crate) fn centered_lines(self, text: &str, width: f32, w: &Window) -> Div {
        let lines = self.normal_lines(text, px(width.max(1.)), None, w);
        div().flex().flex_col().flex_none().items_center().w_full().children(lines.into_iter().map(|line| {
            let height = f32::from(line.ascent.round() + line.descent.round());
            shaped_caption(line, height)
        }))
    }

    pub(crate) fn normal_lines(self, text: &str, width: Pixels, max: Option<usize>, w: &Window) -> Vec<ShapedLine> {
        self.indented_lines(text, width, px(0.), max, w)
    }

    pub(crate) fn indented_lines(self, text: &str, width: Pixels, indent: Pixels, max: Option<usize>, w: &Window) -> Vec<ShapedLine> {
        let korean = interface::uses_bundled_face() && interface::current() == 0;
        self.paragraph_lines(text, width, indent, max, korean.then_some("ko"), w)
    }

    pub(crate) fn settings_lines(self, text: &str, width: Pixels, indent: Pixels, w: &Window) -> Vec<ShapedLine> {
        // The fieldset and its padding are rounded separately in GPUI. Keep
        // the same line for a caption that fits the fractional CSS width.
        let locale = interface::uses_bundled_face().then(|| interface::LANGUAGES[interface::current()].0);
        self.paragraph_lines(text, width + px(0.5), indent, None, locale, w)
    }

    fn paragraph_lines(self, text: &str, width: Pixels, indent: Pixels, max: Option<usize>, locale: Option<&str>, w: &Window) -> Vec<ShapedLine> {
        Self::measured_lines(text, width, indent, max, normal_break, |s| self.paragraph_row(s, locale, w))
    }

    // Dashboard instructions use the same glyph advances as their captions,
    // but keep words together until one exceeds the entire line.
    pub(crate) fn keep_all_lines(self, text: &str, width: Pixels, w: &Window) -> Vec<ShapedLine> {
        let korean = interface::uses_bundled_face() && interface::current() == 0;
        Self::measured_lines(text, width, px(0.), None, wrap, |s| self.paragraph_row(s, korean.then_some("ko"), w))
    }

    pub(crate) fn localized(self, text: &str, w: &Window) -> ShapedLine {
        let korean = interface::uses_bundled_face() && interface::current() == 0;
        self.paragraph_row(text, korean.then_some("ko"), w)
    }

    fn paragraph_row(self, text: &str, locale: Option<&str>, w: &Window) -> ShapedLine {
        let mut line = self.shape(text, w);
        if let Some(locale) = locale && text.contains([' ', '·']) {
            apply_metrics(&mut line, paragraph_metrics(text, locale), px(self.size * self.spacing));
        }
        line
    }

    // A path may wrap inside a long component. Slashes must not force
    // short lines, and the bottom panel indents only the first line.
    pub(crate) fn path_lines(self, text: &str, width: Pixels, indent: Pixels, w: &Window) -> Vec<ShapedLine> {
        let text = text.trim();
        let mut first = self.shape(text, w);
        let end = if let Some(fit) = first.index_for_x((width - indent).max(px(1.))) {
            let end = wrap(text, fit);
            first = self.shape(text[..end].trim_end(), w);
            end
        } else { text.len() };
        if indent > px(0.) && let Some(layout) = Arc::get_mut(&mut *first) {
            layout.width += indent;
            for run in &mut layout.runs {
                let mut glyphs = std::mem::take(&mut run.glyphs).into_vec();
                for glyph in &mut glyphs { glyph.position.x += indent; }
                run.glyphs = glyphs.into_iter().collect();
            }
        }
        let mut lines = vec![first];
        lines.extend(self.wrap_lines(&text[end..], width, None, w));
        lines
    }

    // Pre-wrapped notices preserve indentation and hard breaks. Keep indices
    // in the original UTF-8 string so copying does not add soft line breaks.
    pub(super) fn preformatted(self, text: &str, family: &'static str, width: Pixels, w: &Window) -> Vec<(usize, ShapedLine)> {
        let mono = font(family);
        Self::preserve_lines(text, width, code_break, |s| self.shape_with(s, mono.clone(), None, w))
    }

    // CSS word-break: break-all fills the row even in a hyphenated path.
    pub(crate) fn break_all(self, text: &str, width: Pixels, w: &Window) -> Vec<ShapedLine> {
        Self::preserve_lines(text, width, character_break, |line| self.shape(line, w))
            .into_iter().map(|(_, line)| line).collect()
    }

    pub(crate) fn file_lines(self, text: &str, width: Pixels, w: &Window) -> Vec<(usize, ShapedLine)> {
        Self::preserve_lines(text, width, code_break, |line| self.shape(line, w))
    }

    pub(super) fn quotation(self, text: &str, width: Pixels, strike: Option<u32>, w: &Window) -> Vec<(usize, ShapedLine)> {
        let mut face = font(super::classic_family());
        if cfg!(target_os = "macos") {
            // The annotation browser uses the same serif stack in all three languages.
            face = font("Iowan Old Style");
            face.fallbacks = Some(FontFallbacks::from_fonts(vec![
                "AppleMyungjo".into(), "Batang".into(), "Georgia".into(), "Yu Mincho".into(),
            ]));
        }
        let face = Self::spaced_font(face);
        Self::preserve_lines(text, width, wrap, |s| {
            let run = TextRun {
                len: s.len(), font: face.clone(), color: rgb(self.ink).into(), background_color: None, underline: None,
                strikethrough: strike.map(|color| StrikethroughStyle {
                    thickness: px((self.size / 16.).max(1.)), color: Some(rgb(color).into()),
                }),
            };
            let line = w.text_system().shape_line(s.to_owned().into(), px(self.size), &[run], None);
            Self::space(line, None, px(self.spacing * self.size))
        })
    }

    // Only shape enough text to find the next break. Re-shaping the whole
    // remaining paragraph for each line is quadratic for long annotations.
    fn measure_row(text: &str, width: Pixels, shape: &impl Fn(&str) -> ShapedLine) -> ShapedLine {
        let mut limit = 256;
        while limit < text.len() {
            let Some((end, _)) = text.grapheme_indices(true).find(|(i, _)| *i >= limit) else { break; };
            let line = shape(&text[..end]);
            if line.index_for_x(width).is_some() { return line; }
            limit = end.saturating_mul(2);
        }
        shape(text)
    }

    fn preserve_lines(text: &str, width: Pixels, boundary: fn(&str, usize) -> usize,
        shape: impl Fn(&str) -> ShapedLine) -> Vec<(usize, ShapedLine)> {
        let mut rows = Vec::new();
        let mut offset = 0;
        for raw in text.split('\n') {
            let content = raw.strip_suffix('\r').unwrap_or(raw);
            let mut start = 0;
            loop {
                let rest = &content[start..];
                let full = Self::measure_row(rest, width, &shape);
                let Some(fit) = full.index_for_x(width) else {
                    rows.push((offset + start, full));
                    break;
                };
                let end = boundary(rest, fit);
                // A space at the wrap point hangs at the end of a CSS pre-wrap line.
                let end = rest.len() - rest[end..].trim_start_matches(' ').len();
                if end == 0 || end == rest.len() {
                    let line = if full.text.len() == rest.len() { full } else { shape(rest) };
                    rows.push((offset + start, line));
                    break;
                }
                rows.push((offset + start, shape(&rest[..end])));
                start += end;
            }
            offset += raw.len() + 1;
        }
        rows
    }

    fn mono_face(self) -> Font {
        let mut mono = font(if cfg!(target_os = "macos") { "Menlo" } else { "Consolas" });
        mono.weight = FontWeight(self.weight);
        mono
    }

    pub(crate) fn monospace(self, text: &str, w: &Window) -> ShapedLine {
        self.shape_with(text, self.mono_face(), None, w)
    }

    pub(crate) fn code_lines(self, text: &str, width: Pixels, w: &Window) -> (Vec<ShapedLine>, f32) {
        // Chromium resolves the generic monospace family by document language.
        let (face, step) = if cfg!(target_os = "macos") && interface::current() == 2 {
            let mut face = font("Hiragino Kaku Gothic ProN");
            face.fallbacks = Some(FontFallbacks::from_fonts(vec!["Apple SD Gothic Neo".into()]));
            face.weight = FontWeight(self.weight);
            (face, (self.size * 1.5).round())
        } else {
            (self.mono_face(), leading(self.size, 1.2))
        };
        let lines = Self::measured_lines(text, width, px(0.), None, code_break, |s| self.shape_with(s, face.clone(), None, w));
        (lines, step)
    }

    fn measured_lines(text: &str, width: Pixels, indent: Pixels, max: Option<usize>, split: fn(&str, usize) -> usize,
        shape: impl Fn(&str) -> ShapedLine) -> Vec<ShapedLine> {
        let mut result = Vec::new();
        let mut rest = text.trim();
        while !rest.is_empty() {
            let width = if result.is_empty() { (width - indent).max(px(1.)) } else { width };
            let line = Self::measure_row(rest, width, &shape);
            let Some(fit) = line.index_for_x(width) else {
                result.push(line);
                break;
            };
            if max == Some(result.len() + 1) {
                let room = width - shape("…").width;
                let end = boundary(rest, line.index_for_x(room).unwrap_or(fit));
                result.push(shape(&format!("{}…", rest[..end].trim_end())));
                break;
            }
            let end = split(rest, fit);
            result.push(shape(rest[..end].trim_end()));
            rest = rest[end..].trim_start();
        }
        result
    }
}

// BookManager UI uses 550 for viewer notifications and 700 for help titles.
// The localized advances differ from those of the static drawing faces.
fn viewer_face(weight: f32) -> Option<rustybuzz::Face<'static>> {
    use rustybuzz::{Face, Variation, ttf_parser::Tag};
    let mut face = Face::from_slice(include_bytes!("../../assets/NotoSansKR.ttf"), 0)?;
    face.set_variations(&[Variation { tag: Tag::from_bytes(b"wght"), value: weight }]);
    Some(face)
}

fn toast_metrics(text: &str, locale: &str) -> Option<(rustybuzz::GlyphBuffer, f32)> {
    static FACE: std::sync::LazyLock<Option<rustybuzz::Face<'static>>> = std::sync::LazyLock::new(|| viewer_face(550.));
    font_metrics(text, locale, FACE.as_ref()?)
}

fn heading_metrics(text: &str, locale: &str) -> Option<(rustybuzz::GlyphBuffer, f32)> {
    static FACE: std::sync::LazyLock<Option<rustybuzz::Face<'static>>> = std::sync::LazyLock::new(|| viewer_face(700.));
    font_metrics(text, locale, FACE.as_ref()?)
}

fn paragraph_metrics(text: &str, locale: &str) -> Option<(rustybuzz::GlyphBuffer, f32)> {
    static FACE: std::sync::LazyLock<Option<rustybuzz::Face<'static>>> = std::sync::LazyLock::new(|| {
        rustybuzz::Face::from_slice(include_bytes!("../../backup/legacy2/src/fonts/NotoSansKR-Regular.ttf"), 0)
    });
    font_metrics(text, locale, FACE.as_ref()?)
}

fn font_metrics(text: &str, locale: &str, face: &rustybuzz::Face<'_>) -> Option<(rustybuzz::GlyphBuffer, f32)> {
    let mut text_run = rustybuzz::UnicodeBuffer::new();
    text_run.push_str(text);
    text_run.set_language(locale.parse().ok()?);
    let glyphs = rustybuzz::shape(face, &[], text_run);
    if glyphs.glyph_infos().iter().any(|g| g.glyph_id == 0) { return None; }
    Some((glyphs, face.units_per_em() as f32))
}

fn apply_metrics(line: &mut ShapedLine, metrics: Option<(rustybuzz::GlyphBuffer, f32)>, spacing: Pixels) {
    let Some((metrics, units)) = metrics else { return; };
    // Keep the platform layout for fallback fonts or different ligature clusters.
    let same_clusters = line.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| g.index))
        .eq(metrics.glyph_infos().iter().map(|g| g.cluster as usize));
    if !same_clusters { return; }
    let Some(layout) = Arc::get_mut(line) else { return; };
    let unit = layout.font_size / units;
    let mut x = px(0.);
    let mut positions = metrics.glyph_positions().iter();
    let mut clusters = metrics.glyph_infos().iter().peekable();
    for run in &mut layout.runs {
        let mut glyphs = std::mem::take(&mut run.glyphs).into_vec();
        for (glyph, advance) in glyphs.iter_mut().zip(positions.by_ref()) {
            glyph.position.x = x + unit * advance.x_offset as f32;
            x += unit * advance.x_advance as f32;
            let current = clusters.next().unwrap().cluster;
            if clusters.peek().is_none_or(|next| next.cluster != current) { x += spacing; }
        }
        run.glyphs = glyphs.into_iter().collect();
    }
    layout.width = x;
}

pub(crate) fn shaped_paragraph(lines: Vec<ShapedLine>, width: f32, leading: f32) -> Div {
    let step = px(leading);
    let height = step * lines.len() as f32;
    div().w_full().max_w(px(width.max(1.))).flex_none().h(height)
        .child(canvas(|_, _, _| (), move |bounds, _, w, cx| {
            let mut origin = bounds.origin;
            let style = w.text_style();
            for line in lines {
                let _ = line.paint(origin, step, TextAlign::Left, None, w, cx);
                if let Some(mut underline) = style.underline {
                    underline.color.get_or_insert(style.color);
                    let y = underline_y_offset(step, line.ascent, line.descent);
                    w.paint_underline(origin + point(px(0.), y), line.width, &underline);
                }
                origin.y += step;
            }
        }).size_full())
}

fn boundary(text: &str, fit: usize) -> usize {
    text.grapheme_indices(true).take_while(|(i, _)| *i <= fit).last().map_or(0, |(i, _)| i)
}

fn character_break(text: &str, fit: usize) -> usize {
    boundary(text, fit).max(text.graphemes(true).next().map_or(0, str::len))
}

const WORD_ENDS: [char; 9] = [' ', '-', '‐', '、', '。', '，', '！', '？', '・'];

fn wrap(text: &str, fit: usize) -> usize {
    // word-break: keep-all still allows a break after CJK punctuation.
    // Split an unbroken word only when it would overflow an empty line.
    let end = boundary(text, fit);
    if text[end..].starts_with(char::is_whitespace) { return end; }
    text[..end].rmatch_indices(WORD_ENDS).next().map(|(i, ch)| i + ch.len())
        .unwrap_or_else(|| if end > 0 { end } else { text.graphemes(true).next().map_or(0, str::len) })
}

// The help list can break before a plus introducing the next CJK key name
// and after a percentage, even with word-break: keep-all.
fn shortcut_break(text: &str, fit: usize) -> usize {
    let end = boundary(text, fit);
    if text[end..].starts_with(char::is_whitespace) { return end; }
    text[..end].char_indices().rev().find_map(|(i, ch)| match ch {
        '+' if i > 0 && text[i + 1..].starts_with(|c: char| !c.is_ascii()) => Some(i),
        '%' => Some(i + 1),
        _ if WORD_ENDS.contains(&ch) => Some(i + ch.len_utf8()),
        _ => None,
    }).unwrap_or_else(|| character_break(text, end))
}

// A long file path may wrap inside a component instead of moving the
// entire component to the next line at every directory separator.
fn code_break(text: &str, fit: usize) -> usize {
    let end = boundary(text, fit);
    if text[end..].starts_with(char::is_whitespace) { return end; }
    let natural = unicode_linebreak::linebreaks(text).take_while(|(index, _)| *index <= end)
        .map(|(index, _)| index).filter(|index| !text[..*index].ends_with(['/', '\\'])).last();
    // A prefix followed by an absolute path can break before the leading
    // slash. Without this, the last CJK character moves onto the path line.
    let path = text[..end].rfind(" /").map(|index| index + 1);
    natural.max(path).unwrap_or_else(|| wrap(text, fit))
}

fn normal_break(text: &str, fit: usize) -> usize {
    let end = boundary(text, fit);
    if text[end..].starts_with(char::is_whitespace) { return end; }
    unicode_linebreak::linebreaks(text).take_while(|(index, _)| *index <= end)
        .last().map_or_else(|| wrap(text, fit), |(index, _)| index)
}

#[cfg(test)]
mod tests {
    use super::{character_break, code_break, normal_break, wrap};

    #[test]
    fn current_file_fills_the_row_without_splitting_combined_characters() {
        let path = "folder/archive-check-01.cbz";
        assert_eq!(&path[..character_break(path, 19)], "folder/archive-chec");
        let composed = "a\u{301}";
        assert_eq!(character_break(composed, 0), composed.len());
        assert_eq!(character_break(composed, 1), composed.len());
    }

    #[test]
    fn long_quotes_bound_measurement_and_keep_source_offsets_and_hanging_spaces() {
        use super::{Arc, Lettering, LineLayout, ShapedLine, px};
        use std::cell::Cell;
        let text = format!("{}{}\r\n\n끝", "인용 A\u{301} ".repeat(2000), " ".repeat(600));
        let measured = Cell::new(0);
        let lines = Lettering::preserve_lines(&text, px(48.), |s, _| wrap(s, 48), |s| {
            measured.set(measured.get() + s.len());
            let mut line = ShapedLine::default();
            *line = Arc::new(LineLayout { width: px(s.len() as f32), len: s.len(), ..Default::default() });
            line.text = s.to_owned().into();
            line
        });
        assert!(measured.get() < text.len() * 10);
        for (start, line) in &lines {
            assert_eq!(&text[*start..*start + line.text.len()], line.text.as_ref());
            assert!(!line.text.starts_with('\u{301}'));
        }
        let n = lines.len();
        assert!(lines[n - 3].1.text.ends_with(&" ".repeat(600)));
        assert_eq!(lines[n - 2].0, text.len() - "\n끝".len());
        assert!(lines[n - 2].1.text.is_empty());
        assert_eq!(lines[n - 1].1.text.as_ref(), "끝");
        assert_eq!(lines.iter().map(|(_, line)| line.text.len()).sum::<usize>(), text.len() - 3);
    }

    #[test]
    fn license_paths_stay_together_when_they_fit_the_next_line() {
        let text = "Apache License 2.0. The source is vendored under electron/readive/vendor/qrcode;";
        assert_eq!(&text[..code_break(text, 71)], "Apache License 2.0. The source is vendored under ");
        let link = "- Source: https://github.com/gtanner/qrcode-terminal/tree/v0.11.0/vendor/QRCode";
        assert_eq!(&link[..code_break(link, 71)], "- Source: https://github.com/gtanner/qrcode-");
        let notice = "- Original MIT notice and full license: electron/readive/vendor/qrcode/LICENSE.MIT";
        assert_eq!(&notice[..code_break(notice, 71)], "- Original MIT notice and full license: ");
    }

    #[test]
    fn comparison_paths_use_available_space_and_do_not_split_a_grapheme() {
        let label = "元のバックアップ: ";
        let prefixed = format!("{label}/private/var/folders/long-name/file.cbz");
        assert_eq!(code_break(&prefixed, label.len() + 15), label.len());
        let path = "/private/var/folders/jc/mqs_more/files";
        assert_eq!(&path[..code_break(path, 29)], "/private/var/folders/jc/mqs_m");
        assert_eq!(code_break("C:\\Books\\author-title.txt", 19), "C:\\Books\\author-".len());
        let name = "a\u{301}b";
        assert_eq!(code_break(name, 1), "a\u{301}".len());
    }

    #[test]
    fn viewer_descriptions_wrap_at_cjk_boundaries_and_keep_words_and_punctuation_together() {
        let text = "책의 글꼴을 바꿉니다.";
        assert_eq!(&text[..normal_break(text, "책의 글".len())], "책의 글");
        assert_eq!(normal_break("Keep the spacing", 10), "Keep the ".len());
        assert_eq!(normal_break("あいう。", "あいう".len()), "あい".len());
    }

    #[test]
    fn korean_paragraphs_preserve_localized_spaces_at_a_collection_row_boundary() {
        let text = "소장하고 싶은 소설 시리즈 – 긴 제목이 표시되는 경우의 이름 편집과 삭제 확인";
        let (metrics, units) = super::paragraph_metrics(text, "ko").unwrap();
        let width = metrics.glyph_positions().iter().map(|p| p.x_advance).sum::<i32>() as f32 * 12. / units
            - text.chars().count() as f32 * 0.234;
        assert!((width - 378.72).abs() < 0.01, "{width}");
        assert!(width > 378.703_13);
        assert!(super::paragraph_metrics("다른 글꼴\u{10ffff}", "ko").is_none());
    }

    #[test]
    fn english_settings_hint_fits_a_single_line_at_155_percent() {
        let text = "These settings are shared with the metadata search window. Use Apply below to save your changes.";
        let (metrics, units) = super::paragraph_metrics(text, "en").unwrap();
        let width = metrics.glyph_positions().iter().map(|p| p.x_advance).sum::<i32>() as f32 * 17. / units
            - text.chars().count() as f32 * 0.36;
        assert!((width - 748.936).abs() < 0.01, "{width}");
    }

    #[test]
    fn viewer_shortcuts_keep_the_modifier_and_percentage_boundaries() {
        let text = "マウスボタン+ホイールはページ上のポインターを基準に拡大・縮小します。100%未満への縮小";
        let until = |s: &str| super::shortcut_break(text, text.find(s).unwrap());
        assert_eq!(&text[..until("拡大")], "マウスボタン");
        assert!(text[..until("への")].ends_with("100%"));
        assert_eq!(super::shortcut_break("A+wheel or mouse", 6), 6);
    }

    #[test]
    fn viewer_help_titles_fit_the_icon_column_by_localized_width() {
        for (locale, text, expected) in [
            ("ko", "이 페이지를 단독장으로 분리", 151.516),
            ("ja", "コンテキストメニューを開く", 166.078),
            ("en", "Open Context Menu", 121.844),
        ] {
            let (metrics, units) = super::heading_metrics(text, locale).unwrap();
            let width = metrics.glyph_positions().iter().map(|p| p.x_advance).sum::<i32>() as f32 * 13. / units
                - text.chars().count() as f32 * 0.195;
            assert!((width - expected).abs() < 0.2, "{locale} {width}");
        }
    }

    #[test]
    fn viewer_toasts_follow_localized_variable_font_advances() {
        for (locale, text, expected) in [
            ("ko", "마지막 페이지입니다. 다음장 입력을 한 번 더 하면 다음 파일이 열립니다.", 421.30),
            ("en", "This is the last page. Press Next page once more to open the next file.", 459.30),
            ("ja", "最後のページです。もう一度「次のページ」を押すと次のファイルを開きます。", 500.23),
        ] {
            let (metrics, units) = super::toast_metrics(text, locale).unwrap();
            let width = metrics.glyph_positions().iter().map(|p| p.x_advance).sum::<i32>() as f32 * 14. / units;
            assert!((width - expected).abs() < 0.2, "{locale} {width}");
        }
        assert!(super::toast_metrics("a\u{10ffff}", "en").is_none());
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
        assert_eq!(wrap("表紙の追加・差し替え", "表紙の追加・差し替".len()), "表紙の追加・".len());
    }
}
