use super::ListChange;
use crate::{Browser, Desk, Entry, Library, Menu, Route, number, profile};
use gpui::{AppContext, Context, Window};
use std::collections::HashSet;
use unicode_normalization::UnicodeNormalization;

#[derive(Default)]
pub struct Picker {
    pub entries: Vec<Entry>,
    pub selected: Option<usize>,
    pub editing: Option<usize>,
    pub deleting: Option<usize>,
    pub notice: Option<String>,
    pub(crate) dismissed: Option<(&'static str, gpui::FocusHandle)>,
}

impl Picker {
    pub(crate) fn selected(target: Entry, b: &Browser, lib: &Library) -> Vec<Entry> {
        let mut entries = vec![];
        let mut selected = HashSet::new();
        let item = |e: Entry| e.book(lib).map(Entry::Book).unwrap_or(e);
        let multi = b.selection.indices.iter().any(|&i| item(b.entries[i]) == item(target));
        let mut add = |entry| {
            if matches!(entry, Entry::Book(_) | Entry::Folder(_)) && selected.insert(entry) {
                entries.push(entry);
            }
        };
        if multi {
            for &i in &b.selection.indices { add(item(b.entries[i])); }
        } else {
            add(item(target));
        }
        entries
    }

    pub(crate) fn from_entries(entries: Vec<Entry>) -> Self {
        Self { entries, ..Self::default() }
    }

    fn deleted(&mut self, i: usize) {
        for index in [&mut self.selected, &mut self.editing, &mut self.deleting] {
            *index = index.filter(|&j| j != i).map(|j| j - usize::from(j > i));
        }
    }

    fn additions(&self, list: &crate::library::Collection) -> Vec<Entry> {
        let mut remaining: HashSet<_> = self.entries.iter().copied().collect();
        for &id in &list.files { remaining.remove(&Entry::Book(id)); }
        for &id in &list.folders { remaining.remove(&Entry::Folder(id)); }
        self.entries.iter().copied().filter(|e| remaining.remove(e)).collect()
    }
}

fn membership_summary(total: usize, added: usize, failed: usize) -> String {
    crate::interface::translated!("신규 {}개 · 이미 등록 {}개 · 실패 {}개", added, total - added - failed, failed)
}

impl ListChange {
    // Check disk state on the worker before opening the write transaction. A missing
    // member can still be removed, and deleting a collection must compare every path.
    fn check_additions(&mut self, paths: &mut Vec<(std::path::PathBuf, bool)>) {
        if !self.include || self.clear || self.name.is_some() { return; }
        let mut entries = std::mem::take(&mut self.entries).into_iter();
        paths.retain(|(path, folder)| {
            let entry = entries.next().expect("one entry per resolved path");
            let available = std::fs::symlink_metadata(path).is_ok_and(|meta| {
                if *folder { meta.is_dir() } else { meta.is_file() }
            });
            if available { self.entries.push(entry); }
            available
        });
    }
}

impl Menu {
    pub(crate) fn collection_dialog(self) -> bool {
        matches!(self, Self::PickCollection | Self::NewCollection)
    }
}

fn forget(b: &mut Browser, deleted: usize) {
    for stack in [&mut b.back, &mut b.forward] {
        stack.retain_mut(|route| {
            if let Route::Collection(i) = route {
                if *i == deleted { return false; }
                if *i > deleted { *i -= 1; }
            }
            true
        });
    }
    if let Route::Collection(i) = b.route {
        b.route = if i == deleted { Route::Collections } else { Route::Collection(i - usize::from(i > deleted)) };
    }
}

fn list_name(value: &str, lib: &Library, editing: Option<usize>) -> anyhow::Result<String> {
    let name: String = value.split_whitespace().collect::<Vec<_>>().join(" ").nfc().collect();
    anyhow::ensure!(!name.is_empty() && name.encode_utf16().count() <= 100 && !value.chars().any(char::is_control),
        "컬렉션 이름을 한 줄로 1~100자 입력하세요.");
    let normalized = name.to_lowercase();
    anyhow::ensure!(!lib.collections.iter().enumerate().any(|(i, c)|
        editing != Some(i) && c.name.trim().nfc().collect::<String>().to_lowercase() == normalized),
        "같은 이름의 컬렉션이 있습니다.");
    Ok(name)
}

impl Desk {
    pub(crate) fn wish_count(&self, target: Entry) -> (usize, usize) {
        let entries = Picker::selected(target, &self.browser, &self.lib);
        let folders: HashSet<_> = self.lib.folder_wishes.iter().copied().collect();
        let count = entries.iter().filter(|e| match e {
            Entry::Book(i) => self.lib.books[*i].want,
            Entry::Folder(i) => folders.contains(i),
            _ => false,
        }).count();
        (count, entries.len())
    }

