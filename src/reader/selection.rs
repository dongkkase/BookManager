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

fn show(level: Lookup) -> Action { Action::Panel(Panel::Selection(level)) }

fn choices_for(level: Lookup) -> Option<(usize, Vec<(&'static str, Action)>)> {
    let preview = |provider| show(Lookup::Preview(provider));
    match level {
        Lookup::Search => Some((2, vec![("이 책에서 검색", Action::FindSelected), ("구글 검색", preview(Provider::Google))])),
        Lookup::Dictionary => Some((3, vec![
            ("Naver 사전", preview(Provider::Naver)), ("Google 사전", preview(Provider::Define)),
            ("위키피디아", preview(Provider::Wiki)),
        ])),
        Lookup::Translation => Some((4, vec![("Google 번역", preview(Provider::Translate)), ("DeepL 번역", preview(Provider::DeepL))])),
        _ => None,
    }
}

fn colors(cx: &Context<Reader>) -> Div {
    let c = chrome();
    let mut palette = col().w_full().pb(px(5.)).border_b_1().border_color(rgba(0x78849266)).mb(px(5.));
    for r in 0..2 {
        let mut line = row().w_full().h(px(30.)).flex_none();
        for column in 0..6 {
            let id = if column == 5 { crate::notes::UNDERLINE + r } else { r * 5 + column };
            let mut cell = center().h_full().flex_1().rounded(px(5.)).group("mark-color");
            let title = if let Some(&color) = MARKS.get(id) {
                cell = cell.child(div().size(px(15.)).rounded_full().bg(rgb(color))
                    .border_1().border_color(rgba(0xffffffa3)).shadow(shadow(0x00000026, 1., 2.)));
                crate::notes::NAMES[id]
            } else {
                let (name, title) = if r == 0 { ("ReaderUnderline", "밑줄 긋기") }
                    else { ("ReaderStrikethrough", "취소선 긋기") };
                cell = cell.ml(px(4.)).border_l_1().border_color(rgba(0x78849266))
                    .child(icon(name, 16., c.ink).group_hover("mark-color", |n| n.text_color(rgb(c.accent))));
                title
            };
            line = line.child(tap(cx, ("mark", id), Action::Highlight(id), cell)
                .hover(|n| n.bg(rgb(c.tint))).tooltip(move |_, cx| cx.new(|_| guide::Hint(title)).into()));
        }
        palette = palette.child(line);
    }
    palette
}

impl Reader {
    pub(super) fn selection_bar(&self, menu: Lookup, cx: &Context<Self>) -> Div {
        let layout = Layout::new(self.viewport, self.selection_point);
        let c = chrome();
        let toggle = |next| show(if next == menu { Lookup::Menu } else { next });
        let mut actions = row().w_full().h(px(44.)).flex_none().gap(px(3.));
        let waiting = self.voice.state().2;
        for (i, (name, title, action, active)) in [
            (if waiting { "ReaderSpinner" } else { "ReaderVolumeHigh" }, "TTS", Action::Voice(voice::Cmd::Play), waiting),
            ("ReaderCopy", "복사", Action::Copy, false),
            ("ReaderMagnifyingGlass", "검색", toggle(Lookup::Search), menu == Lookup::Search),
            ("ReaderBookOpen", "사전", toggle(Lookup::Dictionary), menu == Lookup::Dictionary),
            ("ReaderLanguage", "번역", toggle(Lookup::Translation), menu == Lookup::Translation),
        ].into_iter().enumerate() {
            let color = if active { c.accent } else { c.ink };
            let image = icon(name, 14., color).group_hover("selection-tool", |n| n.text_color(rgb(c.accent)));
            let button = col().flex_1().h_full().items_center().justify_center().gap(px(6.)).rounded(px(5.))
                .group("selection-tool").when(active, |n| n.bg(rgb(c.tint)))
                .child(div().relative().size(px(14.)).child(image).when(i >= 2, |n|
                    n.child(at(17., 0., 8., 8.).child(icon("ReaderAngleDown", 8., color)
                        .group_hover("selection-tool", |n| n.text_color(rgb(c.accent)))))))
                .child(line(title, 11., 400., color).line_height(px(crate::interface::size(11.)))
                    .group_hover("selection-tool", |n| n.text_color(rgb(c.accent))));
            if i == 0 && waiting {
                actions = actions.child(button);
            } else {
                actions = actions.child(tap(cx, ("selection-action", i), action, button)
                    .hover(|n| n.bg(rgb(c.tint)))
                    .when(i == 0, |n| n.tooltip(|_, cx| cx.new(|_| guide::Hint("선택 영역 TTS 읽기")).into())));
            }
        }
        let frame = self.chrome_motion.menus.frame();
        let open = !crate::keyboard::is_passive();
        let mut surface = at(layout.left + layout.width * (1. - frame.scale) * 0.5,
            layout.top + frame.y, layout.width * frame.scale, HEIGHT)
            .flex().flex_col().opacity(frame.alpha).when(open, |n| n.occlude())
            .rounded(px(8.)).bg(rgb(c.card)).border_1().border_color(rgba(0x78849294))
            .shadow(c.floating_shadow()).p(px(6.)).child(colors(cx)).child(actions);
        if let Some((level, sub)) = self.chrome_motion.menus.submenu()
            && let Some((column, items)) = choices_for(level) {
            let (x, y, w, h) = layout.menu(column, items.len());
            let enabled = open && level == menu;
            let mut list = at(x - layout.left - 1. + w * (1. - sub.scale), y - layout.top - 1. + sub.y, w * sub.scale, h)
                .flex().flex_col().opacity(sub.alpha).when(enabled, |n| n.occlude())
                .rounded(px(7.)).bg(rgb(c.card)).border_1().border_color(rgba(0x78849294))
                .shadow(c.floating_shadow()).p(px(5.)).gap(px(3.));
            for (index, (title, action)) in items.into_iter().enumerate() {
                let choice = row().group("lookup-item").w_full().h(px(30.)).px(px(9.)).rounded(px(4.))
                    .child(line(title, 12., 400., c.ink).group_hover("lookup-item", |n| n.text_color(rgb(c.accent))));
                list = if enabled {
                    list.child(tap(cx, ("lookup-choice", index), action, choice).hover(|n| n.bg(rgb(c.tint))))
                } else { list.child(choice) };
            }
            surface = surface.child(list);
        }
        surface
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, HEIGHT, Layout, Lookup, Provider, Size, choices_for};
    use crate::reader::Panel;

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
