use super::*;
use anyhow::Result;
use tree::Row;

#[::core::prelude::v1::test]
fn metadata_editor_uses_full_field_names_without_changing_list_headings() {
    use super::fields::{editor_label, field_name};
    interface::with_language(0, || {
        assert_eq!(editor_label(Media::Comic, "alternate_count"), "대체 시리즈\n전체 권수");
        assert_eq!(editor_label(Media::Comic, "rating"), "커뮤니티 평점\n(0-10)");
        assert_eq!(field_name(Media::Comic, "alternate_count"), "대체 시리즈 전체 권수");
        assert_eq!(field_name(Media::Comic, "rating"), "커뮤니티 평점 (0–10)");
    });
    interface::with_language(1, || {
        assert_eq!(editor_label(Media::Comic, "volume"), "Volume");
        assert_eq!(editor_label(Media::Comic, "number"), "Chapter");
        assert_eq!(interface::tr("권"), "Vol");
        assert_eq!(editor_label(Media::Book, "volume"), "Series No.");
    });
    interface::with_language(2, || {
        assert_eq!(editor_label(Media::Comic, "number"), "話数");
        assert_eq!(editor_label(Media::Comic, "writer"), "ストーリー");
        assert_eq!(editor_label(Media::Audio, "writer"), "アーティスト");
    });
}

#[::core::prelude::v1::test]
fn queue_titles_keep_volume_suffixes_separate_from_the_truncated_stem() {
    for (stem, head, tail) in [
        ("여행 제 01권", "여행", " 제 01권"),
        ("Winter Vol. 12.5", "Winter", " Vol. 12.5"),
        ("산책 [111화]", "산책 [", "111화]"),
        ("기록_02", "기록", "_02"),
        ("03.5", "", "03.5"),
        ("제5장 후기", "제5장 후기", ""),
    ] {
        assert_eq!(rules::display_stem(stem), (head, tail));
    }
}

pub(super) fn setup(dir:&Path)->Result<(Queue,tree::Tree)> {
    let mut q=Queue::default();
    for name in ["서재/첫 책 02권.txt","서재/첫 책 03권.txt","둘/산책.txt","서재/끝.pdf"] {
        let path=dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap())?;
        let bytes:&[u8]=if name.ends_with(".pdf") {include_bytes!("../../../examples/books/01 Coast.pdf")} else {b"content"};
        std::fs::write(&path,bytes)?;
        let p=Progress::default();
        let mut f=Source::inspect(path.clone(),Tab::Metadata,&p)?;
        let mut draft=Draft::load(None,&path,&f.stamp,f.fields.clone(),Fields::new(),&p)?;
        f.fields.insert("number","7.20".into());
        f.fields.insert("publisher","keep".into());
        draft.original=f.fields.clone();
        draft.saved=f.fields.clone();
        f.meta=Some(Box::new(draft));
        q.files.push(f);
    }
    q.checked=q.files.len();
    q.active=Some(0);
    let mut tree=tree::Tree::default();
    tree.build(&q);
    Ok((q,tree))
}

#[::core::prelude::v1::test]
fn loading_and_applying_series_metadata_use_distinct_filename_rules() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut q, _) = setup(dir.path())?;
    let book = &mut q.files[0];
    interface::with_language(interface::language("en"), || {
        book.path = dir.path().join("Saved_2.cbz");
        let initial = rules::infer(book, false);
        assert_eq!(get(&initial, "title"), "Saved_2");
        assert_eq!(get(&initial, "series"), "Saved_");
        assert_eq!(get(&initial, "volume"), "");
        assert_eq!(get(&initial, "format"), "Manga");
        assert_eq!(get(&initial, "language"), "ko");
        let completed = rules::infer(book, true);
        assert_eq!(get(&completed, "title"), "Saved_2");
        assert_eq!(get(&completed, "volume"), "");

        book.path = dir.path().join("[스캔] 여행 - 02.cbz");
        let completed = rules::infer(book, true);
        assert_eq!(get(&completed, "title"), "여행 Vol. 02");
        assert_eq!(get(&completed, "volume"), "2");
        book.path = dir.path().join("여행 Vol.03.40.epub");
        let initial = rules::infer(book, false);
        assert_eq!(get(&initial, "language"), "en");
        assert_eq!(get(&initial, "series"), "여행");
        assert_eq!(get(&initial, "volume"), "3.4");
        assert_eq!(get(&rules::infer(book, true), "volume"), "3.40");
    });
    Ok(())
}

