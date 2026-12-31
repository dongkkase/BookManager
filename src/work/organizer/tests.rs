use super::{Batch,Source,Progress,Queue,Tab,Path,layout,tree};
use anyhow::Result;
use std::{fs,io::{Cursor,Write}};
use zip::{ZipWriter,write::SimpleFileOptions};

fn zipped(entries:&[(&str,&[u8])])->Result<Vec<u8>> {
    let mut writer=ZipWriter::new(Cursor::new(Vec::new()));
    for (name,bytes) in entries {
        writer.start_file(*name,SimpleFileOptions::default())?;
        writer.write_all(bytes)?;
    }
    Ok(writer.finish()?.into_inner())
}

fn source(dir:&Path,name:&str,entries:&[(&str,&[u8])])->Result<Source> {
    let path=dir.join(name);
    fs::write(&path,zipped(entries)?)?;
    Source::inspect(path,Tab::Organizer,&Progress::default())
}

#[test]
fn extracted_titles_survive_nested_archives_batch_changes_and_repeated_extraction() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?;
    let page = zipped(&[("01.png", b"page")])?;
    let files = vec![
        source(&dir, "[황성] 혈로행 1-2부 完 (UP) (1080px) - 복사본.zip", &[
            ("혈로행 1부 01-23권 完/혈로행 1부 01권/001.jpg", b"first"),
            ("혈로행 2부 01-14권 完/혈로행 2부 외전 2권/001.jpg", b"second"),
        ])?,
        source(&dir, "프랑켄 프랑 번역본.zip", &[
            ("프랑켄프랑 01_waifu2x_noise2.cbz", &page),
            ("프랑켄프랑 05_waifu2x_noise2_scale_x0_8.cbz", &page),
        ])?,
        source(&dir, "「어서 와, 아빠」 01권.cbz", &[("001.png", b"one")])?,
        source(&dir, "「어서와, 아빠」 02권.cbz", &[("002.png", b"two")])?,
    ];
    let mut queue = Queue::default();
    queue.receive(Batch { items: files, ..Default::default() }, true);
    let mut tree = layout::Layout::default();
    tree.rebuild(&mut queue, true);
    assert_eq!(tree.groups.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(),
        ["혈로행", "프랑켄 프랑 번역본", "「어서 와, 아빠」"]);
    assert_eq!(tree.groups[2].files, [2, 3]);
    assert!(!queue.files[0].org.volumes[0].spinoff);
    assert!(queue.files[0].org.volumes[1].spinoff);
    let preview = |q: &Queue| layout::desired(&q.files, "none").into_iter().map(|v| v.path).collect::<Vec<_>>();
    let names = [
        "혈로행/혈로행 1부 01권.zip", "혈로행/혈로행 2부 외전 02권.zip",
        "프랑켄 프랑 번역본/프랑켄 프랑 번역본 01권.zip", "프랑켄 프랑 번역본/프랑켄 프랑 번역본 05권.zip",
        "「어서 와, 아빠」/「어서 와, 아빠」 01권.cbz", "「어서 와, 아빠」/「어서와, 아빠」 02권.cbz",
    ].map(|name| dir.join(name));
    assert_eq!(preview(&queue), names);
    tree.action(&mut queue, None, 2);
    assert_eq!(queue.files[1].org.volumes[1].name, "프랑켄프랑 05_waifu2x_noise2_scale_x0_8");
    tree.action(&mut queue, Some(1), 4);
    assert_eq!(queue.files[1].org.volumes[1].name, "프랑켄 프랑 번역본 05권");
    tree.action(&mut queue, None, 5);
    tree.action(&mut queue, None, 4);
    assert_eq!(preview(&queue), names);
    assert_eq!(tree.path_rule(&mut queue, None, 0), 4);
    queue.toggle(2);
    assert_eq!(tree.path_rule(&mut queue, None, 1), 3);
    assert_eq!(queue.files[2].org.target, dir);
    assert_eq!(queue.files[3].org.target, dir.join("「어서 와, 아빠」"));
    assert_eq!(tree.path_rule(&mut queue, Some(2), 1), 2);
    queue.toggle(2);
    assert_eq!(preview(&queue), names);
    assert!(names.iter().all(|p| !p.exists()));
    Ok(())
}

