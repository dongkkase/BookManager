//! Layout of the editable chapter page. The title and the first paragraph
//! share a scroll anchor. Neither the title nor the page margins are text offsets.
use super::*;
use crate::{TextInput, interface, style::{col, icon, line, mix}, writer::Project};
use gpui::{AnyElement, AvailableSpace, FontWeight};
use paper::{color, numeric};

mod notes;
mod tools;

pub(super) struct Sheet {
    index: usize,
    title: Option<Entity<TextInput>>,
    neighbors: [Option<String>; 2],
    notes: std::cell::RefCell<Option<notes::Spacing>>,
}

pub(super) const MARGIN: f32 = 18.;

#[derive(Clone, Copy)]
pub(super) struct Metrics {
    scale: f32,
    top: Pixels,
    size: Pixels,
    label: Pixels,
    pub before: Pixels,
    pub after: Pixels,
    pub intro: Pixels,
    pub bottom: Pixels,
    pub minimum: Pixels,
}

impl Metrics {
    pub fn columns(self, bounds: Bounds<Pixels>, viewport: Pixels) -> (Pixels, Pixels) {
        let width = (bounds.size.width - px(2. * MARGIN)).min(px(760. * self.scale)).max(px(16.));
        let inset = px((f32::from(viewport) * 0.04).clamp(26., 60.) * self.scale);
        let body = (width - inset * 2.).max(px(16.));
        (bounds.center().x - body * 0.5, body)
    }
}

impl Sheet {
    pub(super) fn has_next(&self) -> bool { self.neighbors[1].is_some() }
}

impl Manuscript {
    // The title is painted inside the sheet, but precedes the text in the tab order.
    pub(super) fn leave_text(&mut self, reverse: bool, w: &mut Window, cx: &mut Context<Self>) {
        let title = self.sheet.as_ref().and_then(|sheet| sheet.title.clone());
        if reverse {
            if let Some(title) = title {
                self.scroll_to(0., cx);
                title.focus_handle(cx).focus(w, cx);
                title.update(cx, |field, cx| field.highlight_all(w, cx));
            } else {
                w.focus_prev(cx);
            }
        } else {
            w.focus_next(cx);
            if title.is_some_and(|field| field.focus_handle(cx).is_focused(w)) {
                w.focus_next(cx);
            }
        }
    }

    pub fn chapter_sheet(&mut self, project: &Project, index: usize, show_title: bool, title: Entity<TextInput>) {
        let neighbors = [-1, 1].map(|offset| index.checked_add_signed(offset)
            .and_then(|i| project.chapters.get(i)).map(|ch| ch.name().to_owned()));
        self.sheet = Some(Sheet { index, neighbors, title: show_title.then_some(title), notes: Default::default() });
    }

    pub(super) fn sheet_metrics(&self, w: &Window) -> Option<Metrics> {
        let sheet = self.sheet.as_ref()?;
        let style = &self.page.as_ref()?.style;
        let scale = self.chapter_zoom() / 100.;
        let top = px(if crate::titlebar::viewport(w).height <= px(790.) { 20. } else { 32. }) * scale;
        let size = px(numeric(&style["fontSize"], 18.) * numeric(&style["headingScale"], 1.7) * scale);
        let label = px(crate::interface::size(9.) * numeric(&style["lineHeight"], 1.9) * scale);
        let heading = if sheet.title.is_some() { size * 3.1 + px(1.) } else { px(0.) };
        let intro = top + label + px(14. * scale) + heading;
        let bottom = px(62. * scale);
        let minimum = px(580. * scale).max(px(800. * scale) - intro - bottom);
        let [before, after] = sheet.neighbors.each_ref().map(|name| {
            if name.is_some() { px(interface::row_height(67.) + 20.) } else { px(0.) }
        });
        Some(Metrics { scale, top, size, label, before, after, intro: intro + px(MARGIN) + before,
            minimum, bottom: bottom + px(MARGIN) + after })
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn sheet_turn_point(&self, forward: bool) -> Point<Pixels> {
        let page = self.layout.paper.expect("editable page");
        let y = if forward { page.bottom() + px(50.) } else { page.top() - px(50.) };
        let button = point(page.center().x, y);
        assert!(self.layout.bounds.contains(&button));
        button
    }

    fn sheet_element(&self, editor: &Entity<Manuscript>, layout: &Layout, w: &mut Window, cx: &App) -> Option<AnyElement> {
        let paper = layout.paper?;
        let sheet = self.sheet.as_ref()?;
        let page = self.page.as_ref()?;
        let style = &page.style;
        let m = self.sheet_metrics(w)?;
        let c = crate::style::frame_colors();
        let accent = color(&style["accent"]).unwrap_or(0x58705b);
        let mut node = div().relative().flex().flex_col().w(paper.size.width).h(paper.size.height)
            .rounded(px(7. * m.scale)).shadow(c.card_shadow())
            .bg(rgb(color(&style["background"]).unwrap_or(0xfffdf8)));
        if layout.parts.front().is_some_and(|part| part.start == 0) {
            let prefix = format!("{:02} / {}", sheet.index + 1, crate::interface::tr("장"));
            let legend = prefix.chars().map(|c| c.to_string()).collect::<Vec<_>>().join("\u{200a}");
            node = node.pt(m.top).px(layout.left - paper.left())
                .child(div().w_full().h(m.label).line_height(m.label).text_size(px(crate::interface::size(9.) * m.scale))
                    .text_color(rgba(accent << 8 | 0xb3)).mb(px(14. * m.scale)).child(legend));
            if let Some(title) = &sheet.title {
                let mut run = TextRun { len: 0, font: w.text_style().font(), color: rgb(accent).into(),
                    background_color: None, underline: None, strikethrough: None };
                page.family(&mut run, style["font"].as_str().unwrap_or("serif"));
                node = node.child(div().flex_none().w_full().h(m.size * 2. + px(1.)).border_b_1()
                    .border_color(rgb(accent)).text_color(rgb(accent)).font_family(run.font.family)
                    .font_weight(FontWeight::SEMIBOLD).text_size(m.size).line_height(m.size * 1.35)
                    .when(title.focus_handle(cx).is_focused(w), |field| field
                        .shadow(vec![crate::style::outline_ring(crate::style::frame_colors().accent, 2.)])
                        .bg(rgb(color(&style["background"]).unwrap_or(0xfffdf8))))
                    .pb(m.size * 0.65).child(title.clone())
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()));
            }
        }
        if !page.notes.is_empty() { node = self.note_refs(node, editor, layout, paper, c); }
        if layout.parts.back().is_some_and(|p| p.next.is_none()) {
            node = node.children(self.chapter_notes(editor, layout, paper, c));
        }
        if let Some(nav) = &self.navigation {
            if !page.videos.is_empty() {
                for (i, button) in nav.video.buttons.iter().enumerate() {
                    node = node.child(div().absolute().id(("media-control", i)).track_focus(button));
                }
            }
            let reduced = cx.global::<crate::settings::Motion>().reduced(cx);
            for (i, name) in sheet.neighbors.iter().enumerate() {
                let forward = i == 1;
                let focus = &nav.boundaries[i];
                let active = nav.hover == Some(forward) || focus.is_focused(w) && w.last_input_was_keyboard();
                let amount = nav.fades[i].borrow_mut().ease_out(active, 300., reduced, w);
                let edge = if forward { layout.parts.back().is_some_and(|p| p.next.is_none()) }
                    else { layout.parts.front().is_some_and(|p| p.start == 0) };
                if edge && let Some(name) = name {
                    node = node.child(boundary(editor, focus, name, forward, layout, paper, amount));
                }
            }
        }
        Some(node.into_any_element())
    }
}