    pub(crate) fn save_wishes(&mut self, target: Entry, include: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.save_wish_entries(Picker::selected(target, &self.browser, &self.lib), include, w, cx);
    }

    pub(crate) fn save_wish_entries(&mut self, entries: Vec<Entry>, include: bool, w: &mut Window, cx: &mut Context<Self>) {
        let mut change = ListChange::new("wishlist".into());
        let folders: HashSet<_> = self.lib.folder_wishes.iter().copied().collect();
        change.entries = entries;
        change.entries.retain(|entry| match entry {
            Entry::Book(i) => self.lib.books[*i].want != include,
            Entry::Folder(i) => folders.contains(i) != include,
            _ => false,
        });
        if change.entries.is_empty() { return; }
        change.include = include;
        let count = number(change.entries.len());
        let message = if include {
            crate::interface::translated!("읽고 싶은 책에 항목 {}개를 추가했습니다.", count)
        } else {
            crate::interface::translated!("읽고 싶은 책에서 항목 {}개를 제외했습니다.", count)
        };
        self.save_list(change, message, w, cx);
    }

    pub(crate) fn pick_collection(&mut self, target: Entry, w: &mut Window, cx: &mut Context<Self>) {
        if !self.lib.local || self.pending || self.saving_catalog { return; }
        self.pick_entries(Picker::selected(target, &self.browser, &self.lib), w, cx);
    }

    pub(crate) fn pick_entries(&mut self, entries: Vec<Entry>, w: &mut Window, cx: &mut Context<Self>) {
        if !self.lib.local || self.pending || self.saving_catalog || entries.is_empty() { return; }
        self.picker = Picker::from_entries(entries);
        self.form_error = None;
        self.editor.update(cx, |field, cx| {
            field.max_length = Some(100);
            field.reset(w, cx);
        });
        self.pop(Menu::PickCollection, w, cx);
    }

    pub(crate) fn close_collections(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.saving_catalog { return; }
        self.menu = Menu::None;
        self.restore_control(false, w, cx);
        cx.notify();
    }

    pub(crate) fn prompt_collection_delete(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        if !self.lib.local || self.pending || self.saving_catalog || i >= self.lib.collections.len() { return; }
        if !self.menu.collection_dialog() {
            self.new_collection(w, cx);
            self.picker.selected = Some(i);
        }
        self.picker.deleting = Some(i);
        cx.notify();
    }

    pub(crate) fn new_collection(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.lib.local || self.pending || self.saving_catalog { return; }
        self.picker = Picker::default();
        self.form_error = None;
        self.editor.update(cx, |field, cx| {
            field.max_length = Some(100);
            field.reset(w, cx);
        });
        self.pop(Menu::NewCollection, w, cx);
    }

    pub(crate) fn edit_collection(&mut self, index: Option<usize>, w: &mut Window, cx: &mut Context<Self>) {
        if !self.lib.local || self.pending || self.saving_catalog { return; }
        if !self.menu.collection_dialog() {
            self.new_collection(w, cx);
            self.picker.selected = index;
        }
        self.picker.editing = index;
        if index.is_some() { self.picker.deleting = None; }
        let name = index.map_or("", |i| self.lib.collections[i].name.as_str());
        self.editor.update(cx, |field, cx| field.set(name, w, cx));
        cx.notify();
    }