#[test]
fn planned_volumes_follow_natural_order_without_losing_their_members() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let input = source(tmp.path(), "Series.zip", &[
        ("10/001.png", b"last"), ("2/003.png", b"middle"), ("1/020.png", b"first"),
    ])?;
    let names = input.org.volumes.iter().map(|v| (v.name.as_str(), v.slots[0].name.as_str())).collect::<Vec<_>>();
    assert_eq!(names, [("Series 01권", "020.png"), ("Series 02권", "003.png"), ("Series 10권", "001.png")]);
    Ok(())
}

#[test]
fn organizer_numbers_the_expanded_batch_naturally_in_the_selected_language() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?.join("원본");
    fs::create_dir(&dir)?;
    let data = zipped(&[("page.png", b"test")])?;
    let inputs = [10, 2, 1].map(|n| dir.join(format!("달빛 {n}권.cbz")));
    for path in &inputs { fs::write(path, &data)?; }
    for (language, volume, chapter, third) in [(0, "01권", "01화", "03권"), (1, "v01", "c01", "v03"), (2, "01巻", "01話", "03巻")] {
        for paths in [inputs.to_vec(), vec![dir.clone()]] {
            crate::interface::with_language(language, || -> Result<()> {
                let batch = crate::work::intake::collect(Tab::Organizer, paths, Default::default(), Progress::default(), 2)?;
                let mut queue = Queue::default();
                queue.receive(batch, true);
                let mut view = layout::Layout::default();
                view.rebuild(&mut queue, true);
                let order = queue.files.iter().map(|item| &item.path).collect::<Vec<_>>();
                assert_eq!(order, [&inputs[2], &inputs[1], &inputs[0]]);
                assert_eq!(queue.files[0].org.volumes[0].name, format!("달빛 {volume}"));
                view.action(&mut queue, None, 1);
                assert_eq!(queue.files[0].org.volumes[0].name, format!("달빛 {chapter}"));
                view.action(&mut queue, None, 0);
                assert_eq!(queue.files[0].org.volumes[0].name, format!("달빛 {volume}"));
                view.path_rule(&mut queue, None, 0);
                queue.files[1].org.target = dir.join("");
                view.action(&mut queue, None, 5);
                let names = queue.files.iter().map(|item| item.org.volumes[0].name.as_str()).collect::<Vec<_>>();
                assert_eq!(names, ["원본 01", "원본 02", "원본 03"]);
                view.action(&mut queue, None, 6);
                assert_eq!(queue.files[0].org.volumes[0].name, format!("원본 {chapter}"));
                view.action(&mut queue, None, 7);
                assert_eq!(queue.files[2].org.volumes[0].name, format!("원본 {third}"));
                view.action(&mut queue, None, 4);
                assert_eq!(queue.files[0].org.volumes[0].name, format!("달빛 {volume}"));
                Ok(())
            })?;
        }
    }
    for path in &inputs { assert_eq!(fs::read(path)?, data); }
    Ok(())
}

#[test]
fn nested_root_names_and_parent_volume_numbers_have_distinct_sources() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?.join("보관");
    fs::create_dir(&dir)?;
    let book = zipped(&[("01.jpg", b"page")])?;
    let items = vec![
        source(&dir, "묶음.cbz", &[("Root_Files.cbz", &book), ("다른 책.zip", &book)])?,
        source(&dir, "장편 9권.zip", &[("Part 1/Root_Files/01.png", b"a"), ("Part 2/별책/01.png", b"b")])?,
        source(&dir, "공백 01권  .cbz", &[("01.jpg", b"cover")])?,
    ];
    let mut queue = Queue::default();
    queue.receive(Batch { items, ..Default::default() }, true);
    let mut view = layout::Layout::default();
    view.rebuild(&mut queue, true);
    view.path_rule(&mut queue, None, 2);
    assert_eq!(queue.files[2].org.target, dir.join("공백 01권"));
    view.action(&mut queue, None, 2);
    let name = |index: usize, path: &str| queue.files[index].org.volumes.iter()
        .find(|v| v.original == path).unwrap().name.as_str();
    assert_eq!(name(0, "Root_Files"), "Root_Files");
    assert_eq!(name(2, "Root_Files"), "공백 01권");
    view.action(&mut queue, None, 3);
    let nested = queue.files[1].org.volumes.iter().find(|v| v.original == "Part 1/Root_Files").unwrap();
    assert_eq!(nested.name, "보관 09권");
    Ok(())
}

