//! Navigation excerpts share a two-line layout. Search results emphasize the
//! first match and highlights reserve space for an inline icon on line one.
use super::*;
use gpui::{Div, ShapedLine, TextAlign, TextRun, canvas, div, rgb};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum List {
    Results(u64),
    Highlights { notes: u64, generation: u64 },
}

#[derive(Default)]
pub(super) struct Snippets {
    key: Option<(List, bool, [u32; 3])>,
    rows: Vec<Arc<[ShapedLine]>>,
}

fn mark(face: Lettering, line: ShapedLine, range: std::ops::Range<usize>, w: &Window) -> ShapedLine {
    let c = chrome();
    let mut runs = Vec::with_capacity(3);
    for (len, marked) in [(range.start, false), (range.len(), true), (line.len() - range.end, false)] {
        if len == 0 { continue; }
        runs.push(TextRun {
            len,
            font: Lettering::spaced_font(crate::interface::ui_font(if marked { 700. } else { 400. })),
            color: rgb(if marked { c.accent } else { c.ink }).into(),
            background_color: marked.then(|| rgb(c.tint).into()),
            underline: None, strikethrough: None,
        });
    }
    let colored = w.text_system().shape_line(line.text.clone(), px(face.size), &runs, None);
    Lettering::space(colored, None, px(face.spacing * face.size))
}

fn shape(text: &str, query: &str, width: f32, w: &Window) -> Arc<[ShapedLine]> {
    let face = Lettering { size: 13., weight: 400., spacing: -0.015, ink: chrome().ink };
    let mut lines = face.normal_lines(text, px(width), Some(2), w);
    if !query.is_empty() && let Some(start) = text.find(query) {
        let mut offset = text.len() - text.trim_start().len();
        for line in &mut lines {
            let len = if text[offset..].starts_with(line.text.as_ref()) { line.text.len() }
                else { line.text.trim_end_matches('…').len() };
            let lo = start.max(offset);
            let hi = (start + query.len()).min(offset + len);
            if lo < hi {
                *line = mark(face, std::mem::take(line), lo - offset..hi - offset, w);
            }
            offset += len;
            offset = text.len() - text[offset..].trim_start().len();
        }
    }
    lines.into()
}

fn text_width(page: usize, scrollable: bool, w: &Window) -> f32 {
    let face = Lettering { size: 11., weight: 400., spacing: -0.015 * 13. / 11., ink: chrome().muted };
    let label = face.shape(&format!("{}p", page + 1), w);
    // 339px panel content, list insets, row border/padding and page gap.
    let width = 339. - 28. - 18. - 8. - if scrollable { 10. } else { 0. };
    width - f32::from(label.width)
}

impl Snippets {
    pub(super) fn prepare(&mut self, list: List, scrollable: bool) {
        let c = chrome();
        let key = (list, scrollable, [c.ink, c.accent, c.tint]);
        if self.key != Some(key) {
            self.key = Some(key);
            self.rows.clear();
        }
    }

    pub(super) fn row(&mut self, i: usize, hit: &Hit, query: &str, scrollable: bool,
        edge: &mut f32, w: &Window) -> (Div, f32) {
        if self.rows.len() == i {
            self.rows.push(shape(&hit.summary, query, text_width(hit.page, scrollable, w), w));
        }
        self.draw(i, 0., edge, w)
    }

    pub(super) fn highlight(&mut self, i: usize, mark: &Mark, scrollable: bool, edge: &mut f32, w: &Window) -> (Div, f32) {
        let indent = match mark.color {
            crate::notes::UNDERLINE | crate::notes::STRIKE => 21.,
            _ => 18.,
        };
        if self.rows.len() == i {
            let text = mark.extra.get("snippet").and_then(Value::as_str).filter(|t| !t.is_empty()).unwrap_or(&mark.text);
            let face = Lettering { size: 13., weight: 400., spacing: -0.015, ink: chrome().ink };
            // The delete column sits outside the button's horizontal padding.
            let width = text_width(mark.page_index, scrollable, w) - 34. - 16.;
            let text = lookup::plain_text(text, 120);
            self.rows.push(face.indented_lines(&text, px(width), px(indent), Some(2), w).into());
        }
        self.draw(i, indent, edge, w)
    }

    fn draw(&self, i: usize, indent: f32, edge: &mut f32, w: &Window) -> (Div, f32) {
        let lines = self.rows[i].clone();
        let step = leading(13., 1.45);
        let height = lines.len().max(1) as f32 * step;
        let height_with_padding = if indent > 0. { (height + 14.).max(40.) + 18. } else { (height + 18.).max(40.) };
        let row_height = snapped_height(edge, height_with_padding, w.scale_factor());
        let body = div().relative().flex_1().min_w_0().h(px(height)).overflow_hidden()
            .child(canvas(|_, _, _| (), move |bounds, _, w, cx| {
                let mut origin = bounds.origin;
                origin.x += px(indent);
                for line in lines.iter() {
                    let _ = line.paint_background(origin, px(step), TextAlign::Left, None, w, cx);
                    let _ = line.paint(origin, px(step), TextAlign::Left, None, w, cx);
                    origin.x = bounds.origin.x;
                    origin.y += px(step);
                }
            }).size_full());
        (body, row_height)
    }
}
