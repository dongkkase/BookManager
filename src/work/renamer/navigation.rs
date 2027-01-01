use super::*;

// A uniform list paints only a few rows. Use one focus handle per table
// and walk its enabled controls without materializing offscreen widgets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Field {
    Check,
    Optimize,
    Strip,
    Remove,
    Delete,
    Name,
    Top,
    Up,
    Down,
    Bottom,
}

const FILES: [Field; 4] = [Field::Check, Field::Optimize, Field::Strip, Field::Remove];
pub(super) const MOVES: [Field; 4] = [Field::Top, Field::Up, Field::Down, Field::Bottom];
const PAGES: [Field; 6] = [Field::Delete, Field::Name, Field::Top, Field::Up, Field::Down, Field::Bottom];

impl Field {
    pub(super) fn checkbox(self) -> bool {
        matches!(self, Self::Check | Self::Optimize | Self::Strip | Self::Delete)
    }

    fn target(self, row: usize, last: usize) -> Option<usize> {
        match self {
            Self::Top => Some(0),
            Self::Up => Some(row.saturating_sub(1)),
            Self::Down => Some((row + 1).min(last)),
            Self::Bottom => Some(last),
            _ => None,
        }
    }

    fn horizontal_range(self, width: f32) -> (f32, f32) {
        let (left, right) = match self {
            Self::Check => (0., 0.05),
            Self::Optimize => (0.68, 0.82),
            Self::Strip => (0.82, 0.91),
            Self::Remove => (0.91, 1.),
            Self::Delete => (0., 0.09),
            Self::Name => (0.40, 0.71),
            _ => (0.84, 1.),
        };
        (left * width, right * width)
    }
}

fn adjacent(n: usize, pages: Option<&Pages>, from: Option<(usize, Field)>, reverse: bool) -> Option<(usize, Field)> {
    let fields = if pages.is_some() { &PAGES[..] } else { &FILES[..] };
    let limit = n * fields.len();
    let mut position = if let Some((row, field)) = from {
        row * fields.len() + fields.iter().position(|&f| f == field)? + usize::from(!reverse)
    } else if reverse { limit } else { 0 };
    loop {
        if reverse { position = position.checked_sub(1)?; }
        if position >= limit { return None; }
        let row = position / fields.len();
        let field = fields[position % fields.len()];
        if !reverse { position += 1; }
        if let Some(pages) = pages {
            if field == Field::Name && pages.rows[row].deleted { continue; }
            if field.target(row, n - 1) == Some(row) { continue; }
        }
        return Some((row, field));
    }
}

impl Editor {
    pub(super) fn update_focus(&mut self, w: &Window) {
        let table = self.tables.iter().position(|h| h.is_focused(w));
        if let Some(index) = table { self.inside = index == 1; }
        else { self.field = None; }
        self.show_focus = w.last_input_was_keyboard() && table.is_some();
    }

    pub(super) fn focused_cell(&self, node: Div, field: Field, row: usize, c: Colors) -> Div {
        if !self.show_focus || self.field != Some((row, field)) { return node; }
        let radius = if field.checkbox() { 0. } else if MOVES.contains(&field) { 10. } else { 8. };
        node.relative().child(div().absolute().inset(px(-4.)).rounded(px(radius)).border_2().border_color(rgb(c.accent)))
    }
}

impl Desk {
    // The sticky table header is inside the DOM viewport but outside the native list.
    // A selection change scrolls the row into view with one pixel below that header.
    pub(super) fn reveal_renamer_row(&self, inner: bool, row: usize) {
        let scroll = self.archive_scroll(if inner { 21 } else { 20 });
        let bounds = scroll.bounds();
        let header = bounds.top() - self.renamer_strip(inner).bounds().top();
        let inset = if header > px(panel::header_height()) { px(2.) } else { px(1.) };
        let height = px(panel::row_height(self.width <= 1200. || self.height <= 810.));
        let top = height * row as f32;
        let old = scroll.offset();
        let next = if top < -old.y + inset { inset - top }
            else { old.y.min(bounds.size.height - top - height) };
        scroll.set_offset(point(old.x, next.clamp(-scroll.max_offset().y, px(0.))));
    }

    fn reveal_renamer_field(&self, inner: bool, row: usize, field: Field) {
        let strip = self.renamer_strip(inner);
        let scroll = self.archive_scroll(if inner { 21 } else { 20 });
        let view = strip.bounds();
        let height = px(panel::row_height(self.width <= 1200. || self.height <= 810.));
        let control = if field.checkbox() { interface::size(15.) } else { interface::size(24.).max(27.) };
        // Inline checkboxes sit above the row midpoint on the text baseline.
        let baseline = if field.checkbox() { (interface::size(12.) * 0.14).round() } else { 0. };
        let y = scroll.bounds().top() + scroll.offset().y + height * (row as f32 + 0.5) - px(baseline);
        let bounds = Bounds::new(point(view.left(), y - px(control * 0.5)), size(view.size.width, px(control)));
        keyboard::reveal_navigation_in(&scroll, bounds, view, px(0.));
        let viewport = f32::from(view.size.width);
        let max = f32::from(strip.max_offset().x);
        if max <= 0. || viewport <= 0. { return; }
        let x = -f32::from(strip.offset().x);
        let (left, right) = field.horizontal_range(viewport + max);
        let target = x.max(right - viewport).min(left).clamp(0., max);
        if target != x { strip.set_offset(point(px(-target), strip.offset().y)); }
    }

