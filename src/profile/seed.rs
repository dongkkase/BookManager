//! Create the same empty library the existing desktop app would initialize.
//! Call only inside a brand new, private staging directory.
use super::*;
use rusqlite::{Connection,OpenFlags};
use serde_json::json;

const SCHEMA:&str=include_str!("schema.sql");
const FORMATS:&str="1:ZIP,CBZ,RAR,CBR,7Z,CB7,PDF,EPUB,TXT,3GP,AAC,AIF,AIFF,AMR,CAF,FLAC,M4A,M4B,MP3,OGA,OGG,OPUS,WAV,WAVE,WEBM";

pub(super) fn create(dir:&Path)->Result<()>{
    ensure!(!dir.is_symlink(),"새 서재 폴더가 링크입니다.");
    let file=dir.canonicalize()?.join("library.db");
    let config=dir.join("config.json");
    ensure!(!config.try_exists()? && !file.try_exists()?,"이미 존재하는 서재입니다.");
    let mut db=Connection::open_with_flags(&file,OpenFlags::SQLITE_OPEN_CREATE | OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_NOFOLLOW)?;
    db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA journal_mode=WAL;")?;
    let tx=db.transaction()?;
    tx.execute_batch(SCHEMA)?;
    let now=chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis,true);
    let source=format!("reading_activity_source_{}",uuid::Uuid::new_v4().simple());
    tx.execute("INSERT INTO reading_lists(id,name,name_key,kind,created_at) VALUES('want-to-read','','','wishlist',?1)",[&now])?;
    tx.execute("INSERT INTO local_reading_activity_identity(id,source_id,current_epoch_id)
        VALUES('reading_activity_source',?1,'reading_statistics_epoch_initial_v1')",[source])?;
    tx.execute("INSERT INTO library_meta(key,value) VALUES('reading_activity_started_at',?1),
        ('reading_file_activity_dates_version','2'),('file_format_sanitization',?2)",[now.as_str(),FORMATS])?;
    if cfg!(target_os="macos") {
        tx.execute("INSERT INTO library_meta(key,value) VALUES('files_path_normalization_version','darwin-nfd-v1')",[])?;
    }
    tx.commit()?;
    db.close().map_err(|(_,e)|e)?;
    #[cfg(unix)]
    fs::set_permissions(&file,fs::Permissions::from_mode(0o600))?;
    File::open(&file)?.sync_all()?;
    let value=json!({"libraries":[],"library_entries":[],"favorites":[],"folder_favorites":[],"dup_check_folders":[]});
    publish(&config,&serde_json::to_vec_pretty(&value)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_library_uses_legacy_identity_lists_triggers_and_never_reseeds()->Result<()>{
        let temp=tempfile::tempdir()?;
        let dir=temp.path().join("new");
        ensure_private(&dir)?;
        create(&dir)?;
        let path=dir.join("library.db");
        let db=Connection::open(&path)?;
        let source:String=db.query_row("SELECT source_id FROM local_reading_activity_identity",[],|r|r.get(0))?;
        assert!(source.starts_with("reading_activity_source_"));
        let count=|sql:&str|db.query_row(sql,[],|r|r.get::<_,i64>(0));
        assert_eq!(count("SELECT count(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'")?,19);
        assert_eq!(count("SELECT count(*) FROM reading_lists WHERE id='want-to-read' AND kind='wishlist'")?,1);
        db.execute("INSERT INTO files(path,mtime) VALUES('new.epub',123456)",[])?;
        assert!(create(&dir).is_err());
        assert_eq!(count("SELECT count(*) FROM reading_file_activity WHERE path='new.epub'")?,1);
        assert_eq!(count("SELECT count(*) FROM pragma_foreign_key_check")?,0);
        assert_eq!(db.query_row("PRAGMA quick_check",[],|r|r.get::<_,String>(0))?,"ok");
        Ok(())
    }
}