#[::core::prelude::v1::test]
fn comic_draft_retains_volume_padding_until_an_explicit_renumber() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut q, _) = setup(dir.path())?;
    let source = &mut q.files[0];
    assert_eq!(get(&rules::infer(source, false), "volume"), "2");
    source.path = dir.path().join("서재/첫 책 02권.cbz");
    assert_eq!(get(&rules::infer(source, false), "volume"), "02");
    assert_eq!(get(&rules::infer(source, true), "volume"), "2");
    source.path = dir.path().join("서재/첫 책 02.5권.cbz");
    assert_eq!(get(&rules::infer(source, false), "volume"), "");
    Ok(())
}

#[::core::prelude::v1::test]
fn batch_edits_follow_the_group_and_media_while_save_follows_checks()->Result<()> {
    let dir=tempfile::tempdir()?;
    let (mut q,tree)=setup(dir.path())?;
    q.toggle(1);
    assert_eq!(tree.group(0),[0,1,3]);
    let values=q.files[0].values_mut(true);
    values.insert("writer","이름".into());
    values.insert("number","100".into());
    assert_eq!(actions::apply(&mut q,&tree,Action::ApplySeries,false),2);
    assert_eq!(get(&q.files[1].fields,"writer"),"이름");
    assert_eq!(get(&q.files[1].fields,"title"),"첫 책 03권");
    assert_eq!(get(&q.files[1].fields,"volume"),"3");
    assert_eq!(get(&q.files[1].fields,"number"),"7.20");
    assert_eq!(get(&q.files[1].fields,"publisher"),"keep");
    assert!(q.files[1].values(true).is_empty());
    assert_eq!(get(&q.files[2].fields,"writer"),"");
    assert_eq!(get(&q.files[3].fields,"writer"),"");
    q.active=Some(1);
    assert_eq!(save::targets(&q,true).map(|(i,_)|i).collect::<Vec<_>>(),[0,2,3]);
    assert_eq!(save::targets(&q,false).next().unwrap().0,1);
    assert_eq!(actions::apply(&mut q,&tree,Action::ApplyCurrent,true),1);
    assert_eq!(get(&q.files[1].fields,"publisher"),"");
    assert_eq!(actions::apply(&mut q,&tree,Action::Reset,false),2);
    assert_eq!(get(&q.files[1].fields,"publisher"),"keep");
    Ok(())
}

#[::core::prelude::v1::test]
fn series_reset_only_discards_txt_artwork_drafts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut q, tree) = setup(dir.path())?;
    for index in [0, 1, 3] {
        q.files[index].meta.as_mut().unwrap().change = Change::Remove;
        q.files[index].fields.insert("publisher", "draft".into());
    }
    assert_eq!(actions::apply(&mut q, &tree, Action::Reset, false), 2);
    for index in [0, 1] {
        assert!(!q.files[index].meta.as_ref().unwrap().change.changed());
        assert_eq!(get(&q.files[index].fields, "publisher"), "keep");
    }
    assert_eq!(get(&q.files[3].fields, "publisher"), "draft");
    q.active = Some(3);
    assert_eq!(actions::apply(&mut q, &tree, Action::Reset, false), 1);
    assert!(q.files[3].meta.as_ref().unwrap().change.changed());
    assert_eq!(get(&q.files[3].fields, "publisher"), "keep");
    Ok(())
}