#[test]
fn batch_append_keeps_natural_numbers_checks_and_the_selected_source() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?.join("달빛");
    fs::create_dir(&dir)?;
    let mut queue = Queue::default();
    for n in [10, 1, 2] {
        let file = source(&dir, &format!("달빛 {n}권.cbz"), &[("001.png", b"page")])?;
        let path = file.path.clone();
        queue.receive_analysis(Tab::Organizer, Batch { items: vec![file], ..Default::default() }, false);
        assert_eq!(queue.files[queue.active.unwrap()].path, path);
        if n == 10 { queue.toggle(0); }
    }
    let mut view = layout::Layout::default();
    view.rebuild(&mut queue, true);
    let paths = view.groups[0].files.iter().map(|&i| super::names::stem(&queue.files[i].path)).collect::<Vec<_>>();
    assert_eq!(paths, ["달빛 1권", "달빛 2권", "달빛 10권"]);
    assert_eq!(view.action(&mut queue, None, 6), 2);
    let names = |q: &Queue| view.groups[0].files.iter().map(|&i| q.files[i].org.volumes[0].name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&queue), ["달빛 01화", "달빛 02화", "달빛 10권"]);
    assert_eq!(view.action(&mut queue, Some(0), 7), 3);
    assert_eq!(names(&queue), ["달빛 01권", "달빛 02권", "달빛 03권"]);
    assert_eq!(queue.checked, 2);
    Ok(())
}

#[test]
fn batch_filename_never_turns_a_dotted_stem_into_a_parent_path() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?.join("보관");
    fs::create_dir(&dir)?;
    let file = source(&dir, "...zip", &[("001.png", b"data")])?;
    let mut queue = Queue::default();
    queue.receive(Batch { items: vec![file], ..Default::default() }, true);
    let mut view = layout::Layout::default();
    view.rebuild(&mut queue, true);
    view.path_rule(&mut queue, None, 2);
    view.action(&mut queue, None, 2);
    let output = layout::desired(&queue.files, "none");
    assert_eq!(output[0].path, dir.join("파일명_수정필요/보관.zip"));
    assert!(layout::resolve(&output, || false).is_ok());
    Ok(())
}

#[test]
fn batch_extraction_distinguishes_unnumbered_books_and_restores_after_edits() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?;
    let books = source(&dir, "모음집.zip", &[
        ("Root_Files/001.png", b"first"), ("다른 권/001.png", b"second"),
    ])?;
    let mut queue = Queue::default();
    queue.receive(Batch { items: vec![books], ..Default::default() }, true);
    let mut view = layout::Layout::default();
    view.rebuild(&mut queue, true);
    let names = |q: &Queue| {
        let mut names = q.files[0].org.volumes.iter().map(|v| v.name.clone()).collect::<Vec<_>>();
        names.sort();
        names
    };
    assert_eq!(names(&queue), ["다른 권", "모음집"]);
    view.action(&mut queue, None, 2);
    assert_eq!(names(&queue), ["Root_Files", "다른 권"]);
    view.action(&mut queue, Some(0), 6);
    view.action(&mut queue, None, 4);
    assert_eq!(names(&queue), ["다른 권", "모음집"]);
    Ok(())
}

#[test]
fn batch_root_images_literal_folder_and_nested_archive_publish_separately() -> Result<()> {
    use super::engine::{Input, build};
    use crate::{files::output::Batch as Outputs, work::renamer::Options};
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?;
    let inner = zipped(&[("nested.png", b"archive")])?;
    let file = source(&dir, "작품 9권.zip", &[
        ("page.png", b"root"), ("Root_Files/page.png", b"folder"),
        ("Root_Files/ComicInfo.xml", b"<ComicInfo/>"), ("Root_Files.cbz", &inner),
    ])?;
    let original = fs::read(&file.path)?;
    let mut queue = Queue::default();
    queue.receive(Batch { items: vec![file], ..Default::default() }, true);
    let mut view = layout::Layout::default();
    view.rebuild(&mut queue, true);
    assert_eq!(view.groups[0].count, 3);
    view.action(&mut queue, None, 2);
    let mut names = queue.files[0].org.volumes.iter().map(|v| v.name.as_str()).collect::<Vec<_>>();
    names.sort();
    assert_eq!(names, ["Root_Files", "Root_Files", "작품 9권"]);
    view.path_rule(&mut queue, None, 1);
    view.action(&mut queue, None, 7);
    let outputs = layout::resolve(&layout::desired(&queue.files, "none"), || false)?;
    let paths = (0..3).map(|i| outputs[&(0, i)].path.clone()).collect::<Vec<_>>();
    let file = queue.files.pop().unwrap();
    let item = Input { file, paths };
    let mut batch = Outputs::default();
    let job = Progress::default();
    let catalog = dir.join("profile");
    batch.create_parent(&item.paths[0])?;
    assert!(build(&item, &Options::default(), &mut batch, &job)?);
    batch.check(&[&catalog])?;
    assert!(!batch.publish(&catalog, &job, |_| Ok(()))?);
    let mut contents = Vec::new();
    for (i, path) in item.paths.iter().enumerate() {
        assert_eq!(*path, dir.join(format!("작품/작품 {:02}권.zip", i + 1)));
        let mut zip = zip::ZipArchive::new(fs::File::open(path)?)?;
        let page = if zip.index_for_name("nested.png").is_some() { "nested.png" } else { "page.png" };
        let data = std::io::read_to_string(zip.by_name(page)?)?;
        assert_eq!(zip.index_for_name("ComicInfo.xml").is_some(), data == "folder");
        contents.push(data);
    }
    contents.sort();
    assert_eq!(contents, ["archive", "folder", "root"]);
    assert_eq!(fs::read(&item.file.path)?, original);
    Ok(())
}