impl Layout {
    pub(super) fn prepaint_sheet(&self, editor: &Entity<Manuscript>, w: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let paper = self.paper?;
        let mut node = editor.read(cx).sheet_element(editor, self, w, cx)?;
        node.layout_as_root(paper.size.map(AvailableSpace::Definite), w, cx);
        node.prepaint_at(paper.origin, w, cx);
        Some(node)
    }
}

fn boundary(editor: &Entity<Manuscript>, focus: &FocusHandle, name: &str, forward: bool, layout: &Layout, paper: Bounds<Pixels>, amount: f32) -> impl IntoElement {
    let c = crate::style::frame_colors();
    let ink = mix(c.muted, c.ink, amount);
    let title = interface::tr(if forward { "다음 장" } else { "이전 장" });
    let hint = if forward { "맨 아래에서 잠깐 멈춘 뒤 다시 아래로 스크롤하면 다음 장으로 이동합니다" }
        else { "맨 위에서 잠깐 멈춘 뒤 다시 위로 스크롤하면 이전 장으로 이동합니다" };
    let width = (layout.bounds.size.width - px(2. * MARGIN + 10.)).clamp(px(1.), px(760.));
    let height = px(interface::row_height(67.));
    let top = if forward { paper.size.height + px(20.) } else { -height - px(20.) };
    let click = editor.downgrade();
    let key = click.clone();
    let hover = click.clone();
    center().absolute().left((paper.size.width - width) * 0.5).top(top).w(width).h(height)
        .gap(px(12.)).px(px(18.)).rounded(px(6.)).border_1()
        .border_color(rgb(mix(c.line, c.accent, amount))).bg(rgb(mix(c.card, c.tint, amount)))
        .child(icon(if forward { "ToolAngleDown" } else { "ToolAngleUp" }, interface::size(14.), ink))
        .child(col().min_w_0().gap(px(5.)).child(line(format!("{title} · {name}"), 12., 500., ink))
            .child(label(hint, 10., 400., ink).whitespace_normal()
                .line_height(px((interface::size(10.) * 1.48).round())).opacity(0.8)))
        .id(("sheet-turn", usize::from(forward))).track_focus(focus).cursor_pointer()
        .focus_visible(move |n| n.shadow(crate::style::choice_ring(c, false, true)))
        .on_hover(move |over, _, cx| {
            let _ = hover.update(cx, |m, cx| {
                let Some(nav) = &mut m.navigation else { return; };
                if *over { nav.hover = Some(forward); }
                else if nav.hover == Some(forward) { nav.hover = None; }
                cx.notify();
            });
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, w, cx| {
            let _ = click.update(cx, |m, cx| m.ask_turn(forward, w, cx));
            cx.stop_propagation();
        })
        .on_key_down(move |e, w, cx| {
            if !e.is_held && !e.keystroke.modifiers.modified() && matches!(e.keystroke.key.as_str(), "enter" | "space") {
                let _ = key.update(cx, |m, cx| m.ask_turn(forward, w, cx));
                cx.stop_propagation();
            }
        })
}
