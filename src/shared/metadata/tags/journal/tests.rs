use super::*;
use super::super::tests::seed;
use std::io::{Seek,SeekFrom};

struct Trial {
    _temp:tempfile::TempDir,
    root:PathBuf,
    source:PathBuf,
    original:Vec<u8>,
    id:String,
    payload:Vec<u8>,
    temp:PathBuf,
    backup:Option<PathBuf>,
}

fn crash(backup:bool)->Result<Trial> {
    let temp=tempfile::Builder::new().prefix("bm-crash-").tempdir()?;
    let books=temp.path().canonicalize()?;
    let source=books.join("테스트 2권.cbz");
    let root=books.join("rust");
    seed(&source,Some("<ComicInfo><Genre>변경 전</Genre></ComicInfo>"))?;
    let original=fs::read(&source)?;
    let p=Job::default();
    let scan=Scan::read(None,std::slice::from_ref(&source),false,true,&p)?;
    let plan=scan.preview(Input::Add{values:["추가한 값".into(),"다른 값".into()],auto:true},backup,&p)?;
    let (guard,dir)=queue(&root)?;
    let (item,edit)=(&scan.rows[0],&plan.edits[0]);
    let mut file=disk::open(&source,false,false)?;
    let packet=item.packet(&mut file,&edit.changes)?;
    let payload=packet.bytes.clone();
    let mut j=Journal::begin(&dir,item,edit,&packet,backup)?;
    j.backup(&mut file,&p)?;
    j.prepare(packet)?;
    j.record("append-started")?;
    assert!(pending(&root).is_err());
    drop(guard);
    assert!(queue(&root).is_err());
    assert!(Item::load(&source,true).is_err());
    Ok(Trial{_temp:temp,root,source,original,payload,temp:j.head.temp(),id:j.head.id,backup:j.head.backup_path})
}

#[test]
fn finishes_full_adopts_unmodified_and_rolls_back_only_matching_partial_tails()->Result<()> {
    for backup in [false,true] {
        for steps in [0,1,2] {
            let case=crash(backup)?;
            let added=case.payload.len()*steps/2;
            File::options().append(true).open(&case.source)?.write_all(&case.payload[..added])?;
            let pending_items=pending(&case.root)?;
            assert_eq!(pending_items.len(),1);
            assert_eq!(pending_items[0].id,case.id);
            assert_eq!(pending_items[0].backup,case.backup);
            let restored=recover(&case.root,&case.id,&case.source,&Job::default())?;
            assert_eq!(restored.appended,steps==2);
            let content=fs::read(&case.source)?;
            if restored.appended {
                assert_eq!(content,[case.original.as_slice(),case.payload.as_slice()].concat());
                assert_eq!(get(&restored.changes,"volume_count"),"2");
                assert_eq!(get(&restored.fields,"tags"),"다른 값");
            } else {
                assert_eq!(content,case.original);
                assert!(restored.changes.is_empty());
            }
            if let Some(path)=case.backup {assert_eq!(fs::read(path)?,case.original);}
            assert!(!case.temp.exists());
            assert!(pending(&case.root)?.is_empty());
            assert_eq!(restored.journal, location(&case.root).join("history").join(format!("{}.jsonl", case.id)));
            assert!(restored.journal.is_file());
            assert!(recover(&case.root,&case.id,&case.source,&Job::default()).is_err());
            assert!(Item::load(&case.source,true)?.is_some());
        }
    }
    Ok(())
}

#[test]
fn refuses_unrelated_bytes_changed_source_backup_payload_owner_or_record_and_stays_pending()->Result<()> {
    for kind in ["appended","source","backup","payload","owner","journal","replaced"] {
        let case=crash(true)?;
        let mut extra=case.payload[..case.payload.len()-1].to_vec();
        if kind=="appended" {extra[0]^=1;}
        File::options().append(true).open(&case.source)?.write_all(&extra)?;
        let damage=|path:&Path|->Result<()> {
            let mut file=File::options().write(true).open(path)?;
            file.seek(SeekFrom::Start(0))?;
            Ok(file.write_all(b"bad")?)
        };
        match kind {
            "source"=>damage(&case.source)?,
            "backup"=>damage(case.backup.as_ref().unwrap())?,
            "payload"=>damage(&case.temp.join("append.bin"))?,
            "owner"=>damage(&marker(&case.source)?)?,
            "journal"=>damage(&location(&case.root).join(format!("{}.jsonl",case.id)))?,
            "replaced"=>{
                let previous=case.source.with_extension("prev");
                fs::rename(&case.source,&previous)?;
                fs::copy(previous,&case.source)?;
            }
            _=>{}
        }
        let before=fs::read(&case.source)?;
        assert!(recover(&case.root,&case.id,&case.source,&Job::default()).is_err(),"{kind}");
        assert_eq!(fs::read(&case.source)?,before);
        assert!(case.temp.is_dir() && marker(&case.source)?.exists());
        assert!(queue(&case.root).is_err());
    }
    Ok(())
}
