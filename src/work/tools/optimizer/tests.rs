use super::*;
use super::scan::{Listing,Rules,Scope,State};
use std::fs;

fn fixture()->Result<(tempfile::TempDir,PathBuf)> {
    let tmp=tempfile::Builder::new().prefix("bm-names-").tempdir()?;
    let root=tmp.path().canonicalize()?;
    for folder in ["자료","bak",".숨김","자료/아래"] {fs::create_dir_all(root.join(folder))?;}
    for name in ["ㅎㅏㄴㄱㅡㄹ.TXT","ㅎㅏㄴㄱㅡㄹ.bak.txt","자료/ㅎㅏㄴㄱㅡㄹ.cbz","자료/아래/ㅇㅣㄹㅣ.mp3",
        ".숨김/ㅁㅗㄱㄹㅗㄱ.ttf","bak/그림 ㅂㅐㄱㅇㅓㅂ.zip","검토 ㄱㅣ.dat","보존 ㄱㅏ.txt","보존 가.txt","정상.txt"] {
        fs::write(root.join(name),b"broken book contents should not matter")?;
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("자료"),root.join("연결"))?;
        std::os::unix::fs::symlink(root.join("정상.txt"),root.join("ㅇㅕㄴㄱㅕㄹ.txt"))?;
    }
    Ok((tmp,root))
}

#[::core::prelude::v1::test]
fn scan_only_names_skips_links_and_handles_overlapping_inputs_and_options()->Result<()> {
    let (_tmp,root)=fixture()?;
    let files=[root.join("ㅎㅏㄴㄱㅡㄹ.TXT"),root.clone(),root.join("자료")];
    let p=Progress::default();
    let scan=|rules:&Rules|Listing::scan(&files,rules,&HashSet::new(),vec![],&p);
    let mut opts=Rules::default();
    let first=scan(&opts)?;
    assert_eq!(first.scanned,7);
    assert_eq!(first.rows.len(),5);
    assert_eq!(first.rows.iter().filter(|v|v.checked).count(),3);
    assert!(first.rows.iter().any(|v|v.state==State::Occupied && !v.checked));
    assert!(first.rows.iter().any(|v|v.review && !v.checked && v.valid()));
    opts.scope=Scope::Books;
    assert_eq!(scan(&opts)?.rows.len(),4);
    opts.scope=Scope::Custom;
    opts.custom=" *.txt, cbz; .TTF ".into();
    assert_eq!(scan(&opts)?.rows.len(),3);
    opts.hidden=true;
    opts.backup=true;
    assert_eq!(scan(&opts)?.rows.len(),5);
    opts.recursive=false;
    assert_eq!(scan(&opts)?.rows.len(),4);
    opts.compat=false;
    opts.modern=false;
    assert!(scan(&opts).is_err());
    opts.compat=true;
    opts.custom="a/1".into();
    assert!(scan(&opts).is_err());
    p.cancel();
    assert!(scan(&Rules::default()).is_err());
    Ok(())
}

#[::core::prelude::v1::test]
fn manual_edits_conflict_only_in_the_same_folder_and_versions_are_rechecked()->Result<()> {
    let (_tmp,root)=fixture()?;
    let p=Progress::default();
    let scan=|prior|Listing::scan(std::slice::from_ref(&root),&Rules::default(),&HashSet::new(),prior,&p);
    let mut found=scan(vec![])?;
    let a=found.rows.iter().position(|v|v.name=="ㅎㅏㄴㄱㅡㄹ.TXT").unwrap();
    let b=found.rows.iter().position(|v|v.name.starts_with("보존")).unwrap();
    found.rows[b].next="한글.txt".into();
    found.rows[b].state=found.rows[b].examine();
    found.conflicts();
    assert!(found.rows[a].duplicate && found.rows[b].duplicate);
    found.rows[b].next="수정.txt".into();
    found.conflicts();
    assert!(found.rows[b].valid());
    let next=scan(found.rows)?;
    assert_eq!(next.rows[b].next,"수정.txt");
    fs::write(&next.rows[b].path,b"replacement")?;
    assert_eq!(next.rows[b].examine(),State::Stale);
    assert_eq!(scan(next.rows)?.rows[b].next,"보존 가.txt");
    Ok(())
}

#[::core::prelude::v1::test]
fn dropped_files_stay_in_first_seen_folder_and_file_order() -> Result<()> {
    let (_tmp, root) = fixture()?;
    let files = ["자료/ㅎㅏㄴㄱㅡㄹ.cbz", "검토 ㄱㅣ.dat", "자료/ㄱㅏ.txt", "보존 ㄱㅏ.txt"].map(|name| root.join(name));
    fs::write(&files[2], b"test")?;
    let paths = Listing::scan(&files, &Rules::default(), &HashSet::new(), vec![], &Progress::default())?.rows;
    assert_eq!(paths.iter().map(|r| &r.path).collect::<Vec<_>>(), [&files[0], &files[2], &files[1], &files[3]]);
    Ok(())
}
