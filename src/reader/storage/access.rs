//! Each profile has one native process. Readers and cover jobs may share
//! the annotation file lock, but may not race on the same book. Whole-library
//! operations still take the original exclusive lock.
use anyhow::{Context, Result, ensure};
use std::{fs::File, path::{Path, PathBuf}, sync::{Arc, Mutex, Weak}};
use crate::{interface, profile, snapshot};

static ACTIVE: Mutex<Vec<Weak<Book>>> = Mutex::new(Vec::new());

pub(crate) struct Book {
    path: PathBuf,
    resolved: PathBuf,
    editing: bool,
}

fn key(path: &Path) -> PathBuf {
    let key = snapshot::key(path);
    #[cfg(any(target_os = "macos", windows))]
    let key = PathBuf::from(key.to_string_lossy().to_lowercase());
    key
}

impl Book {
    fn claim(path: &Path, editing: bool) -> Result<Arc<Self>> {
        let resolved = path.canonicalize().unwrap_or_else(|_| path.to_owned());
        let next = Arc::new(Self { path: key(path), resolved: key(&resolved), editing });
        let mut active = ACTIVE.lock().unwrap_or_else(|err| err.into_inner());
        active.retain(|entry| entry.strong_count() != 0);
        for other in active.iter().filter_map(Weak::upgrade) {
            if other.path != next.path && other.resolved != next.resolved { continue; }
            ensure!(!other.editing, "{}", interface::tr("표지 저장이 끝난 뒤 이 책을 다시 열어 주세요."));
            ensure!(!editing, "{}", interface::tr("읽던 위치와 책갈피를 보존하려면 이 책의 뷰어를 닫은 뒤 저장해 주세요."));
        }
        active.push(Arc::downgrade(&next));
        Ok(next)
    }

    pub(crate) fn reading(path: &Path) -> Result<Arc<Self>> {
        Self::claim(path, false)
    }
}

pub(crate) type Reading = (File, Option<Arc<Book>>);

pub(crate) struct Edit {
    root: PathBuf,
    _lock: File,
    _book: Option<Arc<Book>>,
}

impl Edit {
    pub(crate) fn root(&self) -> &Path { &self.root }

    pub(crate) fn all(root: &Path) -> Result<Self> {
        profile::ensure_private(root)?;
        let lock = profile::open_private(&root.join(".annotations-lock"))?;
        lock.try_lock().context("열린 뷰어를 닫고 다시 시도하세요.")?;
        Ok(Self { root: root.to_owned(), _lock: lock, _book: None })
    }

    pub(crate) fn cover(root: &Path, path: &Path) -> Result<Self> {
        let book = Book::claim(path, true)?;
        profile::ensure_private(root)?;
        let lock = profile::open_private(&root.join(".annotations-lock"))?;
        lock.try_lock_shared().context("독서 기록을 가져오는 중입니다. 잠시 후 다시 시도하세요.")?;
        Ok(Self { root: root.to_owned(), _lock: lock, _book: Some(book) })
    }
}