    pub(crate) fn save_collection_name(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.menu.collection_dialog() || self.saving_catalog { return; }
        self.picker.notice = None;
        let editing = self.picker.editing;
        let name = match list_name(&self.editor.read(cx).content, &self.lib, editing) {
            Ok(name) => name,
            Err(e) => {
                self.form_error = Some(e.to_string());
                cx.notify();
                return;
            }
        };
        let key = editing.map_or_else(|| format!("local:{}", self.lib.catalog_revision + 1),
            |i| self.lib.collections[i].key.clone());
        let mut change = ListChange::new(key);
        change.name = Some(name);
        let message = if editing.is_some() { "컬렉션 이름을 변경했습니다." } else { "새 컬렉션을 만들었습니다." };
        self.save_list(change, message.to_owned(), w, cx);
    }

    pub(crate) fn clear_collection(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let list = &self.lib.collections[i];
        let shared = self.lib.shared.is_some();
        if list.imported() && list.original.is_none() && !shared { return; }
        let mut change = ListChange::new(list.key.clone());
        change.clear = true;
        if shared {
            change.entries = list.files.iter().copied().map(Entry::Book)
                .chain(list.folders.iter().copied().map(Entry::Folder)).collect();
        }
        let message = if list.imported() && !shared { "가져온 컬렉션을 복원했습니다." } else { "컬렉션을 삭제했습니다." };
        self.save_list(change, message.to_owned(), w, cx);
    }

    pub(crate) fn exclude_members(&mut self,i:usize,target:Entry,w:&mut Window,cx:&mut Context<Self>) {
        let list=&self.lib.collections[i];
        let current:HashSet<_>=list.files.iter().copied().map(Entry::Book)
            .chain(list.folders.iter().copied().map(Entry::Folder)).collect();
        let mut change=ListChange::new(list.key.clone());
        change.entries=Picker::selected(target,&self.browser,&self.lib);
        change.entries.retain(|e|current.contains(e));
        if change.entries.is_empty() {
            self.message("컬렉션에 직접 등록된 항목만 제외할 수 있습니다.",cx);
            return;
        }
        change.include=false;
        let message=crate::interface::translated!("컬렉션에서 항목 {}개를 제외했습니다.",number(change.entries.len()));
        self.save_list(change,message,w,cx);
    }

    pub(crate) fn add_members(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.picker.selected else { return; };
        let Some(list) = self.lib.collections.get(i) else { return; };
        if self.picker.entries.is_empty() { return; }
        let mut change = ListChange::new(list.key.clone());
        change.entries = self.picker.additions(list);
        if change.entries.is_empty() {
            self.form_error = None;
            self.picker.notice = Some(membership_summary(self.picker.entries.len(), 0, 0));
            cx.notify();
            return;
        }
        let message = crate::interface::translated!("파일·폴더 {}개를 추가했습니다.", number(change.entries.len()));
        self.save_list(change, message, w, cx);
    }

