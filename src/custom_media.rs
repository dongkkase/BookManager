//! Managed copies live next to the settings that reference them. Display
//! names and source paths never participate in a managed file lookup.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use unicode_normalization::UnicodeNormalization;

pub(crate) mod loading;
#[cfg(test)]
mod tests;

const MAX_BYTES: u64 = 20 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Image,
    Sound,
}

impl Kind {
    fn directory(self) -> &'static str {
        match self {
            Self::Image => "loading-images",
            Self::Sound => "notification-sounds",
        }
    }

    pub(crate) fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Image => &["gif", "png", "jpg", "jpeg", "webp"],
            Self::Sound => &["mp3", "wav", "ogg", "flac", "m4a"],
        }
    }

    fn accepts(self, ext: &str) -> bool { self.extensions().contains(&ext) }

    pub(crate) fn invalid(self) -> &'static str {
        match self {
            Self::Image => "이미지를 읽을 수 없습니다. 파일 형식과 크기를 확인하세요.",
            Self::Sound => "알림음을 읽을 수 없습니다. 파일 형식과 크기를 확인하세요.",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Item {
    pub(crate) id: String,
    pub(crate) name: String,
}

fn valid_id(id: &str, kind: Kind) -> bool {
    id.split_once('.').is_some_and(|(uuid, ext)| {
        uuid.len() == 32 && uuid.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            && kind.accepts(ext)
    })
}

impl Item {
    pub(crate) fn file(&self, kind: Kind, root: &Path) -> Managed {
        Managed { kind, root: root.to_owned(), id: self.id.clone() }
    }
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 1024 && !name.contains(['/', '\\']) && !name.chars().any(char::is_control)
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Collection {
    pub(crate) items: Vec<Item>,
    pub(crate) selected: Option<String>,
    pub(crate) random: bool,
}

impl Collection {
    pub(crate) fn read(value: &serde_json::Value, kind: Kind) -> Self {
        let mut list: Self = serde_json::from_value(value.clone()).unwrap_or_default();
        let mut ids = HashSet::new();
        list.items.retain(|item| valid_id(&item.id, kind) && valid_name(&item.name) && ids.insert(item.id.clone()));
        list.selected = list.selected.filter(|id| ids.contains(id));
        list
    }

    pub(crate) fn index(&self) -> Option<usize> {
        let key = self.selected.as_ref()?;
        self.items.iter().position(|item| &item.id == key)
    }

    pub(crate) fn choose(&self, manual: bool, previous: Option<usize>) -> Option<usize> {
        if manual || !self.random { return self.index(); }
        let count = self.items.len();
        if count == 0 { return None; }
        // Draw uniformly from the other files when a repeat can be avoided.
        if let Some(last) = previous.filter(|&i| count > 1 && i < count) {
            let next = fastrand::usize(0..count - 1);
            return Some(next + usize::from(next >= last));
        }
        Some(fastrand::usize(0..count))
    }

    pub(crate) fn push(&mut self, mut item: Item) {
        let duplicate = |name: &str| self.items.iter().any(|other| other.name == name);
        if duplicate(&item.name) && let Some((stem, ext)) = item.name.rsplit_once('.') {
            let mut n = 2;
            while duplicate(&format!("{stem} ({n}).{ext}")) { n += 1; }
            item.name = format!("{stem} ({n}).{ext}");
        }
        self.selected = Some(item.id.clone());
        self.items.push(item);
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Managed {
    root: PathBuf,
    kind: Kind,
    id: String,
}

fn check_directory(dir: &Path) -> Result<()> {
    let meta = dir.symlink_metadata()?;
    ensure!(dir.is_absolute() && meta.is_dir() && !crate::library::reparse_point(&meta), "데이터 폴더를 확인하세요.");
    Ok(())
}

fn read_bounded(path: &Path) -> Result<Vec<u8>> {
    let meta = path.symlink_metadata()?;
    ensure!(meta.is_file() && !crate::library::reparse_point(&meta), "일반 파일을 선택하세요.");
    ensure!(meta.len() <= MAX_BYTES, "20MB 이하의 파일을 선택하세요.");
    let mut data = Vec::with_capacity(meta.len() as usize);
    File::open(path)?.take(MAX_BYTES + 1).read_to_end(&mut data)?;
    ensure!(!data.is_empty() && data.len() as u64 == meta.len(), "파일을 읽을 수 없습니다.");
    Ok(data)
}

impl Managed {
    fn path(&self) -> Result<PathBuf> {
        ensure!(valid_id(&self.id, self.kind), "잘못된 파일 이름입니다.");
        check_directory(&self.root)?;
        let dir = self.root.join(self.kind.directory());
        check_directory(&dir)?;
        Ok(dir.join(&self.id))
    }

    pub(crate) fn read(&self) -> Result<Vec<u8>> { read_bounded(&self.path()?) }

    pub(crate) fn remove(&self) -> Result<()> {
        let path = self.path()?;
        if path.try_exists()? {
            let meta = path.symlink_metadata()?;
            ensure!(meta.is_file() && !crate::library::reparse_point(&meta), "등록된 파일을 확인하세요.");
            fs::remove_file(path)?;
        }
        Ok(())
    }
}

// The settings draft owns each newly created copy. Cancelling a picker,
// discarding a draft or losing the window must not leave unregistered files.
pub(crate) struct Upload {
    pub(crate) item: Item,
    pub(crate) file: Managed,
    saved: bool,
}

impl Upload {
    pub(crate) fn prepare(kind: Kind, root: &Path, path: &Path, active: impl Fn() -> bool) -> Result<Self, &'static str> {
        if !active() { return Err(kind.invalid()); }
        let name: String = path.file_name().and_then(|name| name.to_str()).ok_or(kind.invalid())?.nfc().collect();
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or_default().to_ascii_lowercase();
        if !valid_name(&name) || !kind.accepts(&ext) { return Err("지원하는 형식의 파일을 선택하세요."); }
        if path.symlink_metadata().is_ok_and(|m| m.len() > MAX_BYTES) { return Err("20MB 이하의 파일을 선택하세요."); }
        let data = read_bounded(path).map_err(|_| kind.invalid())?;
        match kind {
            Kind::Image => { loading::decode(&data, false, &active).map_err(|_| kind.invalid())?; }
            Kind::Sound if !crate::work::sound::valid_upload(&data) => return Err("알림음을 재생할 수 없습니다."),
            Kind::Sound => {}
        }
        if !active() { return Err(kind.invalid()); }
        let item = Item { id: format!("{}.{ext}", uuid::Uuid::new_v4().simple()), name };
        Self::write(kind, root, item, &data)
            .map_err(|_| "파일을 등록하지 못했습니다. 파일과 데이터 폴더 권한을 확인하세요.")
    }

    fn write(kind: Kind, root: &Path, item: Item, data: &[u8]) -> Result<Self> {
        let file = item.file(kind, root);
        check_directory(root)?;
        let dir = root.join(kind.directory());
        if !dir.try_exists()? { crate::profile::ensure_private(&dir)?; }
        let target = file.path()?;
        let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
        temp.write_all(data)?;
        temp.as_file().sync_all()?;
        temp.persist_noclobber(target)?;
        Ok(Self { item, file, saved: false })
    }

    pub(crate) fn commit(&mut self) { self.saved = true; }
}

impl Drop for Upload {
    fn drop(&mut self) {
        if !self.saved { let _ = self.file.remove(); }
    }
}