#[test]
fn numbered_archives_use_the_first_page_after_the_cover_without_renaming_the_source() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?.join("다운로드");
    fs::create_dir(&dir)?;
    let file = source(&dir, "03.cbz", &[
        ("!Cover.jpg", b"front"), ("씨앗 여행 001.jpg", b"page"), ("ComicInfo.xml", b"<ComicInfo/>"),
    ])?;
    assert_eq!(file.org.series, "씨앗 여행");
    let volume = &file.org.volumes[0];
    assert_eq!(volume.extracted, "씨앗 여행 03권");
    assert_eq!(volume.original, "Root_Files");
    assert_eq!(volume.slots.len(), 3);
    assert!(dir.join("03.cbz").is_file());
    Ok(())
}

#[test]
fn common_wrappers_split_only_at_book_boundaries_and_keep_manual_names() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?;
    let mut series = source(&dir, "SeriesArchive.zip", &[
        ("Series/01권/001.JFIF", b"one"), ("Series/02권/001.heif", b"two"),
    ])?;
    assert_eq!(series.org.volumes.len(), 1);
    assert_eq!(series.org.volumes[0].name, "SeriesArchive");
    series.org.volumes[0].name = "합본".into();
    series.org.select_flatten(true);
    assert_eq!(series.org.volumes.len(), 2);
    series.org.volumes[1].name = "둘째".into();
    series.org.select_flatten(false);
    assert_eq!(series.org.volumes[0].name, "합본");
    series.org.select_flatten(true);
    assert_eq!(series.org.volumes[1].name, "둘째");
    let mut books = source(&dir, "Collected.zip", &[
        ("작품/작품 01권/001.jpg", b"one"), ("작품/작품 01권/ComicInfo.xml", b"<ComicInfo><Title>A</Title></ComicInfo>"),
        ("작품/작품 02권/001.jpg", b"two"), ("작품/작품 02권/ComicInfo.xml", b"<ComicInfo><Title>B</Title></ComicInfo>"),
    ])?;
    for flatten in [false, true] {
        books.org.select_flatten(flatten);
        assert_eq!(books.org.volumes.len(), 2);
        for (i, volume) in books.org.volumes.iter().enumerate() {
            assert_eq!(volume.pages, 1);
            assert_eq!(volume.slots.len(), 2);
            assert_eq!(volume.slots[1].name, "ComicInfo.xml");
            assert_eq!(volume.slots[1].index, 2 * i + 1);
        }
    }
    let mut single = source(&dir, "Single.cbz", &[
        ("권/상/000.png", b"a"), ("권/하/001.png", b"b"), ("권/ComicInfo.xml", b"<ComicInfo/>"),
    ])?;
    single.org.select_flatten(true);
    assert_eq!(single.org.volumes.len(), 1);
    let mut matching = source(&dir, "권.zip", &[
        ("권/상/01.png", b"a"), ("권/하/02.png", b"b"), ("권/ComicInfo.xml", b"<ComicInfo/>"),
    ])?;
    matching.org.select_flatten(true);
    assert_eq!(matching.org.volumes.len(), 1);
    let archive = zipped(&[("모음/01/01.jpg", b"a"), ("모음/02/01.jpg", b"b")])?;
    let mut wrapped = source(&dir, "세트.zip", &[("세트.zip", &archive), ("notes.txt", b"keep")])?;
    assert_eq!(wrapped.org.volumes.len(), 1);
    wrapped.org.select_flatten(true);
    assert_eq!(wrapped.org.volumes.len(), 2);
    assert_eq!(wrapped.org.wrapper, Some(0));
    assert!(wrapped.org.extra);
    let indexed = source(&dir, "모음.zip", &[
        ("ComicInfo.xml", b"<ComicInfo/>"), ("모음/01/01.jpg", b"a"), ("모음/02/01.jpg", b"b"),
        ("모음/01/ComicInfo.xml", b"<ComicInfo/>"), ("모음/02/ComicInfo.xml", b"<ComicInfo/>"),
    ])?;
    assert!(indexed.org.extra);
    assert_eq!(indexed.org.volumes.len(), 2);
    assert!(indexed.org.volumes.iter().all(|book| book.slots.len() == 2));
    Ok(())
}

