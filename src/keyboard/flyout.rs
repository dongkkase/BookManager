//! Keep the original row, scroll position and menu visible beside its submenu.
use super::*;

impl Menu {
    pub(crate) fn shelf_popup(self) -> bool {
        self.context_parent() || self.flyout() || matches!(self, Self::Collection(_) | Self::DetailActions(_))
    }

    pub(crate) fn shelf_branch(self, id: usize) -> Option<Menu> {
        let (target, single) = match self {
            Self::Root(root) => return match id {
                8 => Some(Self::RootLists(root)),
                9 => Some(Self::RootTools(root)),
                _ => None,
            },
            Self::Context(book) => (Entry::Book(book), false),
            Self::FolderContext(folder, single) => (Entry::Folder(folder), single),
            _ => return None,
        };
        match id {
            8 => Some(Self::AddTo(target, single)),
            100_003 => Some(Self::SendTo(target, single)),
            _ => None,
        }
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
        if self.keys.pointer_context { button.focus.focus(w, cx); }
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

    pub(super) fn context_commands(&self) -> &Group {
        if self.menu.flyout() { &self.keys.groups[Area::Parent as usize] } else { self.keys.options() }
    }

    fn pointed_command(&self, w: &Window) -> Option<&Button> {
        let position = w.mouse_position();
        if !self.keys.context_bounds.get()?.contains(&position)
            || self.menu.flyout() && self.keys.scroll.bounds().contains(&position) {
            return None;
        }
        self.context_commands().entries.iter().find(|b| b.bounds.get().is_some_and(|r| r.contains(&position)))
    }

    pub(super) fn open_pointed_branch(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(button) = self.pointed_command(w).cloned()
            && self.open_on_hover(&button) && let ElementId::NamedInteger(name, id) = &button.id
            && name == "option" && let Some(menu) = self.menu.shelf_branch(*id as usize) {
            self.invoke_control(&button, None, &move |s, _, _| s.menu = menu, w, cx);
        }
    }

    pub(crate) fn context_highlight(&self, menu: Menu, focus: bool, w: &Window) -> Option<shell::BarButton> {
        if !menu.context_parent() { return None; }
        let button = if focus {
            if !matches!(menu, Menu::Root(_)) { return None; }
            self.context_commands().active(w).filter(|b| self.keys.focus_visible(&b.focus, w))?
        } else { self.pointed_command(w)? };
        match &button.id {
            ElementId::NamedInteger(name, id) if name == "option" =>
                Some(shell::BarButton::Context(menu, "option", *id as usize)),
            _ => None,
        }
    }

    // The main menu follows the detail panel. Its submenu is rendered
    // in a portal after the footer. Neither loops back to its first item.
    pub(super) fn step_context(&self, back: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.keys.pointer_context { return false; }
        let footer = &self.keys.groups[Area::Footer as usize];
        let child = self.menu.flyout().then(|| self.keys.options());
        let header = self.header_home();
        let order = self.context_commands().entries.iter().chain(&footer.entries)
            .chain(child.into_iter().flat_map(|g| &g.entries)).filter(|b| b.present()).chain(header);
        let mut previous: Option<&Button> = None;
        let mut forward = false;
        for button in order {
            if forward {
                button.focus.focus(w, cx);
                return true;
            }
            if button.focus.is_focused(w) {
                if back {
                    if let Some(before) = previous {
                        before.focus.focus(w, cx);
                        return true;
                    }
                    // Reuse the detail panel's own reverse order.
                    if let Some(first) = footer.entries.iter().find(|b| b.present()) {
                        first.focus.focus(w, cx);
                    }
                    return false;
                }
                forward = true;
            }
            previous = Some(button);
        }
        false
    }

    pub(super) fn focus_context_command(&mut self, entering: bool, w: &mut Window, cx: &mut Context<Self>) {
        if !self.keys.pointer_context { return; }
        if entering && self.keys.groups[Area::Footer as usize].entries.iter()
            .find(|b| b.present()).is_some_and(|b| b.focus.is_focused(w))
            && let Some(first) = self.context_commands().entries.iter().find(|b| b.present()) {
            first.focus.focus(w, cx);
        }
        let Some(button) = self.context_commands().active(w).cloned() else {
            if self.menu.flyout() { self.keys.reveal_focus(w, cx); }
            return;
        };
        let parent = self.parent_menu();
        let scroll = parent.as_ref().map_or(&self.keys.scroll, |p| &p.scroll);
        if let Some(bounds) = button.bounds.get() {
            let before = scroll.offset();
            dialog::reveal_navigation(scroll, bounds);
            crate::style::scroll::reveal(scroll, before, w, cx);
        }
        if let ElementId::NamedInteger(name, id) = &button.id && name == "option"
            && let Some(menu) = parent.map_or(self.menu, |p| p.menu).shelf_branch(*id as usize)
            && self.menu != menu {
            self.invoke_control(&button, Some(Edge::First), &move |s, _, _| s.menu = menu, w, cx);
        }
    }

    pub(crate) fn close_pointer_context(&mut self) {
        self.menu = Menu::None;
        self.keys.pointer_context = false;
        self.keys.context_queries = None;
        self.keys.history.clear();
        self.keys.close_flyout = None;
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
