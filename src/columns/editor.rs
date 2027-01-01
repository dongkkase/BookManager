use super::{Layouts, NamedLayouts, Preset};
use crate::*;
use unicode_normalization::UnicodeNormalization;

#[path = "presets.rs"]
mod presets;

#[path = "layout_view.rs"]
mod layout_view;

// Object.keys lists array indices first, leaving "01", "+1" and other names in insertion order.
fn object_index(name: &str) -> Option<u32> {
    name.parse::<u32>().ok().filter(|n| *n != u32::MAX && n.to_string() == name)
}

impl Layouts {
    fn preset(&self, b: &Browser) -> Preset {
        Preset { columns: self.columns.clone(), sort_key: b.sort.key().into(),
            sort_order: if b.descending { "desc" } else { "asc" }.into(), group_key: b.group.key().into() }
    }

    fn named_edit(&mut self, previous: Option<&str>, name: &str, preset: Preset) -> Result<(), &'static str> {
        let name: String = name.trim().nfc().collect();
        if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
            return Err("레이아웃 이름을 1~100자로 입력하세요.");
        }
        if previous != Some(name.as_str()) && self.named.contains_key(&name) {
            return Err("같은 이름의 레이아웃이 있습니다.");
        }
        if previous.is_none() && self.named.len() >= 128 { return Err("최대 128개까지 저장할 수 있습니다."); }
        if let Some(old) = previous.filter(|&old| old != name) { self.named.shift_remove(old); }
        if let Some(index) = object_index(&name) && !self.named.contains_key(&name) {
            let at = self.named.keys().take_while(|key| object_index(key).is_some_and(|n| n < index)).count();
            self.named.shift_insert(at, name, preset);
        } else {
            self.named.insert(name, preset);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum LayoutField {
    Target,
    Group,
    Sort,
    Order,
}

#[derive(Default)]
pub(crate) struct Editor {
    pub current: Preset,
    original: Preset,
    named: NamedLayouts,
    target: Option<String>,
}

impl Editor {
    fn open(saved: &Layouts, browser: &Browser, name: Option<&str>) -> Self {
        let current = saved.preset(browser);
        let target = name.filter(|name| saved.named.contains_key(*name)).map(String::from);
        Self { original: current.clone(), current, named: saved.named.clone(), target }
    }

    pub(crate) fn active(&self) -> &Preset {
        self.target.as_ref().and_then(|name| self.named.get(name)).unwrap_or(&self.current)
    }

    fn active_mut(&mut self) -> &mut Preset {
        self.target.as_ref().and_then(|name| self.named.get_mut(name)).unwrap_or(&mut self.current)
    }

    fn changed(&self, saved: &Layouts) -> bool {
        self.current != self.original || self.named != saved.named
    }

    fn move_column(&mut self, from: usize, to: usize) {
        let columns = &mut self.active_mut().columns;
        if from != to && from < columns.len() && to < columns.len() {
            let column = columns.remove(from);
            columns.insert(to, column);
        }
    }

    fn update(&mut self, field: LayoutField, key: &str) {
        match field {
            LayoutField::Target => self.target = self.named.get_key_value(key).map(|(name, _)| name.clone()),
            LayoutField::Group => self.active_mut().group_key = key.to_owned(),
            LayoutField::Sort => self.active_mut().sort_key = key.to_owned(),
            LayoutField::Order => self.active_mut().sort_order = key.to_owned(),
        }
    }
}

impl Desk {
    pub fn edit_layout(&mut self, name: Option<&str>, w: &mut Window, cx: &mut Context<Self>) {
        self.table.editor = Editor::open(&self.table.saved, &self.browser, name);
        self.menu = Menu::Columns;
        self.form_error = None;
        self.table.removing = None;
        self.focus.focus(w, cx);
        cx.notify();
    }

    fn use_preset(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = self.table.saved.named.get(key).cloned() {
            self.set_layout(&p);
            self.commit_columns(w, cx);
        }
    }

    fn set_layout(&mut self, preset: &Preset) {
        self.browser.sort = if preset.sort_key == "activity" && self.browser.route.activity_sort() {
            Sort::Activity
        } else {
            Sort::from_key(&preset.sort_key)
        };
        self.browser.descending = preset.sort_order == "desc";
        self.browser.group = Group::from_key(&preset.group_key);
        self.browser.folded.clear();
        self.table.saved.columns.clone_from(&preset.columns);
    }

    fn commit_columns(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.table.wheel.stop();
        self.table.offset = 0.;
        self.persist_layout();
        self.menu = Menu::None;
        let current: HashSet<_> = self.browser.selection.indices.iter()
            .filter_map(|&i| self.browser.entries.get(i).copied()).collect();
        let active = self.browser.selection.active.and_then(|ix| self.browser.entries.get(ix)).copied();
        self.refresh(w,cx);
        let cursor = active.and_then(|e| self.browser.entries.iter().position(|v| *v == e));
        let indices = self.browser.entries.iter().enumerate()
            .filter_map(|(i,e)| current.contains(e).then_some(i)).collect();
        self.browser.selection = Selection::from_indices(indices, cursor, &self.browser.entries, &self.lib);
        if let Some(ix) = cursor { self.reveal(ix, ScrollStrategy::Center); }
    }

    pub fn apply_layout(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let editor = &self.table.editor;
        if self.menu != Menu::Columns || !editor.changed(&self.table.saved) { return; }
        self.table.saved.named.clone_from(&editor.named);
        if editor.current != editor.original {
            let current = editor.current.clone();
            self.set_layout(&current);
            self.commit_columns(w, cx);
            self.table.editor.original = current;
            self.menu = Menu::Columns;
        } else {
            self.persist_layout();
        }
        self.form_error = None;
        cx.notify();
    }

    pub(crate) fn column_drop(&self, point: Point<Pixels>) -> Option<usize> {
        let viewport = self.keys.inner.bounds();
        if self.menu != Menu::Columns || !viewport.contains(&point) { return None; }
        let y = f32::from(point.y - viewport.top() - self.keys.inner.offset().y);
        let slot = (y / layout_view::column_height()).round() as usize;
        Some(slot.min(self.table.editor.active().columns.len()))
    }

    pub(crate) fn drag_layout_column(&mut self, position: Point<Pixels>, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Drag::LayoutColumn { from, start, position: last, scroll }) = self.drag else { return; };
        if last.is_none() && (position.y - start.y).abs().max((position.x - start.x).abs()) < px(4.) {
            return;
        }
        self.drag = Some(Drag::LayoutColumn { from, start, position: Some(position), scroll });
        if scroll.is_none() { self.scroll_layout_columns(Instant::now(), w, cx); }
    }

    fn scroll_layout_columns(&mut self, previous: Instant, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Drag::LayoutColumn { from, start, position: Some(at), .. }) = self.drag else { return; };
        let handle = &self.keys.inner;
        let bounds = handle.bounds();
        let offset = handle.offset();
        let speed = if self.menu == Menu::Columns && bounds.contains(&at) {
            let distance = f32::from((at.y - bounds.top()).min(bounds.bottom() - at.y));
            let direction = if at.y < bounds.center().y { 1. } else { -1. };
            direction * 750. * (1. - distance / 22.).max(0.)
        } else { 0. };
        let elapsed = previous.elapsed().as_secs_f32().clamp(0.001, 0.032);
        let y = (offset.y + px(speed * elapsed)).clamp(-handle.max_offset().y, px(0.));
        let scroll = (offset.y != y).then(Instant::now);
        self.drag = Some(Drag::LayoutColumn { from, start, position: Some(at), scroll });
        if let Some(time) = scroll {
            handle.set_offset(point(offset.x, y));
            cx.on_next_frame(w, move |s, w, cx| {
                if matches!(s.drag, Some(Drag::LayoutColumn { scroll: Some(active), .. }) if active == time) {
                    s.scroll_layout_columns(time, w, cx);
                }
            });
        }
        cx.notify();
    }

    pub(crate) fn reorder_layout_column(&mut self, from: usize, to: usize) {
        if self.menu == Menu::Columns { self.table.editor.move_column(from, to); }
    }
}