#[test]
fn cbr_zip_compatibility_has_the_same_preview_and_expires_after_one_run() -> Result<()> {
    use super::{actions::run_options, engine::{Input, build}};
    use crate::{files::output::Batch as Outputs, work::{container::Kind, renamer::Options}};
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?;
    let root = dir.join("catalog");
    let opts = Options { format: "cbr".into(), ..Default::default() };
    let mut legacy = true;
    for (name, expected) in [("호환.zip", Kind::Zip), ("기본.zip", Kind::Rar)] {
        let job = Progress::default();
        let file = source(&dir, name, &[("1.jpg", b"one"), ("2.jpg", b"two")])?;
        let preview = layout::resolve(&layout::desired(std::slice::from_ref(&file), &opts.format), || false)?;
        let dest = preview[&(0, 0)].path.clone();
        assert_eq!(dest.extension().unwrap(), "cbr");
        let item = Input { file, paths: vec![dest.clone()] };
        let mut batch = Outputs::default();
        assert!(build(&item, &run_options(&opts, &mut legacy), &mut batch, &job)?);
        assert!(!legacy);
        assert_eq!(opts.format, "cbr");
        batch.replace(&item.file.path, &item.file.stamp, &dest, false)?;
        batch.check(&[&root])?;
        assert!(!batch.publish(&root, &job, |_| Ok(()))?);
        assert_eq!(Kind::detect(&dest)?, expected);
    }
    Ok(())
}

#[test]
fn cover_joins_body_and_hidden_entries_stay_hidden_after_flattening() -> Result<()> {
    use crate::work::{container::{Archive, Recipe}, renamer::Options};
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?;
    let job = Progress::default();
    let file = source(&dir, "WithCover.zip", &[
        ("Cover.jpg", b"front"), ("pages/001.jpe", b"first"), ("pages/002.tif", b"second"),
        (".old/ComicInfo.xml", b"<ComicInfo><Title>old</Title></ComicInfo>"),
        ("__MACOSX/Cover.jpg", b"ignored"), (".old/backup.cbz", b"old book"),
    ])?;
    assert_eq!(file.org.volumes.len(), 1);
    assert_eq!(file.org.volumes[0].pages, 3);
    let slots = super::engine::flatten(file.org.volumes[0].slots.clone())?;
    let out = dir.join("out.zip");
    let opts = Options::default();
    Recipe { slots, compression: &opts.compression, format: "none", policy: Default::default() }
        .render(&file.path, &out, false, &job)?;
    let mut archive = Archive::open(&out, &job)?;
    for name in [".old/ComicInfo.xml", "__MACOSX/Cover.jpg", ".old/backup.cbz"] {
        assert!(archive.entries.iter().any(|e| e.name == name));
    }
    let first = archive.entries.iter().position(|v| v.name == "!Cover.jpg").unwrap();
    assert_eq!(archive.read(first, 128)?, b"front");
    let mut fields = crate::publication::info::Fields::new();
    crate::publication::info::scan(&out, &mut fields)?;
    assert!(!fields.contains_key("title"));
    assert_eq!(fields["page_count"], "3");
    assert_eq!(leaf::comic::Document::open(&out)?.page_names(), ["!Cover.jpg", "001.jpe", "002.tif"]);
    let renamed = Source::inspect(out, Tab::Renamer, &job)?;
    assert_eq!(renamed.pages.count(), 3);
    Ok(())
}

