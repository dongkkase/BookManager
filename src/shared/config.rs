use super::*;
use std::io::Write;

pub(super) struct Settings {
    _lock:Connection,
    pub value:Value,
    file:PathBuf,
    start:import::Identity,
    original:Vec<u8>,
}

impl Settings {
    pub(super) fn commit_history(self)->Result<(import::Identity,Option<import::Identity>)> {
        let file=self.file.clone();
        let before=self.start.clone();
        self.commit_bytes(|expected|{
            let stamp=identity(&file).ok().flatten();
            let confirmed=fs::read(&file).is_ok_and(|actual|actual==expected)
                && identity(&file).ok().flatten()==stamp;
            Ok((before,stamp.filter(|_|confirmed)))
        })
    }

    fn prepared(&self,data:&[u8])->Result<tempfile::NamedTempFile> {
        let mut temp=tempfile::NamedTempFile::new_in(self.file.parent().unwrap())?;
        temp.write_all(data)?;
        temp.as_file().sync_all()?;
        Ok(temp)
    }

    pub fn commit<T>(self,save:impl FnOnce()->Result<T>)->Result<T> {
        self.commit_bytes(|_|save())
    }

    fn commit_bytes<T>(self,save:impl FnOnce(&[u8])->Result<T>)->Result<T> {
        let changed=serde_json::from_slice::<Value>(&self.original)?!=self.value;
        let staged=if changed {
            let mut data=serde_json::to_vec_pretty(&self.value)?;
            data.push(b'\n');
            Some((self.prepared(&data)?,self.prepared(&self.original)?,data))
        } else {None};
        ensure!(identity(&self.file)?==Some(self.start) && fs::read(&self.file)?==self.original,
            "다른 창에서 설정을 변경했습니다. F5로 다시 확인하세요.");
        let Some((next,previous,data))=staged else {return save(&self.original);};
        next.persist(&self.file)?;
        let result=save(&data);
        if result.is_err() {
            ensure!(fs::read(&self.file)?==data,"설정 파일을 다른 창에서 수정했습니다. 경로를 확인하세요.");
            previous.persist(&self.file).context("기존 설정의 경로를 복구하지 못했습니다.")?;
        }
        result
    }
}

pub(crate) struct Preferences {
    pub general:crate::preferences::Values,
    pub search:crate::providers::Policy,
    pub voice:voice::Credentials,
    pub credentials: crate::preferences::StoredCredentials,
}

pub(crate) struct Services {
    pub search:crate::providers::Draft,
    pub voice:voice::Draft,
}

impl Shared {
    // A dev instance of legacy2 uses this same SQLite transaction as its
    // settings mutex. Installed copies also get a final file identity check.
    fn lock_file(&self) -> Result<PathBuf> {
        let cwd = std::env::current_dir()?;
        // Unit tests use separate library copies. A shared developer lock would
        // serialize unrelated fixtures and compete with the running application.
        if !cfg!(test) && cwd.join("backup/legacy2/electron/developmentConfig.js").is_file() {
            let dir = cwd.join(".cache");
            ensure!(!dir.is_symlink(), "설정 잠금 경로를 확인하세요.");
            fs::create_dir_all(&dir)?;
            Ok(dir.join("dev-settings.lock"))
        } else {
            Ok(self.0.backup.parent().context("프로필 경로를 확인하세요.")?.join(".settings-shared-lock"))
        }
    }

    pub(crate) fn preferences(&self)->Result<(Preferences,PathBuf,Vec<scan::Registration>)> {
        let raw=self.settings()?.value;
        let folders=scan::registry::parse(&raw)?;
        let values=Preferences {
            general:crate::preferences::Values::read(&raw),
            search:crate::providers::Policy::read(&raw),
            voice:voice::Credentials::from(&raw),
            credentials: crate::preferences::StoredCredentials::read(&raw),
        };
        Ok((values,self.0.source.clone(),folders))
    }

