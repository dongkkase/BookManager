//! Trap tab order at the edges of the active dialog. Input elements and
//! buttons share GPUI's paint order, including dynamically added fields.
use super::*;

pub(super) struct Dialog {
    root:FocusHandle,
    end:FocusHandle,
}

impl Dialog {
    pub(super) fn new(cx:&App)->Self {
        Self {root:cx.focus_handle().tab_stop(true), end:cx.focus_handle().tab_stop(true)}
    }

    pub(super) fn wrap(&self, card:Div)->Div {
        card.tab_group().track_focus(&self.root)
            .child(div().absolute().size(px(0.)).track_focus(&self.end))
    }

    pub(super) fn contains(&self,w:&Window,cx:&App)->bool {
        self.root.contains_focused(w,cx) && !self.root.is_focused(w) && !self.end.is_focused(w)
    }

    pub(super) fn step(&self, reverse:bool, w:&mut Window,cx:&mut App) {
        let edge=if reverse {&self.end} else {&self.root};
        let advance=|w:&mut Window,cx:&mut App| if reverse {w.focus_prev(cx);} else {w.focus_next(cx);};
        if !self.contains(w,cx) {edge.focus(w,cx);}
        advance(w,cx);
        if !self.contains(w,cx) {
            edge.focus(w,cx);
            advance(w,cx);
            if !self.contains(w,cx) {self.root.focus(w,cx);}
        }
    }
}

impl Menu {
    pub(crate) fn common_dialog(self) -> bool {
        matches!(self, Self::Libraries|Self::Scan(_,_)|Self::Commands|Self::GroupList|
            Self::Genres|Self::Index|Self::Columns|Self::Book(_)|Self::AuthorEdit(_)|Self::AuthorAuto|Self::Contributors(_)|
            Self::EditBook(_)|Self::PickCollection|Self::Collection(_)|Self::NewCollection|
            Self::RenameCollection(_)|Self::RemoveCollection(_)|Self::Note(_)|Self::NoteBooks|
            Self::DeleteNote(_)|Self::NoteExport|Self::CopyNote|Self::ImportNotes|Self::ClearDuplicates|
            Self::Duplicates|Self::FileCheck|Self::Rename|Self::MoveFiles|Self::DeleteFiles|Self::GoTo|
            Self::Goal|Self::ReadingStatus|Self::ForgetReading|Self::ClearHistory)
    }
}

pub(super) fn reveal(handle:&ScrollHandle, bounds:Bounds<Pixels>)->Pixels {
    let viewport=handle.bounds();
    if viewport.size.height<=px(0.) {return px(0.);}
    let upper=viewport.top()+px(3.)-bounds.top();
    let lower=viewport.bottom()-px(3.)-bounds.bottom();
    let delta=upper.max(px(0.))+lower.min(px(0.));
    if delta==px(0.) {return px(0.);}
    let offset=handle.offset();
    let y=(offset.y+delta).clamp(-handle.max_offset().y,px(0.));
    handle.set_offset(point(offset.x,y));
    y-offset.y
}

impl Keys {
    pub(crate) fn wrap_dialog(&self,card:Div)->Div {
        if let Some(dialog)=&self.dialog {dialog.wrap(card)} else {card}
    }

    pub(super) fn reveal_focus(&self,w:&Window) {
        let Some(button)=self.options().active(w) else {return;};
        let Some(mut bounds)=button.bounds.get() else {return;};
        if matches!(button.name(),"toggle-column"|"column-step"|"column-move") {
            bounds.origin.y+=reveal(&self.inner,bounds);
        }
        if button.name()!="close" {reveal(&self.scroll,bounds);}
    }
}