#[::core::prelude::v1::test]
fn removing_checked_books_keeps_the_original_list_position_and_drafts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut q, mut tree) = setup(dir.path())?;
    let paths = q.files.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
    q.check_all(false);
    q.toggle(0);
    q.toggle(1);
    q.files[3].fields.insert("publisher", "edited".into());
    tree.select(&mut q, Row::File(1), false);
    q.remove_checked(Tab::Metadata);
    tree.build(&q);
    assert_eq!(q.active, Some(1));
    assert_eq!(q.checked, 0);
    assert_eq!(q.files[1].path, paths[3]);
    assert_eq!(get(&q.files[1].fields, "publisher"), "edited");
    q.toggle(0);
    q.remove_checked(Tab::Metadata);
    assert_eq!(q.active, Some(0));
    assert_eq!(q.files[0].path, paths[3]);
    assert!(paths.iter().all(|p| p.exists()));
    Ok(())
}

#[::core::prelude::v1::test]
fn folding_the_queue_keeps_the_draft_and_navigates_from_the_visible_parent() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut q, mut tree) = setup(dir.path())?;
    tree.select(&mut q, Row::File(3), false);
    q.toggle(0);
    q.files[3].fields.insert("publisher", "draft".into());
    let checked = q.checked;
    let m = tree::Metrics::new();
    tree.toggle_groups(q.active);
    assert_eq!(tree.rows.len(), 2);
    assert!(tree.all_closed());
    assert_eq!(m.top(&tree, 1), m.header + 1.);
    assert_eq!(m.at(&tree, m.header + 0.5), 0);
    assert_eq!(tree.position(Row::File(3)), 0);
    assert_eq!(q.active, Some(3));
    tree.toggle_groups(q.active);
    assert_eq!(tree.rows.len(), 6);
    assert_eq!(tree.cursor, 3);
    assert_eq!(m.top(&tree, 4), m.header + 3. * m.file + 1.);
    assert_eq!(m.at(&tree, m.top(&tree, 4) - 0.5), 3);
    assert_eq!(q.checked, checked);
    assert_eq!(get(&q.files[3].fields, "publisher"), "draft");
    tree.toggle_groups(q.active);
    tree.step(&mut q, 1);
    assert_eq!(tree.selected, Some(1));
    assert_eq!(q.active, None);
    Ok(())
}

#[::core::prelude::v1::test]
fn removing_a_selected_group_leaves_no_implicit_target_for_edits() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut q, mut tree) = setup(dir.path())?;
    tree.select(&mut q, Row::Group(0), true);
    tree.remove(&mut q, Row::Group(0));
    assert_eq!(q.files.len(), 1);
    assert!(q.active.is_none() && tree.selected.is_none());
    tree.step(&mut q, 1);
    assert_eq!(tree.selected, Some(0));
    tree.step(&mut q, 1);
    assert_eq!(q.active, Some(0));
    Ok(())
}

#[::core::prelude::v1::test]
fn removal_reselects_a_neighbor_and_never_touches_files()->Result<()> {
    let dir=tempfile::tempdir()?;
    let (mut q,mut tree)=setup(dir.path())?;
    let paths=q.files.iter().map(|f|f.path.clone()).collect::<Vec<_>>();
    tree.select(&mut q,Row::Group(0),true);
    assert!(tree.closed(0));
    assert_eq!(q.active,None);
    tree.step(&mut q,1);
    assert_eq!(tree.selected,Some(1));
    tree.select(&mut q,Row::File(0),false);
    tree.remove(&mut q,Row::File(0));
    assert_eq!(q.files[q.active.unwrap()].path,paths[1]);
    tree.remove(&mut q,Row::Group(0));
    assert_eq!(q.files.len(),1);
    assert_eq!(q.files[q.active.unwrap()].path,paths[2]);
    assert!(paths.iter().all(|p|p.exists()));
    Ok(())
}

#[::core::prelude::v1::test]
fn combined_picker_splits_first_genre_and_deduplicates_case_and_delimiters() {
    let mut fields=Fields::from([("genre","판타지".into()),("tags","SF, SF;sf、Drama".into())]);
    rules::toggle(&mut fields,"genre","판타지",true);
    assert_eq!(get(&fields,"genre"),"SF");
    assert_eq!(get(&fields,"tags"),"Drama");
    rules::toggle(&mut fields,"genre","만화",true);
    assert_eq!(get(&fields,"tags"),"Drama, 만화");
}

