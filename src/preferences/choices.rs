//! The field keeps its value while the menu has a separate keyboard cursor.
use super::*;
use std::time::Instant;

pub(super) struct Popup {
    list: List,
    cursor: Option<usize>,
    motion: MenuMotion,
    effects: style::SelectEffects,
    origin: Pixels,
    viewport: Size<Pixels>,
    active: bool,
}

impl Panel {
    pub(super) fn toggle_choices(&mut self, list: List, w: &Window) {
        self.typeahead = None;
        if self.selected.take().is_some_and(|(open, _)| open == list) { return; }
        self.choices = ScrollHandle::new();
        self.selected = Some((list, self.index(list)));
        *self.popup.get_mut() = Some(Popup {
            list, cursor: None, origin: self.scroll.offset().y, viewport: w.viewport_size(),
            active: w.is_window_active(), motion: MenuMotion::new(Instant::now(), true),
            effects: Default::default(),
        });
    }

    pub(super) fn sync_choices(&mut self, w: &Window, automated: bool) {
        if !matches!(self.selected, Some((List::Sound, _))) { self.media.audition = None; }
        let Some(popup) = self.popup.get_mut() else { return; };
        if self.scroll.offset().y != popup.origin || popup.viewport != w.viewport_size()
            || !automated && popup.active && !w.is_window_active() {
            self.selected = None;
            self.media.audition = None;
            self.popup.get_mut().take();
        }
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn choice_moving(&self) -> bool {
        self.popup.borrow().as_ref().is_some_and(|p| p.motion.running() || p.motion.closing == self.selected.is_some())
    }
}

impl List {
    pub(super) fn row_height(self) -> f32 {
        interface::size(28.).max(if self == List::Loading { 58. } else { 35. })
    }
}

struct Rows {
    count: usize,
    row: f32,
    title: f32,
    divider: Option<usize>,
}

impl Rows {
    fn top(&self, index: usize) -> f32 {
        let groups = 1 + usize::from(index >= interface::BUNDLED.len() && self.count > interface::BUNDLED.len());
        let divider = if self.divider.is_some_and(|first| index >= first) { 9. } else { 0. };
        self.row * index as f32 + self.title * groups as f32 + divider
    }

    fn reveal(&self, cursor: usize, scroll: f32, height: f32) -> f32 {
        // scrollIntoView(nearest) includes the popup padding at either end.
        let top = self.top(cursor) + 5.;
        let bottom = top + self.row;
        let limit = (self.top(self.count) + 10. - height).max(0.);
        if top < scroll { top } else { scroll.max(bottom - height) }.clamp(0., limit)
    }
}

impl Desk {
    pub(crate) fn preference_choice_scroll(&self) -> ScrollHandle { self.prefs.choices.clone() }

