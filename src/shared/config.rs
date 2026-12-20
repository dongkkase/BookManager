use super::*;
use std::io::Write;

impl Shared {
    // A dev instance of legacy2 uses this same SQLite transaction as its
    // settings mutex. Installed copies also get a final file identity check.
    fn lock_file(&self) -> Result<PathBuf> {
        let cwd = std::env::current_dir()?;
        if cwd.join("backup/legacy2/electron/developmentConfig.js").is_file() {
            let dir = cwd.join(".cache");
            ensure!(!dir.is_symlink(), "설정 잠금 경로를 확인하세요.");
            fs::create_dir_all(&dir)?;
            Ok(dir.join("dev-settings.lock"))
        } else {
            Ok(self.0.backup.parent().context("프로필 경로를 확인하세요.")?.join(".settings-shared-lock"))
        }
    }

    pub(super) fn patch(&self, edit: impl FnOnce(&mut Value) -> Result<()>) -> Result<()> {
        self.verify_paths()?;
        let lock = self.lock_file()?;
        profile::open_private(&lock)?;
        let mut guard = Connection::open_with_flags(&lock, OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_NOFOLLOW | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        guard.busy_timeout(Duration::from_millis(1500))?;
        let _tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let file = self.0.source.join("config.json");
        let start = identity(&file)?.context("기존 설정 파일이 없습니다.")?;
        ensure!(start.size < 64 * 1024 * 1024, "기존 설정 파일을 확인하세요.");
        let original = fs::read(&file)?;
        let mut raw: Value = serde_json::from_slice(&original)?;
        ensure!(raw["libraries"].as_array().is_some_and(|v| !v.is_empty()
            && v.iter().all(|p| p.as_str().is_some_and(|s| Path::new(s).is_absolute())))
            && raw["library_data_prune_pending"] != true, "기존 앱의 서재 설정을 먼저 확인하세요.");
        edit(&mut raw)?;
        let mut temp = tempfile::NamedTempFile::new_in(&self.0.source)?;
        serde_json::to_writer_pretty(&mut temp, &raw)?;
        temp.write_all(b"\n")?;
        temp.as_file().sync_all()?;
        ensure!(identity(&file)? == Some(start) && fs::read(&file)? == original,
            "다른 창에서 설정을 변경했습니다. F5로 다시 확인하세요.");
        temp.persist(file)?;
        Ok(())
    }

    pub fn favorite(&self, path: &Path, add: bool) -> Result<()> {
        self.favorites(&[path], add)
    }

    pub fn favorites(&self, targets: &[&Path], add: bool) -> Result<()> {
        let edit = targets.iter().map(|p| key(p)).collect::<Result<std::collections::BTreeSet<_>>>()?;
        if edit.is_empty() { return Ok(()); }
        self.patch(|raw| {
            let mut entries = Vec::<Value>::new();
            let mut seen = std::collections::HashMap::<String,usize>::new();
            for name in ["folder_favorites", "favorites"] {
                if let Some(list) = raw.get(name) {
                    for value in list.as_array().context("기존 즐겨찾기를 확인해 주세요.")? {
                        let path = value.as_str().or_else(||value["path"].as_str())
                            .context("기존 즐겨찾기 경로를 확인해 주세요.")?;
                        let id = key(Path::new(path))?;
                        if !add && edit.contains(&id) { continue; }
                        if let Some(&slot) = seen.get(&id) {
                            if value.is_object() && entries[slot].is_string() { entries[slot] = value.clone(); }
                        } else {
                            seen.insert(id,entries.len());
                            entries.push(value.clone());
                        }
                    }
                }
            }
            if add {
                for item in edit {
                    if !seen.contains_key(&item) { entries.push(Value::String(item)); }
                }
            }
            // The config manager normalizes both keys from the first nonempty one.
            // Keep names and other legacy fields intact even on its next save.
            raw["favorites"] = Value::Array(entries.clone());
            raw["folder_favorites"] = Value::Array(entries);
            Ok(())
        })
    }
}
