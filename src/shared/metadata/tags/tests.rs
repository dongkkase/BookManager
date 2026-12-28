use super::*;
use std::io::Write;
use zip::{ZipWriter,write::SimpleFileOptions};

pub(super) fn seed(path:&Path,xml:Option<&str>)->Result<()> {
    let mut zip=ZipWriter::new(File::create(path)?);
    zip.start_file("01.jpg",SimpleFileOptions::default())?;
    zip.write_all(&[7;1000])?;
    if let Some(xml)=xml {
        zip.start_file("ComicInfo.xml",SimpleFileOptions::default())?;
        zip.write_all(xml.as_bytes())?;
    }
    zip.finish()?;
    Ok(())
}

#[test]
fn remove_case_match_and_merge_compatibility_have_separate_rules()->Result<()> {
    let fields=Fields::from([("genre","가, 가, Ga, GA, ga\nA/B".into()),("tags","가, 가, 나".into())]);
    let summary=selection::summarize([&fields,&fields].into_iter());
    assert_eq!(summary[0].len(),5);
    assert_eq!(summary[1].len(),2);
    assert!(summary.iter().flatten().all(|v|v.count==2));
    let remove=Input::Remove([HashSet::from(["가".to_owned(),"Ga".to_owned()]),HashSet::new()]);
    assert_eq!(remove.edits(&fields,Fields::new()),Fields::from([("genre","GA, ga, A/B".into())]));
    assert_eq!(merge("abc, ＤＥＦ, æ, 가/나","ABC, def, Æ, 가/나, a, ㅏ"),"abc, ＤＥＦ, æ, 가/나, a, ㅏ");
    let add=|s:String|Input::Add{values:[String::new(),s],auto:false}.checked();
    assert!(add("x\u{0}".into()).is_err());
    assert!(add("x".repeat(20001)).is_err());
    assert!(add((0..201).map(|n|n.to_string()).collect::<Vec<_>>().join(",")).is_err());
    assert!(add(",  ,".into()).is_err());
    assert!(add("A,a,c / d".into()).is_ok());
    Ok(())
}

#[test]
fn tag_choices_keep_distinct_case_variants_in_korean_numeric_order() {
    let fields = Fields::from([("tags", "TAG, TaG, 태그10, tag, 태그2, Tag, TaG".into())]);
    let labels = selection::summarize([&fields].into_iter());
    let names = labels[1].iter().map(|v| v.text.as_str()).collect::<Vec<_>>();
    assert_eq!(names, ["태그2", "태그10", "tag", "Tag", "TaG", "TAG"]);
    assert!(labels[1].iter().all(|v| v.count == 1));
}

#[test]
fn grouped_volume_and_chapter_numbers_only_infer_count_when_unambiguous() {
    let names=["one/만화 001권 (완결)","two/만화 Volume 003","two/만화 V.2 Ch 2.5","two/abc 第3巻","one/abc 第7巻",
        "one/다름 01화","one/다름 02권","one/4-6권","one/123","one/005","one/abc chapter 12.5",
        "two/no number","one/p 2147483648권","one/다른 0화","two/미상 03화","two/미상 4권~6권"];
    let series=Fields::from([("series","미상".into())]);
    let empty=Fields::new();
    let files=names.map(|v|PathBuf::from(format!("{v}.cbz")));
    let (values,skipped)=selection::numbers(files.iter().zip(names).map(|(p,n)|(p.as_path(),if n.contains('~') {&series} else {&empty})));
    assert_eq!(skipped,9);
    let counts=values.iter().map(|v|get(v,"volume_count")).collect::<Vec<_>>();
    assert_eq!(counts,["3","3","3","7","7","","","","123","123","","","","","",""]);
    assert_eq!(get(&values[2],"volume"),"2");
    assert_eq!(get(&values[2],"number"),"2.5");
    assert_eq!(get(&values[5],"number"),"1");
    assert_eq!(get(&values[10],"number"),"12.5");
    assert_eq!(get(&values[13],"number"),"0");
}

#[test]
fn scan_only_checked_cbz_reject_links_deduplicate_and_keep_preview_read_only()->Result<()> {
    let dir=tempfile::Builder::new().prefix("bm-tags-").tempdir()?;
    let root=dir.path().canonicalize()?;
    for name in ["1","bak",".old"] {
        fs::create_dir(root.join(name))?;
        seed(&root.join(name).join("1권.cbz"),Some("<ComicInfo><Tags>x2,x10,x1,보관</Tags></ComicInfo>"))?;
    }
    let first=root.join("1/1권.cbz");
    let bytes=fs::read(&first)?;
    seed(&root.join("책 3권.CBZ"),None)?;
    seed(&root.join("책 4권.zip"),None)?;
    seed(&root.join("기타.cbz"),None)?;
    fs::hard_link(root.join("기타.cbz"),root.join("hard.cbz"))?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(&first,root.join("sym.cbz"))?;
    let p=Job::default();
    let paths=[root.clone(),first.clone()];
    let scan=Scan::read(None,&paths,false,false,&p)?;
    assert_eq!((scan.found,scan.count(),scan.errors.len(),scan.missing),(4,1,2,1));
    let labels=scan.labels[1].iter().map(|v|v.text.as_str()).collect::<Vec<_>>();
    assert_eq!(labels,["보관","x1","x2","x10"]);
    let values=Input::Remove([HashSet::new(),HashSet::from(["x2".to_owned()])]);
    let plan=scan.preview(values.clone(),true,&p)?;
    assert_eq!(plan.copies,bytes.len() as u64);
    assert!(plan.growth>0 && plan.growth==plan.temporary);
    assert_eq!(fs::read(&first)?,bytes);
    let add=Scan::read(None,&paths,false,true,&p)?;
    assert_eq!(add.count(),2);
    assert!(add.preview(values.clone(),false,&p).is_err());
    let plan=add.preview(Input::Add{values:["추가".into(),String::new()],auto:true},false,&p)?;
    assert_eq!((plan.len(),plan.copies,plan.skipped),(2,0,0));
    assert_eq!(fs::read(&first)?,bytes);
    fs::write(&first,b"changed")?;
    assert!(scan.preview(values,true,&p).is_err());
    Ok(())
}