    pub(super) fn preference_choices(&self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let p = &self.prefs;
        let mut state = p.popup.borrow_mut();
        let popup = state.as_mut()?;
        let list = popup.list;
        let open = p.selected.is_some();
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        if reduced {
            if !open { *state = None; return None; }
            popup.motion = MenuMotion::new(Instant::now(), false);
        }
        popup.motion.advance(open, Instant::now());
        if popup.motion.running() { w.request_animation_frame(); }
        else if !open { *state = None; return None; }
        let frame = popup.motion.frame;
        let slot = p.form.slot(PrefAction::Show(list))?;
        let anchor = p.form.control_bounds(slot)?;
        let field = self.content_bounds(anchor);
        let values = p.titles(list);
        let rows = Rows {
            count: values.len(),
            divider: list.uploads().map(|(_, i)| i).filter(|&i| i < values.len()),
            row: list.row_height(),
            title: if list == List::Font { 16. + leading(interface::size(12.), 1.4) } else { 0. },
        };
        let cursor = p.selected.map(|(_, i)| i).or(popup.cursor)?;
        let selected = p.index(list);
        let available = (self.width - 16.).max(1.);
        let minimum = if list.uploads().is_some() { 288. } else { 146. };
        let width = f32::from(field.size.width).max(minimum).min(available);
        let left = f32::from(field.left()).clamp(8., self.width.max(width + 16.) - width - 8.);
        let full = rows.top(rows.count) + 12.;
        let above = f32::from(field.top()) - 12.;
        let below = self.height - f32::from(field.bottom()) - 12.;
        let up = below < full && above > below;
        let height = full.min(420.).min(if up { above } else { below }).max(1.);
        let top = if up { f32::from(field.top()) - 4. - height * frame.scale }
            else { f32::from(field.bottom()) + 4. };
        let mut offset = -f32::from(p.choices.offset().y);
        if popup.cursor != Some(cursor) {
            offset = rows.reveal(cursor, offset, height - 2.);
            p.choices.set_offset(point(px(0.), px(-offset)));
            popup.cursor = Some(cursor);
        }

        let c = self.c;
        let gutter = if full > height { 10. } else { 0. };
        let mut items = col().size_full().min_h_0().p(px(5.)).pr(px(5. + gutter));
        // Font lists may have hundreds of items. Only build visible rows
        // and keep group headings outside the selectable option indices.
        let mut content = col().w_full().relative().flex_none().h(px(rows.top(rows.count)));
        let first = ((offset - 2. * rows.title - 14.) / rows.row).floor().max(0.) as usize;
        let end = ((offset + height) / rows.row).ceil() as usize + 1;
        popup.effects.retain(first..end);
        let pointer = w.mouse_position() - point(px(0.), self.titlebar);
        let inside = open && pointer.y >= px(top) && pointer.y < px(top + height);
        for (i, value) in values.iter().enumerate().take(end).skip(first) {
            let y = rows.top(i);
            if list == List::Font && (i == 0 || i == interface::BUNDLED.len()) {
                let title = if i == 0 {
                    ["프로그램 포함 폰트", "Bundled Fonts", "同梱フォント"][interface::current()]
                } else { interface::tr("시스템 폰트") };
                content = content.child(row().absolute().top(px(y - rows.title)).h(px(rows.title))
                    .px(px(8.)).child(label(title.to_owned(), 12., 650., c.muted)));
            }
            if rows.divider == Some(i) {
                content = content.child(div().absolute().top(px(y - 5.)).left(px(8.)).right(px(8.))
                    .h(px(1.)).bg(rgb(c.line)));
            }
            let current = i == cursor;
            // Keyboard navigation changes the active option but does not
            // move the pointer off the option it was hovering.
            let pointed = inside && gpui::Bounds::new(
                point(px(left + 6.), px(top + 6. + y - offset)),
                size(px(width - 12. - gutter), px(rows.row)),
            ).contains(&pointer);
            let (ink, background) = popup.effects.colors(i, current, pointed, c, reduced, w);
            let item = row().absolute().top(px(y)).w_full().h(px(rows.row)).gap(px(10.)).px(px(10.)).rounded(px(6.))
                .text_color(rgb(ink)).bg(rgb(background))
                .child(center().size(px(14.)).flex_none().when(selected == i, |n| n.child(icon("Check", 14., c.accent))))
                .child(div().flex_1().min_w_0().truncate().font(interface::ui_font(450.))
                    .text_size(px(interface::size(13.))).line_height(px(leading(interface::size(13.), 1.4)))
                    .child(list.display(i, value)));
            let uploaded = rows.divider.is_some_and(|first| i >= first);
            let item = match list {
                List::Loading => {
                    let file = i.checked_sub(1).map(|n| p.draft.loading_images.items[n].file(Kind::Image, p.media_root()));
                    let animate = open && !reduced && (if p.keyboard_nav { current } else { pointed });
                    item.child(custom_media::loading::Swatch { file, animate })
                }
                List::Sound => {
                    let active = p.media.audition.as_ref().is_some_and(|a| a.index == i);
                    let title = interface::tr(if active { "미리 듣기 정지" } else { "미리 듣기" });
                    let play = center().size(px(26.)).rounded(px(6.)).flex_none()
                        .child(icon(if active { "Square" } else { "Play" }, 15., c.accent))
                        .id(("pref-preview-sound", i))
                        .when(open && !p.saving && p.media.busy.is_none(), |b| b.cursor_pointer()
                            .hover(move |n| n.bg(rgb(mix(c.card, c.accent, 0.12))))
                            .active(move |n| n.bg(rgb(mix(c.card, c.accent, 0.21))))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                cx.stop_propagation();
                                s.prefs.keyboard_nav = false;
                                s.preview_chime(i, cx);
                                cx.notify();
                            })));
                    item.child(explain(play, format!("{title} · Shift+Space"), c))
                }
                _ => item,
            };
            let item = if uploaded {
                let remove = center().size(px(26.)).rounded(px(6.)).flex_none()
                    .child(icon("Trash2Outline", 15., c.danger)).id(("pref-delete-upload", i))
                    .when(open && !p.saving && p.media.busy.is_none(), |b| b.cursor_pointer()
                        .hover(move |n| n.bg(rgb(mix(c.card, c.danger, 0.12))))
                        .active(move |n| n.bg(rgb(mix(c.card, c.danger, 0.21))))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            cx.stop_propagation();
                            s.prefs.keyboard_nav = false;
                            s.prefs.delete_media(list, i);
                            cx.notify();
                        })));
                item.pr(px(5.)).child(explain(remove, format!("{} · {value}", interface::tr("삭제")), c))
            } else if list.uploads().is_some() {
                // Reserve the delete column so all previews line up.
                item.pr(px(5.)).child(div().w(px(26.)).flex_none())
            } else { item };
            content = content.child(item.id(("pref-choice", i)).when(open, |n| n.cursor_pointer()
                .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
                .on_hover(cx.listener(|_, _: &bool, _, cx| cx.notify()))
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.prefs.keyboard_nav = false;
                    s.accept_preference_choice(list, i);
                    cx.stop_propagation();
                    cx.notify();
                }))));
        }
        items = items.child(content);
        let menu = col().absolute().left(px(left)).top(px(top + frame.y)).opacity(frame.alpha)
            .w(px(width * frame.scale)).h(px(height * frame.scale)).overflow_hidden()
            .rounded(c.card_radius_or(10.).min(px(16.))).shadow(dropdown_shadow())
            .border_1().border_color(rgb(c.edge)).bg(rgb(c.card))
            .child(self.scroll_region(items.id("pref-choice-list").overflow_y_scroll(), &p.choices, 97, cx));
        if !open { return Some(menu); }
        Some(menu.occlude().on_mouse_down(MouseButton::Left, |_, w, cx| {
            w.prevent_default();
            cx.stop_propagation();
        }).on_mouse_down_out(cx.listener(move |s, e: &MouseDownEvent, _, cx| {
            if anchor.contains(&e.position) { return; }
            s.prefs.selected = None;
            cx.notify();
        })))
    }
}
