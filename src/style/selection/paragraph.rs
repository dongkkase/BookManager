//! A paragraph whose measured glyph positions must also drive drag selection.
use super::*;
use crate::style::Lettering;

pub(crate) struct Paragraph {
    pub(super) bounds: Cell<Bounds<Pixels>>,
    text: SharedString,
    rows: Vec<(usize, ShapedLine)>,
    step: Pixels,
    centered: bool,
    face: Lettering,
}

impl Paragraph {
    pub(crate) fn new(text: &str, face: Lettering, width: f32, step: f32, w: &Window) -> Self {
        let lines = face.normal_lines(text, px(width.max(1.)), None, w);
        Self::from_lines(text, face, step, lines)
    }

    pub(crate) fn preformatted(text: &'static str, face: Lettering, family: &'static str,
        width: f32, step: f32, w: &Window) -> Self {
        let rows = face.preformatted(text, family, px(width.max(1.)), w);
        Self { bounds: Cell::default(), text: text.into(), rows, step: px(step), centered: false, face }
    }

    pub(crate) fn file_lines(text: &str, face: Lettering, width: f32, step: f32, w: &Window) -> Self {
        let rows = face.file_lines(text, px(width.max(1.)), w);
        Self { bounds: Cell::default(), text: text.to_owned().into(), rows, step: px(step), centered: false, face }
    }

    pub(crate) fn quotation(text: &str, face: Lettering, width: f32, step: f32, strike: Option<u32>, w: &Window) -> Self {
        let rows = face.quotation(text, px(width.max(1.)), strike, w);
        Self { bounds: Cell::default(), text: text.to_owned().into(), rows, step: px(step), centered: false, face }
    }

    pub(crate) fn from_lines(text: &str, face: Lettering, step: f32, lines: Vec<ShapedLine>) -> Self {
        // The wrapper omits whitespace at soft breaks. Keep byte offsets into
        // the original text so copying across lines retains those spaces.
        let mut rest = text;
        let rows = lines.into_iter().map(|line| {
            rest = rest.trim_start();
            let start = text.len() - rest.len();
            rest = &rest[line.text.len()..];
            (start, line)
        }).collect();
        Self { bounds: Cell::default(), text: text.to_owned().into(), rows, step: px(step), centered: false, face }
    }

    pub(crate) fn centered(mut self, centered: bool) -> Self {
        self.centered = centered;
        self
    }

    fn left(&self, bounds: Bounds<Pixels>, line: &ShapedLine) -> Pixels {
        if self.centered { bounds.center().x - line.width * 0.5 } else { bounds.left() }
    }

    pub(crate) fn height(&self) -> f32 {
        f32::from(self.step) * self.rows.len() as f32
    }

    pub(super) fn index(&self, at: Point<Pixels>) -> usize {
        let bounds = self.bounds.get();
        if at.y < bounds.top() { return 0; }
        let row = ((at.y - bounds.top()) / self.step) as usize;
        let Some((start, line)) = self.rows.get(row) else { return self.text.len(); };
        start + line.closest_index_for_x(at.x - self.left(bounds, line))
    }
}

impl Desk {
    pub(crate) fn selectable_paragraph(&self, area: Passage, id: usize, paragraph: impl Into<Rc<Paragraph>>, cx: &Context<Self>) -> Div {
        let paragraph = paragraph.into();
        #[cfg(feature = "visual-checks")]
        if self.automated && id == 1 && matches!(area, Passage::Detail(_)) {
            self.passages.title.replace(Some(paragraph.clone()));
        }
        let text = paragraph.text.clone();
        let selected = self.passage_range(area, id, &text);
        let measure = paragraph.clone();
        let layout = Layout::Spaced(paragraph.clone());
        let c = self.c;
        let node = div().w_full().flex_none().h(px(paragraph.height())).child(canvas(
            move |bounds, _, _| measure.bounds.set(bounds),
            move |bounds, _, w, cx| {
                let step = paragraph.step;
                let mut origin = bounds.origin;
                let clip = w.content_mask().bounds;
                let first = ((clip.top() - bounds.top()) / step).floor().max(0.) as usize;
                origin.y += step * first as f32;
                for (start, line) in paragraph.rows.iter().skip(first) {
                    if origin.y >= clip.bottom() { break; }
                    origin.x = paragraph.left(bounds, line);
                    let _ = line.paint(origin, step, TextAlign::Left, None, w, cx);
                    if let Some(range) = &selected && range.end > *start && range.start < start + line.len() {
                        let left = line.x_for_index(range.start.saturating_sub(*start));
                        let right = line.x_for_index((range.end - start).min(line.len()));
                        let rect = Bounds::new(origin + point(left, px(0.)), size(right - left, step));
                        w.with_content_mask(Some(ContentMask { bounds: rect }), |w| {
                            w.paint_quad(fill(rect, rgb(c.accent)));
                            let face = Lettering { ink: c.button, ..paragraph.face };
                            let mut selected = face.shape(&line.text, w);
                            // The foreground color changes, but path fonts and
                            // measured glyph positions must stay fixed.
                            *selected = std::sync::Arc::clone(line);
                            let _ = selected.paint(origin, step, TextAlign::Left, None, w, cx);
                        });
                    }
                    origin.y += step;
                }
            },
        ).size_full());
        self.bind_passage(node, area, id, text, layout, cx)
    }
}
