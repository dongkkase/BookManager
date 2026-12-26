//! The dashboard stays pinned. The other nine entries have independent visibility and order.
use super::*;
pub(crate) mod libraries;
pub(crate) mod directories;
pub(crate) mod places;
pub(crate) mod tree;
mod scan;
use serde::{Serialize,Deserialize};
use serde_json::Value;
use std::collections::BTreeSet;

pub const VISIBLE: &str = "bookmanager.folderSidebar.readingDisplayFields";
pub const ORDER: &str = "bookmanager.folderSidebar.readingOrder";

const ENTRIES: [(&str, Route, &str); 9] = [
    ("favorites",Route::Favorites,"FolderHeart"),
    ("collections",Route::Collections,"Layers"),
    ("recent-reading",Route::Recent,"Clock3"),
    ("recent-added",Route::Added,"History"),
    ("recent-updated",Route::Updated,"RefreshCw"),
    ("wishlist",Route::Want,"Bookmark"),
    ("authors",Route::Authors,"Users"),
    ("annotations",Route::Notes,"TextQuote"),
    ("missing-volumes",Route::Missing,"Search"),
];

#[derive(Default,Clone,Serialize,Deserialize,PartialEq,Debug)]
#[serde(default)]
pub struct Arrangement {
    order: Vec<String>,
    hidden: BTreeSet<String>,
}

impl Arrangement {
    pub fn imported(order: &Value, visible: &Value) -> Self {
        let mut out = Self::default();
        if let Some(keys) = order.as_array() {
            for value in keys {
                if let Some(k) = value.as_str()
                    && ENTRIES.iter().any(|(id,_,_)| *id == k)
                    && !out.order.iter().any(|s| s == k) {
                    out.order.push(k.to_owned());
                }
            }
        }
        for (key,_,_) in ENTRIES {
            if visible[key] == false { out.hidden.insert(key.to_owned()); }
        }
        out
    }

    fn rows(&self) -> Vec<usize> {
        let mut rows = Vec::with_capacity(ENTRIES.len());
        for name in &self.order {
            if let Some(id) = ENTRIES.iter().position(|e| e.0 == name) && !rows.contains(&id) {
                rows.push(id);
            }
        }
        for id in 0..ENTRIES.len() {
            if !rows.contains(&id) { rows.push(id); }
        }
        rows
    }

    pub fn visible(&self) -> impl Iterator<Item = (usize,Route,&'static str)> + '_ {
        self.rows().into_iter().filter_map(|id| {
            let (key,route,icon) = ENTRIES[id];
            (!self.hidden.contains(key)).then_some((id + 1,route,icon))
        })
    }

    fn toggle(&mut self, slot: usize) {
        if let Some(&id) = self.rows().get(slot) {
            let key = ENTRIES[id].0;
            if !self.hidden.remove(key) { self.hidden.insert(key.to_owned()); }
        }
    }

    fn reorder(&mut self, from: usize, to: usize) {
        let mut rows = self.rows();
        if from >= rows.len() || to >= rows.len() || from == to { return; }
        let value = rows.remove(from);
        rows.insert(to,value);
        self.order = rows.into_iter().map(|i| ENTRIES[i].0.to_owned()).collect();
    }
}

const ROW: f32 = 36.;

impl Desk {
    pub fn links(&self) -> &Arrangement {
        self.workspace.sidebar_links.as_ref().unwrap_or(&self.lib.sidebar_links)
    }

    fn update_links(&mut self, slot: usize, change: impl FnOnce(&mut Arrangement), cx: &mut Context<Self>) {
        let mut state = self.links().clone();
        change(&mut state);
        self.workspace.sidebar_links = Some(state);
        self.workspace.changed |= self.lib.local;
        self.sidebar_scroll.set_offset(point(px(0.),px(0.)));
        self.link_cursor = slot;
        cx.notify();
    }

    pub fn move_link(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if self.menu == Menu::Section && from != to {
            self.update_links(to, |state| state.reorder(from,to),cx);
        }
    }

