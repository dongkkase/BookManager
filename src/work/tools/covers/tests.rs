use super::*;
use crate::shared::metadata::Draft;

fn queue(root:&Path)->Result<Queue> {
    let p=Progress::default();
    let mut q=Queue::default();
    for name in ["left/같음/1.txt","left/같음/2.txt","right/같음/1.txt","left/같음/sub/3.txt"] {
        let path=root.join(name);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(&path,name)?;
        let mut f=Source::inspect(path,Tab::Tools,&p)?;
        f.meta=Some(Box::new(Draft::default()));
        q.files.push(f);
    }
    q.check_all(true);
    q.active=Some(0);
    Ok(q)
}

#[::core::prelude::v1::test]
fn similarly_named_groups_and_nested_folders_are_independent()->Result<()> {
    let tmp=tempfile::tempdir()?;
    let mut q=queue(tmp.path())?;
    let mut groups=Groups::default();
    groups.build(&q);
    assert_eq!(groups.items.len(),3);
    assert_eq!(groups.items[0].indexes,[0,1]);
    groups.closed.insert(groups.items[0].path.clone());
    groups.build(&q);
    assert_eq!(groups.rows.len(),5);
    assert_eq!(groups.positions[&0],0);
    q.toggle(0);
    let path=q.files[0].path.clone();
    groups.remove(&mut q,0);
    assert_eq!(q.files.len(),2);
    assert_eq!(q.checked,2);
    assert!(path.exists());
    assert_eq!(groups.items.len(),2);
    assert_ne!(Scope::for_book(&path,true),Scope::for_book(&q.files[0].path,true));
    assert_ne!(Scope::for_book(&path,true),Scope::for_book(&path,false));
    Ok(())
}

#[::core::prelude::v1::test]
fn cover_search_handles_volume_markers_without_losing_numeric_titles() {
    use unicode_normalization::UnicodeNormalization;

    for (name, title) in [
        ("마귀 001화.zip", "마귀"),
        ("마귀001화.cbz", "마귀"),
        ("마귀 제12권 (완결).zip", "마귀"),
        ("마귀 001~100화.zip", "마귀"),
        ("마귀 1권-12권.cbz", "마귀"),
        ("마귀 [001-100] (완결).zip", "마귀"),
        ("마계 001화_고해상도_전체판.zip", "마계"),
        ("마귀 1권 001화.zip", "마귀"),
        ("Book vol3 [digital].zip", "Book"),
        ("Book Vol. 03-04.zip", "Book"),
        ("Book Volume 3.zip", "Book"),
        ("Book Chapter 12.cbz", "Book"),
        ("作品 第12巻.cbz", "作品"),
        (r"C:\library\마귀 001화.zip", "마귀"),
        ("/library/마귀 제12권.zip", "마귀"),
        ("1984.zip", "1984"),
        ("86 001화.cbz", "86"),
        ("1984 제1권.zip", "1984"),
        ("Fahrenheit 451.epub", "Fahrenheit 451"),
        ("Match 12.cbz", "Match 12"),
        ("20세기 소년.zip", "20세기 소년"),
        ("제5도살장.zip", "제5도살장"),
        ("노트 1권의 비밀.zip", "노트 1권의 비밀"),
        ("1화.zip", "1화"),
    ] {
        assert_eq!(web::search_title(Path::new(name), false), title, "{name}");
        assert_eq!(web::search_title(Path::new(&name.nfd().collect::<String>()), false), title, "{name}");
    }
    assert_eq!(web::search_title(Path::new("Dr. Stone 1권"), true), "Dr. Stone");
    assert_eq!(web::search_title(Path::new("별빛 여행 1~12권 (완결)"), true), "별빛 여행");
}

#[::core::prelude::v1::test]
fn queue_keys_visit_visible_books_only_and_folding_keeps_choices() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let q = queue(tmp.path())?;
    let mut groups = Groups::default();
    groups.build(&q);
    groups.fold(0);
    assert_eq!(groups.adjacent(Some(0), "home"), Some(2));
    assert_eq!(groups.adjacent(Some(2), "up"), Some(2));
    assert_eq!(groups.adjacent(Some(2), "down"), Some(3));
    groups.toggle_all();
    assert_eq!(groups.adjacent(None, "home"), Some(0));
    assert_eq!(groups.adjacent(None, "end"), Some(3));
    groups.toggle_all();
    assert_eq!(groups.adjacent(None, "down"), None);
    assert_eq!(q.checked, 4);
    assert_eq!(q.active, Some(0));
    Ok(())
}
