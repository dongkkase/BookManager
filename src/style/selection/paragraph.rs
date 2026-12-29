//! A paragraph whose measured glyph positions must also drive drag selection.
use super::*;
use crate::style::Lettering;

pub(crate) struct Paragraph {
    pub(super) bounds: Cell<Bounds<Pixels>>,
    text: SharedString,
    rows: Vec<(usize, ShapedLine)>,
    step: Pixels,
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
        Self { bounds: Cell::default(), text: text.into(), rows, step: px(step), face }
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
        Self { bounds: Cell::default(), text: text.to_owned().into(), rows, step: px(step), face }
    }

    pub(crate) fn height(&self) -> f32 {
        f32::from(self.step) * self.rows.len() as f32
    }

    pub(super) fn index(&self, at: Point<Pixels>) -> usize {
        let bounds = self.bounds.get();
        if at.y < bounds.top() { return 0; }
        let row = ((at.y - bounds.top()) / self.step) as usize;
        let Some((start, line)) = self.rows.get(row) else { return self.text.len(); };
        start + line.closest_index_for_x(at.x - bounds.left())
    }
}

impl Desk {
    pub(crate) fn selectable_paragraph(&self, area: Passage, id: usize, paragraph: impl Into<Rc<Paragraph>>, cx: &Context<Self>) -> Div {
        let paragraph = paragraph.into();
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