#[test]
fn seasons_independent_inner_archives_and_same_name_wrapper_keep_all_attachments()->Result<()> {
    let tmp=tempfile::tempdir()?;
    let dir=tmp.path().canonicalize()?;
    let first=zipped(&[("2.png",b"test")])?;
    let entries=zipped(&[
        ("winter/season 1/01/page.png",b"1"),("winter/season 1/02/page.png",b"2"),
        ("winter/season 1/02/ComicInfo.xml",b"<ComicInfo/>"),("winter/03.cbz",&first),
    ])?;
    let file=source(&dir,"winter.zip",&[("winter.zip",&entries),("note.txt",b"Keep")])?;
    let volumes=&file.org.volumes;
    assert_eq!(file.org.wrapper,Some(0));
    assert!(file.org.extra);
    assert_eq!(volumes.len(),3);
    assert!(volumes.iter().any(|v|v.nested.is_some()));
    assert!(volumes.iter().any(|v|v.slots.iter().any(|s|s.name=="ComicInfo.xml")));
    let mut q=Queue::default();
    q.receive(Batch{items:vec![file],..Default::default()},true);
    let mut layout=layout::Layout::default();
    layout.rebuild(&mut q,true);
    assert_eq!(layout.rows.len(),4);
    let max_bytes = q.files[0].stamp.size;
    assert_eq!((layout.max_count, layout.max_bytes), (3, max_bytes));
    assert_eq!(layout.selected_count(), 0);
    for metrics in [tree::Metrics::new(808.,590.),tree::Metrics::new(1440.,875.)] {
        for i in 0..4 {
            let top = metrics.top(&layout,i);
            assert_eq!(metrics.at(&layout,top),i);
            assert_eq!(metrics.at(&layout,metrics.top(&layout,i+1)-0.5),i);
        }
    }
    layout.select(1,false,false);
    layout.select(3,true,false);
    assert_eq!(layout.selected_count(),3);
    layout.expand(None,false);
    assert_eq!(layout.rows.len(),1);
    assert_eq!((layout.max_count, layout.max_bytes), (3, max_bytes));
    layout.rebuild(&mut Queue::default(), true);
    assert_eq!((layout.max_count, layout.max_bytes), (0, 0));
    Ok(())
}

#[test]
fn folding_groups_preserves_the_selection_order_and_exclusion_follows_the_nearest_group() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?;
    let names = ["봄 1권.cbz", "여름 1권.cbz", "봄 2권.cbz", "가을 1권.cbz"];
    let files = names.iter().map(|name| source(&dir, name, &[("page.png", b"one")])).collect::<Result<_>>()?;
    let mut q = Queue::default();
    q.receive(Batch { items: files, ..Default::default() }, true);
    let mut tree = layout::Layout::default();
    tree.rebuild(&mut q, true);
    assert_eq!(tree.groups.len(), 3);
    let second = tree.groups[1].start;
    let third = tree.groups[2].start;
    tree.select(second, false, false);
    tree.select(0, false, true);
    tree.select(third, false, true);
    tree.select(third, false, true);
    assert_eq!(tree.active(), 0);
    tree.expand_selected(false);
    assert_eq!(tree.selected_count(), 2);
    assert_eq!(tree.groups[2].start, 2);
    assert_eq!(tree.rows.len(), 4);
    tree.expand(None, true);
    tree.select(third + 1, false, false);
    tree.select(1, false, true);
    assert_eq!(tree.selected_volumes().collect::<Vec<_>>(), [(3, 0), (0, 0)]);
    tree.expand(Some(0), false);
    assert_eq!(tree.selected_count(), 1);
    assert_eq!(tree.selected_volumes().collect::<Vec<_>>(), [(3, 0)]);
    tree.expand(None, false);
    assert_eq!(tree.selected_count(), 0);
    tree.expand(None, true);
    assert_eq!(tree.selected_count(), 2);
    assert_eq!(tree.active(), 1);
    tree.select(second + 1, true, false);
    assert_eq!(tree.selected_volumes().collect::<Vec<_>>(), [(0, 0), (2, 0), (1, 0)]);
    assert!(tree.remove(&mut q, &[0].into()));
    assert!(tree.is_selected(tree.groups[1].start));
    assert_eq!(q.active, Some(1));
    assert_eq!(q.checked, 3);
    assert!(tree.remove(&mut q, &tree.selected_files()));
    assert!(tree.is_selected(tree.groups[1].start));
    assert!(tree.remove(&mut q, &tree.selected_files()));
    assert!(tree.is_selected(0));
    assert!(tree.remove(&mut q, &tree.selected_files()));
    assert_eq!((q.active, q.checked, tree.selected_count()), (None, 0, 0));
    assert!(names.iter().all(|name| dir.join(name).is_file()));
    Ok(())
}

