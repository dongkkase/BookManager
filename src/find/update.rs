use super::{Source, database, extract::{Worker,Terms}};
use crate::{Library, import::identity, number, snapshot};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params, params_from_iter};
use std::{
    collections::{HashMap,HashSet}, path::{Path,PathBuf},
    sync::{Arc, Mutex, atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed}},
};

#[derive(Clone,Copy,Eq,PartialEq)]
pub enum Action { Changes, All, Clear }

pub struct Book {
    pub path: PathBuf,
    pub root: usize,
    pub ext: String,
}

#[derive(Default)]
pub struct Progress {
    pub stop: AtomicBool,
    pub total: AtomicUsize,
    pub done: AtomicUsize,
    changed: AtomicUsize,
    pub(super) failed: AtomicUsize,
    pub(super) current: Mutex<PathBuf>,
    unchanged: AtomicUsize,
    skipped: AtomicUsize,
    removed: AtomicUsize,
}

impl Progress {
    pub fn report(&self, action: Action) -> String {
        if action == Action::Clear { return crate::interface::translated!("내용 색인 {}건 삭제",number(self.removed.load(Relaxed))); }
        let mut text = crate::interface::translated!("갱신 {} · 유지 {} · 실패 {} · 연결 해제 {}개",
            number(self.changed.load(Relaxed)), number(self.unchanged.load(Relaxed)),
            number(self.failed.load(Relaxed)), number(self.skipped.load(Relaxed)));
        if self.removed.load(Relaxed) > 0 { text.push_str(&crate::interface::translated!(" · 정리 {}",number(self.removed.load(Relaxed)))); }
        text
    }
}

pub fn eligible(lib: &Library) -> Vec<Book> {
    let roots: HashMap<_,_> = lib.roots.iter().enumerate().map(|(i,id)| (*id,i)).collect();
    lib.registered().iter().enumerate().filter_map(|(i,book)| {
        if !matches!(book.format.as_ref(),"TXT"|"PDF"|"EPUB") { return None; }
        let path = lib.path(i)?;
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        if !matches!(ext.as_str(),"txt"|"pdf"|"epub") { return None; }
        let mut dir = book.folder;
        while !roots.contains_key(&dir) { dir = lib.folders.get(dir)?.parent?; }
        Some(Book { path, root: *roots.get(&dir)?, ext: format!(".{ext}") })
    }).collect()
}

#[derive(PartialEq)]
struct Record {
    id: i64,
    size: u64,
    mtime: f64,
    status: String,
    version: i64,
    updated: String,
}

impl Record {
    fn read(db: &Connection, path:&str) -> Result<Option<Self>> {
        Ok(db.prepare_cached("SELECT document_id,size,mtime,status,extractor_version,indexed_at FROM documents WHERE path=?")?
            .query_row([path], |r| Ok(Self { id:r.get(0)?, size:r.get(1)?, mtime:r.get(2)?, status:r.get(3)?,
                version:r.get(4)?, updated:r.get(5)? })).optional()?)
    }
    fn same(&self, size:u64, mtime:f64) -> bool {
        self.size == size && (self.mtime-mtime).abs() < 2. && self.version == 2 &&
            matches!(self.status.as_str(),"ok"|"ready"|"truncated"|"empty"|"encrypted"|"unsupported"|"ocr_required")
    }
}

struct Document<'a> {
    path: &'a str,
    root: &'a str,
    ext: &'a str,
    size: u64,
    mtime: f64,
    previous: Option<Record>,
}

impl Document<'_> {
    fn save(&self, db: &mut Connection, terms: Terms) -> Result<()> {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure!(Record::read(&tx,self.path)? == self.previous, "다른 앱에서 색인을 변경했습니다. 다시 갱신하세요.");
        if let Some(old) = &self.previous {
            tx.execute("DELETE FROM document_terms_fts WHERE rowid=?", [old.id])?;
        }
        let time = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis,true);
        let error = match terms.status.as_str() {
            "failed" => "파일을 읽거나 내용을 추출할 수 없습니다.",
            "truncated" => "일부 내용만 색인했습니다.",
            "encrypted" => "암호화된 도서입니다.",
            "unsupported" => "지원하는 형식이나 크기를 벗어납니다.",
            "ocr_required" => "추출 가능한 본문이 없습니다.",
            _ => "",
        };
        tx.execute("INSERT INTO documents(path,library_path,size,mtime,ext,status,error,token_count,indexed_at,extractor_version)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,2) ON CONFLICT(path) DO UPDATE SET library_path=excluded.library_path,
            size=excluded.size,mtime=excluded.mtime,ext=excluded.ext,status=excluded.status,error=excluded.error,
            token_count=excluded.token_count,indexed_at=excluded.indexed_at,extractor_version=2",
            params![self.path,self.root,self.size,self.mtime,self.ext,terms.status,error,terms.words.len(),time])?;
        if !terms.words.is_empty() {
            tx.execute("INSERT INTO document_terms_fts(rowid,tokens) SELECT document_id, ? FROM documents WHERE path=?",
                params![terms.words.join(" "),self.path])?;
        }
        tx.commit()?;
        Ok(())
    }
}

