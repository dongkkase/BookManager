//! Main-window keyboard traversal. A dropdown returns to its trigger on Tab;
//! dialogs retain their field order and the reading window has its own keys.
mod buttons;
mod catalog;
mod dialog;
mod library;
mod history;
#[cfg(feature="visual-checks")]
mod probe;
pub(crate) use buttons::{checked,click,describe};
pub(crate) use dialog::reveal;

use super::*;
use buttons::{Button,Group};
use std::{cell::Cell,rc::Rc};

#[derive(Clone,Copy,Default)]
enum Edge {
    First,
    Last,
    #[default]
    Selected,
    Next,
    Previous,
}

impl Edge {
    fn index(self, current:usize, count:usize) -> usize {
        match self {
            Self::First=>0,
            Self::Last=>count-1,
            Self::Selected=>current,
            Self::Next=>(current+1)%count,
            Self::Previous=>(current+count-1)%count,
        }
    }
}

impl Menu {
    pub(crate) fn dropdown(self) -> bool {
        matches!(self,Self::Scope|Self::Target|Self::Filter|Self::Group|Self::Sort|Self::More|
            Self::Context(_)|Self::SendTo(_)|Self::Format|Self::Folders|Self::Settings|Self::LibraryDisplay|
            Self::Root(_)|Self::RootLists(_)|Self::RootTools(_)|Self::DetailActions(_))
    }
}

#[derive(Clone,Copy)]
pub(crate) enum Area { Header, Toolbar, Details, Catalog, Options }

struct Back {
    id:ElementId,
    bounds:Option<Bounds<Pixels>>,
    previous:Menu,
    origin:Point<Pixels>,
}

#[derive(Default)]
pub(crate) struct Keys {
    groups:[Group;5],
    return_card:Option<ElementId>,
    pub catalog_scroll:ScrollHandle,
    history:Vec<Back>,
    shown:Option<Menu>,
    edge:Edge,
    #[cfg(feature="visual-checks")]
    pub(crate) reveal_requested:Option<usize>,
    pub scroll:ScrollHandle,
    pub inner:ScrollHandle,
    dialog:Option<dialog::Dialog>,
}

impl Keys {
    fn options(&self) -> &Group {
        &self.groups[Area::Options as usize]
    }

    pub(crate) fn anchor(&self)->Option<Bounds<Pixels>> {
        let last=self.history.last()?;
        if last.previous==Menu::None {
            self.groups[..Area::Options as usize].iter().flat_map(|g|&g.entries)
                .find(|b|b.id==last.id).and_then(|b|b.bounds.get())
        } else {last.bounds}
    }

    pub(crate) fn focused(&self,w:&Window)->bool {self.active(w).is_some()}

    fn active(&self,w:&Window) -> Option<&Button> {
        self.groups.iter().find_map(|g|g.active(w))
    }

    fn show_option(&self, edge:Edge, w:&mut Window, cx:&mut Context<Desk>) {
        let options=self.options();
        options.focus(edge,w,cx);
        self.reveal_focus(w);
        cx.notify();
    }
}

impl Desk {
    pub(crate) fn controls<T>(&mut self, area:Area, draw:impl FnOnce(&mut Self)->T) -> T {
        let mut group=std::mem::take(&mut self.keys.groups[area as usize]);
        let view=group.render(self.c.accent,||draw(self));
        self.keys.groups[area as usize]=group;
        view
    }

    pub(crate) fn control_hint(&self,w:&Window)->Option<Anchored> {
        if !w.last_input_was_keyboard() || self.work_busy() || self.exit.active() || self.saving_catalog {return None;}
        let button=if self.menu==Menu::None {self.keys.active(w)} else {self.keys.options().active(w)}?;
        let bounds=button.bounds.get()?;
        let hint=button.explanation()?;
        let c=self.c;
        Some(anchored().anchor(Anchor::TopCenter).attach(bounds,Anchor::BottomCenter)
            .offset(point(px(0.),px(7.))).snap_to_window_with_margin(px(8.))
            .child(col().max_w(px((self.width-32.).min(460.))).rounded(px(7.)).px(px(10.)).py(px(6.))
                .border_1().border_color(rgb(c.line)).bg(rgb(c.card)).shadow(shadow(0x10213d24,4.,10.))
                .child(label(hint,12.,560.,c.ink).whitespace_normal())))
    }