    pub fn drag_link(&mut self, slot: usize, start: f32, y: f32) {
        let to = (slot as f32 + ((y - start) / ROW).round()).clamp(0.,(ENTRIES.len()-1) as f32);
        self.drag = Some(Drag::Shortcut(slot,start,to as usize));
    }

    pub fn link_key(&mut self, key: &str, reverse: bool, cx: &mut Context<Self>) -> bool {
        let i = self.link_cursor;
        match key {
            "tab" => self.link_cursor = (i + if reverse { ENTRIES.len()-1 } else { 1 }) % ENTRIES.len(),
            "home" => self.link_cursor = 0,
            "end" => self.link_cursor = ENTRIES.len()-1,
            "up" => self.move_link(i,i.saturating_sub(1),cx),
            "down" => self.move_link(i,(i+1).min(ENTRIES.len()-1),cx),
            "space" | "enter" => self.update_links(i,|state| state.toggle(i),cx),
            "escape" => { self.menu = Menu::None; self.drag = None; }
            _ => return false,
        }
        cx.stop_propagation();
        cx.notify();
        true
    }

    pub fn link_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut panel = col().w_full().flex_none();
        let state = self.links();
        let target = match self.drag { Some(Drag::Shortcut(_,_,to)) => to, _ => self.link_cursor };
        for (i,id) in state.rows().into_iter().enumerate() {
            let (key,route,_) = ENTRIES[id];
            let active = !state.hidden.contains(key);
            let grip = center().h(px(32.)).w(px(30.)).flex_none().rounded(px(6.))
                .when(target == i,|n|n.bg(rgb(c.tint))).cursor_pointer()
                .child(icon("GripVertical",15.,if target == i { c.accent } else { c.muted }))
                .on_mouse_down(MouseButton::Left,cx.listener(move |s, e: &MouseDownEvent,_,cx| {
                    s.link_cursor = i;
                    s.drag = Some(Drag::Shortcut(i,f32::from(e.position.y),i));
                    cx.stop_propagation();
                    cx.notify();
                }));
            let toggle = row().flex_1().h(px(32.)).px(px(8.)).rounded(px(6.)).gap(px(9.))
                .child(icon(if active { "SquareCheck" } else { "Square" },15.,if active {c.accent} else {c.muted}))
                .child(label(route.title(&self.lib).to_owned(),12.5,570.,if active {c.ink} else {c.muted}));
            panel = panel.child(row().w_full().h(px(ROW)).flex_none()
                .child(grip).child(button(toggle,("toggle-shortcut",id),c,cx,move |s,_,cx|
                    s.update_links(i,|state|state.toggle(i),cx))));
        }
        panel.child(hairline(c.line).my(px(6.))).child(row().w_full().gap(px(6.)).px(px(5.))
            .child(label("끌기 또는 Tab과 ↑ ↓",11.,530.,c.muted)).child(grow())
            .child(button(chip("RotateCcw","초기화",c),"reset-shortcuts",c,cx,|s,_,cx|
                s.update_links(0,|state|*state=Arrangement::default(),cx))))
    }
}

#[cfg(test)]
mod tests {
    use super::{Arrangement,Route};
    use serde_json::json;

    #[test]
    fn old_order_excludes_dashboard_and_keeps_hidden_rows_movable() {
        let mut a = Arrangement::imported(&json!(["authors","dashboard","unknown","authors","annotations",null]),
            &json!({"authors":false,"dashboard":false,"collections":0}));
        assert_eq!(a.rows(),[6,7,0,1,2,3,4,5,8]);
        assert_eq!(a.visible().count(),8);
        assert_eq!(a.visible().next().unwrap().1,Route::Notes);
        a.reorder(0,2);
        a.toggle(2);
        assert_eq!(a.visible().nth(2).unwrap().1,Route::Authors);
        for slot in 0..9 { a.toggle(slot); }
        assert_eq!(a.visible().count(),0);
        let b: Arrangement = serde_json::from_slice(&serde_json::to_vec(&a).unwrap()).unwrap();
        assert_eq!(a,b);
        assert_eq!(b.rows().len(),9);
    }
}
