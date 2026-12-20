//! The same version-1, contentless FTS5 tables as the desktop catalog.
use super::{Source, LIMIT, extract};
use crate::{import::identity, profile};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params_from_iter};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};
use unicode_normalization::UnicodeNormalization;

const SCHEMA: &str = "
    CREATE TABLE content_index_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
    INSERT INTO content_index_meta VALUES ('schema_version', '1');
    CREATE TABLE documents (
        document_id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, library_path TEXT NOT NULL,
        size INTEGER NOT NULL DEFAULT 0, mtime REAL NOT NULL DEFAULT 0, ext TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL DEFAULT 'pending', error TEXT NOT NULL DEFAULT '', token_count INTEGER NOT NULL DEFAULT 0,
        indexed_at TEXT NOT NULL DEFAULT '', extractor_version INTEGER NOT NULL DEFAULT 1
    );
    CREATE INDEX documents_library_status_idx ON documents(library_path, status);
    CREATE VIRTUAL TABLE document_terms_fts USING fts5(tokens, content='', contentless_delete=1, detail=none, tokenize='unicode61');";

const COLUMNS: &str = "path title series series_group volume number writer creators penciller inker colorist letterer cover_artist editor publisher imprint genre isbn format summary characters teams locations story_arc tags notes web album album_artist composer codec container";

#[derive(Default, Debug)]
pub struct Status {
    pub bytes: u64,
    pub total: usize,
    pub searchable: usize,
    pub tokens: u64,
    pub kinds: BTreeMap<String, usize>,
    pub formats: BTreeMap<String, usize>,
    pub last: String,
}

impl Status {
    pub fn count(&self, states: &[&str]) -> usize {
        states.iter().filter_map(|&k| self.kinds.get(k)).sum()
    }
}

fn root_args(roots: &[PathBuf]) -> Vec<String> {
    let mut keys = Vec::new();
    for p in roots {
        if let Some(p) = p.to_str() {
            for name in [p.to_string(), p.nfc().collect(), p.nfd().collect()] {
                if !keys.contains(&name) { keys.push(name); }
            }
        }
    }
    keys
}

pub fn root_filter(roots: &[PathBuf]) -> (String, Vec<String>) {
    let values = root_args(roots);
    let placeholders = vec!["?"; values.len()].join(",");
    (format!("library_path IN ({placeholders})"), values)
}

fn validated(db: &Connection) -> Result<()> {
    let version: String = db.query_row("SELECT value FROM content_index_meta WHERE key='schema_version'", [], |r| r.get(0))?;
    ensure!(version == "1", "지원하지 않는 내용 검색 인덱스 버전입니다.");
    let sql: String = db.query_row("SELECT sql FROM sqlite_schema WHERE type='table' AND name='document_terms_fts'",
        [], |r| r.get(0))?;
    let sql = sql.split_whitespace().collect::<String>().to_ascii_lowercase();
    ensure!(["usingfts5(", "content=''", "contentless_delete=1", "detail=none", "tokenize='unicode61'"]
        .iter().all(|v| sql.contains(v)), "기존 본문 색인의 형식이 다릅니다.");
    Ok(())
}

impl Source {
    pub fn index_db(&self, write: bool) -> Result<Option<Connection>> {
        if let Some(link) = &self.shared {
            ensure!(link.content_path()? == self.index, "연결된 서재가 변경되었습니다.");
        }
        let parent = self.index.parent().context("색인 경로가 없습니다.")?;
        ensure!(parent.is_absolute() && !parent.is_symlink(), "잘못된 색인 경로입니다.");
        let missing = identity(&self.index)?.is_none();
        if missing && !write { return Ok(None); }
        if !parent.exists() { profile::ensure_private(parent)?; }
        for suffix in ["-wal","-shm","-journal"] {
            identity(&parent.join(format!("content.db{suffix}")))?;
        }
        if missing {
            // Never initialize an existing empty or incompatible file in place.
            let tmp = tempfile::NamedTempFile::new_in(parent)?;
            {
                let db = Connection::open_with_flags(tmp.path(), OpenFlags::SQLITE_OPEN_READ_WRITE)?;
                db.execute_batch(SCHEMA)?;
                validated(&db)?;
            }
            tmp.as_file().sync_all()?;
            tmp.persist_noclobber(&self.index)?;
        }
        let file = parent.canonicalize()?.join("content.db");
        let db = crate::shared::open_existing(&file,write).context("본문 색인 열기")?;
        db.execute_batch("PRAGMA cache_size=-6144;")?;
        validated(&db).context("본문 색인 구조 확인")?;
        if write {
            ensure!(db.query_row("SELECT 1 FROM sqlite_schema WHERE type='trigger' LIMIT 1", [], |_| Ok(1)).optional()?.is_none(),
                "기존 색인의 테이블 구성이 다릅니다.");
            db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;")?;
        }
        Ok(Some(db))
    }

