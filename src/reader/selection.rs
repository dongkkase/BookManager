//! The selection palette stays under the pointer when changing lookup providers.
use super::*;
use lookup::Provider;

const HEIGHT: f32 = 129.;
const MARGIN: f32 = 10.;

struct Layout {
    left: f32,
    top: f32,
    width: f32,
    menus_above: bool,
}

impl Layout {
    fn new(view: Size, (x, y): (f32, f32)) -> Self {
        let width = (view.w - 2. * MARGIN).clamp(1., 300.);
        let left = (x - width / 2.).clamp(MARGIN, (view.w - width - MARGIN).max(MARGIN));
        let below = y - 12. - MARGIN < HEIGHT && view.h - y > y;
        let top = (if below { y + 12. } else { y - 12. - HEIGHT })
            .clamp(MARGIN, (view.h - MARGIN - HEIGHT).max(MARGIN));
        Self { left, top, width, menus_above: view.h - top - HEIGHT < 125. }
    }

    fn menu(&self, column: usize, count: usize) -> (f32, f32, f32, f32) {
        let width = crate::interface::size(142.).max(142.).min(self.width);
        let height = 9. + count as f32 * 33.;
        let right = self.left + self.width - 7. - (4 - column) as f32 * (self.width - 11.) / 5.;
        let left = (right - width).max(MARGIN);
        let top = if self.menus_above { self.top + 79. - height } else { self.top + HEIGHT - 8. };
        (left, top.max(MARGIN), width, height)
    }
}

// The PDF text spans start one em above the baseline. Chrome positions
// the menu at the caret's ascent, including half the font's extra leading.
// Keep selection and annotation rectangles aligned with the PDF glyphs.
fn pdf_caret_top(top: f32, height: f32) -> f32 {
    let font = height.max(6.);
    (top + 0.81 * height - font).max(0.) - (font * 0.23).ceil()
}

// The transparent PDF text layer lays out each span in the viewer's UI font.
// Only the popup follows this caret. Keep the actual PDF geometry for marks.
fn pdf_caret_left(w: &Window, text: &Text, last: usize, forward: bool, scale: f32) -> f32 {
    let letter = &text.letters[last];
    let r = letter.rect;
    let fallback = (r.x + if forward { r.w } else { 0. }) * scale;
    let font = (r.h * scale).max(6.);
    let mut first = last;
    while first > 0 {
        let prev = &text.letters[first - 1];
        let next = &text.letters[first];
        if prev.end != next.start || (prev.rect.h - r.h).abs() > r.h * 0.05
            || (prev.rect.y - r.y).abs() > r.h * 0.1
            || (next.rect.x - prev.rect.x - prev.rect.w).abs() > r.h * 0.19
            || text.orientation(prev.start) != leaf::TextOrientation::Horizontal {
            break;
        }
        if last - first >= 256 { return fallback; }
        first -= 1;
    }
    let start = &text.letters[first];
    let end = if forward { letter.end } else { letter.start };
    let Some(prefix) = text.value.get(start.start..end) else { return fallback };
    if prefix.len() > 1024 || !(6.0..=512.0).contains(&font) { return fallback; }
    let x = start.rect.x * scale + plain_width(w, prefix, font, 400.);
    if (x - fallback).abs() <= font.max(12.) { x } else { fallback }
}

fn show(level: Lookup) -> Action { Action::Panel(Panel::Selection(level)) }