#[test]
fn a_user_folder_survives_regroup_and_numbers_reset_only_by_output_folder()->Result<()> {
    let tmp=tempfile::tempdir()?;
    let dir=tmp.path().canonicalize()?;
    let files=["봄 1권.cbz","봄 2권.zip","여름 1권.zip"].into_iter()
        .map(|name|source(&dir,name,&[("01.png",b"test")])).collect::<Result<Vec<_>>>()?;
    let mut queue=Queue::default();
    queue.receive(Batch{items:files,..Default::default()},true);
    let mut view=layout::Layout::default();
    view.rebuild(&mut queue,true);
    assert_eq!(view.groups.len(),2);
    assert_eq!(queue.files[0].org.target,dir.join("봄"));
    view.action(&mut queue,None,7);
    let names=queue.files.iter().map(|f|f.org.volumes[0].name.clone()).collect::<Vec<_>>();
    assert_eq!(names,["봄 01권","봄 02권","여름 01권"]);
    view.path_rule(&mut queue,Some(0),0);
    queue.files[1].org.target=dir.join("사용자");
    view.rebuild(&mut queue,false);
    assert_eq!(queue.files[1].org.target,dir.join("사용자"));
    assert_eq!(queue.files[0].org.target,dir);
    queue.toggle(1);
    assert_eq!(view.targets(&queue,None),vec![0,2]);
    assert_eq!(view.targets(&queue,Some(0)),vec![0,1]);
    Ok(())
}

#[test]
fn every_repeated_path_warns_and_the_outer_extension_is_preserved() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?;
    let nested = zipped(&[("p.png", b"inside")])?;
    let mut file = source(&dir, "제목.cbz", &[("a/page.png", b"1"), ("b/page.png", b"2"), ("c.zip", &nested)])?;
    assert_eq!(file.org.volumes.len(), 3);
    for v in &mut file.org.volumes { v.name = "두 권".into(); }
    let files = [file];
    let desired = layout::desired(&files, "none");
    assert!(desired.iter().all(|v| v.path == dir.join("두 권.cbz")));
    assert!(layout::desired(&files, "7z").iter().all(|v| v.path == dir.join("두 권.7z")));
    let outputs = layout::resolve(&desired, || false)?;
    assert!(outputs.values().all(|output| output.conflict));
    for (i, name) in ["두 권.cbz", "두 권_1.cbz", "두 권_2.cbz"].iter().enumerate() {
        assert_eq!(outputs[&(0,i)].path, dir.join(name));
        assert!(!dir.join(name).exists());
    }
    Ok(())
}

#[test]
fn duplicate_pairs_precede_existing_files_without_changing_reservation_order() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?;
    fs::write(dir.join("existing.cbz"), b"untouched")?;
    let names = ["existing", "A", "B", "A", "B", "A"];
    let requests = names.iter().enumerate().map(|(i, name)| layout::Desired {
        index: (i, 0), source: dir.join(format!("{i}.zip")), path: dir.join(format!("{name}.cbz")),
    }).collect::<Vec<_>>();
    let outputs = layout::resolve(&requests, || false)?;
    let order = layout::conflict_order(&requests, &outputs, &[(0, 1), (0, 2), (1, 1), (0, 3), (1, 2), (0, 4)]);
    assert_eq!(order.iter().map(|v| v.index.0).collect::<Vec<_>>(), [1, 3, 5, 2, 4, 0]);
    assert_eq!(outputs[&(5, 0)].path, dir.join("A_2.cbz"));
    assert_eq!(fs::read(dir.join("existing.cbz"))?, b"untouched");
    Ok(())
}

#[test]
fn current_file_and_reserved_names_are_not_overwritten()->Result<()> {
    let tmp=tempfile::tempdir()?;
    let dir=tmp.path().canonicalize()?;
    let mut file=source(&dir,"series.zip",&[("1/page.png",b"a"),("2/page.png",b"b")])?;
    for v in &mut file.org.volumes {v.name="book".into();}
    fs::write(dir.join("book.zip"),b"existing")?;
    let outputs=layout::resolve(&layout::desired(&[file],"zip"),||false)?;
    assert_eq!(outputs[&(0,0)].path,dir.join("book_1.zip"));
    assert_eq!(outputs[&(0,1)].path,dir.join("book_2.zip"));
    assert!(outputs[&(0,0)].conflict && outputs[&(0,1)].conflict);
    assert_eq!(fs::read(dir.join("book.zip"))?,b"existing");
    Ok(())
}