    fn invoke_control(&mut self,button:&Button,edge:Option<Edge>,action:&buttons::Action,w:&mut Window,cx:&mut Context<Self>) {
        if self.exit.active() || self.work_busy() || self.saving_catalog || self.find.index.busy() {return;}
        let menu=self.menu;
        let origin=self.popup_origin;
        let route=self.browser.route;
        let tab=self.work.tab;
        if button.name()=="tool-entry" {
            self.keys.return_card=edge.map(|_|button.id.clone());
        }
        action(self,w,cx);
        let mouse=edge.is_none();
        if mouse && self.menu==Menu::None && button.focus.is_focused(w) {
            self.focus.focus(w,cx);
        }
        if self.menu!=menu {
            if self.menu==Menu::None {
                if (!mouse || button.name()=="close") && self.work.tab==tab && route==self.browser.route && (self.focus.is_focused(w) || button.focus.is_focused(w)) {
                    self.restore_control(matches!(button.name(),"close"|"cancel-details"|"cancel-layout"),w,cx);
                }
                if self.menu==Menu::None {self.keys.history.clear();}
            } else {
                if menu==Menu::None {self.keys.history.clear();}
                if self.menu.dropdown() {
                    self.keys.edge=edge.unwrap_or_default();
                    if let Some(bounds)=button.bounds.get() {
                        self.popup_origin=point(bounds.left()+px(10.),bounds.bottom()-px(10.));
                    }
                }
                if self.keys.history.last().is_some_and(|back|back.previous==self.menu) {
                    self.keys.history.pop();
                } else if menu==Menu::None || (menu.dropdown() && (self.menu.dropdown() || self.menu.common_dialog())) ||
                    (matches!(menu,Menu::Book(_)) && matches!(self.menu,Menu::Context(_)|Menu::DetailActions(_)|Menu::EditBook(_))) {
                    self.keys.history.push(Back {id:button.id.clone(),bounds:button.bounds.get(),previous:menu,origin});
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn restore_control(&mut self,one:bool,w:&mut Window,cx:&mut Context<Self>) {
        let Some(back)=(if one {self.keys.history.pop()} else {self.keys.history.drain(..).next()}) else {
            self.focus.focus(w,cx);
            return;
        };
        self.popup_origin=back.origin;
        self.menu=back.previous;
        if self.menu==Menu::None {
            let target=self.keys.groups[..Area::Options as usize].iter().flat_map(|g|&g.entries)
                .find(|button|button.id==back.id);
            target.map_or(&self.focus,|b|&b.focus).focus(w,cx);
        } else {
            self.focus.focus(w,cx);
            let menu=self.menu;
            cx.on_next_frame(w,move|s,w,cx| {
                if s.menu==menu && let Some(button)=s.keys.options().entries.iter().find(|b| b.id==back.id) {
                    button.focus.focus(w,cx);
                    s.keys.show_option(Edge::Selected,w,cx);
                }
            });
        }
    }

    pub(crate) fn control_frame(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if !self.work.folder() || self.browser.route==Route::Dashboard ||
            (self.browser.route==Route::Notes && self.notebook.feed) {
            self.keys.groups[Area::Toolbar as usize]=Group::default();
            self.keys.groups[Area::Details as usize]=Group::default();
        }
        self.catalog_frame(w,cx);
        if self.keys.shown==Some(self.menu) {return;}
        let menu=self.menu;
        if menu==Menu::None && (self.keys.options().active(w).is_some() ||
            self.keys.dialog.as_ref().is_some_and(|d|d.contains(w,cx))) {
            self.focus.focus(w,cx);
        }
        self.keys.shown=Some(menu);
        self.keys.scroll=ScrollHandle::new();
        self.keys.inner=ScrollHandle::new();
        self.keys.dialog=menu.common_dialog().then(||dialog::Dialog::new(cx));
        if menu==Menu::None {self.keys.history.clear();}
        if !menu.common_dialog() && !menu.dropdown() && menu!=Menu::Search {
            self.keys.groups[Area::Options as usize]=Group::default();
        }
        let edge=std::mem::take(&mut self.keys.edge);
        if menu.common_dialog() {
            cx.on_next_frame(w,move|s,w,cx| {
                if s.menu==menu && !s.work_busy() && !s.saving_catalog && !s.exit.active()
                    && let Some(dialog)=&s.keys.dialog && !dialog.contains(w,cx) {
                    dialog.step(false,w,cx);
                    cx.notify();
                }
            });
        } else if menu.dropdown() {
            cx.on_next_frame(w,move |s,w,cx| {
                if s.menu==menu && s.keys.options().active(w).is_none() {
                    s.keys.show_option(edge,w,cx);
                }
            });
        }
    }

    pub(crate) fn control_key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        if e.prefer_character_input || self.exit.active() {return false;}
        let key=e.keystroke.key.as_str();
        let mods=e.keystroke.modifiers;
        let plain=!mods.control && !mods.platform && !mods.alt;
        if self.menu.common_dialog() && let Some(dialog)=&self.keys.dialog {
            if plain && key=="tab" {
                dialog.step(mods.shift,w,cx);
                self.keys.reveal_focus(w);
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            if key=="escape" && e.is_held {
                cx.stop_propagation();
                return true;
            }
        }
        if self.menu==Menu::Search && plain && key=="tab" {
            self.menu=Menu::None;
            if mods.shift {w.focus_prev(cx);} else {w.focus_next(cx);}
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        if self.menu.dropdown() {
            cx.stop_propagation();
            if !plain {return true;}
            let edge=match key {
                "tab"|"escape"=>{
                    if !e.is_held {
                        self.menu=Menu::None;
                        self.restore_control(true,w,cx);
                        cx.notify();
                    }
                    return true;
                }
                "home"=>Edge::First,
                "end"=>Edge::Last,
                "down"|"right"=>Edge::Next,
                "up"|"left"=>Edge::Previous,
                _=>return true,
            };
            self.keys.show_option(edge,w,cx);
            return true;
        }
        if self.menu==Menu::None && self.catalog_open() && plain {return self.catalog_key(key,mods.shift,w,cx);}
        if self.menu!=Menu::None || !self.work.folder() {return false;}
        let button=self.keys.active(w).is_some();
        if key=="tab" && plain {
            if mods.shift {w.focus_prev(cx);} else {w.focus_next(cx);}
        } else if key=="escape" && button {
            self.focus.focus(w,cx);
        } else if !(button && plain && !matches!(key,"f1"|"f2"|"f3"|"f5")) {
            return false;
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::Edge;

    #[test]
    fn option_keys_wrap_at_both_edges_and_work_with_one_item() {
        for count in [1,2,5,17] {
            assert_eq!(Edge::Next.index(count-1,count),0);
            assert_eq!(Edge::Previous.index(0,count),count-1);
            assert_eq!(Edge::First.index(count-1,count),0);
            assert_eq!(Edge::Last.index(0,count),count-1);
            assert_eq!(Edge::Selected.index(count-1,count),count-1);
        }
    }
}
