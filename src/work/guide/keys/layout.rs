//! Keep shortcut names and keycaps aligned as the guide wraps and changes columns.
use super::*;
use std::collections::HashMap;

#[derive(Default)]
pub(in crate::work::guide) struct Layout {
    // Only keep the current panel geometry and typeface. Hover and keyboard
    // focus changes can redraw the guide without reshaping all 154 rows.
    frame: Option<(f32, f32, Font, u32)>,
    wide: bool,
    pairs: HashMap<(&'static str, &'static str, u32), Rc<Pair>>,
}

struct Pair {
    name: Vec<ShapedLine>,
    key: Vec<ShapedLine>,
    key_width: f32,
    name_step: f32,
    key_step: f32,
    height: f32,
}

fn widths(name: f32, key: f32, width: f32) -> (f32, f32) {
    // dt and dd shrink in proportion to their intrinsic widths. The latter
    // includes the keycap's border and cannot exceed 58% of the row.
    let available = (width - 9.).max(1.);
    let key = key.min(width * 0.58).min(available * key / (name + key).max(1.)).max(17.);
    ((available - key).max(1.), key)
}

impl Pair {
    fn new(name: &str, key: &str, width: f32, ink: u32, w: &Window) -> Self {
        let text = Lettering::workspace(12., 400., ink);
        let cap = Lettering::workspace(11., 600., ink);
        let name_step = leading(text.size, 1.55);
        let key_step = leading(cap.size, 1.45);
        let fit = |face: Lettering, value: &str, line: ShapedLine, room: f32| {
            if line.width <= px(room + 0.01) { vec![line] }
            else { face.normal_lines(value, px(room), None, w) }
        };
        let label = text.shape(name, w);
        let shortcut = cap.shape(key, w);
        let (name_width, key_width) = widths(label.width.into(), f32::from(shortcut.width) + 16., width);
        let name = fit(text, name, label, name_width);
        let key = fit(cap, key, shortcut, key_width - 16.);
        let height = 18. + (name_step * name.len() as f32).max(9. + key_step * key.len() as f32);
        Self { name, key, key_width, name_step, key_step, height }
    }

    fn view(self: &Rc<Self>, height: f32, divider: bool, c: Colors) -> Div {
        let paragraph = |align: TextAlign| {
            let pair = self.clone();
            canvas(|_, _, _| (), move |area, _, w, cx| {
                let (lines, step) = if align == TextAlign::Right {
                    (&pair.key, px(pair.key_step))
                } else {
                    (&pair.name, px(pair.name_step))
                };
                let mut origin = area.origin;
                for line in lines {
                    let _ = line.paint(origin, step, align, Some(area.size.width), w, cx);
                    origin.y += step;
                }
            }).size_full()
        };
        let label = grow().h(px(self.name_step * self.name.len() as f32)).child(paragraph(TextAlign::Left));
        let code = div().flex_none().w(px(self.key_width)).h(px(9. + self.key_step * self.key.len() as f32))
            .rounded(px(5.)).px(px(7.)).py(px(3.)).bg(rgb(c.soft)).border_1().border_b_2().border_color(rgb(c.line))
            .child(paragraph(TextAlign::Right));
        row().w_full().flex_none().h(px(height)).gap(px(9.))
            .when(divider, |n| n.border_t_1().border_color(rgb(c.line)))
            .child(label).child(code)
    }
}

fn split(pairs: &[Rc<Pair>]) -> usize {
    // Balance the two columns by height. A wrapped shortcut stays together.
    let total = pairs.iter().map(|pair| pair.height + 1.).sum::<f32>() - 1.;
    let mut used = -1.;
    let mut best = (0, total);
    for (i, pair) in pairs.iter().enumerate() {
        used += pair.height + 1.;
        let difference = (total - used * 2.).abs();
        if difference >= best.1 { break; }
        best = (i + 1, difference);
    }
    best.0
}

impl Layout {
    pub(super) fn prepare(&mut self, width: f32, wide: bool, c: Colors) {
        self.wide = wide;
        let frame = (width, interface::scale(), interface::ui_font(400.), c.ink);
        if self.frame.as_ref() != Some(&frame) {
            self.pairs.clear();
            self.frame = Some(frame);
        }
    }

    pub(super) fn section(&mut self, topic: &Section, rows: &[&Row], width: f32, mac: bool, c: Colors, w: &Window) -> Div {
        let lang = interface::current();
        let heading = Lettering::workspace(13., 700., c.ink);
        let count = Lettering::workspace(11., 500., c.muted);
        let top = row().id(topic.id).gap(px(9.)).mb(px(12.)).child(icon(topic.icon, 16., c.accent))
            .child(shaped_caption(heading.shape(topic.title[lang], w), leading(heading.size, 1.55)))
            .child(shaped_caption(count.shape(&number(rows.len()), w), leading(count.size, 1.55)));
        let card = view::section(c).child(top);
        let columns = self.wide && rows.len() > 24;
        let available = width - 42.;
        let room = if columns { (available - 32.) * 0.5 } else { available };
        let pairs = rows.iter().map(|item| {
            let name = item.title[lang];
            let key = item.key[usize::from(mac)];
            self.pairs.entry((name, key, room.to_bits())).or_insert_with(||
                Rc::new(Pair::new(name, key, room, c.ink, w))).clone()
        }).collect::<Vec<_>>();
        let column = |start: usize, end: usize| {
            let mut edge = 0.;
            col().flex_1().children((start..end).map(|i| {
                let height = snapped_height(&mut edge, pairs[i].height + f32::from(i > 0), w.scale_factor());
                pairs[i].view(height, i > 0, c)
            }))
        };
        if columns {
            let at = split(&pairs);
            card.child(row().w_full().items_start().gap(px(32.)).child(column(0, at)).child(column(at, pairs.len())))
        } else {
            card.child(column(0, pairs.len()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{snapped_height, widths};

    #[test]
    fn large_type_keeps_the_column_end_aligned_on_scaled_displays() {
        for scale in [1., 1.25, 1.5, 2.] {
            let mut edge = 0.;
            let total = (0..29).map(|i| snapped_height(&mut edge, 52.640625 - f32::from(i == 0), scale)).sum::<f32>();
            assert!((total - 1_525.578_1).abs() <= 0.501 / scale);
        }
    }

    #[test]
    fn shortcut_text_and_key_share_the_row_when_their_labels_are_long() {
        assert_eq!(widths(80., 60., 400.), (331., 60.));
        let (name, key) = widths(360., 180., 459.);
        assert_eq!((name, key), (300., 150.));
        assert!((widths(44., 610., 400.).1 - 232.).abs() < 0.01);
    }
}
