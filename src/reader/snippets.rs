//! Search results wrap in two lines with the first match marked, including
//! matches spanning a line break. Cache the shaped text across hover frames.
use super::*;
use gpui::{Div, ShapedLine, TextAlign, TextRun, canvas, div, rgb};

#[derive(Default)]
pub(super) struct Snippets {
    key: Option<(u64, bool, [u32; 3])>,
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

impl Snippets {
    pub(super) fn prepare(&mut self, query: u64, scrollable: bool) {
        let c = chrome();
        let key = (query, scrollable, [c.ink, c.accent, c.tint]);
        if self.key != Some(key) {
            self.key = Some(key);
            self.rows.clear();
        }
    }

    pub(super) fn row(&mut self, i: usize, hit: &Hit, query: &str, scrollable: bool,
        edge: &mut f32, w: &Window) -> (Div, f32) {
        if self.rows.len() == i {
            let page = Lettering { size: 11., weight: 400., spacing: -0.015 * 13. / 11., ink: chrome().muted };
            let label = page.shape(&format!("{}p", hit.page + 1), w);
            // 339px panel content, list insets, row border/padding and page gap.
            let width = 339. - 28. - 18. - 8. - if scrollable { 10. } else { 0. };
            self.rows.push(shape(&hit.summary, query, width - f32::from(label.width), w));
        }
        let lines = self.rows[i].clone();
        let step = leading(13., 1.45);
        let height = lines.len() as f32 * step;
        let row_height = snapped_height(edge, (height + 18.).max(40.), w.scale_factor());
        let body = div().flex_1().min_w_0().h(px(height)).overflow_hidden()
            .child(canvas(|_, _, _| (), move |bounds, _, w, cx| {
                let mut origin = bounds.origin;
                for line in lines.iter() {
                    let _ = line.paint_background(origin, px(step), TextAlign::Left, None, w, cx);
                    let _ = line.paint(origin, px(step), TextAlign::Left, None, w, cx);
                    origin.y += px(step);
                }
            }).size_full());
        (body, row_height)
    }
}
