//! The chapter toolbar uses the same shaped lines and cell frames as hit testing.
use super::*;

impl Layout {
    fn selection_box(&self, range: Range<usize>, head: usize) -> Option<Bounds<Pixels>> {
        let caret = |at: usize| self.parts.iter().find(|part| part.contains(at)).map(|part| {
            // Anchor above the glyphs, excluding the extra leading of the book's line spacing.
            let p = point(self.left, part.top) + part.position(at);
            let step = part.step;
            let text = (part.font_size * 1.22).min(step);
            Bounds::new(p + point(px(0.), (step - text) * 0.5), size(px(1.), text))
        });
        if !range.is_empty() && let (Some(a), Some(b)) = (caret(range.start), caret(range.end)) {
            let top = a.top().min(b.top());
            let bottom = a.bottom().max(b.bottom());
            if bottom - top <= self.bounds.size.height * 0.5 - px(8.) {
                return Some(Bounds::from_corners(point(a.left().min(b.left()), top),
                    point(a.right().max(b.right()), bottom)));
            }
        }
        caret(head)
    }

    fn object_box(&self, at: usize) -> Option<Bounds<Pixels>> {
        let part = self.parts.iter().find(|p| p.contains(at))?;
        if let Some(object) = &part.object {
            return Some(Bounds::new(point(self.left + part.dx, part.top), size(object.width, object.height)));
        }
        self.frames.iter().find(|f| f.column.is_some()
            && (f.range.contains(&part.start) || part.start == f.range.end)).map(|f| f.bounds)
    }

}

impl Manuscript {
    fn tool_layout(&self) -> Rc<Layout> {
        self.staged_sheet.borrow().upgrade().unwrap_or_else(|| self.layout.clone())
    }

    pub(crate) fn tools_available(&self) -> bool {
        !self.whole_chapter && self.drag.is_none() && !self.composing() && !self.locked && self.sheet.is_some()
    }

    pub(crate) fn tool_stage(&self) -> Bounds<Pixels> {
        self.tool_layout().bounds
    }

    pub(crate) fn tool_gutter(&self) -> Pixels {
        let layout = self.tool_layout();
        layout.left - layout.bounds.left() - px(38.)
    }

    pub(crate) fn link_anchor(&self, block: bool) -> Option<Bounds<Pixels>> {
        if !self.tools_available() { return None; }
        let layout = self.tool_layout();
        let range = self.range();
        if let Some(object) = layout.object_box(range.start) { return Some(object); }
        if block && range.is_empty() && let Some(part) = layout.parts.iter().find(|p| p.contains(range.start)) {
            return Some(Bounds::new(point(layout.left, part.top), size(layout.width, part.content_height)));
        }
        layout.selection_box(range, self.head())
    }

    pub(crate) fn tool_anchor(&self, object: bool) -> Option<Bounds<Pixels>> {
        if !self.tools_available() { return None; }
        let layout = self.tool_layout();
        if object && let Some(rect) = layout.object_box(self.range().start) { return Some(rect); }
        layout.selection_box(self.range(), self.head())
    }
}
