//! Manual, read-only verification of indexed paths and byte counts.
use super::*;
use scan::{Counts, Finding, Progress, Report, State, Targets};
use std::sync::{Arc, atomic::Ordering::Relaxed};
use unicode_normalization::UnicodeNormalization;

mod scan;

pub fn verify(lib: &Library) -> anyhow::Result<serde_json::Value> {
    let report = Targets::new(lib).run(&Progress::default())
        .ok_or_else(|| anyhow::anyhow!("파일 연결 검사가 취소되었습니다."))?;
    Ok(serde_json::to_value(report)?)
}

const PAGE: usize = 4;
pub const TABS: [&str; 5] = ["경로 미확인", "다른 서재 후보", "크기 변경", "확인 불가", "표기 차이"];

#[derive(Default)]
pub struct Dialog {
    active: Option<Arc<Progress>>,
    tab: usize,
    offset: usize,
}

pub struct Results {
    pub counts: Counts,
    items: [Vec<Finding>; TABS.len()],
}

impl Results {
    fn new(report: Report) -> Self {
        let mut items: [Vec<Finding>; TABS.len()] = Default::default();
        for item in report.findings {
            match item.state {
                State::Missing | State::MissingFolder => items[usize::from(item.candidate.is_some())].push(item),
                State::Changed => items[2].push(item),
                State::Unavailable | State::Unrecorded => items[3].push(item),
                State::Matched => {}
            }
            if item.normalized { items[4].push(item); }
        }
        Self { counts: report.counts, items }
    }

    pub fn books(&self, tab: usize) -> impl Iterator<Item = usize> + '_ {
        let mut seen = HashSet::new();
        self.items[tab].iter().map(|i| i.candidate.unwrap_or(i.id)).filter(move |id| seen.insert(*id))
    }

    pub fn candidate(&self, id: usize) -> Option<usize> {
        let index = self.items[1].binary_search_by_key(&id, |item| item.id).ok()?;
        self.items[1][index].candidate
    }
}

impl Dialog {
    fn running(&self, flag: &Arc<Progress>) -> bool {
        self.active.as_ref().is_some_and(|a| Arc::ptr_eq(a, flag))
    }

    pub fn checking(&self) -> bool { self.active.is_some() }
    pub fn cancel(&mut self) {
        if let Some(flag) = self.active.take() { flag.cancelled.store(true, Relaxed); }
    }
}

