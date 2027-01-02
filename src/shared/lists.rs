use super::*;
use std::collections::BTreeSet;
use uuid::Uuid;

pub(crate) struct ListEdit<'a> {
    pub key: &'a str,
    pub when: &'a str,
    pub expected_name: Option<&'a str>,
    pub name: Option<&'a str>,
    pub paths: &'a [(PathBuf, bool)],
    pub include: bool,
    pub remove: bool,
}

impl Shared {
    pub fn list(&self, change: ListEdit<'_>) -> Result<(String, usize)> {
        let wish = change.key == "wishlist";
        let create = change.key.starts_with("local:");
        let id = if wish { "want-to-read".to_owned() } else if create { Uuid::new_v4().to_string() }
            else { change.key.strip_prefix("legacy:").context("컬렉션을 다시 선택하세요.")?.to_owned() };
        ensure!(!wish || (change.name.is_none() && !change.remove), "기본 읽기 목록은 삭제할 수 없습니다.");
        ensure!(!create || change.name.is_some(), "다시 가져온 후 컬렉션을 선택하세요.");
        let inserted = self.write(|db| {
            if !create {
                let current: Option<(String, String)> = db.query_row("SELECT name,kind FROM reading_lists WHERE id=?1",
                    [&id], |row| Ok((row.get(0)?, row.get(1)?))).optional()?;
                let (name, kind) = current.context("다른 창에서 목록을 삭제했습니다. F5로 다시 확인하세요.")?;
                ensure!((wish && kind == "wishlist") || (!wish && kind == "collection"
                    && change.expected_name == Some(name.as_str())), "다른 창에서 목록을 변경했습니다. F5로 다시 확인하세요.");
            }
            if change.remove {
                let mut q = db.prepare("SELECT path,is_directory FROM reading_list_members WHERE list_id=?1")?;
                let mut current = BTreeSet::new();
                let mut rows = q.query([&id])?;
                while let Some(row) = rows.next()? {
                    ensure!(current.insert((key(Path::new(row.get_ref(0)?.as_str()?))?,row.get::<_,bool>(1)?)),
                        "같은 경로의 등록이 여러 개 있습니다. 목록을 확인하세요.");
                }
                let expected = change.paths.iter().map(|(p, dir)| Ok((key(p)?, *dir))).collect::<Result<BTreeSet<_>>>()?;
                ensure!(current == expected, "목록 구성이 변경되었거나 연결되지 않은 항목이 있습니다. F5로 다시 확인하세요.");
                ensure!(db.execute("DELETE FROM reading_lists WHERE id=?1 AND kind='collection'", [&id])? == 1,
                    "삭제할 컬렉션을 찾지 못했습니다.");
                return Ok(0);
            }
            let when = change.when;
            if let Some(name) = change.name {
                let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").nfc().collect();
                ensure!(!name.is_empty() && name.encode_utf16().count() <= 100, "컬렉션 이름을 확인하세요.");
                let name_key = name.to_lowercase();
                ensure!(!db.prepare("SELECT 1 FROM reading_lists WHERE name_key=?1 AND id<>?2")?.exists(params![name_key, id])?,
                    "같은 이름의 컬렉션이 있습니다.");
                if create {
                    db.execute("INSERT INTO reading_lists(id,name,name_key,kind,created_at)
                        VALUES(?1,?2,?3,'collection',?4)", params![id, name, name_key, when])?;
                } else {
                    db.execute("UPDATE reading_lists SET name=?1,name_key=?2 WHERE id=?3", params![name, name_key, id])?;
                }
            }
            let mut add = db.prepare("INSERT OR IGNORE INTO reading_list_members(list_id,path,added_at,is_directory)
                VALUES(?1,?2,?3,?4)")?;
            let mut remove = db.prepare("DELETE FROM reading_list_members WHERE list_id=?1 AND path=?2 AND is_directory=?3")?;
            let mut existing = db.prepare("SELECT path,is_directory FROM reading_list_members
                WHERE list_id=?1 AND path IN (?2,?3) LIMIT 2")?;
            let mut inserted = 0;
            for (path, folder) in change.paths {
                let normalized = key(path)?;
                let mut rows = existing.query(params![id, normalized, normalized.nfc().collect::<String>()])?;
                if let Some(row) = rows.next()? {
                    ensure!(row.get::<_,bool>(1)? == *folder, "파일과 폴더 구분이 변경되었습니다. F5로 다시 확인하세요.");
                    let saved: String = row.get(0)?;
                    ensure!(rows.next()?.is_none(), "같은 경로의 등록이 여러 개 있습니다.");
                    if !change.include { remove.execute(params![id,saved,folder])?; }
                } else if change.include {
                    let p = if *folder { normalized }
                        else { file_key(db,path)?.context("서재에서 도서가 이동됐습니다. 다시 확인하세요.")? };
                    inserted += add.execute(params![id,p,when,folder])?;
                }
            }
            Ok(inserted)
        })?;
        Ok((if wish { "wishlist".into() } else { format!("legacy:{id}") }, inserted))
    }
}

pub(crate) fn mark_metadata(db: &Connection, path: &str) -> Result<()> {
    if db.column_exists(None, "reading_file_activity", "metadata_updated_at")? {
        db.execute("INSERT INTO reading_file_activity(path,metadata_updated_at,updated_at) VALUES(?1,?2,?2)
            ON CONFLICT(path) DO UPDATE SET metadata_updated_at=excluded.metadata_updated_at,
            updated_at=max(updated_at,excluded.metadata_updated_at)", params![path, now()])?;
    }
    Ok(())
}