#[test]
fn retained_queue_rechecks_a_moved_or_replaced_source_before_staging() -> Result<()> {
    use super::engine::{Input, build};
    use crate::{files::output::Batch as Outputs, work::renamer::Options};
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?;
    let file = source(&dir, "series.zip", &[("chapter/page.png", b"page")])?;
    let input = Input { file, paths: vec![dir.join("volume.cbz")] };
    let opts = Options::default();
    let progress = Progress::default();
    let mut batch = Outputs::default();
    fs::rename(&input.file.path, &input.paths[0])?;
    let original = fs::read(&input.paths[0])?;
    assert!(build(&input, &opts, &mut batch, &progress).is_err());
    let replacement = zipped(&[("chapter/page.png", b"a different book")])?;
    fs::write(&input.file.path, &replacement)?;
    assert!(build(&input, &opts, &mut batch, &progress).is_err());
    assert!(batch.outputs.is_empty());
    assert_eq!(fs::read(&input.paths[0])?, original);
    assert_eq!(fs::read(&input.file.path)?, replacement);
    Ok(())
}

#[test]
fn flatten_five_archives_in_place_without_backups()->Result<()> {
    use super::engine::{Input,build};
    use crate::{files::output::Batch as Outputs,work::renamer::Options};
    let tmp=tempfile::tempdir()?;
    let base=tmp.path().canonicalize()?;
    let dir=base.join("books");
    let root=base.join("profile");
    fs::create_dir(&dir)?;
    let opts=Options{flatten:true,backup:false,..Default::default()};
    let p=Progress::default();
    let mut batch=Outputs::default();
    for n in 1..=5 {
        let name=format!("시리즈／한글 {n}권.zip");
        let file=source(&dir,&name,&[("권/상/01.png",b"first"),("권/하/02.png",b"second"),
            ("권/ComicInfo.xml",b"<ComicInfo/>")])?;
        let path=file.path.clone();
        let original=fs::read(&path)?;
        let item=Input{file,paths:vec![path.clone()]};
        let mut part=Outputs::default();
        assert!(build(&item,&opts,&mut part,&p)?);
        batch.join_stages(part)?;
        batch.replace(&path,&item.file.stamp,&path,opts.backup)?;
        assert_eq!(fs::read(&path)?,original);
    }
    batch.check(&[&root])?;
    let warning=batch.publish(&root,&p,|outputs|{
        assert_eq!(outputs.len(),5);
        for output in outputs {
            let mut zip=zip::ZipArchive::new(fs::File::open(&output.path)?)?;
            assert_eq!(zip.len(),3);
            for (name,expected) in [("01.png","first"),("02.png","second"),("ComicInfo.xml","<ComicInfo/>")] {
                assert_eq!(std::io::read_to_string(zip.by_name(name)?)?,expected);
            }
        }
        Ok(())
    })?;
    assert!(!warning);
    assert_eq!(fs::read_dir(&dir)?.count(),5);
    assert!(!root.join("outputs.pending.json").exists());
    Ok(())
}

#[test]
fn uncommitted_stages_never_touch_the_originals_or_leave_partial_parts()->Result<()> {
    use super::engine::{Input,build};
    use crate::{files::output::Batch as Outputs,work::renamer::Options};
    let tmp=tempfile::tempdir()?;
    let dir=tmp.path().canonicalize()?;
    let folder=dir.join("outputs");
    let inner=zipped(&[("one.png",b"a"),("ComicInfo.xml",b"<ComicInfo/>")])?;
    let source=source(&dir,"Outer.zip",&[("A.cbz",&inner),("B.cbz",&inner),("extra.txt",b"retain")])?;
    let saved=fs::read(&source.path)?;
    assert!(source.org.extra);
    let item=Input{file:source,paths:vec![folder.join("A.cbz"),folder.join("B.cbz")]};
    let p=Progress::default();
    {
        let mut batch=Outputs::default();
        batch.create_parent(&item.paths[0])?;
        let mut part=Outputs::default();
        assert!(build(&item,&Options::default(),&mut part,&p)?);
        batch.join_stages(part)?;
        batch.replace(&item.file.path,&item.file.stamp,&item.paths[0],true)?;
        assert_eq!(batch.outputs.len(),2);
        assert!(item.paths.iter().all(|v|!v.exists()));
        p.cancel();
        assert!(batch.publish(&dir,&p,|_|panic!("unexpected commit")).is_err());
    }
    assert!(!folder.exists());
    assert!(!dir.join("bak").exists());
    assert_eq!(fs::read(&item.file.path)?,saved);
    assert_eq!(fs::read_dir(&dir)?.count(),1);
    Ok(())
}