    pub(crate) fn focus_renamer_table(&mut self, inner: bool, w: &mut Window, cx: &mut Context<Self>) {
        if w.last_input_was_keyboard() {
            keyboard::reveal(&self.work.queues[1].viewport, self.archive_scroll(if inner { 21 } else { 20 }).bounds());
        }
        let editor = &mut self.work.rename;
        editor.inside = inner;
        editor.editing = None;
        editor.field = None;
        editor.tables[usize::from(inner)].focus(w, cx);
        cx.notify();
    }

    pub(super) fn select_renamer_field(&mut self, inner: bool, row: usize, field: Field, w: &mut Window, cx: &mut Context<Self>) {
        if w.last_input_was_keyboard() { self.reveal_renamer_field(inner, row, field); }
        if field == Field::Name {
            self.edit_page(row, w, cx);
            // On Tab the whole filename is selected with its beginning visible.
            self.work.rename.input.update(cx, |input, cx| input.select_from_end(w, cx));
            return;
        }
        // Only input fields select their row. Tabbing onto an action must not switch previews.
        if !field.checkbox() { self.focus_renamer_table(inner, w, cx); }
        else if inner { self.focus_page(row, w, cx); }
        else { self.focus_source(row, w, cx); }
        self.work.rename.field = Some((row, field));
        cx.notify();
    }

    pub(crate) fn renamer_tab(&mut self, control: &str, reverse: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let q = &self.work.queues[1];
        let Some(active) = q.active else { return false; };
        let editor = &self.work.rename;
        let source = editor.tables[0].is_focused(w);
        let inner = editor.tables[1].is_focused(w);
        let input = editor.input.focus_handle(cx).is_focused(w);
        if input && editor.input.read(cx).marked_range.is_some() { return true; }
        let pages = &q.files[active].pages;
        let after_pages = if q.omitted.is_empty() { "archive-info" } else { "archive-skipped" };
        let (in_pages, current) = if input && matches!(editor.editing, Some(Edit::Page { .. })) {
            (true, Some((pages.active, Field::Name)))
        } else if source && editor.field.is_none() {
            if reverse { return false; }
            return self.focus_archive_control("archive-all", w, cx);
        } else if source || inner {
            if inner && reverse && editor.field.is_none() { (false, None) }
            else { (inner, editor.field) }
        } else if control == "archive-all" {
            if reverse { self.focus_renamer_table(false, w, cx); return true; }
            (false, None)
        } else if reverse && (control == after_pages || q.omitted.is_empty() && self.work.after_queue.is_focused(w)) {
            (true, None)
        } else { return false; };
        let count = if in_pages { pages.rows.len() } else { q.files.len() };
        if let Some((row, field)) = adjacent(count, in_pages.then_some(pages), current, reverse) {
            self.select_renamer_field(in_pages, row, field, w, cx);
        } else if in_pages == reverse {
            self.focus_renamer_table(true, w, cx);
        } else {
            self.focus_archive_control(if in_pages { after_pages } else { "archive-all" }, w, cx);
        }
        true
    }

    pub(crate) fn renamer_option_tab(&mut self, control: &str, w: &mut Window, cx: &mut Context<Self>) {
        match control {
            "archive-custom" => self.focus_custom_pattern(w, cx),
            "archive-start" => {
                self.start_edit(Edit::Start, &self.work.rename.start_text(), w, cx);
            }
            _ => {}
        }
    }

    pub(super) fn activate_renamer_field(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let editor = &self.work.rename;
        let Some((row, field)) = editor.field else { return; };
        let q = &mut self.work.queues[1];
        let Some(active) = q.active else { return; };
        let i = if editor.inside { active } else { row };
        let Some(file) = q.files.get_mut(i) else { return; };
        let pages = &mut file.pages;
        if editor.inside && row >= pages.rows.len() { return; }
        match field {
            Field::Check => q.toggle(i),
            Field::Optimize => pages.optimize = !pages.optimize,
            Field::Strip => pages.strip = !pages.strip,
            Field::Remove => self.remove_source(i, w, cx),
            Field::Delete => { pages.toggle(row); q.revision += 1; }
            Field::Name => self.edit_page(row, w, cx),
            _ => {
                if let Some(to) = field.target(row, pages.rows.len().saturating_sub(1)) {
                    self.move_page(row, to, w, cx);
                }
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{adjacent, Field, Pages};
    use super::super::pages::Page;

    #[test]
    fn tab_visits_only_enabled_controls_in_both_directions() {
        let pages = Pages {
            rows: (0..3).map(|member| Page { member, deleted: member == 1 }).collect(),
            deleted: 1, ..Pages::default()
        };
        let next = |from, back| adjacent(3, Some(&pages), from, back);
        assert_eq!(next(Some((0, Field::Name)), false), Some((0, Field::Down)));
        assert_eq!(next(Some((0, Field::Down)), true), Some((0, Field::Name)));
        assert_eq!(next(Some((1, Field::Delete)), false), Some((1, Field::Top)));
        assert_eq!(next(Some((2, Field::Up)), false), None);
        let mut path = Vec::new();
        while let Some(cell) = next(path.last().copied(), false) { path.push(cell); }
        let mut back = Vec::new();
        while let Some(cell) = next(back.last().copied(), true) { back.push(cell); }
        assert_eq!(path.len(), 13);
        assert!(path.iter().eq(back.iter().rev()));
    }
}
