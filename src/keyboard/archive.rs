use super::*;

impl Menu {
    pub(crate) fn organizer_dropdown(self) -> bool {
        matches!(self, Self::OrgFolders | Self::OrgRules)
    }

    pub(crate) fn archive_dropdown(self) -> bool {
        self.organizer_dropdown() || self == Self::ArchivePattern
    }
}

impl Keys {
    pub(crate) fn organizer_group_menu(&self) -> bool {
        self.history.last().is_some_and(|back| matches!(&back.id,
            ElementId::NamedInteger(name,_) if name == "org-folder" || name == "org-batch"))
    }
}

impl Button {
    fn organizer_menu(&self) -> Option<(Menu,Option<usize>)> {
        let ElementId::NamedInteger(name,i) = &self.id else { return None; };
        match (name.as_ref(),*i) {
            ("org-action",1) => Some((Menu::OrgFolders,None)),
            ("org-action",2) => Some((Menu::OrgRules,None)),
            ("org-folder",g) => Some((Menu::OrgFolders,Some(g as usize))),
            ("org-batch",g) => Some((Menu::OrgRules,Some(g as usize))),
            _ => None,
        }
    }
}

impl Desk {
    fn open_organizer_button(&mut self, button: Button, keyboard: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some((menu,group)) = button.organizer_menu() else { return; };
        if self.menu.organizer_dropdown() {
            if self.keys.history.last().is_some_and(|back| back.id == button.id) { return; }
            self.menu = Menu::None;
            self.keys.shown = None;
        }
        self.invoke_control(&button,keyboard.then_some(Edge::First),&move |s,w,cx| {
            s.organizer_rule_menu(menu,group,w,cx);
        },w,cx);
    }

    pub(crate) fn organizer_pointer(&mut self, pos: Point<Pixels>, w: &mut Window, cx: &mut Context<Self>) {
        if self.menu != Menu::None && !self.menu.organizer_dropdown() { return; }
        if self.menu.organizer_dropdown() && self.keys.scroll.bounds().dilate(px(7.)).contains(&pos) {
            return;
        }
        let button = self.keys.groups[Area::Toolbar as usize].entries.iter()
            .find(|b| b.organizer_menu().is_some() && b.bounds.get().is_some_and(|r|r.contains(&pos))).cloned();
        if let Some(button) = button {
            self.open_organizer_button(button,false,w,cx);
        } else if self.menu.organizer_dropdown() && !w.last_input_was_keyboard() {
            self.menu = Menu::None;
            self.focus.focus(w,cx);
            cx.notify();
        }
    }

    pub(crate) fn focus_archive_control(&self, name: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(target) = self.keys.groups[Area::Toolbar as usize].entries.iter().find(|b| b.name() == name)
            else { return false; };
        target.focus.focus(w, cx);
        cx.notify();
        true
    }

    pub(super) fn archive_tab(&mut self, reverse: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if !matches!(self.work.tab,work::Tab::Organizer | work::Tab::Renamer) { return false; }
        if self.work.tab == work::Tab::Renamer {
            let button = self.keys.groups[Area::Toolbar as usize].active(w).cloned();
            let control = button.as_ref().map_or("", |b| b.name());
            if self.renamer_tab(control, reverse, w, cx) {
                self.reveal_archive_control(w);
                return true;
            }
        }
        if reverse { w.focus_prev(cx); } else { w.focus_next(cx); }
        self.reveal_archive_control(w);
        if self.work.tab == work::Tab::Renamer && let Some(button) = self.keys.groups[Area::Toolbar as usize].active(w).cloned() {
            self.renamer_option_tab(button.name(), w, cx);
        }
        if self.work.tab == work::Tab::Organizer && let Some(button) = self.keys.groups[Area::Toolbar as usize].active(w).cloned() {
            if let ElementId::NamedInteger(name,g) = &button.id && name == "org-dir" {
                self.edit_organizer_path(*g as usize,w,cx);
            } else {
                self.open_organizer_button(button,true,w,cx);
            }
        }
        cx.notify();
        true
    }
}