    pub(crate) fn apply_preferences(&self,old:&crate::preferences::Values,next:&crate::preferences::Values,
        folders:Option<(&[scan::Registration],&[scan::Registration])>,services:Option<&Services>,
    )->Result<(Preferences,Vec<PathBuf>)>{
        // Validate any manually selected Google account file off the UI
        // thread before acquiring the settings or library write locks.
        if let Some(draft)=services {draft.voice.validate()?;}
        let apply=|raw:&mut Value|->Result<Preferences>{
            let general=next.commit(old,raw)?;
            let (search,voice)=if let Some(draft)=services {
                // Search checks the revision of all API keys. Apply it
                // first and return the revision after both edits.
                let search=draft.search.commit(raw)?;
                if draft.voice.dirty() {
                    let voice=draft.voice.apply(raw)?;
                    (crate::providers::Policy::read(raw),voice)
                } else {(search,voice::Credentials::from(raw))}
            } else {(crate::providers::Policy::read(raw),voice::Credentials::from(raw))};
            let credentials = crate::preferences::StoredCredentials::read(raw);
            Ok(Preferences { general, search, voice, credentials })
        };
        if let Some((before,after))=folders {
            return self.register_with(before,after,apply);
        }
        let mut settings=self.settings()?;
        let saved=apply(&mut settings.value)?;
        settings.commit(||Ok((saved,Vec::new())))
    }

    pub(crate) fn apply_appearance(&self, old: crate::appearance::Theme, next: crate::appearance::Theme)
        -> Result<crate::appearance::Theme> {
        let mut settings = self.settings()?;
        let saved = next.commit(old, &mut settings.value)?;
        settings.commit(|| Ok(saved))
    }

    pub(crate) fn archive_settings(&self,old:&crate::work::renamer::Options,next:&crate::work::renamer::Options)->Result<()> {
        self.patch(|settings|next.merge(old,settings))
    }

    pub(super) fn patch(&self, edit: impl FnOnce(&mut Value) -> Result<()>) -> Result<()> {
        let mut settings=self.settings()?;
        edit(&mut settings.value)?;
        settings.commit(||Ok(()))
    }

    pub(super) fn settings(&self)->Result<Settings> {
        self.verify_paths()?;
        let lock = self.lock_file()?;
        profile::open_private(&lock)?;
        let guard = Connection::open_with_flags(&lock, OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_NOFOLLOW | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        guard.busy_timeout(Duration::from_millis(1500))?;
        guard.execute_batch("BEGIN IMMEDIATE")?;
        let file = self.0.source.join("config.json");
        let start = identity(&file)?.context("기존 설정 파일이 없습니다.")?;
        ensure!(start.size < 64 * 1024 * 1024, "기존 설정 파일을 확인하세요.");
        let original = fs::read(&file)?;
        let raw: Value = serde_json::from_slice(&original)?;
        ensure!(raw["libraries"].as_array().is_some_and(|v| v.iter().all(|p| p.as_str().is_some_and(|s| Path::new(s).is_absolute())))
            && raw["library_data_prune_pending"] != true, "기존 앱의 서재 설정을 먼저 확인하세요.");
        Ok(Settings{_lock:guard,value:raw,file,start,original})
    }

    pub fn favorite(&self, path: &Path, add: bool) -> Result<()> {
        self.favorites(&[path], add)
    }

    pub fn favorites(&self, targets: &[&Path], add: bool) -> Result<()> {
        let edit = targets.iter().map(|p| {
            let path = key(p)?;
            Ok((import::favorite_key(&path), path))
        }).collect::<Result<std::collections::BTreeMap<_,_>>>()?;
        if edit.is_empty() { return Ok(()); }
        self.patch(|raw| {
            let mut entries = Vec::<Value>::new();
            let mut seen = std::collections::HashMap::<String,usize>::new();
            let mut older = Vec::new();
            for name in ["favorites", "folder_favorites"] {
                let fallback = name == "folder_favorites" && raw["favorites"].is_array();
                if let Some(list) = raw.get(name).filter(|v| !v.is_null()) {
                    for value in list.as_array().context("기존 즐겨찾기를 확인해 주세요.")? {
                        let path = value.as_str().or_else(||value["path"].as_str())
                            .context("기존 즐겨찾기 경로를 확인해 주세요.")?;
                        let id = import::favorite_key(&key(Path::new(path.trim()))?);
                        if !add && edit.contains_key(&id) { continue; }
                        if let Some(&slot) = seen.get(&id) {
                            if value.is_object() && entries[slot].is_string() { entries[slot] = value.clone(); }
                        } else if fallback && !edit.contains_key(&id) {
                            older.push(value.clone());
                        } else {
                            seen.insert(id,entries.len());
                            entries.push(value.clone());
                        }
                    }
                }
            }
            if add {
                for (id, item) in edit {
                    if !seen.contains_key(&id) { entries.push(Value::String(item)); }
                }
            }
            // Preserve older registrations without reviving them on an unrelated edit.
            raw["favorites"] = Value::Array(entries.clone());
            entries.extend(older);
            raw["folder_favorites"] = Value::Array(entries);
            Ok(())
        })
    }
}
