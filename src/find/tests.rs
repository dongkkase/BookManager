use super::{Action,Source,Found,Target,database,extract,LIMIT};
use crate::{Library,snapshot};
use anyhow::{Result,Context as _};
use rusqlite::Connection;
use std::path::{Path,PathBuf};
use unicode_normalization::UnicodeNormalization;
use super::update::{Progress,eligible};
use std::{fs,sync::atomic::Ordering::Relaxed};
use anyhow::ensure;

fn fixture(path: &Path) -> Source {
    let path = path.canonicalize().unwrap();
    Source { roots: vec![path.join("서가")], index: path.join("content_index/content.db"), shared:None, snapshot:None }
}

#[test]
fn literal_normalization_limits_dedup_and_partial_results() -> Result<()> {
    assert_eq!(extract::literal_query(" 걷기 OR \"Blue\" 걷기 *　Ｆ ").unwrap(),"\"걷기\"* AND \"or\"* AND \"blue\"* AND \"f\"*");
    assert!(extract::literal_query(&"A".repeat(4097)).is_err());
    let empty = |v:&str| Err(anyhow::anyhow!(v.to_owned()));
    let list: Vec<_> = (0..LIMIT+1).map(|i| PathBuf::from(format!("자료-{i}"))).collect();
    let merged = Found::merge(Ok(list.clone()),Ok((list.clone(),false)));
    assert_eq!(merged.paths.len(),LIMIT);
    assert!(merged.limited);
    let one = Found::merge(Ok(list[..2].to_vec()),Ok((list[1..3].to_vec(),false)));
    assert_eq!(one.paths,list[..3]);
    let partial = Found::merge(empty("db"),Ok((list[..1].to_vec(),false)));
    assert_eq!(partial.paths,list[..1]);
    let failure = partial.warning.unwrap();
    assert_eq!(failure.caption(Target::All), "파일 정보 검색에 실패했습니다.");
    assert_eq!(failure.caption(Target::Metadata), "서재를 검색할 수 없습니다.");
    let partial = Found::merge(Ok(list[..1].to_vec()),Err(anyhow::anyhow!("index")));
    assert_eq!(partial.paths,list[..1]);
    let failure = partial.warning.unwrap();
    assert_eq!(failure.caption(Target::All), "내용 검색에 실패했습니다.");
    assert_eq!(failure.caption(Target::Content), "서재를 검색할 수 없습니다.");
    let none = Found::merge(empty("db"),Err(anyhow::anyhow!("index")));
    assert!(none.paths.is_empty());
    let failure = none.warning.unwrap();
    assert_eq!(failure.caption(Target::All), "서재를 검색할 수 없습니다.");
    assert_eq!(failure.detail(), "파일 정보와 내용 검색에 실패했습니다.");
    Ok(())
}

#[test]
fn literal_metadata_search_scopes_paths_and_matches_decomposed_text() -> Result<()> {
    let home = tempfile::tempdir()?;
    let folder = home.path().join("library_");
    let db = Connection::open_in_memory()?;
    db.execute_batch("CREATE TABLE files(path TEXT, title TEXT, series TEXT, notes TEXT)")?;
    let hit = folder.join("자료.pdf");
    let miss = home.path().join("library1/다른.pdf");
    for path in [&hit,&miss] {
        db.execute("INSERT INTO files VALUES(?,'1%_책',NULL,?)",rusqlite::params![path.to_str(),"특수한 메모".nfd().collect::<String>()])?;
    }
    db.execute("INSERT INTO files VALUES(?,'123권',NULL,NULL)",[folder.join("두번째.pdf").to_str()])?;
    for q in ["%_", "특수한 메모","1%_"] {
        assert_eq!(database::file_info(&db,std::slice::from_ref(&folder),q)?,std::slice::from_ref(&hit));
    }
    assert!(database::file_info(&db,&[folder],"\" OR 1=1").unwrap().is_empty());
    Ok(())
}

