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

#[derive(Default)]
struct Found {
    paths: Vec<PathBuf>,
    warning: Option<&'static str>,
    limited: bool,
    hint: bool,
}

impl Found {
    fn merge(info: Result<Vec<PathBuf>>, content: Result<(Vec<PathBuf>,bool)>) -> Self {
        let warning = match (info.is_err(), content.is_err()) {
            (true,true) => Some("파일 정보와 내용 검색에 실패했습니다."),
            (true,false) => Some("파일 정보 검색에 실패했습니다."),
            (false,true) => Some("내용 색인을 읽을 수 없습니다."),
            _ => None,
        };
        let (text, empty) = content.unwrap_or_default();
        let mut paths = Vec::new();
        let mut seen = HashSet::new();
        let mut limited = false;
        for path in info.unwrap_or_default().into_iter().chain(text) {
            if !seen.insert(snapshot::key(&path)) { continue; }
            if paths.len() == LIMIT { limited = true; break; }
            paths.push(path);
        }
        Self { paths, warning, limited, hint: empty }
    }
}

pub struct ResultSet {
    query: String,
    target: Target,
    pub ids: Vec<usize>,
    pub warning: Option<&'static str>,
    pub limited: bool,
    pub hint: bool,
}

impl ResultSet {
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
        let limited = found.limited || ids.len() > LIMIT;
        ids.truncate(LIMIT);
        let hint = request.target != Target::Metadata && (found.hint || ids.is_empty());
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
    serial: u64,
    pub restore_selection: bool,
    pub index: panel::Index,
    pub tags: tags::Panel,
    pub option: Option<usize>,
    pub history: Option<usize>,
    pub draft: Option<SharedString>,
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
    pub fn recall_query(&mut self, down: bool, w: &mut Window, cx: &mut Context<Self>) {
        let terms = &self.lib.searches;
        if terms.is_empty() { return; }
        if self.find.draft.is_none() { self.find.draft = Some(self.search.read(cx).content.clone()); }
        let index = match (self.find.history,down) {
            (None,true) => Some(0),
            (None,false) => Some(terms.len()-1),
            (Some(i),true) => (i+1 < terms.len()).then_some(i+1),
            (Some(i),false) => i.checked_sub(1),
        };
        self.find.history = index;
        let text = index.and_then(|i|terms.get(i).map(String::as_str)).or(self.find.draft.as_deref()).unwrap_or("");
        self.menu = Menu::Search;
        self.search.update(cx, |t,cx| t.replace_selection(text,w,cx));
        cx.notify();
    }

    pub fn search_option(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let modes = [Target::Metadata,Target::Content,Target::All];
        let (selected, count) = match self.menu {
            Menu::Scope => (usize::from(!self.browser.global_search),2),
            Menu::Target => (modes.iter().position(|m|*m==self.browser.target).unwrap_or(0),3),
            _ => return false,
        };
        let i = self.find.option.unwrap_or(selected).min(count-1);
        match key {
            "up" | "left" => self.find.option = Some((i+count-1)%count),
            "down" | "right" => self.find.option = Some((i+1)%count),
            "home" => self.find.option = Some(0),
            "end" => self.find.option = Some(count-1),
            "enter" | "space" => {
                if self.menu == Menu::Scope { self.browser.global_search = i == 0; }
                else { self.browser.target = modes[i]; }
                self.find.invalidate(&mut self.browser);
                self.refresh(w,cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    pub fn drive_search(&mut self, cx: &mut Context<Self>) {
        let placeholder = if !self.browser.can_search_all() { "목록 내 검색" }
            else if !self.browser.global_search || !self.lib.local { "제목, 파일명, 작가, 출판사 검색" }
            else {
                match self.browser.target {
                    Target::Metadata => "제목, 파일명, 작가, 출판사 검색",
                    Target::Content => "본문 단어 검색",
                    Target::All => "파일 정보와 본문 검색",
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
                Err(_) => Found { warning: Some("서재 연결을 확인하고 다시 검색하세요."), ..Default::default() },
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

    pub fn search_badges(&self, mut row: Stateful<Div>, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        if self.browser.needs_results(&self.lib) {
            return row.child(label("검색 중…",12.,600.,c.accent));
        }
        if let Some(found) = &self.browser.matches && self.browser.indexed_search(&self.lib) {
            row = row.child(label(format!("{} · {}건",found.target.label(),number(found.ids.len())),12.,610.,c.muted));
            if let Some(warning) = found.warning { row = row.child(label(warning,12.,610.,c.gold)); }
            if found.limited { row = row.child(label("최대 3,000건 표시",12.,600.,c.muted)); }
            if found.hint || (found.warning.is_some() && found.target != Target::Metadata) {
                row = row.child(button(chip("Database","내용 색인 확인",c).h(px(24.)), "open-index-hint",c,cx,Self::open_index));
            }
        }
        row
    }
}
