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

// A window resize caps the existing panel at 48vw. Only initial layout and
// dragging reserve 520px for content, without changing the stored width on resize.
pub(crate) fn visible_width(requested: f32, window: f32) -> f32 {
    requested.round().clamp(220., (window * 0.48).round().clamp(220., 520.))
}

pub(crate) fn width(requested: f32, window: f32) -> f32 {
    requested.round().clamp(220., (window - 520.).clamp(220., 520.))
}

#[derive(Clone, Copy)]
pub(crate) struct SectionMotion {
    start: Instant,
    from: f32,
}

impl SectionMotion {
    fn openness(self, expanded: bool) -> (f32, f32) {
        let t = (self.start.elapsed().as_secs_f32() / 0.22).min(1.);
        let target = if expanded { 1. } else { 0. };
        let height = self.from + (target - self.from) * bezier(t, [0.22, 1., 0.36, 1.]);
        let opacity = self.from + (target - self.from) * ease(t);
        (height, opacity)
    }
}

#[derive(Clone, Copy)]
struct Switch {
    start: Instant,
    on: bool,
    from: (f32, f32),
    values: (f32, f32),
}

#[derive(Default)]
pub(crate) struct Switches([Option<Switch>; columns::FIELDS.len()]);

impl Desk {
    pub(crate) fn animate_menu_switches(&mut self, w: &mut Window, cx: &Context<Self>) {
        if !matches!(self.menu, Menu::LibraryDisplay | Menu::Section | Menu::Columns) || cx.global::<settings::Motion>().reduced(cx) {
            self.menu_switches = Switches::default();
            return;
        }
        let now = Instant::now();
        let mut toggles = [false; columns::FIELDS.len()];
        if self.menu == Menu::Columns {
            for column in &self.table.editor.active().columns {
                toggles[column.index()] = column.visible;
            }
        } else {
            let state = self.links();
            for (i, entry) in ENTRIES.iter().enumerate() {
                toggles[i] = !state.hidden.contains(entry.0);
            }
            toggles[ENTRIES.len()..12].copy_from_slice(&self.library_display().info);
        }
        for (i, on) in toggles.into_iter().enumerate() {
            let amount = u8::from(on) as f32;
            let values = (amount, amount);
            let state = self.menu_switches.0[i].get_or_insert(Switch { start: now, on, from: values, values });
            if state.on != on {
                state.on = on;
                state.from = state.values;
                state.start = now;
            }
            if state.values != values {
                let t = now.saturating_duration_since(state.start).as_secs_f32() / 0.18;
                if t >= 1. {
                    state.values = values;
                } else {
                    state.values = (state.from.0 + (amount - state.from.0) * ease(t),
                        state.from.1 + (amount - state.from.1) * bezier(t, [0.2, 0.8, 0.2, 1.]));
                    w.request_animation_frame();
                }
            }
        }
    }

    pub(crate) fn menu_switch(&self, id: usize, on: bool, large: bool) -> Div {
        let c = self.c;
        let amount = u8::from(on) as f32;
        let (color, position) = self.menu_switches.0[id].map_or((amount, amount), |s| s.values);
        let (width, height) = if large { (40., 24.) } else { (30., 18.) };
        row().w(px(width)).h(px(height)).flex_none().px(px(3.)).rounded_full()
            .bg(rgb(mix(c.edge, c.accent, color)))
            .child(dot(height - 6., 0xf2f6fc).ml(px((width - height) * position)))
    }

    fn field_toggle(&self, title: &str, id: usize, on: bool) -> Div {
        let c = self.c;
        let switch = self.menu_switch(id, on, false);
        row().h(px(interface::row_height(30.))).gap(px(8.))
            .child(line(title.to_owned(), 12., 400., c.ink).flex_1()).child(switch)
    }

    pub(crate) fn toggle_section(&mut self, index: usize, cx: &mut Context<Self>) {
        let was_open = self.sections[index];
        if let Some(motion) = self.section_motion.get_mut(index) {
            let from = motion.map_or(if was_open { 1. } else { 0. }, |m| m.openness(was_open).0);
            *motion = (!cx.global::<settings::Motion>().reduced(cx)).then(|| SectionMotion { start: Instant::now(), from });
        }
        self.sections[index] = !was_open;
        cx.notify();
    }

