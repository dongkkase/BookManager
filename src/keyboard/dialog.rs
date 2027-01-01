//! Trap tab order at the edges of the active dialog. Input elements and
//! buttons share GPUI's paint order, including dynamically added fields.
use super::*;

pub(crate) struct Dialog {
    root:FocusHandle,
    end:FocusHandle,
}

impl Dialog {
    pub(crate) fn new(cx:&App)->Self {
        Self {root:cx.focus_handle().tab_stop(true), end:cx.focus_handle().tab_stop(true)}
    }

    pub(crate) fn root(&self) -> &FocusHandle { &self.root }

    pub(crate) fn wrap(&self, card:Div)->Div {
        card.tab_group().track_focus(&self.root)
            .child(div().absolute().size(px(0.)).track_focus(&self.end))
    }

    pub(crate) fn contains(&self,w:&Window,cx:&App)->bool {
        self.root.contains_focused(w,cx) && !self.root.is_focused(w) && !self.end.is_focused(w)
    }

    pub(crate) fn step(&self, reverse:bool, w:&mut Window,cx:&mut App) {
        self.advance(reverse, false, w, cx);
    }

    pub(super) fn advance(&self, reverse: bool, include_root: bool, w: &mut Window, cx: &mut App) {
        let edge=if reverse {&self.end} else {&self.root};
        let advance=|w:&mut Window,cx:&mut App| if reverse {w.focus_prev(cx);} else {w.focus_next(cx);};
        let inside = self.contains(w, cx);
        if !inside { edge.focus(w, cx); }
        advance(w,cx);
        if !self.contains(w,cx) {
            // Native <dialog> elements place the dialog itself between
            // the final footer action and the first title-bar button.
            if include_root && inside {
                self.root.focus(w, cx);
                return;
            }
            edge.focus(w,cx);
            advance(w,cx);
            if !self.contains(w,cx) {self.root.focus(w,cx);}
        }
    }
}

impl Menu {
    pub(crate) fn common_dialog(self) -> bool {
        matches!(self, Self::Redraw|Self::Recommendations|Self::TxtConfirm|Self::TxtFind|Self::TxtSymbols(_)|Self::Libraries|Self::ArchiveName|Self::ArchiveConfirm|Self::WorkReport|Self::MetaFilters|Self::MetaSearch|Self::MetaReset|Self::MetaRemove(_)|Self::Scan(_,_)|Self::Commands|
            Self::Genres|Self::Index|Self::Columns|Self::SaveLayout|Self::ReplaceLayout|Self::RemoveLayout|Self::MissingVolumes|Self::Book(_)|Self::AuthorEdit(_)|Self::AuthorAuto|Self::Contributors(_)|
            Self::EditBook(_)|Self::PickCollection|Self::NewCollection|
            Self::Note(_)|
            Self::Rating(_)|Self::DeleteNote(_)|Self::NoteExport|Self::CopyNote|Self::ImportNotes|Self::ClearDuplicates|
            Self::Duplicates|Self::FileCheck|Self::Rename|Self::MoveFiles|Self::DeleteFiles|Self::GoTo|
            Self::ClearHistory|Self::ToolReceive)
    }
}

pub(crate) fn reveal(handle:&ScrollHandle, bounds:Bounds<Pixels>)->Pixels {
    reveal_nearest(handle, bounds, px(3.))
}

pub(crate) fn reveal_nearest(handle: &ScrollHandle, bounds: Bounds<Pixels>, inset: Pixels) -> Pixels {
    let viewport=handle.bounds();
    if viewport.size.height<=px(0.) {return px(0.);}
    let upper=viewport.top()+inset-bounds.top();
    let lower=viewport.bottom()-inset-bounds.bottom();
    let delta=upper.max(px(0.))+lower.min(px(0.));
    if delta==px(0.) {return px(0.);}
    let offset=handle.offset();
    let y=(offset.y+delta).clamp(-handle.max_offset().y,px(0.));
    handle.set_offset(point(offset.x,y));
    y-offset.y
}

// Like sequential focus navigation in Chromium, bring a partly visible
// control to the nearest edge and center a control outside the viewport.
pub(crate) fn reveal_navigation(handle: &ScrollHandle, bounds: Bounds<Pixels>) -> Pixels {
    reveal_navigation_above(handle, bounds, px(0.))
}

pub(crate) fn reveal_navigation_above(handle: &ScrollHandle, bounds: Bounds<Pixels>, bottom_inset: Pixels) -> Pixels {
    let mut viewport = handle.bounds();
    viewport.size.height -= bottom_inset;
    reveal_navigation_in(handle, bounds, viewport, px(0.))
}

pub(crate) fn reveal_in_padded_view(handle: &ScrollHandle, bounds: Bounds<Pixels>, padding: Pixels) -> Pixels {
    reveal_navigation_in(handle, bounds, handle.bounds().inset(padding), px(0.))
}