#[::core::prelude::v1::test]
fn metadata_edit_time_prefers_xmp_and_keeps_bad_dates_literal() {
    let fields=Fields::from([("pdf_metadata","2026-01-01T17:30:00Z".to_owned()),("pdf_modified","2020-04-30".to_owned()),
        ("modified","2020-15-90".to_owned())]);
    assert_eq!(rules::date(Media::Pdf,&fields),"2026-01-02 02:30:00");
    assert_eq!(rules::date(Media::Comic,&fields),"2020-15-90");
    assert_eq!(rules::date(Media::Book,&fields),"No Data");
    assert_eq!(rules::date(Media::Text,&Fields::new()),"No Data");
}

#[::core::prelude::v1::test]
fn cover_series_tracks_the_current_text_draft_without_touching_pdf_or_another_group()->Result<()> {
    let dir=tempfile::tempdir()?;
    let (mut q,tree)=setup(dir.path())?;
    let pic=Candidate::new(include_bytes!("../../../assets/app.png"))?;
    assert_eq!(covers::spread(&mut q,&tree,Some(pic.clone())),1);
    let change=|i:usize,q:&Queue|q.files[i].meta.as_ref().unwrap().change.clone();
    let Change::Set(data)=change(1,&q) else {panic!()};
    assert_eq!(pic.bytes()?,data.bytes()?);
    q.files[0].meta.as_mut().unwrap().change=Change::Remove;
    assert_eq!(covers::spread(&mut q,&tree,Some(pic)),1);
    assert!(matches!(change(1,&q),Change::Remove));
    assert!(matches!((change(2,&q),change(3,&q)),(Change::Keep,Change::Keep)));
    Ok(())
}

#[::core::prelude::v1::test]
fn automatic_titles_use_the_ui_language_and_keep_padded_decimal_chapters() -> Result<()> {
    let home = tempfile::tempdir()?;
    let (mut queue, tree) = setup(home.path())?;
    queue.files[0].path = home.path().join("서재/[팀] 첫 책 Vol. 03.txt");
    queue.files[1].path = home.path().join("서재/첫 책 제001.5화.txt");
    interface::with_language(interface::language("en"), || {
        let book = &mut queue.files[1];
        book.fields.remove("number");
        rules::complete(book, None, false);
        assert_eq!(get(&book.fields, "number"), "1.5");
        book.fields.insert("number", "98".into());
        rules::complete(book, None, false);
        assert_eq!(get(&book.fields, "number"), "98");
        assert_eq!(actions::apply(&mut queue, &tree, Action::Infer("title"), false), 2);
        assert_eq!(get(&queue.files[0].fields, "title"), "첫 책 Vol. 03");
        assert_eq!(get(&queue.files[1].fields, "title"), "첫 책 Ch. 001.5");
        assert_eq!(get(&queue.files[0].fields, "volume"), "3");
        assert_eq!(get(&queue.files[1].fields, "number"), "1.5");
    });
    interface::with_language(interface::language("ko"), || {
        let book = &mut queue.files[1];
        rules::complete(book, Some("title"), false);
        assert_eq!(get(&book.fields, "title"), "첫 책 001.5화");
    });
    Ok(())
}

#[::core::prelude::v1::test]
fn individual_automatic_fields_follow_type_and_group_without_using_the_save_checkboxes() -> Result<()> {
    let home = tempfile::tempdir()?;
    let (mut queue, tree) = setup(home.path())?;
    let group = &tree.groups[tree.parent(0)];
    assert_eq!(group.targets(Media::Text), 2);
    assert_eq!(group.targets(Media::Pdf), 1);
    let before = group.checked(&queue);
    queue.toggle(1);
    assert_eq!(group.checked(&queue), before - 1);
    for file in &mut queue.files { file.fields.insert("title", "수정한 제목".to_owned()); }
    assert_eq!(actions::apply(&mut queue, &tree, Action::Infer("title"), false), 2);
    for (i, file) in queue.files.iter().enumerate() {
        assert_eq!(get(&file.fields, "title") == "수정한 제목", i >= 2);
    }
    assert_eq!(group.checked(&queue), before - 1);
    Ok(())
}
