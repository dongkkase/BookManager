//! Prepare a library only on a normal startup. A valid current library wins
//! over any old portable copies. Never move, modify or merge the source.
use super::*;
use super::locations::Locations;
use rusqlite::{Connection,OpenFlags};
use serde_json::{Value,json};
mod copy;

const MARKER:&str=".portable-data-migration.json";
const PENDING:&str="BookManagerData.portable-migration-pending";
const BACKUP:&str="BookManagerData.before-portable-migration";

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub(crate) enum Origin {Existing,Created,Restored,Migrated,Offline}

pub(crate) fn prepare()->Result<Origin>{
    if std::env::var_os("BM_NATIVE_PROFILE").is_some() || std::env::var_os("BM_LEGACY_DATA").is_some(){
        return Ok(Origin::Existing);
    }
    let locations=Locations::system()?;
    let offline=!locations.active.try_exists()? && crate::snapshot::current()?.is_some();
    install(&locations,offline)
}

fn database(dir:&Path)->Result<Connection>{
    ensure!(!dir.is_symlink(),"이전 대상 폴더가 링크입니다.");
    let db=Connection::open_with_flags(dir.canonicalize()?.join("library.db"),OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY;")?;
    Ok(db)
}

fn ordinary(path:&Path)->Result<bool>{
    match path.symlink_metadata(){
        Ok(meta)=>{ensure!(!meta.is_symlink(),"데이터 경로에 링크가 있습니다.");Ok(true)}
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(false),
        Err(e)=>Err(e.into()),
    }
}

fn valid_pair(dir:&Path)->Result<()>{
    ensure!(dir.is_dir() && !dir.is_symlink(),"서재 데이터 경로가 일반 폴더가 아닙니다.");
    for name in ["library.db","config.json"]{
        let item=dir.join(name);
        ensure!(ordinary(&item)? && item.is_file() && item.metadata()?.len()>0,
            "서재 DB와 설정 파일을 모두 확인할 수 없습니다. 기존 폴더를 유지합니다.");
    }
    Ok(())
}

fn validate_stage(dir:&Path)->Result<()>{
    valid_pair(dir)?;
    let config=dir.join("config.json");
    ensure!(config.metadata()?.len()<=64*1024*1024,"설정 파일이 너무 큽니다.");
    let value:Value=serde_json::from_slice(&fs::read(config)?)?;
    ensure!(value.is_object(),"설정 파일의 형식을 확인하세요.");
    let db=database(dir)?;
    for table in ["files","library_meta","reading_states","library_folders","reading_lists"]{
        ensure!(db.table_exists(None,table)?,"이전 서재는 기존 앱에서 한 번 연 뒤 다시 시도하세요.");
    }
    crate::startup::Progress::Checking.report();
    let result:String=db.query_row("PRAGMA quick_check(1)",[],|r|r.get(0))?;
    ensure!(result=="ok","이전한 DB의 무결성 검사에 실패했습니다.");
    db.prepare("SELECT item_id, revision, device_id, updated_at, retain_outside_library FROM reading_states LIMIT 0")?;
    db.prepare("SELECT name_key FROM reading_lists LIMIT 0")?;
    let prefs=crate::import::settings(&dir.join("config.json"),dir)?;
    drop(crate::snapshot::Snapshot::decode(dir.to_path_buf(),&serde_json::to_vec(&prefs)?,&db)?);
    let busy:i64=db.query_row("PRAGMA wal_checkpoint(TRUNCATE)",[],|r|r.get(0))?;
    ensure!(busy==0,"복사한 서재 DB의 저장이 끝나지 않았습니다.");
    db.close().map_err(|(_,e)|e)?;
    sync_staged_database(&dir.join("library.db"))?;
    Ok(())
}

fn verified_marker(dir:&Path)->Result<()>{
    let marker=dir.join(MARKER);
    if ordinary(&marker)? {
        ensure!(marker.is_file() && marker.metadata()?.len()<65536,"이전 완료 기록을 확인하세요.");
        let data:Value=serde_json::from_slice(&fs::read(marker)?)?;
        ensure!(data["version"]==1 && data["completed"]==true,"이전 완료 기록을 확인하세요.");
    }
    Ok(())
}

fn old_library(locations:&Locations)->Result<Option<&Path>>{
    for dir in &locations.older {
        if !ordinary(dir)? {continue;}
        if dir.file_name().is_some_and(|n|n=="data") && !dir.join("library.db").try_exists()? {
            let path=dir.join("config.json");
            if !ordinary(&path)? || !path.is_file() || path.metadata()?.len()>64*1024*1024
                || !serde_json::from_slice::<Value>(&fs::read(path)?).is_ok_and(|v|v["libraries"].is_array()){
                continue;
            }
        }
        valid_pair(dir)?;
        return Ok(Some(dir));
    }
    Ok(None)
}

pub(super) fn install(locations:&Locations,offline:bool)->Result<Origin>{
    let active=&locations.active;
    let parent=active.parent().context("저장 폴더를 찾을 수 없습니다.")?;
    let pending=parent.join(PENDING);
    let interrupted=ordinary(&pending)?;
    if interrupted {
        ensure!(pending.is_file() && pending.metadata()?.len()<128 && fs::read(&pending)?==b"portable-data-migration",
            "이전 작업의 중단 기록을 확인하세요.");
    }
    if ordinary(active)? {
        verified_marker(active)?;
        valid_pair(active)?;
        if interrupted {fs::remove_file(&pending)?;}
        return Ok(Origin::Existing);
    }
    let backup=parent.join(BACKUP);
    let (selected,origin)=if interrupted {
        valid_pair(&backup).context("중단된 이전 작업의 백업을 확인하세요.")?;
        (Some(backup.as_path()),Origin::Restored)
    }else if offline {
        return Ok(Origin::Offline);
    }else if let Some(old)=old_library(locations)?{
        (Some(old),Origin::Migrated)
    }else{
        ensure!(!ordinary(&backup)?,"이전 데이터 백업이 있습니다. 저장 폴더를 먼저 확인하세요.");
        (None,Origin::Created)
    };

    let mut builder=fs::DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o700);
    builder.recursive(true).create(parent)?;
    let mut staging=tempfile::Builder::new();
    staging.prefix(".BookManagerData-migration-");
    #[cfg(unix)]
    staging.permissions(fs::Permissions::from_mode(0o700));
    let stage=staging.tempdir_in(parent)?;
    let dir=stage.path();
    if let Some(old)=selected {
        copy::tree(old,dir)?;
        verified_marker(dir)?;
        copy::covers(dir,old,active)?;
        if locations.portable.as_deref()==Some(old) {
            publish(&dir.join(MARKER),&serde_json::to_vec(&json!({"version":1,"completed":true,"source":old}))?)?;
        }
    }else{
        seed::create(dir)?;
    }
    verified_marker(dir)?;
    validate_stage(dir)?;
    ensure!(!ordinary(active)?,"다른 앱에서 저장 폴더를 만들었습니다. 다시 시작해 주세요.");
    fs::rename(dir,active)?;
    if interrupted {fs::remove_file(&pending)?;}
    Ok(origin)
}

