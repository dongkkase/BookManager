//! A manual name check for the visible list or the selected books. Only
//! directory entries and file sizes are read. Results are saved on request.
use super::*;
use scan::{Progress, Report};
use std::{path::Path, sync::{Arc, atomic::Ordering::Relaxed}};
use unicode_normalization::UnicodeNormalization;

mod cache;
mod tracking;
pub use tracking::Tracking;
mod compare;
pub(crate) use compare::matched as matching_units;
mod scan;

const PAGE: usize = 3;

pub(crate) fn percentage(score: u16) -> String {
    (f32::from(score) / 10.).to_string()
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Scope {
    Selected,
    #[default]
    Listing,
    Library,
}

impl Scope {
    fn targets(self, target: Option<usize>, b: &Browser, lib: &Library) -> Vec<usize> {
        match self {
            Self::Selected => target.into_iter().flat_map(|id| catalog::Picker::selected(Entry::Book(id), b, lib))
                .filter_map(|entry| entry.book(lib)).collect(),
            Self::Listing => {
                let mut seen = HashSet::new();
                b.entries.iter().filter_map(|entry| entry.book(lib)).filter(|&id| seen.insert(id)).collect()
            }
            Self::Library => (0..lib.registered().len()).collect(),
        }
    }
}

#[derive(Default)]
pub struct Dialog {
    scope: Scope,
    target: Option<usize>,
    targets: Vec<usize>,
    roots: Vec<(PathBuf, bool)>,
    progress: Option<Arc<Progress>>,
    result: Option<Arc<Report>>,
    warning:Option<String>,
    stored:bool,
    subject: usize,
    offset: usize,
}

impl Drop for Dialog {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Dialog {
    fn new(scope: Scope, target: Option<usize>, targets: Vec<usize>) -> Self {
        let mut dialog = Self::default();
        dialog.scope = scope;
        dialog.target = target;
        dialog.targets = targets;
        dialog
    }

    fn cancel(&mut self) {
        if let Some(progress) = self.progress.take() { progress.cancelled.store(true, Relaxed); }
    }

    fn running(&self, flag: &Arc<Progress>) -> bool {
        self.progress.as_ref().is_some_and(|active| Arc::ptr_eq(active, flag))
    }

    pub fn checking(&self) -> bool { self.progress.is_some() }

    pub fn counts(&self) -> Option<[usize; 3]> {
        let r = self.result.as_ref()?;
        Some([self.targets.len(), r.subjects.len(), r.checked])
    }

    fn reset(&mut self) {
        self.cancel();
        self.result = None;
        self.warning=None;
        self.stored=false;
        self.subject = 0;
        self.offset = 0;
    }
}

impl Desk {
    pub fn duplicate_dialog(&mut self, target: Option<usize>, w: &mut Window, cx: &mut Context<Self>) {
        if !self.lib.local { return; }
        let scope = if target.is_some() { Scope::Selected }
            else if self.browser.route == Route::Dashboard { Scope::Library } else { Scope::Listing };
        let targets = scope.targets(target, &self.browser, &self.lib);
        if targets.is_empty() { self.message("검사할 도서를 선택하세요.", cx); return; }
        let mut dialog = Dialog::new(scope, target, targets);
        dialog.roots = self.lib.connections().into_iter().map(|path| (path, true)).collect();
        if let Some(id)=target && let Some(result)=self.tracking.last.as_ref()
            && let Some(slot)=result.subjects.iter().position(|item|item.id==id) {
            dialog.subject=slot;
            dialog.result=Some(result.clone());
            dialog.roots.clone_from(&self.tracking.roots);
            dialog.stored=self.tracking.stored;
        }
        self.duplicates = Some(dialog);
        self.menu = Menu::Duplicates;
        self.focus.focus(w, cx);
        cx.notify();
    }

    pub fn check_duplicates(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.duplicates else { return };
        if dialog.targets.is_empty() || dialog.checking() || !dialog.roots.iter().any(|(_, on)| *on) { return; }
        dialog.reset();
        let roots = dialog.roots.iter().filter(|(_, on)| *on).map(|(p, _)| p.clone()).collect();
        let targets = dialog.targets.iter().filter_map(|&id| self.lib.path(id).map(|path| (id, path))).collect();
        let flag = Arc::new(Progress::default());
        dialog.progress = Some(flag.clone());
        let scanner = flag.clone();
        let tick = flag.clone();
        let task = cx.background_spawn(async move {scan::check(targets, roots, &scanner).map(Arc::new)});
        cx.spawn_in(w, async move |view, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(180)).await;
                let active = view.update(cx, |s, cx| {
                    if !s.duplicates.as_ref().is_some_and(|d| d.running(&tick)) { return false; }
                    cx.notify();
                    true
                });
                if !matches!(active, Ok(true)) { break; }
            }
        }).detach();
        cx.spawn_in(w, async move |view, cx| {
            let report = task.await;
            let _ = view.update(cx, |s, cx| {
                let Some(d) = &mut s.duplicates else { return };
                if s.menu != Menu::Duplicates || !d.running(&flag) { return; }
                d.progress = None;
                d.result=report.clone();
                let roots=d.roots.clone();
                if let Some(found)=report {s.apply_matches(found,roots,false);}
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub fn duplicate_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut body = col().w_full().flex_none().p(px(8.)).gap(px(10.));
        let Some(d) = &self.duplicates else { return body };
        let count = number(d.targets.len());
        if let Some(progress) = &d.progress {
            return body.child(label(crate::interface::translated!("{}권과 파일명을 비교하고 있습니다.", count), 14., 650., c.ink))
                .child(line(crate::interface::translated!("확인한 파일 {}개", number(progress.checked.load(Relaxed))), 13., 550., c.muted))
                .child(button(chip("X", "검사 취소", c), "cancel-duplicates", c, cx, |s, _, _| {
                    if let Some(d) = &mut s.duplicates { d.reset(); }
                }));
        }
        let selected = d.roots.iter().filter(|(_, on)| *on).count();
        let mut top = row().w_full().gap(px(8.)).child(line(
            crate::interface::translated!("대상 {}권  ·  비교할 폴더 {}개", count, number(selected)), 13., 660., c.ink
        )).child(grow());
        if d.result.is_some() {
            top = top.child(button(chip("Folders", "폴더 선택", c), "dup-settings", c, cx, |s, _, _| {
                if let Some(d) = &mut s.duplicates { d.reset(); }
            }));
        }
        if selected > 0 && !d.targets.is_empty() {
            let text = if d.result.is_some() { "다시 검사" } else { "검사 시작" };
            top = top.child(button(chip("FolderSearch", text, c), "check-duplicates", c, cx, Self::check_duplicates));
        }
        body = body.child(top).child(hairline(c.line));
        let Some(report) = &d.result else {
            let mut scopes = row().w_full().gap(px(5.));
            for (i, (scope, title)) in [(Scope::Selected, "선택한 도서"), (Scope::Listing, "현재 목록"),
                (Scope::Library, "전체 서재")].into_iter().enumerate() {
                if scope == Scope::Selected && d.target.is_none() || scope == Scope::Listing && self.browser.route == Route::Dashboard {
                    continue;
                }
                let active = scope == d.scope;
                let choice = center().flex_none().h(px(28.)).px(px(11.)).rounded(c.round(7.))
                    .when(active, |n| n.bg(rgb(c.tint))).child(label(title, 12., 580., if active { c.accent } else { c.muted }));
                scopes = scopes.child(button(choice, ("dup-scope", i), c, cx, move |s, _, cx| {
                    let Some(d) = s.duplicates.as_mut() else { return; };
                    if d.checking() || scope == d.scope { return; }
                    let targets = scope.targets(d.target, &s.browser, &s.lib);
                    if targets.is_empty() { s.message("검사할 도서를 선택하세요.", cx); return; }
                    d.reset();
                    d.scope = scope;
                    d.targets = targets;
                }));
            }
            body = body.child(scopes).child(label("비교할 라이브러리를 선택하세요.", 12.5, 620., c.ink))
                .child(line("선택한 폴더의 현재 파일명과 비교합니다. 본문을 읽거나 파일을 변경하지 않습니다.", 12., 520., c.muted))
                .child(line("숫자가 모두 같고 제목 유사도가 70% 이상인 다른 파일을 찾습니다.", 12., 520., c.muted));
            for (i, (path, on)) in d.roots.iter().enumerate() {
                let color = if *on { c.accent } else { c.muted };
                let node = row().w_full().flex_none().gap(px(9.)).rounded(px(6.)).p(px(7.))
                    .when(*on, |n| n.bg(rgb(c.tint)))
                    .child(icon(if *on { "Check" } else { "Square" }, 14., color))
                    .child(line(path.to_string_lossy().nfc().collect::<String>(), 12., 540., color));
                body = body.child(button(node, ("dup-root", i), c, cx, move |s, _, _| {
                    if let Some(d) = &mut s.duplicates && let Some((_, on)) = d.roots.get_mut(i) { *on = !*on; }
                }));
            }
            if self.lib.shared.is_some() {
                body=body.child(row().gap(px(6.)).child(button(chip("Database","저장 결과 열기",c),"dup-from-db",c,cx,Self::load_matches))
                    .child(button(outline(c).child(label("저장 결과 비우기",12.,590.,c.ink)),"dup-clear",c,cx,|s,w,cx|s.pop(Menu::ClearDuplicates,w,cx))));
            }
            if let Some(text)=d.warning.as_ref() {body=body.child(line(text.clone(),12.,560.,c.gold));}
            return body;
        };
        let n = report.subjects.len();
        if self.lib.shared.is_some() {
            let mut actions=row().w_full().gap(px(8.));
            if d.stored {
                actions=actions.child(line("저장한 결과 · 현재 연결된 파일만 표시",11.5,600.,c.muted));
            } else if report.unavailable==0 && !report.verified.is_empty() && d.roots.iter().all(|v|v.1) {
                actions=actions.child(button(chip("Database","결과 저장",c),"dup-persist",c,cx,Self::save_matches));
            }
            body=body.child(actions.child(grow()).child(button(chip("X","검사 해제",c),"dup-off",c,cx,Self::stop_matching)));
        }
        body = body.child(line(crate::interface::translated!("파일 {}개 확인  ·  후보가 있는 도서 {}권  ·  파일명 기준 추정치",
            number(report.checked), number(n)), 12., 550., c.muted));
        if report.unavailable > 0 || report.skipped > 0 {
            body = body.child(line(crate::interface::translated!("접근하지 못한 항목 {}개  ·  비교에서 제외된 도서 {}권",
                number(report.unavailable), number(report.skipped)), 12., 570., c.gold));
        }
        let Some(item) = report.subjects.get(d.subject) else {
            return body.child(label("확인한 파일에서 중복 후보를 찾지 못했습니다.", 13., 640., c.ink));
        };
        let step = |next: bool| move |s: &mut Self, _: &mut Window, _: &mut Context<Self>| {
            if let Some(d) = &mut s.duplicates {
                d.subject = (d.subject + if next { 1 } else { n - 1 }) % n;
                d.offset = 0;
            }
        };
        let mut header = row().w_full().gap(px(7.))
            .child(label(crate::interface::translated!("기준 도서  {} / {}", number(d.subject + 1), number(n)), 13., 640., c.ink))
            .child(grow());
        if n > 1 {
            header = header.child(button(chip("ChevronLeft", "이전 도서", c), "dup-prev", c, cx, step(false)))
                .child(button(chip("ChevronRight", "다음 도서", c), "dup-next", c, cx, step(true)));
        }
        body = body.child(header);
        if let Some(path) = self.lib.path(item.id) {
            body = body.child(self.comparison_file(0, &path, item.size, None, cx));
        }
        let total = report.matches(item).count();
        let end = (d.offset + PAGE).min(total);
        let mut nav = row().w_full().gap(px(7.))
            .child(label(crate::interface::translated!("중복 후보  {}–{} / {}", number(d.offset + 1), number(end), number(total)), 13., 650., c.ink))
            .child(grow());
        if d.offset > 0 {
            nav = nav.child(button(chip("ChevronLeft", "이전 후보", c), "dup-before", c, cx, |s, _, _| {
                if let Some(d) = &mut s.duplicates { d.offset = d.offset.saturating_sub(PAGE); }
            }));
        }
        if end < total {
            nav = nav.child(button(chip("ChevronRight", "다음 후보", c), "dup-after", c, cx, move |s, _, _| {
                if let Some(d) = &mut s.duplicates { d.offset = end; }
            }));
        }
        body = body.child(nav);
        for (i, (file, score)) in report.matches(item).skip(d.offset).take(PAGE).enumerate() {
            body = body.child(self.comparison_file(i + 1, &file.path, file.size, Some(score), cx));
        }
        body
    }

    fn comparison_file(&self, slot: usize, path: &Path, size: u64, score: Option<u16>, cx: &Context<Self>) -> Div {
        let c = self.c;
        let name = path.file_name().unwrap_or_default().to_string_lossy().nfc().collect::<String>();
        let parent = path.parent().unwrap_or(path);
        let root = self.lib.roots.iter().map(|&i| &self.lib.folders[i].path)
            .filter(|root| parent.starts_with(root)).max_by_key(|root| root.as_os_str().len());
        let relative = root.and_then(|root| root.parent()).and_then(|base| parent.strip_prefix(base).ok())
            .unwrap_or(parent);
        let mut dir = relative.to_string_lossy().nfc().collect::<String>();
        if dir.chars().count() > 26 {
            let tail = dir.chars().count() - 23;
            dir = format!("…{}", dir.chars().skip(tail).collect::<String>());
        }
        let info = if let Some(score) = score {
            format!("{:.1}%  ·  {}", score as f32 / 10., bytes(size))
        } else { bytes(size) };
        let reveal = path.to_owned();
        let copy = path.to_string_lossy().into_owned();
        row().w_full().flex_none().gap(px(7.)).rounded(px(7.)).p(px(9.)).bg(rgb(c.soft))
            .child(col().flex_1().gap(px(2.)).child(line(name, 13., 630., c.ink)).child(line(dir, 11., 510., c.muted)))
            .child(label(info, 11.5, 620., c.accent))
            .child(button(chip("FolderOpen", "위치", c), ("dup-folder", slot), c, cx,
                move |s, w, cx| s.reveal_book(reveal.clone(), w, cx)))
            .child(button(square("Copy", c), ("dup-copy", slot), c, cx, move |s, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                s.message("파일 경로를 복사했습니다.", cx);
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::{Browser, Entry, Library, Scope};

    #[test]
    fn scopes_keep_selection_list_and_registered_library_distinct() {
        let mut lib = Library::default();
        lib.books.resize_with(5, Default::default);
        let mut b = Browser { entries: vec![Entry::Book(2), Entry::Book(1), Entry::Book(4), Entry::Book(2)],
            ..Browser::default() };
        b.selection.choose(0, false, false, &b.entries, &lib);
        b.selection.choose(1, false, true, &b.entries, &lib);
        assert_eq!(Scope::Selected.targets(Some(1), &b, &lib), [2, 1]);
        assert_eq!(Scope::Selected.targets(Some(4), &b, &lib), [4]);
        assert_eq!(Scope::Listing.targets(None, &b, &lib), [2, 1, 4]);
        assert_eq!(Scope::Library.targets(None, &b, &lib), [0, 1, 2, 3, 4]);
    }
}
