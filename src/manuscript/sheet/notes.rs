//! Chapter-end footnotes share the manuscript's scroll anchor. Measure on
//! reaching the last band, then only mount buttons intersecting the viewport.
use super::*;

pub(super) struct Spacing {
    width: Pixels,
    font: gpui::Font,
    size: Pixels,
    line: Pixels,
    offsets: Vec<Pixels>,
}

impl Spacing {
    fn height(&self) -> Pixels { self.offsets.last().copied().unwrap_or_default() }
}

fn content(n: &crate::writer::Node) -> &str {
    let text = n.attr("text");
    if text.is_empty() { interface::tr("각주 내용이 비어 있습니다.") } else { text }
}

impl Manuscript {
    pub(in crate::manuscript) fn notes_height(&self, width: Pixels, w: &mut Window) -> Pixels {
        let (Some(sheet), Some(page)) = (&self.sheet, &self.page) else { return px(0.); };
        if page.notes.is_empty() { return px(0.); }
        let scale = self.chapter_zoom() / 100.;
        let size = px(numeric(&page.style["fontSize"], 18.) * 0.85 * scale);
        let line = size * numeric(&page.style["lineHeight"], 1.9);
        let mut run = TextRun { len: 0, font: w.text_style().font(), color: rgb(0x282923).into(),
            background_color: None, underline: None, strikethrough: None };
        page.family(&mut run, page.style["font"].as_str().unwrap_or("serif"));
        let mut cached = sheet.notes.borrow_mut();
        if let Some(v) = &*cached && (v.width, v.size, v.line) == (width, size, line) && v.font == run.font {
            return v.height();
        }
        let mut y = size * 3. + px(1.) + line * 1.17;
        let mut offsets = Vec::with_capacity(page.notes.len() + 1);
        for (i, (_, note)) in page.notes.iter().enumerate() {
            offsets.push(y);
            let text: SharedString = content(note).to_owned().into();
            run.len = text.len();
            let num = size * ((i + 1).ilog10() + 1) as f32 * 0.56;
            let wrap = (width - num - px(10.)).max(px(1.));
            let height = w.text_system().shape_text(text, size, std::slice::from_ref(&run), Some(wrap), None)
                .unwrap_or_default().iter().fold(px(0.), |h, row| h + row.size(line).height.max(line));
            y += height.max(line) + size * 1.2;
        }
        offsets.push(y);
        *cached = Some(Spacing { width, font: run.font, size, line, offsets });
        y
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn sheet_note_point(&self, inline: bool) -> Point<Pixels> {
        let page = self.page.as_ref().unwrap();
        let &(pos, _) = page.notes.last().unwrap();
        if inline { return self.layout.bounds_for(pos..pos + '\u{fffc}'.len_utf8()).unwrap().center(); }
        let cached = self.sheet.as_ref().unwrap().notes.borrow();
        let spacing = cached.as_ref().unwrap();
        let paper = self.layout.paper.unwrap();
        let point = point(self.layout.left + px(12.), paper.bottom() - px(62. * self.chapter_zoom() / 100.)
            - spacing.height() + spacing.offsets[page.notes.len() - 1] + spacing.line);
        assert!(self.layout.bounds.contains(&point));
        point
    }

    fn open_note(&mut self, at: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.composing() || self.locked { return; }
        let Some((_, range)) = self.page.as_ref().and_then(|p| p.flow.note(at)) else { return; };
        self.show(range, false, w, cx);
        cx.emit(Signal::Quick(Quick::Footnote));
    }

    pub(super) fn chapter_notes(&self, editor: &Entity<Self>, layout: &Layout, paper: Bounds<Pixels>, c: Colors) -> Option<Div> {
        let page = self.page.as_ref()?;
        let cached = self.sheet.as_ref()?.notes.borrow();
        let v = cached.as_ref()?;
        let top = paper.size.height - px(62. * self.chapter_zoom() / 100.) - v.height();
        let start = paper.top() + top;
        let visible = layout.bounds.top() - start..layout.bounds.bottom() - start;
        if visible.end < px(0.) || visible.start > v.height() { return None; }
        let ink = color(&page.style["color"]).unwrap_or(0x282923);
        let mut group = div().absolute().left(layout.left - paper.left()).top(top).w(v.width).h(v.height())
            .font_family(v.font.family.clone()).text_color(rgb(ink)).text_size(v.size).line_height(v.line)
            .child(div().absolute().w_full().top(v.size * 2.).border_t_1().border_color(rgb(0xaeb5b0))
                .pt(v.size).text_size(v.size * 1.17).line_height(v.line * 1.17)
                .font_weight(FontWeight::BOLD).child(interface::tr("각주").to_owned()));
        let first = v.offsets.partition_point(|&y| y <= visible.start).saturating_sub(1);
        for (i, (at, n)) in page.notes.iter().enumerate().skip(first) {
            let y = v.offsets[i];
            if y >= visible.end { break; }
            let number = i + 1;
            let at = *at;
            let click = editor.downgrade();
            let key = click.clone();
            let button = div().absolute().top(y).w_full().h(v.offsets[i + 1] - y).py(v.size * 0.6)
                .flex().items_start().gap(px(10.)).rounded(px(3.))
                .child(div().w(v.size * (number.ilog10() + 1) as f32 * 0.56).flex_none().text_size(v.size * 0.8).child(number.to_string()))
                .child(div().min_w_0().flex_1().whitespace_normal().child(content(n).to_owned()))
                .id(("sheet-note", i)).tab_index(0).cursor_pointer()
                .focus_visible(move |d| d.shadow(crate::style::shadow((c.accent << 8) | 0x66, 0., 4.)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, w, cx| {
                    let _ = click.update(cx, |m, cx| m.open_note(at, w, cx));
                    cx.stop_propagation();
                })
                .on_key_down(move |e, w, cx| {
                    if !e.is_held && !e.keystroke.modifiers.modified() && matches!(e.keystroke.key.as_str(), "enter" | "space") {
                        let _ = key.update(cx, |m, cx| m.open_note(at, w, cx));
                        cx.stop_propagation();
                    }
                });
            group = group.child(button);
        }
        Some(group)
    }
}

impl Manuscript {
    pub(super) fn note_refs(&self, mut sheet: Div, editor: &Entity<Self>, layout: &Layout, paper: Bounds<Pixels>, c: Colors) -> Div {
        let Some(page) = &self.page else { return sheet; };
        for part in &layout.parts {
            let Some(rich) = &part.rich else { continue; };
            for (offset, area) in rich.note_boxes(part.step) {
                let at = part.start + offset;
                let Ok(i) = page.notes.binary_search_by_key(&at, |(pos, _)| *pos) else { continue; };
                let note = &page.notes[i].1;
                let pos = area.origin + point(layout.left + part.dx, part.top) - paper.origin;
                let owner = editor.downgrade();
                let hit = div().absolute().left(pos.x).top(pos.y).w(area.size.width).h(area.size.height)
                    .id(("sheet-reference", i)).cursor_pointer()
                    .on_mouse_down(MouseButton::Left, move |e, w, cx| {
                        if e.modifiers.shift { return; }
                        let _ = owner.update(cx, |m, cx| {
                            if m.composing() || m.locked { return; }
                            m.focus.focus(w, cx);
                            m.doc.select(at, at + '\u{fffc}'.len_utf8());
                            m.moved(false, w, cx);
                        });
                        cx.stop_propagation();
                    });
                sheet = sheet.child(crate::style::explain(hit, content(note).chars().take(350).collect::<String>(), c));
            }
        }
        sheet
    }
}