#[cfg(test)]
mod tests {
    use super::Layouts;
    use crate::{Browser, Group, Sort};
    #[test]
    fn saved_layouts_keep_object_key_order_after_overwrite_and_reload() {
        let mut saved = Layouts::default();
        let preset = saved.preset(&Browser::default());
        for name in ["Z", "A", "10", "01", "a", "2", "독서"] {
            saved.named_edit(None, name, preset.clone()).unwrap();
        }
        saved.named_edit(Some("Z"), "Z", preset).unwrap();
        let json = serde_json::to_vec(&saved).unwrap();
        let loaded: Layouts = serde_json::from_slice(&json).unwrap();
        assert_eq!(loaded.named.keys().map(String::as_str).collect::<Vec<_>>(),
            ["2", "10", "Z", "A", "01", "a", "독서"]);
    }

    #[test]
    fn named_edits_preserve_hidden_columns_order_and_independence() {
        let mut a = Layouts::default();
        a.columns.swap(2,8);
        a.columns[6].visible = false;
        let b = Browser { group: Group::AuthorSeries, sort: Sort::Column(10), ..Default::default() };
        let before = a.preset(&b);
        a.named_edit(None,"공부",before.clone()).unwrap();
        a.columns[6].visible = true;
        assert!(a.named_edit(None,"공부",a.preset(&b)).is_err());
        a.named_edit(Some("공부"),"전공",before.clone()).unwrap();
        assert_eq!(a.named["전공"], before);
        assert_eq!(Group::from_key(&before.group_key), b.group);
        assert_eq!(Sort::from_key(&before.sort_key), b.sort);
        assert_ne!(a.columns[6].visible, before.columns[6].visible);
    }
}
