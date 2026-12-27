//! The chapter toolbar uses the same shaped lines and cell frames as hit testing.
use super::*;

impl Layout {
    fn selection_box(&self, range: Range<usize>, head: usize) -> Option<Bounds<Pixels>> {
        let caret = |at: usize| self.position(at).map(|p|
            Bounds::new(p, size(px(1.), self.step_at(at))));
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
        self.drag.is_none() && !self.composing() && !self.locked && self.sheet.is_some()
    }

    pub(crate) fn tool_stage(&self) -> Bounds<Pixels> {
        self.tool_layout().bounds
    }

    pub(crate) fn tool_gutter(&self) -> Pixels {
        let layout = self.tool_layout();
        layout.left - layout.bounds.left() - px(38.)
    }

    pub(crate) fn tool_anchor(&self, object: bool) -> Option<Bounds<Pixels>> {
        if !self.tools_available() { return None; }
        let layout = self.tool_layout();
        if object && let Some(rect) = layout.object_box(self.range().start) { return Some(rect); }
        layout.selection_box(self.range(), self.head())
    }
}