impl Drop for Dialog {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Desk {
    pub fn check_files(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.lib.local || self.menu != Menu::FileCheck || self.file_check.checking() { return; }
        let targets = Targets::new(&self.lib);
        let progress = Arc::new(Progress::default());
        self.file_check.active = Some(progress.clone());
        let tick = progress.clone();
        let worker = progress.clone();
        let task = cx.background_spawn(async move { targets.run(&worker) });
        cx.spawn_in(w, async move |view, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(250)).await;
                let running = view.update(cx, |s, cx| {
                    if !s.file_check.running(&tick) { return false; }
                    cx.notify();
                    true
                });
                if !matches!(running, Ok(true)) { break; }
            }
        }).detach();
        cx.spawn_in(w, async move |view, cx| {
            let Some(report) = task.await else { return };
            let _ = view.update_in(cx, |s, w, cx| {
                if s.menu == Menu::FileCheck && s.file_check.running(&progress) {
                    let results = Results::new(report);
                    s.file_check.active = None;
                    s.file_check.tab = results.items.iter().position(|v| !v.is_empty()).unwrap_or(0);
                    s.file_check.offset = 0;
                    s.lib.checked = Some(results);
                    if matches!(s.browser.route, Route::Checked(_)) {
                        s.refresh(w, cx);
                        s.menu = Menu::FileCheck;
                    }
                    cx.notify();
                }
            });
        }).detach();
        cx.notify();
    }

    pub fn file_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let total = self.lib.registered().len();
        let mut body = col().w_full().p(px(8.)).gap(px(10.)).flex_none();
        let d = &self.file_check;
        if !d.checking() && self.lib.checked.is_none() {
            return body.child(label(crate::interface::translated!("현재 서재에 등록된 {}권의 경로와 크기를 확인합니다.", number(total)), 14., 650., c.ink))
                .child(line("내용을 읽거나 원본과 서재를 수정하지 않습니다. 같은 크기라도 내용은 다를 수 있습니다.", 12., 520., c.muted))
                .child(line("외장 드라이브나 NAS를 연결하세요. 서재가 크면 몇 분 정도 걸릴 수 있습니다.", 12., 520., c.muted))
                .child(row().child(grow()).child(button(chip("FolderSearch", "검사 시작", c), "check-files", c, cx, Self::check_files)));
        };
        if let Some(progress) = &d.active {
            let done = progress.checked.load(Relaxed);
            let percent = (done * 100 / total.max(1)).min(100) as u8;
            let status = if done == total { "다른 서재에서 후보 확인 중" } else { "등록 경로 확인 중" };
            return body.child(row().w_full()
                .child(label(status, 14., 650., c.ink)).child(grow())
                .child(label(crate::interface::translated!("{} / {}권", number(done), number(total)), 13., 600., c.muted)))
                .child(percentage(percent, 595., 5., c.accent, (c.line << 8) | 255))
                .child(row().child(grow()).child(button(chip("X", "검사 취소", c), "cancel-files", c, cx,
                    |s, _, _| s.file_check.cancel())));
        }
        let Some(results) = &self.lib.checked else { return body };
        let stats = crate::interface::translated!("최근 검사 {}권  ·  크기 일치 {}권  ·  등록 경로에 없음 {}권",
            number(results.counts.total), number(results.counts.matched), number(results.counts.missing));
        body = body.child(row().w_full().gap(px(7.)).child(line(stats, 13., 660., c.ink)).child(grow())
            .child(button(chip("FolderSearch", "다시 검사", c), "recheck-files", c, cx, Self::check_files)));
        let items = &results.items[d.tab];
        if items.is_empty() {
            return body.child(line("등록 경로에서 모든 파일을 찾았으며 크기가 일치합니다.", 13., 560., c.muted));
        }
        let mut filters = row().w_full().flex_wrap().gap(px(4.));
        for (ix, entries) in results.items.iter().enumerate().filter(|(_, e)| !e.is_empty()) {
            let selected = ix == d.tab;
            let tag = format!("{} {}", TABS[ix], number(entries.len()));
            let node = label(tag, 12., 610., if selected { c.accent } else { c.muted })
                .flex_none().rounded(px(6.)).px(px(8.)).py(px(6.)).bg(rgb(if selected { c.tint } else { c.soft }));
            filters = filters.child(button(node, ("files-tab", ix), c, cx, move |s, _, _| {
                s.file_check.tab = ix;
                s.file_check.offset = 0;
            }));
        }
        let caption = [
            "먼저 저장소 연결과 폴더 이동 여부를 확인하세요. ‘경로 복사’는 등록 위치를 복사합니다.",
            "다른 서재에 상대 경로와 크기가 같은 파일이 한 개 있습니다. 내용을 확인한 뒤 이용하세요.",
            "등록한 시점과 현재 파일의 크기가 다릅니다. 내용이 바뀌었는지 확인하세요.",
            "권한, 연결 상태, 파일 종류 또는 등록 크기를 확인할 수 없는 항목입니다.",
            "유니코드 표기만 다른 항목입니다. 원래 독서 기록을 유지하며 열 수 있습니다.",
        ][d.tab];
        body = body.child(filters).child(line(caption, 12., 510., c.muted)).child(hairline(c.line));
        let end = (d.offset + PAGE).min(items.len());
        for &item in &items[d.offset..end] {
            body = body.child(self.file_finding(item, cx));
        }
        let mut nav = row().w_full().gap(px(8.)).child(label(
            crate::interface::translated!("{}–{} / {}권", number(d.offset + 1), number(end), number(items.len())), 12., 600., c.muted
        )).child(grow()).child(button(chip("LibraryBig", "목록에서 검색", c), "files-browse", c, cx, Self::browse_check));
        if d.offset > 0 {
            nav = nav.child(button(chip("ChevronLeft", "이전", c), "files-prev", c, cx, |s, _, _| {
                s.file_check.offset = s.file_check.offset.saturating_sub(PAGE);
            }));
        }
        if end < items.len() {
            nav = nav.child(button(chip("ChevronRight", "다음", c), "files-next", c, cx, move |s, _, _| {
                s.file_check.offset = end;
            }));
        }
        body.child(nav)
    }

    pub fn browse_check(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.lib.checked.is_some() {
            self.go(Route::Checked(self.file_check.tab), w, cx);
        }
    }

    fn file_finding(&self, item: Finding, cx: &Context<Self>) -> Div {
        let c = self.c;
        let id = item.id;
        let book = &self.lib.books[id];
        let Some(path) = self.lib.path(id) else { return row() };
        let filename = path.file_name().unwrap_or_default().to_string_lossy().nfc().collect::<String>();
        let status = match item.state {
            State::MissingFolder => "폴더 없음".into(),
            State::Missing => "파일 없음".into(),
            State::Changed => crate::interface::translated!("{} → {} 바이트", book.size, item.size),
            State::Unrecorded => "등록 크기 없음".into(),
            State::Unavailable => "접근 불가".into(),
            State::Matched => "표기 차이".into(),
        };
        let root_name = |id: usize| {
            let mut index = self.lib.books[id].folder;
            while let Some(parent) = self.lib.folders[index].parent { index = parent; }
            self.lib.folders[index].name.as_str()
        };
        let info = if let Some(candidate) = item.candidate {
            format!("{}  ·  {} → {}  ·  {}", status, root_name(id), root_name(candidate), bytes(book.size))
        } else if self.lib.folders[book.folder].parent.is_none() {
            format!("{status}  ·  {}", root_name(id))
        } else {
            format!("{status}  ·  {}  ·  {}", root_name(id), self.lib.folders[book.folder].name)
        };
        let original = path.to_string_lossy().into_owned();
        let target = item.candidate.unwrap_or(id);
        let action = if item.candidate.is_some() { "후보 보기" } else { "서재에서 보기" };
        row().w_full().flex_none().gap(px(7.)).rounded(px(7.)).p(px(9.)).bg(rgb(c.soft))
            .child(col().flex_1().min_w_0().gap(px(2.)).child(line(filename, 13., 630., c.ink))
                .child(line(info, 11., 510., c.muted)))
            .child(button(chip("Copy", "경로 복사", c), ("files-path", id), c, cx, move |s, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(original.clone()));
                s.message("등록 경로를 복사했습니다.", cx);
            }))
            .child(button(chip("FolderOpen", action, c), ("files-open", id), c, cx,
                move |s, w, cx| s.show_book_folder(target, w, cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::{Browser, Entry, Library, Results, Progress, Targets, Route};
    use std::fs;

    #[test]
    fn candidate_view_keeps_search_within_the_results_and_uses_the_live_book() {
        let temp = tempfile::tempdir().unwrap();
        let roots: Vec<_> = ["a", "b", "c"].map(|name| temp.path().join(name)).into();
        for root in &roots {
            fs::create_dir(root).unwrap();
            fs::write(root.join("구름 1권.txt"), "abcd").unwrap();
        }
        fs::write(roots[0].join("구름 2권.txt"), "abcd").unwrap();
        let mut lib = Library::local(roots.clone()).unwrap();
        let book = |i: usize| lib.lookup(&roots[i].canonicalize().unwrap().join("구름 1권.txt")).unwrap();
        let (first, second, present) = (book(0), book(1), book(2));
        for folder in &roots[..2] { fs::remove_file(folder.join("구름 1권.txt")).unwrap(); }
        let results = Results::new(Targets::new(&lib).run(&Progress::default()).unwrap());
        assert_eq!(results.candidate(first), Some(present));
        assert_eq!(results.candidate(second), Some(present));
        assert_eq!(results.candidate(present), None);
        assert_eq!(results.counts.candidate, 2);
        lib.checked = Some(results);
        let mut browser = Browser::default();
        browser.visit(Route::Checked(1), &lib, false);
        assert_eq!(browser.entries, [Entry::Book(present)]);
        browser.global_search = true;
        browser.query = "구름".to_string();
        browser.rebuild(&lib);
        assert_eq!(browser.entries, [Entry::Book(present)]);
        browser.query = "2권".to_string();
        browser.rebuild(&lib);
        assert!(browser.entries.is_empty());
    }
}
