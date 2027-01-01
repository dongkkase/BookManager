//! Catalog queries keep the submitted phrase and the editable input independent.
use super::*;
use anyhow::{Context as _, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

mod database;
#[cfg(test)]
mod tests;
mod extract;
mod update;
mod panel;
pub mod tags;
mod tag_panel;
pub use extract::serve;
pub use update::Action;

pub const LIMIT: usize = 3000;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Target { #[default] Metadata, Content, All }

impl Target {
    pub fn label(self) -> &'static str {
        match self { Self::Metadata => "파일 정보", Self::Content => "내용", Self::All => "전체" }
    }
}

#[derive(Clone)]
pub struct Source {
    shared: Option<shared::Shared>,
    snapshot: Option<PathBuf>,
    index: PathBuf,
    roots: Vec<PathBuf>,
}

impl Source {
    fn new(lib: &Library) -> Result<Self> {
        let shared = lib.shared.clone();
        let index = if let Some(link) = &shared { link.content_path()? }
            else { profile::root().join("content_index/content.db") };
        let roots = lib.roots.iter().map(|&id| lib.folders[id].path.clone()).collect();
        Ok(Self { shared, snapshot: lib.snapshot.as_ref().map(|s| s.root.clone()), index, roots })
    }

    fn catalog_db(&self) -> Result<Connection> {
        if let Some(link) = &self.shared { return link.read(); }
        snapshot::open(self.snapshot.as_ref().context("별도 서재입니다.")?)
    }

    fn search(&self, query: &str, target: Target) -> Found {
        std::thread::scope(|scope| {
            let body = (target != Target::Metadata).then(|| scope.spawn(|| self.body(query)));
            let meta = if target == Target::Content || self.snapshot.is_none() { Ok(Vec::new()) }
                else { self.metadata(query) };
            let body = body.map(|v| v.join().unwrap_or_else(|_| Err(anyhow::anyhow!("내용 검색 중단"))))
                .unwrap_or(Ok((Vec::new(),false)));
            Found::merge(meta,body)
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SearchFailure { Metadata, Content, Both, Library }

impl SearchFailure {
    fn detail(self) -> &'static str {
        match self {
            Self::Metadata => "파일 정보 검색에 실패했습니다.",
            Self::Content => "내용 검색에 실패했습니다.",
            Self::Both => "파일 정보와 내용 검색에 실패했습니다.",
            Self::Library => "서재 연결을 확인하고 다시 검색하세요.",
        }
    }

    fn caption(self, target: Target) -> &'static str {
        if target == Target::All && matches!(self, Self::Metadata | Self::Content) {
            self.detail()
        } else {
            "서재를 검색할 수 없습니다."
        }
    }
}

#[derive(Default)]
struct Found {
    paths: Vec<PathBuf>,
    warning: Option<SearchFailure>,
    limited: bool,
    content_empty: Option<bool>,
}

impl Found {
    fn merge(info: Result<Vec<PathBuf>>, content: Result<(Vec<PathBuf>,bool)>) -> Self {
        let warning = match (info.is_err(), content.is_err()) {
            (true,true) => Some(SearchFailure::Both),
            (true,false) => Some(SearchFailure::Metadata),
            (false,true) => Some(SearchFailure::Content),
            _ => None,
        };
        let content_empty = content.as_ref().ok().map(|(_, empty)| *empty);
        let (text, _) = content.unwrap_or_default();
        let mut paths = Vec::new();
        let mut seen = HashSet::new();
        let mut limited = false;
        for path in info.unwrap_or_default().into_iter().chain(text) {
            if !seen.insert(snapshot::key(&path)) { continue; }
            if paths.len() == LIMIT { limited = true; break; }
            paths.push(path);
        }
        Self { paths, warning, limited, content_empty }
    }
}

pub struct ResultSet {
    query: String,
    target: Target,
    pub ids: Vec<usize>,
    warning: Option<SearchFailure>,
    pub limited: bool,
    pub hint: bool,
}

impl ResultSet {
    pub(crate) fn warning(&self) -> Option<&'static str> {
        self.warning.map(|failure| failure.caption(self.target))
    }

    fn new(found: Found, lib: &Library, request: Request) -> Self {
        let mut ids = Vec::new();
        if lib.snapshot.is_none() && request.target == Target::All {
            let query = request.query.nfc().collect::<String>().to_lowercase();
            ids.extend(lib.registered().iter().enumerate().filter_map(|(i,b)| b.matches(&query).then_some(i)).take(LIMIT+1));
        }
        let mut used = ids.iter().copied().collect::<HashSet<_>>();
        for id in lib.resolve_many(&found.paths) {
            if used.insert(id) { ids.push(id); }
            if ids.len() > LIMIT { break; }
        }
        let limited = found.limited || ids.len() >= LIMIT;
        ids.truncate(LIMIT);
        let hint = request.target != Target::Metadata && found.content_empty.is_some_and(|empty| empty || ids.is_empty());
        Self { query: request.query, target: request.target, ids, warning:found.warning, limited, hint }
    }
}

impl Library {
    // A flat directory with thousands of results must be visited at most once.
    pub fn resolve_many(&self, paths: &[PathBuf]) -> Vec<usize> {
        if paths.len() < 24 { return paths.iter().filter_map(|p| self.lookup(p)).collect(); }
        let mut folders = HashMap::new();
        let mut matches = vec![None; paths.len()];
        for (i,path) in paths.iter().enumerate() {
            let Some(folder) = path.parent().and_then(|p| self.directory(p)) else { continue; };
            let Some(name) = path.file_name() else { continue; };
            folders.entry(folder).or_insert_with(HashMap::new).insert(snapshot::key(Path::new(name)), i);
        }
        for (folder,mut names) in folders {
            for &id in &self.folders[folder].direct {
                let Some(file) = self.books[id].file.as_deref().and_then(Path::file_name) else { continue; };
                if let Some(i) = names.remove(&snapshot::key(Path::new(file))) { matches[i] = Some(id); }
                if names.is_empty() { break; }
            }
        }
        matches.into_iter().flatten().collect()
    }
}

impl Browser {
    pub fn full_search(&self) -> bool {
        self.global_search && self.can_search_all() && !self.query.is_empty()
    }
    pub fn indexed_search(&self, lib: &Library) -> bool {
        self.full_search() && lib.local && (self.target != Target::Metadata ||
            (lib.snapshot.is_some() && !self.query.split_whitespace().any(|t| t.chars().all(|c| library::INITIALS.contains(c)))))
    }
    pub fn needs_results(&self, lib: &Library) -> bool {
        self.indexed_search(lib) && self.matches.as_ref().is_none_or(|r| r.query != self.query || r.target != self.target)
    }
}

#[derive(Clone,PartialEq,Eq)]
struct Request {
    query: String,
    target: Target,
    generation: usize,
    serial: u64,
}

#[derive(Default)]
pub struct Search {
    running: Option<Request>,
    pub(crate) retry_return: Option<FocusHandle>,
    serial: u64,
    pub restore_selection: bool,
    pub index: panel::Index,
    pub tags: tags::Panel,
    pub query_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
}

impl Search {
    pub fn invalidate(&mut self, b: &mut Browser) {
        self.serial = self.serial.wrapping_add(1);
        self.running = None;
        self.restore_selection = false;
        b.matches = None;
    }
}

impl Desk {
    pub fn drive_search(&mut self, cx: &mut Context<Self>) {
        let placeholder = if self.browser.route == crate::Route::Recent { "최근 읽은 항목 검색" }
            else if !self.browser.can_search_all() { "이 목록에서 검색" }
            else if !self.browser.global_search || !self.lib.local || self.lib.roots.is_empty() { "제목, 파일명, 작가, 출판사 검색" }
            else {
                match self.browser.target {
                    Target::Metadata => "제목, 파일명, 작가, 출판사 검색",
                    Target::Content => "EPUB, PDF, TXT 내용 검색",
                    Target::All => "파일 정보와 내용에서 검색...",
                }
            };
        if self.search.read(cx).placeholder.as_ref() != placeholder {
            self.search.update(cx, |t,cx| { t.placeholder = placeholder.into(); cx.notify(); });
        }
        if !self.browser.needs_results(&self.lib) || self.pending {
            self.find.running = None;
            return;
        }
        let request = Request { query: self.browser.query.clone(), target: self.browser.target,
            generation:self.generation, serial:self.find.serial };
        if self.find.running.as_ref() == Some(&request) { return; }
        self.find.running = Some(request.clone());
        let source = Source::new(&self.lib);
        let job = request.clone();
        let task = cx.background_spawn(async move {
            match source {
                Ok(source) => source.search(&job.query, job.target),
                Err(_) => Found { warning: Some(SearchFailure::Library), ..Default::default() },
            }
        });
        cx.spawn(async move |desk,cx| {
            let found = task.await;
            let _ = desk.update(cx, |s,cx| {
                if s.find.running.as_ref() != Some(&request) || s.generation != request.generation
                    || s.browser.query != request.query || s.browser.target != request.target
                    || !s.browser.needs_results(&s.lib) { return; }
                s.find.running = None;
                s.browser.matches = Some(ResultSet::new(found,&s.lib,request));
                s.browser.rebuild(&s.lib);
                if std::mem::take(&mut s.find.restore_selection) {
                    s.restore_search_selection();
                }
                cx.notify();
            });
        }).detach();
    }

    pub(crate) fn search_result(&self) -> Option<&ResultSet> {
        self.browser.matches.as_ref().filter(|_| {
            self.browser.indexed_search(&self.lib) && !self.browser.needs_results(&self.lib)
        })
    }

    pub(crate) fn index_hint(&self, w: &Window) -> Option<Anchored> {
        if !self.work.folder() || !self.search_result()?.hint { return None; }
        let bounds = self.find.query_bounds.get()?;
        let c = self.c;
        let arrow = canvas(|_,_,_| (), move |bubble,_,w,_| {
            let x = bubble.right() - px(14.);
            let left = point(x - px(6.), bubble.top() + px(1.));
            let top = point(x, bubble.top() - px(5.));
            let right = point(x + px(6.), bubble.top() + px(1.));
            let mut path = PathBuilder::fill();
            path.move_to(left);
            path.line_to(top);
            path.line_to(right);
            path.close();
            if let Ok(path) = path.build() { w.paint_path(path, rgb(c.bg)); }
            let mut edge = PathBuilder::stroke(px(1.));
            edge.move_to(left);
            edge.line_to(top);
            edge.line_to(right);
            if let Ok(edge) = edge.build() { w.paint_path(edge, rgb(c.line)); }
        }).absolute().inset_0().size_full();
        let text = interface::tr("내용 검색을 사용하려면 먼저 인덱스 데이터를 수집해 주세요.");
        let face = Lettering::workspace(11., 500., c.gold);
        let width = (self.width - 46.).clamp(1., 258.).min(f32::from(face.shape(text, w).width));
        let note = div().relative().w(px(width + 22.)).px(px(10.)).py(px(8.))
            .bg(rgb(c.bg)).border_1().border_color(rgb(c.line)).rounded(px(5.))
            .shadow(shadow(0x00000073, 6., 8.))
            .child(shaped_paragraph(face.normal_lines(text, px(width), None, w), width, leading(face.size, 1.45)))
            .child(arrow);
        let below = 8. - (f32::from(bounds.size.height) - footer_hit().max(28.)) * 0.5;
        Some(anchored().anchor(Anchor::TopRight).attach(bounds, Anchor::BottomRight)
            .offset(point(px(-7.), px(below))).snap_to_window_with_margin(self.popup_margin(12.)).child(note))
    }

    pub(crate) fn search_notice_height(&self) -> f32 {
        let Some(found) = self.search_result() else { return 0.; };
        if found.warning.is_some() {
            10. + footer_hit()
        } else if found.limited {
            10. + (interface::size(12.) * 1.44).round().max(15.)
        } else { 0. }
    }

    pub(crate) fn search_notice(&self, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let mut row = row().flex_none().w_full().h(px(self.search_notice_height())).px(self.browse_padding()).gap(px(8.))
            .bg(rgba((c.gold << 8) | 20)).child(icon("AlertCircle", 15., c.gold).flex_none())
            .id("search-notice").overflow_x_scroll();
        let Some(found) = self.search_result() else { return row; };
        if let Some(problem) = found.warning {
            let text = problem.caption(found.target);
            let caption = label(text, 12., 500., c.gold).flex_none().id("search-warning");
            row = row.child(if text == problem.detail() { caption } else { title_hint(caption, problem.detail(), c) });
        }
        if found.limited {
            row = row.child(label(format!("{} {} · {}", interface::tr("표시된 검색 결과"), number(found.ids.len()),
                interface::tr("검색 결과는 최대 3,000개까지 표시합니다")), 12., 500., c.gold).flex_none());
        }
        if found.warning.is_some() {
            row = row.child(click(center().flex_none().px(px(8.)).rounded(px(7.)).bg(rgb(c.accent)).h(px(footer_hit()))
                .child(label("새로고침", 12., 620., c.button)), "retry-search", cx, |s,w,cx| {
                    s.find.invalidate(&mut s.browser);
                    s.refresh(w, cx);
                    // The button disappears while searching. Resume Tab at
                    // this position even if the retry fails again.
                    let position = cx.focus_handle().tab_stop(true);
                    position.focus(w, cx);
                    s.find.retry_return = Some(position);
                }));
        }
        row
    }
}