pub(crate) fn reveal_navigation_in(handle: &ScrollHandle, bounds: Bounds<Pixels>, viewport: Bounds<Pixels>, gap: Pixels) -> Pixels {
    if viewport.size.height <= px(0.) { return px(0.); }
    let delta = if bounds.bottom() <= viewport.top() - gap || bounds.top() >= viewport.bottom() + gap {
        viewport.center().y - bounds.center().y
    } else if bounds.top() < viewport.top() {
        viewport.top() - bounds.top()
    } else if bounds.bottom() > viewport.bottom() {
        viewport.bottom() - bounds.bottom()
    } else {
        return px(0.);
    };
    let offset = handle.offset();
    let y = (offset.y + delta).clamp(-handle.max_offset().y, px(0.));
    handle.set_offset(point(offset.x, y));
    y - offset.y
}

pub(crate) fn reveal_column(handle: &ScrollHandle, bounds: Bounds<Pixels>) -> Pixels {
    let viewport = handle.bounds();
    if viewport.size.width <= px(0.) { return px(0.); }
    let left = viewport.left() + px(4.) - bounds.left();
    let right = viewport.right() - px(4.) - bounds.right();
    let delta = left.max(px(0.)) + right.min(px(0.));
    if delta == px(0.) { return px(0.); }
    let offset = handle.offset();
    let x = (offset.x + delta).clamp(-handle.max_offset().x, px(0.));
    handle.set_offset(point(x, offset.y));
    x - offset.x
}

impl Keys {
    pub(crate) fn dialog_focused(&self, w: &Window) -> bool {
        self.dialog.as_ref().is_some_and(|dialog| dialog.root.is_focused(w))
    }

    pub(crate) fn dialog_focus_visible(&self, w: &Window) -> bool {
        self.dialog.as_ref().is_some_and(|dialog| self.focus_visible(&dialog.root, w))
    }

    pub(crate) fn focus_dialog_root(&self, w: &mut Window, cx: &mut App) {
        if let Some(dialog) = &self.dialog && !dialog.root.is_focused(w) {
            dialog.root.focus(w, cx);
        }
    }

    pub(crate) fn wrap_dialog(&self,card:Div)->Div {
        if let Some(dialog)=&self.dialog {dialog.wrap(card)} else {card}
    }

    pub(super) fn reveal_focus(&self, w: &Window, cx: &mut App) {
        let animate = crate::style::scroll::capture([&self.inner, &self.scroll]);
        self.position_focus(w);
        animate(w, cx);
    }

    fn position_focus(&self, w: &Window) {
        let Some(button)=self.options().active(w) else {return;};
        let Some(mut bounds)=button.bounds.get() else {return;};
        // Fixed command bars are outside the scrollable document. Focusing
        // Skip must not hide the conflict's filename or jump the comparison.
        if matches!(button.name(), "move-all" | "move-overwrite" | "move-rename" | "move-skip" | "move-now"
            | "move-cancel" | "name-cancel" | "name-apply" | "close-list" | "add-members" | "writer-manage-format"
            | "voice-view" | "voice-cancel" | "voice-apply") { return; }
        if matches!(button.name(), "voice-mode" | "voice-listen" | "voice-add" | "voice-remove") {
            if button.name() == "voice-remove" {
                bounds.origin.y += reveal_in_padded_view(&self.inner, bounds, px(7.));
            }
            reveal_in_padded_view(&self.scroll, bounds, px(7.));
            return;
        }
        if matches!(button.name(), "name-preview" | "name-preset" | "name-case" | "name-regex" | "name-parent"
            | "name-pad" | "name-sequence" | "name-position" | "gap-expand" | "gap-folder"
            | "rating-value" | "rating-close" | "rating-save") {
            reveal_navigation(&self.scroll, bounds);
            return;
        }
        if button.name() == "css-pick" {
            bounds.origin.y += reveal_in_padded_view(&self.inner, bounds, px(7.));
        } else if matches!(button.name(), "pick-list" | "rename-list" | "delete-list" | "toggle-column" | "column-move") {
            bounds.origin.y += reveal_navigation(&self.inner, bounds);
        } else if matches!(button.name(),"author-command"|"preset-pick") {
            bounds.origin.y+=reveal(&self.inner,bounds);
        }
        if matches!(button.name(), "ink-action" | "ink-picker") {
            reveal(&self.inner, bounds);
        } else if !matches!(button.name(), "close" | "close-daily" | "txt-dismiss" | "txt-all" | "txt-replace" | "symbol-done" | "inline-x" | "inline-apply" | "table-header" | "insert-matrix") {
            reveal(&self.scroll, bounds);
        }
    }
}