fn choices_for(level: Lookup) -> Option<(usize, Vec<(&'static str, Action)>)> {
    let preview = |provider: Provider| (provider.title(), show(Lookup::Preview(provider)));
    let items = match level {
        Lookup::Search => vec![("이 책에서 검색", Action::FindSelected), preview(Provider::Google)],
        Lookup::Dictionary => vec![preview(Provider::Naver), preview(Provider::Define), preview(Provider::Wiki)],
        Lookup::Translation => vec![preview(Provider::Translate), preview(Provider::DeepL)],
        _ => return None,
    };
    Some((level.tool_index()?, items))
}

fn tool(cx: &Context<Reader>, id: (&'static str, usize), action: Action, cell: Div) -> Stateful<Div> {
    let c = chrome();
    if crate::keyboard::is_passive() { return cell.id(id); }
    // The open submenu already tints its trigger. Other buttons retain their outline.
    let expanded = matches!(action, Action::Panel(Panel::Selection(Lookup::Menu)));
    let button = Controls::focus_target(cell, id, !expanded, cx).cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, w, cx| { w.prevent_default(); cx.stop_propagation(); })
        .focus_visible(move |n| n.bg(rgb(c.tint)).text_color(rgb(c.accent)))
        .on_click(cx.listener(move |r, _, w, cx| {
            cx.stop_propagation();
            r.action(action, w, cx);
        }));
    Button::Panel(id.0, id.1).watch(button, cx)
}

fn title(text: &'static str, size: f32) -> Div {
    div().text_size(px(crate::interface::size(size))).font_weight(FontWeight::NORMAL)
        .min_w_0().truncate().child(crate::interface::tr(text))
}

fn colors(reader: &Reader, cx: &Context<Reader>) -> Div {
    let c = chrome();
    let mut palette = div().relative().w_full().h(px(66.)).flex_none().border_b_1().border_color(rgba(0x78849266)).mb(px(5.));
    // Paint the two decorations last so tabbing follows the ten swatches first.
    for id in 0..=crate::notes::STRIKE {
        let (row, col) = if id < crate::notes::UNDERLINE { (id / 5, id % 5) } else { (id - crate::notes::UNDERLINE, 5) };
        let t = Button::Panel("mark", id).amount(reader);
        let mut cell = center().size_full().rounded(px(5.)).when(t > 0., |n| n.bg(rgb(c.tint)));
        let title = if let Some(&color) = MARKS.get(id) {
            cell = cell.child(div().size(px(15.)).rounded_full().bg(rgb(color)).border_1().border_color(rgba(0xffffffa3))
                .shadow(vec![gpui::BoxShadow { color: rgba(0x00000038).into(), ..crate::style::outline_ring(0, 1.) }]));
            crate::notes::NAMES[id]
        } else {
            let (name, title) = if row == 0 { ("ReaderUnderline", "밑줄 긋기") }
                else { ("ReaderStrikethrough", "취소선 긋기") };
            cell = cell.border_l_1().border_color(rgba(0x78849266)).child(icon(name, 16., mix(c.ink, c.accent, t)));
            title
        };
        let slot = div().absolute().left(gpui::relative(col as f32 / 6.)).top(px(row as f32 * 30.))
            .w(gpui::relative(1. / 6.)).h(px(30.)).when(col == 5, |n| n.pl(px(4.)));
        palette = palette.child(slot.child(title_hint(tool(cx, ("mark", id), Action::Highlight(id), cell), title, c)));
    }
    palette
}

impl Reader {
    fn selection_anchor(&self, w: &Window) -> Option<(f32, f32)> {
        // The original document sends the pointer position from its own viewport.
        if self.session.kind == "epub" && !self.prefs.optimized { return None; }
        let selection = self.selection?;
        let place = self.places(self.page).into_iter().find(|p| p.index == selection.page)?;
        let size = self.meta.sizes.get(selection.page)?;
        let text = self.text_at(selection.page)?;
        let forward = selection.anchor < selection.focus;
        let last = if forward { selection.focus - 1 } else { selection.focus };
        let letter = text.letters.get(last)?;
        let direction = text.orientation(letter.start);
        let r = self.selection_box(letter.rect, direction);
        let (x, y) = match direction {
            leaf::TextOrientation::Horizontal => (if forward { r.x + r.w } else { r.x }, r.y),
            leaf::TextOrientation::Flipped => (if forward { r.x } else { r.x + r.w }, r.y + r.h),
            leaf::TextOrientation::CounterClockwise => (r.x, if forward { r.y } else { r.y + r.h }),
            _ => (r.x, if forward { r.y + r.h } else { r.y }),
        };
        let sx = place.rect.w / size.w.max(1.);
        let sy = place.rect.h / size.h.max(1.);
        let (dx, dy) = if self.session.kind == "pdf" && direction == leaf::TextOrientation::Horizontal {
            // A single canvas is centered inside a wrapper with a 24px gutter.
            let inset = if self.page_number_visible() && self.first_of(self.page) == self.end_of(self.page) {
                (24. - (self.stage().w - place.rect.w) * 0.5).max(12.)
            } else { 0. };
            (inset + pdf_caret_left(w, &text, last, forward, sy), pdf_caret_top(y * sy, r.h * sy))
        } else { (x * sx, y * sy) };
        Some((place.rect.x + dx, self.top() + place.rect.y + dy))
    }

    pub(super) fn selection_bar(&self, menu: Lookup, w: &Window, cx: &Context<Self>) -> Div {
        let layout = Layout::new(self.viewport, self.selection_anchor(w).unwrap_or(self.selection_point));
        let c = chrome();
        let toggle = |next| show(if next == menu { Lookup::Menu } else { next });
        let open = !crate::keyboard::is_passive();
        let mut actions = row().relative().w_full().h(px(44.)).flex_none().gap(px(3.));
        let waiting = self.voice.state().2;
        let palette = colors(self, cx);
        let mut submenu = self.chrome_motion.menus.submenu().and_then(|(level, frame)| {
            let (column, items) = choices_for(level)?;
            Some((column, level, frame, items))
        });
        for (i, (name, text, action, active)) in [
            ("ReaderVolumeHigh", "TTS", Action::Voice(voice::Cmd::Play), waiting),
            ("ReaderCopy", "복사", Action::Copy, false),
            ("ReaderMagnifyingGlass", "검색", toggle(Lookup::Search), menu == Lookup::Search),
            ("ReaderBookOpen", "사전", toggle(Lookup::Dictionary), menu == Lookup::Dictionary),
            ("ReaderLanguage", "번역", toggle(Lookup::Translation), menu == Lookup::Translation),
        ].into_iter().enumerate() {
            let t = if active { 1. } else { Button::Panel("selection-action", i).amount(self) };
            let ink = mix(c.ink, c.accent, t);
            let image = if i == 0 && waiting { voice_spinner("selection-preparing", 14., c.accent, self.reduce(cx)) }
                else { icon(name, 14., ink).into_any_element() };
            let button = col().flex_1().h_full().items_center().justify_center().px(px(2.)).py(px(3.)).gap(px(6.)).rounded(px(5.))
                .text_color(rgb(ink)).bg(rgb(mix(c.card, c.tint, t)))
                .child(div().relative().size(px(14.)).child(image).when(i >= 2, |n|
                    n.child(at(17., 0., 8., 8.).child(icon("ReaderAngleDown", 8., ink)))))
                .child(title(text, 11.).max_w_full().line_height(px(crate::interface::size(11.))));
            if i == 0 && waiting {
                actions = actions.child(button);
            } else {
                let button = tool(cx, ("selection-action", i), action, button);
                let button = match i {
                    0 => title_hint(button, "선택 영역 TTS 읽기", c),
                    3 => title_hint(button, "사전 검색", c),
                    4 => title_hint(button, "번역", c),
                    _ => button,
                };
                actions = actions.child(button);
            }
            if submenu.as_ref().is_none_or(|m| m.0 != i) { continue; }
            let Some((column, level, sub, items)) = submenu.take() else { continue; };
            let (x, y, w, h) = layout.menu(column, items.len());
            let enabled = open && level == menu;
            let mut list = at(x - layout.left - 7. + w * (1. - sub.scale), y - layout.top - 78. + sub.y, w * sub.scale, h)
                .flex().flex_col().opacity(sub.alpha).when(enabled, |n| n.occlude())
                .rounded(px(8.)).bg(rgb(c.card)).border_1().border_color(rgba(0x78849294))
                .shadow(c.floating_shadow()).p(px(5.)).gap(px(3.));
            for (index, (text, action)) in items.into_iter().enumerate() {
                let t = Button::Panel("lookup-choice", index).amount(self);
                let choice = row().w_full().h(px(30.)).px(px(9.)).rounded(px(4.))
                    .bg(rgb(mix(c.card, c.tint, t))).text_color(rgb(mix(c.ink, c.accent, t))).child(title(text, 12.));
                list = if enabled { list.child(tool(cx, ("lookup-choice", index), action, choice)) } else { list.child(choice) };
            }
            actions = actions.child(list);
        }
        let frame = self.chrome_motion.menus.frame();
        at(layout.left + layout.width * (1. - frame.scale) * 0.5, layout.top + frame.y, layout.width * frame.scale, HEIGHT)
            .flex().flex_col().opacity(frame.alpha).when(open, |n| n.occlude())
            .rounded(px(8.)).bg(rgb(c.card)).border_1().border_color(rgba(0x78849294))
            .shadow(c.floating_shadow()).p(px(6.)).child(palette).child(actions)
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, HEIGHT, Layout, Lookup, Provider, Size, choices_for};
    use crate::reader::Panel;

    #[test]
    fn large_pdf_title_uses_the_caret_height_to_place_the_toolbar() {
        let view = Size { w: 1280., h: 900. };
        let caret = 80. + super::pdf_caret_top(90.45, 54.95);
        let palette = Layout::new(view, (718., caret));
        assert!((palette.top - 159.).abs() < 0.1);
        assert!((Layout::new(view, (718., caret + 40.)).top - 46.).abs() < 0.1);
    }

    #[test]
    fn palette_and_dropdown_clear_the_page_edges() {
        for (w, h) in [(1280., 900.), (500., 420.), (308., 350.)] {
            for (x, y) in [(0., 0.), (w / 2., h * 0.5), (w, h)] {
                let layout = Layout::new(Size { w, h }, (x, y));
                assert!(layout.left >= 10. && layout.left + layout.width <= w - 10.);
                assert!(layout.top >= 10. && layout.top + HEIGHT <= h - 10.);
                for (column, count) in [(2, 2), (3, 3), (4, 2)] {
                    let (left, top, width, height) = layout.menu(column, count);
                    assert!(left >= 10. && left + width <= w - 10.);
                    assert!(top >= 10. && top + height <= h - 10.);
                }
            }
        }
    }

    #[test]
    fn selection_submenus_keep_search_dictionary_and_translation_distinct() {
        for (level, column, providers) in [
            (Lookup::Search, 2, &[Provider::Google][..]),
            (Lookup::Dictionary, 3, &[Provider::Naver, Provider::Define, Provider::Wiki][..]),
            (Lookup::Translation, 4, &[Provider::Translate, Provider::DeepL][..]),
        ] {
            let (slot, mut entries) = choices_for(level).unwrap();
            assert_eq!(column, slot);
            if level == Lookup::Search { assert!(matches!(entries.remove(0).1, Action::FindSelected)); }
            assert_eq!(entries.len(), providers.len());
            for ((_, action), expected) in entries.into_iter().zip(providers) {
                let Action::Panel(Panel::Selection(Lookup::Preview(provider))) = action else { panic!() };
                assert_eq!(provider, *expected);
                assert_eq!(Lookup::Preview(provider).parent(), Some(level));
            }
        }
    }
}