#[test]
fn incremental_index_survives_failures_interruptions_and_offline_libraries() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let mut source = fixture(temp.path());
    let root = &source.roots[0];
    fs::create_dir(root)?;
    let file = root.join("원본.txt");
    fs::write(&file,"Hello 복원검사 고양이 고양이")?;
    let lib = Library::local(vec![root.to_owned()])?;
    assert_eq!(source.status()?.total,0);
    assert!(!source.index.exists());
    let docs = || eligible(&lib);
    source.apply(Action::Changes,docs(),None,&Progress::default(),extract::extract)?;
    assert_eq!(source.status()?.tokens,3);
    assert_eq!(source.body("hello 고양")?.0,std::slice::from_ref(&file));
    let db = source.index_db(false)?.unwrap();
    let tokens: Option<String> = db.query_row("SELECT tokens FROM document_terms_fts",[],|r|r.get(0))?;
    assert_eq!(tokens,None);
    drop(db);
    source.apply(Action::Changes,docs(),None,&Progress::default(),|_|panic!("unchanged file was read"))?;
    fs::write(&file,"새로 들어온 내용입니다")?;
    source.apply(Action::All,docs(),None,&Progress::default(),|_| anyhow::bail!("실패"))?;
    assert_eq!(source.body("고양")?.0.len(),1);
    let stop = Progress::default();
    source.apply(Action::All,docs(),None,&stop,|p| { stop.stop.store(true,Relaxed); extract::extract(p) })?;
    assert_eq!(source.body("고양")?.0.len(),1);
    source.apply(Action::Changes,docs(),None,&Progress::default(),extract::extract)?;
    assert!(source.body("고양")?.0.is_empty());
    assert_eq!(source.body("새로")?.0.len(),1);
    fs::rename(&source.roots[0],temp.path().join("분리"))?;
    source.apply(Action::All,vec![],None,&Progress::default(),extract::extract)?;
    assert_eq!(source.status()?.total,1);
    assert!(source.apply(Action::Clear,vec![],Some(2),&Progress::default(),extract::extract).is_err());
    let root = source.roots.pop().unwrap();
    source.roots.push(temp.path().join("other"));
    assert!(source.body("새로")?.0.is_empty());
    assert_eq!(source.status()?.total,0);
    source.roots = vec![root];
    source.apply(Action::Clear,vec![],Some(1),&Progress::default(),extract::extract)?;
    assert_eq!(source.status()?.total,0);
    assert_eq!(fs::read_to_string(temp.path().join("분리/원본.txt"))?, "새로 들어온 내용입니다");
    Ok(())
}

#[test]
fn unknown_index_versions_are_left_untouched() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let source = fixture(tmp.path());
    let db = source.index_db(true)?.unwrap();
    db.execute("UPDATE content_index_meta SET value='97'",[])?;
    drop(db);
    assert!(source.status().is_err());
    assert!(source.index_db(true).is_err());
    let db = Connection::open(&source.index)?;
    assert_eq!(db.query_row("SELECT value FROM content_index_meta",[],|r|r.get::<_,String>(0))?,"97");
    Ok(())
}

#[test]
fn native_text_formats_cover_korean_pdf_and_epub() -> Result<()> {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/books");
    for (ext,word) in [("epub","가게들이"),("pdf","blue")] {
        let path = fs::read_dir(&examples)?.flatten().map(|d|d.path()).find(|p|p.extension().is_some_and(|s|s == ext)).unwrap();
        let words = extract::extract(&path)?;
        assert_eq!(words.status,"ok");
        assert!(words.words.iter().any(|t|t == word));
    }
    Ok(())
}

#[test]
#[ignore = "requires separately verified, disposable catalog and FTS copies"]
fn existing_index_matches_the_existing_catalog() -> Result<()> {
    let root = PathBuf::from(std::env::var_os("BM_AUDIT_SNAPSHOT").context("snapshot")?);
    let index = PathBuf::from(std::env::var_os("BM_AUDIT_INDEX").context("index")?);
    ensure!(root.join("library.db").metadata()?.permissions().readonly() && index.is_file());
    let lib = snapshot::Snapshot::load(root).context("catalog")?;
    let mut source = Source::new(&lib)?;
    source.index = index;
    let status = source.status().context("status")?;
    let hits = source.body("the").context("body")?;
    assert!(!hits.0.is_empty());
    assert_eq!(hits.0.len(),lib.resolve_many(&hits.0).len());
    assert!(status.searchable>0);
    let info = source.metadata(".epub").context("meta")?;
    assert_eq!(info.len(),lib.resolve_many(&info).len());
    let total = eligible(&lib).len();
    let mut tags = super::tags::Counts::default();
    for i in 0..lib.registered().len() { tags.add(super::tags::BookTags::read(&lib, i)); }
    let counts = tags.finish();
    assert_eq!(counts.total,lib.registered().len());
    assert_eq!(counts.values[15].iter().map(|v| v.1).sum::<usize>(),lib.registered().len());
    println!("tag_categories={} tag_values={}",counts.values.iter().filter(|v| !v.is_empty()).count(),
        counts.values.iter().map(Vec::len).sum::<usize>());
    println!("indexed={} searchable={} eligible={} text_hits={} info_hits={}",status.total,status.searchable,total,hits.0.len(),info.len());
    Ok(())
}