    pub fn status(&self) -> Result<Status> {
        let mut out = Status::default();
        let Some(db) = self.index_db(false)? else { return Ok(out); };
        let (filter, roots) = root_filter(&self.roots);
        let mut q = db.prepare(&format!("SELECT lower(ext), status, count(*), coalesce(sum(token_count),0),
            max(indexed_at) FROM documents WHERE {filter} GROUP BY 1,2"))?;
        let mut rows = q.query(params_from_iter(roots)).context("상태 조회")?;
        while let Some(row) = rows.next().context("상태 행 집계")? {
            let (ext, status, n) = (row.get::<_,String>(0)?, row.get::<_,String>(1)?, row.get::<_,usize>(2)?);
            out.total += n;
            *out.formats.entry(ext).or_default() += n;
            *out.kinds.entry(status).or_default() += n;
            out.tokens += row.get::<_,u64>(3)?;
            out.last = out.last.max(row.get::<_,String>(4)?);
        }
        out.searchable = out.count(&["ok","ready","truncated"]);
        for name in ["content.db", "content.db-wal","content.db-shm"] {
            out.bytes += fs::metadata(self.index.with_file_name(name)).map_or(0, |v| v.len());
        }
        Ok(out)
    }

    pub fn body(&self, text: &str) -> Result<(Vec<PathBuf>, bool)> {
        let Some(db) = self.index_db(false)? else { return Ok((vec![], true)); };
        let query = extract::literal_query(text)?;
        let (filter, roots) = root_filter(&self.roots);
        let empty = !db.query_row(&format!("SELECT EXISTS(SELECT 1 FROM documents WHERE {filter}
            AND token_count>0 AND status IN ('ok','ready','truncated'))"), params_from_iter(&roots), |r| r.get::<_,bool>(0))?;
        if query.is_empty() || empty { return Ok((vec![], empty)); }
        let sql = format!("SELECT path FROM document_terms_fts JOIN documents ON documents.document_id=document_terms_fts.rowid
            WHERE document_terms_fts MATCH ? AND status IN ('ready','ok','truncated') AND {filter}
            ORDER BY path COLLATE NOCASE LIMIT {}", LIMIT + 1);
        let mut values = vec![query];
        values.extend(roots);
        Ok((paths(&db,&sql,&values)?, false))
    }

    pub fn metadata(&self, text: &str) -> Result<Vec<PathBuf>> {
        let db = self.catalog_db()?;
        file_info(&db, &self.roots, text)
    }
}

fn paths(db: &Connection, sql: &str, values: &[String]) -> Result<Vec<PathBuf>> {
    let mut statement = db.prepare(sql)?;
    let rows = statement.query_map(params_from_iter(values), |r| r.get::<_,String>(0).map(PathBuf::from))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn like(text: &str) -> String { text.replace('\\',"\\\\").replace('%',"\\%").replace('_',"\\_") }

pub(super) fn file_info(db: &Connection, roots: &[PathBuf], text: &str) -> Result<Vec<PathBuf>> {
    if text.trim().is_empty() || roots.is_empty() { return Ok(vec![]); }
    ensure!(text.len() <= 4096 && !text.contains('\0'), "검색어를 짧게 입력해 주세요.");
    let mut variants = vec![text.nfc().collect::<String>(),text.nfd().collect()];
    variants.dedup();
    let words = variants.iter().map(|s| format!("%{}%",like(s))).collect::<Vec<_>>();
    let fields: Vec<_> = COLUMNS.split_whitespace().filter(|c| db.column_exists(None,"files",c).unwrap_or(false)).collect();
    let mut args = root_args(roots).into_iter().map(|s| {
        let path = Path::new(&s);
        let prefix = if path.parent().is_none() { s } else { format!("{s}{}",std::path::MAIN_SEPARATOR) };
        format!("{}%", like(&prefix))
    }).collect::<Vec<_>>();
    ensure!(!args.is_empty() && args.len() < 800 && fields.contains(&"path"), "서재 검색 경로를 확인하세요.");
    let filter = vec!["f.path LIKE ? ESCAPE '\\'";args.len()].join(" OR ");
    let mut checks = Vec::new();
    for field in &fields {
        for word in &words {
            args.push(word.to_string());
            checks.push(format!("f.{field} LIKE ? ESCAPE '\\'"));
        }
    }
    let order = if fields.contains(&"series") && fields.contains(&"title") {
        "coalesce(nullif(f.series,''),nullif(f.title,''),f.path) COLLATE NOCASE, "
    } else { "" };
    let clause = format!("({filter}) AND ({}) ORDER BY {order}f.path COLLATE NOCASE LIMIT {}",checks.join(" OR "),LIMIT+1);
    if variants.iter().all(|s| s.chars().count() >= 3) {
        let phrase = variants.iter().map(|s| format!("\"{}\"",s.replace('"',"\"\""))).collect::<Vec<_>>().join(" OR ");
        let sql = format!("SELECT f.path FROM files_search_fts JOIN files_search_ids ids ON ids.search_id=files_search_fts.rowid
            JOIN files f ON f.path=ids.path WHERE files_search_fts MATCH ? AND {clause}");
        let mut fts = vec![phrase];
        fts.extend_from_slice(&args);
        if let Ok(rows) = paths(db,&sql,&fts) { return Ok(rows); }
    }
    paths(db,&format!("SELECT f.path FROM files f WHERE {clause}"),&args)
}