#[cfg(test)]
mod tests;

#[cfg(feature="visual-checks")]
pub(crate) fn verify_fixture()->Result<()>{
    let active=source().context("임시 서재가 필요합니다.")?;
    let dir=active.parent().context("임시 서재 상위 경로가 없습니다.")?;
    ensure!(dir.canonicalize()?==dir && dir.parent()==Some(std::env::temp_dir().canonicalize()?.as_path())
        && dir.file_name().is_some_and(|n|n.to_string_lossy().starts_with("bm-startup-"))
        && active==dir.join("catalog") && root()==dir.join("rust") && !root().is_symlink()
        && annotation_source().is_none(),"격리된 임시 서재만 사용할 수 있습니다.");
    let portable=dir.join("data");
    let locations=Locations{active,older:vec![portable.clone()],portable:Some(portable)};
    let origin=install(&locations,false)?;
    let lib=crate::shared::open()?.context("임시 서재를 열 수 없습니다.")?;
    let db=lib.shared.as_ref().context("임시 서재가 연결되지 않았습니다.")?.read()?;
    let page:Option<i64>=db.query_row("SELECT MAX(page_index) FROM reading_states",[],|row|row.get(0))?;
    println!("{}",json!({"origin":format!("{origin:?}"),"books":lib.books.len(),"roots":lib.roots.len(),
        "reading":lib.reading.len(),"page":page}));
    Ok(())
}