    fn save_list(&mut self, change: ListChange, message: String, w: &mut Window, cx: &mut Context<Self>) {
        if !self.lib.local || self.pending || self.saving_catalog { return; }
        let picker = self.menu.collection_dialog();
        if picker {
            self.form_error = None;
            self.picker.notice = None;
        }
        let dialog = self.menu;
        let mut paths = match change.paths(&self.lib) {
            Ok(paths) => paths,
            Err(e) => {
                if picker { self.form_error = Some(e.to_string()); } else { self.message(e.to_string(), cx); }
                cx.notify();
                return;
            }
        };
        if !picker { self.menu = Menu::None; self.focus.focus(w, cx); }
        self.saving_catalog = true;
        let revision = self.lib.catalog_revision;
        let shared = self.lib.shared.clone();
        let previous = self.lib.collections.iter().find(|c| c.key == change.key).map(|c| c.name.clone());
        let requested = paths.len();
        let task = cx.background_spawn(async move {
            let mut change = change;
            change.check_additions(&mut paths);
            let added = if paths.is_empty() && requested > 0 {
                0
            } else if let Some(link) = shared {
                let (key, inserted) = link.list(crate::shared::ListEdit {
                    key: &change.key, when: &change.when, name: change.name.as_deref(), expected_name: previous.as_deref(),
                    paths: &paths, include: change.include, remove: change.clear,
                })?;
                change.key = key;
                inserted
            } else {
                change.store(&profile::root(), revision, &paths)?;
                paths.len()
            };
            Ok::<_, anyhow::Error>((change, added))
        });
        cx.spawn_in(w, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.saving_catalog = false;
                match result {
                    Err(e) if picker && s.menu == dialog => s.form_error = Some(e.to_string()),
                    Err(e) => s.message(crate::interface::translated!("서재 변경 저장 실패 · {}", crate::interface::tr(&e.to_string())), cx),
                    Ok((change, added)) => {
                        let wishes = change.key == "wishlist";
                        let selected = change.key.clone();
                        let named = change.name.is_some();
                        let clear = change.clear;
                        let failed = requested - change.entries.len();
                        let including = change.include && !clear && !named;
                        let deleted = if failed > 0 && failed == requested { None } else { change.install(&mut s.lib) };
                        if let Some(i) = deleted { forget(&mut s.browser, i); }
                        let open = picker && s.menu == dialog;
                        if (wishes && s.browser.route == Route::Want)
                            || (!wishes && matches!(s.browser.route, Route::Collections | Route::Collection(_))) {
                            if open { s.browser.rebuild(&s.lib); } else { s.refresh(w, cx); }
                        }
                        if open {
                            if named {
                                s.picker.selected = s.lib.collections.iter().position(|list| list.key == selected);
                                s.picker.editing = None;
                                s.editor.update(cx, |t, cx| t.reset(w, cx));
                            } else if clear {
                                if s.picker.editing == s.picker.deleting {
                                    s.picker.editing = None;
                                    s.editor.update(cx, |t, cx| t.reset(w, cx));
                                }
                                if let Some(i) = deleted { s.picker.deleted(i); }
                                s.picker.deleting = None;
                            } else if added < s.picker.entries.len() {
                                s.picker.notice = Some(membership_summary(s.picker.entries.len(), added, failed));
                            } else {
                                s.close_collections(w, cx);
                            }
                        } else if including && added < requested {
                            s.message(membership_summary(requested, added, failed), cx);
                        } else { s.message(message, cx); }
                    }
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Collection;

    #[test]
    fn readding_members_skips_duplicates_without_removing_anything() {
        let list = Collection { files: vec![4], folders: vec![9], ..Default::default() };
        let mut picker = Picker { entries: vec![Entry::Folder(9), Entry::Book(4)], selected: Some(0), ..Picker::default() };
        assert!(picker.additions(&list).is_empty());
        picker.entries.extend([Entry::Book(9), Entry::Book(9), Entry::Folder(4)]);
        assert_eq!(picker.additions(&list), [Entry::Book(9), Entry::Folder(4)]);
    }

    #[test]
    fn removing_a_different_collection_keeps_the_selection_and_edit_on_the_right_rows() {
        let mut picker = Picker { selected: Some(2), editing: Some(1), deleting: Some(0), ..Picker::default() };
        picker.deleted(0);
        assert_eq!((picker.selected, picker.editing, picker.deleting), (Some(1), Some(0), None));
        picker.deleted(0);
        assert_eq!((picker.selected, picker.editing), (Some(0), None));
        picker.deleted(0);
        assert_eq!(picker.selected, None);
    }

    #[test]
    fn names_and_route_history_keep_the_right_list() {
        let mut lib = Library::empty();
        lib.collections.push(Collection { name: "한글 Test".into(), ..Default::default() });
        assert!(list_name(" 한글 TEST ", &lib, None).is_err());
        assert!(list_name(" 한글 Test  ", &lib, Some(0)).is_ok());
        assert!(list_name("\n  ", &lib, None).is_err());
        assert!(list_name("가\n나", &lib, None).is_err());
        assert!(list_name(&"가".repeat(100), &lib, None).is_ok());
        assert!(list_name(&"가".repeat(101), &lib, None).is_err());
        let mut b = Browser {
            route: Route::Collection(2),
            back: vec![Route::Dashboard, Route::Collection(1), Route::Collection(2)],
            forward: vec![Route::All, Route::Collection(1)],
            ..Default::default()
        };
        forget(&mut b, 1);
        assert_eq!(b.route, Route::Collection(1));
        assert_eq!(b.back, [Route::Dashboard, Route::Collection(1)]);
        assert_eq!(b.forward, [Route::All]);
        forget(&mut b, 1);
        assert_eq!(b.route, Route::Collections);
        assert_eq!(b.back, [Route::Dashboard]);
    }
}