fn remove(db: &mut Connection, roots: &[PathBuf], keep: Option<&HashSet<PathBuf>>, expected: Option<usize>,
    progress: &Progress) -> Result<()> {
    if roots.is_empty() { return Ok(()); }
    let (filter,args) = database::root_filter(roots);
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let records = tx.prepare(&format!("SELECT document_id,path FROM documents WHERE {filter}"))?
        .query_map(params_from_iter(args), |row| Ok((row.get::<_,i64>(0)?,row.get::<_,String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ensure!(expected.is_none_or(|n| n == records.len()), "색인된 문서 수가 바뀌었습니다. 다시 확인하세요.");
    let mut removed = 0;
    for (id,path) in records {
        if progress.stop.load(Relaxed) { return Ok(()); }
        if keep.is_some_and(|keys| keys.contains(&snapshot::key(Path::new(&path)))) { continue; }
        tx.execute("DELETE FROM document_terms_fts WHERE rowid=?", [id])?;
        tx.execute("DELETE FROM documents WHERE document_id=?", [id])?;
        removed += 1;
    }
    if progress.stop.load(Relaxed) { return Ok(()); }
    tx.commit()?;
    progress.removed.store(removed,Relaxed);
    Ok(())
}

impl Source {
    pub fn run(&self, action: Action, books: Vec<Book>, expected: Option<usize>, progress: Arc<Progress>) -> Result<()> {
        let mut worker: Option<Worker> = None;
        self.apply(action, books, expected, &progress, |file| {
            if worker.is_none() { worker = Some(Worker::start()?); }
            let result = worker.as_mut().unwrap().request(file,&progress.stop);
            if result.is_err() { worker = None; }
            result
        })
    }

    pub(super) fn apply(&self, action: Action, books: Vec<Book>, expected: Option<usize>, p: &Progress,
        mut extract: impl FnMut(&Path) -> Result<Terms>) -> Result<()> {
        if p.stop.load(Relaxed) { return Ok(()); }
        let Some(mut db) = self.index_db(true)? else { anyhow::bail!("색인을 열 수 없습니다."); };
        if action == Action::Clear {
            ensure!(expected.is_some_and(|n| n > 0), "삭제할 색인을 먼저 확인하세요.");
            remove(&mut db,&self.roots,None,expected,p)?;
            if p.removed.load(Relaxed) > 0 {
                let _ = db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM; PRAGMA wal_checkpoint(TRUNCATE);");
            }
            return Ok(());
        }
        let online: HashSet<_> = self.roots.iter().enumerate().filter_map(|(i,root)| {
            root.symlink_metadata().is_ok_and(|m| m.is_dir()).then_some(i)
        }).collect();
        p.skipped.store(self.roots.len() - online.len(),Relaxed);
        let mut keep = HashSet::new();
        let books: Vec<_> = books.into_iter().filter(|b| online.contains(&b.root))
            .filter(|b| keep.insert(snapshot::key(&b.path))).collect();
        p.total.store(books.len(),Relaxed);
        for book in books {
            if p.stop.load(Relaxed) { break; }
            if let Ok(mut current) = p.current.lock() { current.clone_from(&book.path); }
            let root = &self.roots[book.root];
            ensure!(snapshot::key(&book.path).starts_with(snapshot::key(root)), "서재 밖의 경로입니다.");
            let Some((path,root)) = book.path.to_str().zip(root.to_str()) else {
                p.failed.fetch_add(1,Relaxed);
                p.done.fetch_add(1,Relaxed);
                continue;
            };
            let previous = Record::read(&db,path)?;
            let actual = leaf::book_file::locate(&book.path).ok().filter(|(_,m)| m.is_file());
            let size = actual.as_ref().map_or(0, |(_,m)| m.len());
            let mtime = actual.as_ref().and_then(|(_,m)|m.modified().ok())
                .and_then(|t|t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0.,|d|d.as_secs_f64()*1000.);
            if action == Action::Changes && actual.is_some() && previous.as_ref().is_some_and(|r| r.same(size,mtime)) {
                p.unchanged.fetch_add(1,Relaxed);
            } else {
                let doc = Document { path,root,ext:&book.ext,size,mtime,previous };
                let terms = if let Some((file,_)) = actual {
                    let before = identity(&file).ok().flatten();
                    let terms = extract(&file).unwrap_or_else(|_| Terms::empty("failed"));
                    if before.is_some() && identity(&file).ok().flatten() == before { terms }
                    else { Terms::empty("failed") }
                } else { Terms::empty("failed") };
                if p.stop.load(Relaxed) { break; }
                if terms.status == "failed" {
                    if doc.previous.is_none() { doc.save(&mut db,terms)?; }
                    p.failed.fetch_add(1,Relaxed);
                } else {
                    doc.save(&mut db,terms)?;
                    p.changed.fetch_add(1,Relaxed);
                }
            }
            p.done.fetch_add(1, Relaxed);
        }
        if action == Action::All && !p.stop.load(Relaxed) && p.failed.load(Relaxed) == 0 {
            // A simultaneous catalog scan may have discovered new books since this view was loaded.
            if let Some(link) = &self.shared {
                let db = link.read()?;
                let mut stmt = db.prepare("SELECT path FROM files WHERE lower(ltrim(ext,'.')) IN ('txt','pdf','epub')")?;
                for path in stmt.query_map([],|row| row.get::<_,String>(0))? {
                    if p.stop.load(Relaxed) { return Ok(()); }
                    keep.insert(snapshot::key(Path::new(&path?)));
                }
            }
            let roots: Vec<_> = online.iter().map(|&i| self.roots[i].clone()).collect();
            remove(&mut db,&roots,Some(&keep),None,p)?;
        }
        Ok(())
    }
}
