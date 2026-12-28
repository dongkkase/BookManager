//! Keep the original row, scroll position and menu visible beside its submenu.
use super::*;

impl Menu {
    pub(crate) fn shelf_popup(self) -> bool {
        self.context_parent() || self.flyout() || matches!(self, Self::Collection(_) | Self::DetailActions(_))
    }

    pub(crate) fn context_parent(self) -> bool {
        matches!(self, Self::Context(_) | Self::FolderContext(..) | Self::Root(_))
    }

    pub(crate) fn flyout(self) -> bool {
        matches!(self, Self::SendTo(..) | Self::AddTo(..) | Self::RootLists(_) | Self::RootTools(_))
    }
}

impl Button {
    pub(super) fn branch(&self) -> bool {
        self.name() == "option" && matches!(self.id, ElementId::NamedInteger(_, 8 | 9 | 100_003))
    }
}

pub(crate) struct ParentMenu {
    pub menu: Menu,
    pub origin: Point<Pixels>,
    pub trigger: Bounds<Pixels>,
    pub scroll: ScrollHandle,
}

impl Desk {
    pub(crate) fn parent_menu(&self) -> Option<ParentMenu> {
        if !self.menu.flyout() { return None; }
        let last = self.keys.history.last()?;
        if !last.previous.context_parent() { return None; }
        Some(ParentMenu {
            menu: last.previous,
            trigger: last.bounds?,
            origin: last.origin,
            scroll: last.scroll.clone(),
        })
    }

    fn parent_button(&self, button: &Button) -> bool {
        self.menu.flyout() && self.keys.groups[Area::Parent as usize].entries.iter()
            .any(|entry| Rc::ptr_eq(&entry.bounds, &button.bounds))
    }

    pub(super) fn open_on_hover(&self, button: &Button) -> bool {
        (self.menu.context_parent() && !self.keys.closed_trigger.is_some_and(|r| button.bounds.get() == Some(r)))
            || (self.parent_button(button)
            && self.keys.history.last().is_some_and(|back| back.id != button.id))
    }

    pub(super) fn toggle_flyout(&mut self, button: &Button, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if !button.branch() || !self.parent_button(button)
            || self.keys.history.last().is_none_or(|back| back.id != button.id) { return false; }
        // Clicking an already expanded trigger collapses it until the pointer re-enters the row.
        self.keys.closed_trigger = button.bounds.get();
        self.restore_control(true, w, cx);
        cx.notify();
        true
    }

    pub(super) fn activate_parent(&mut self, button: &Button) {
        if self.parent_button(button) && let Some(back) = self.keys.history.pop() {
            self.menu = back.previous;
            self.keys.scroll = back.scroll;
            self.popup_origin = back.origin;
            self.keys.close_flyout = None;
        }
    }

    pub(crate) fn keep_flyout(&mut self) {
        self.keys.close_flyout = None;
    }

    pub(crate) fn leave_flyout(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.keys.closed_trigger.is_some_and(|r| !r.contains(&e.position)) {
            self.keys.closed_trigger = None;
        }
        if !self.menu.flyout() || w.last_input_was_keyboard() { return; }
        if self.keys.history.last().and_then(|b| b.bounds).is_some_and(|r| r.contains(&e.position)) {
            self.keep_flyout();
            return;
        }
        if self.keys.close_flyout.is_some() { return; }
        let start = Instant::now();
        self.keys.close_flyout = Some(start);
        cx.spawn_in(w, async move |view, cx| {
            cx.background_executor().timer(Duration::from_millis(120)).await;
            let _ = view.update_in(cx, |s, w, cx| {
                if s.menu.flyout() && s.keys.close_flyout == Some(start) {
                    s.restore_control(true, w, cx);
                    cx.notify();
                }
            });
        }).detach();
    }
}