    pub(crate) fn section_frame(&mut self, w: &mut Window, cx: &Context<Self>) -> [(f32, f32); 3] {
        std::array::from_fn(|i| {
            let expanded = self.sections[i];
            if let Some(motion) = self.section_motion[i] {
                if motion.start.elapsed() < Duration::from_millis(220) && !cx.global::<settings::Motion>().reduced(cx) {
                    w.request_animation_frame();
                    return motion.openness(expanded);
                }
                self.section_motion[i] = None;
            }
            if expanded { (1., 1.) } else { (0., 0.) }
        })
    }
}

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
        let to = (slot as f32 + ((y - start) / interface::row_height(32.)).round()).clamp(0.,(ENTRIES.len()-1) as f32);
        self.drag = Some(Drag::Shortcut(slot,start,to as usize));
    }

    pub fn link_key(&mut self, key: &str, reverse: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let i = self.link_cursor;
        match key {
            "tab" => self.leave_display_menu(reverse, w, cx),
            "escape" => {
                self.menu = Menu::None;
                self.drag = None;
                self.restore_control(true, w, cx);
            }
            "left" => self.link_grip = true,
            "right" => self.link_grip = false,
            "up" if self.link_grip => self.move_link(i, i.saturating_sub(1), cx),
            "down" if self.link_grip => self.move_link(i, (i + 1).min(ENTRIES.len() - 1), cx),
            "up" => self.link_cursor = (i + ENTRIES.len() - 1) % ENTRIES.len(),
            "down" => self.link_cursor = (i + 1) % ENTRIES.len(),
            "home" | "end" => {
                self.link_cursor = if key == "home" { 0 } else { ENTRIES.len() - 1 };
                self.link_grip = false;
            }
            "space" | "enter" if !self.link_grip => self.update_links(i, |state| state.toggle(i), cx),
            _ => return false,
        }
        cx.stop_propagation();
        cx.notify();
        true
    }

    pub fn link_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let state = self.links();
        let mut panel = col().w_full().flex_none().child(
            label("끌어서 순서 변경", 11., 400., mix(c.muted, c.card, 0.46)).px(px(14.)).py(px(9.)));
        let drag = match self.drag { Some(Drag::Shortcut(from, _, to)) => Some((from, to)), _ => None };
        for (i, id) in state.rows().into_iter().enumerate() {
            let (key, route, _) = ENTRIES[id];
            let on = !state.hidden.contains(key);
            let focused = drag.is_none() && self.link_cursor == i && self.menu == Menu::Section;
            let outline = |n: Div| n.relative().child(keyboard_ring(c, 4., 0.));
            let grip = center().h_full().w(px(28.)).flex_none().rounded(px(4.))
                .when(focused && self.link_grip, outline)
                .cursor_grab().child(icon("HandleDots", 12., mix(c.muted, c.card, 0.46)))
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    if s.menu != Menu::Section { return; }
                    s.link_cursor = i;
                    s.link_grip = true;
                    s.drag = Some(Drag::Shortcut(i, f32::from(e.position.y), i));
                    cx.stop_propagation();
                    cx.notify();
                }));
            let toggle = self.field_toggle(route.title(&self.lib), id, on).flex_1().h_full().px(px(8.)).rounded(px(4.))
                .when(focused && !self.link_grip, outline);
            let entry = row().relative().w_full().px(px(6.)).h(px(interface::row_height(32.))).flex_none()
                .when(drag.is_some_and(|(from, _)| from == i), |n| n.opacity(0.45))
                .child(grip).child(button(toggle, ("toggle-shortcut", id), c, cx, move |s, _, cx| {
                    s.link_grip = false;
                    s.update_links(i, |state| state.toggle(i), cx);
                }));
            panel = panel.child(entry.when_some(drag.filter(|&(from, to)| to == i && from != to), |n, (from, to)| {
                let bar = div().absolute().left(px(6.)).right(px(6.)).h(px(2.)).bg(rgb(c.accent));
                n.child(if to > from { bar.bottom_0() } else { bar.top_0() })
            }));
        }
        panel
    }
}

#[cfg(test)]
mod tests {
    use super::{Arrangement,Route};
    use serde_json::json;

    #[test]
    fn sidebar_keeps_space_for_the_file_list_and_restores_large_widths() {
        assert_eq!(super::width(184., 1920.), 220.);
        assert_eq!(super::width(520., 900.), 380.);
        assert_eq!(super::visible_width(520., 900.), 432.);
        assert_eq!(super::visible_width(224., 654.), 224.);
        assert_eq!(super::visible_width(520., 1280.), 520.);
        assert_eq!(super::width(518.6, 1280.), 519.);
        assert_eq!(super::width(900., 1600.), 520.);
    }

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
