use crate::browser::{Browser, Entry, Filter, Group, Route, Sort};
use crate::library::{Library, COUNT, number, bytes, initial};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;

#[test]
fn finder_urls_are_local_and_decoded_once() {
    use crate::file_url;
    let url = if cfg!(windows) { "file:///C:/Books/a%20%23%25%25.pdf" } else { "file:///Books/a%20%23%25%25.pdf" };
    assert_eq!(file_url(url).unwrap().file_name().unwrap(), "a #%%.pdf");
    for bad in ["https://example.org/a.pdf", "file://server/book", "file:////share/a",
        "file:///%2Fshare/a", "file:///a.pdf?q", "file:///%00", "file:///a%2", "file:///a%xx"] {
        assert!(file_url(bad).is_none());
    }
}

fn demo() -> &'static Library {
    static COLLECTION: OnceLock<Library> = OnceLock::new();
    COLLECTION.get_or_init(Library::demo)
}

#[test]
fn summary_and_catalog_match_the_reference() {
    let lib = demo();
    assert_eq!(lib.books.len(), COUNT);
    assert_eq!(lib.roots.iter().map(|&i| lib.folders[i].count).collect::<Vec<_>>(), [35091, 35076, 35083, 23390]);
    assert_eq!(lib.recent.len(), 50);
    assert_eq!(lib.added.len(), 186);
    assert_eq!(lib.updated.len(), 72);
    assert_eq!(lib.authors.len(), 8218);
    assert_eq!(lib.notes.len(), 6);
    assert_eq!(lib.favorites.len(), 6);
    assert_eq!(lib.collections.len(), 4);
    assert_eq!(lib.wanted.len(), 164);
    assert_eq!(lib.books[lib.reading[0]].page(), 205);
    assert_eq!(lib.books[lib.suggestions[0]].title, "시간 수집가");
    assert_eq!(lib.books[lib.added[0]].title, "별의 항해자");
    let mut b = Browser::default();
    b.visit(Route::Folder(0), lib, true);
    assert_eq!(b.entries, [Entry::Folder(2), Entry::Folder(1), Entry::Folder(3)]);
    assert_eq!((b.folders, b.files), (3, 35091));
    assert_eq!(bytes(b.total), "178.9 GB");
    b.visit(Route::Folder(2), lib, true);
    assert_eq!(b.entries.len(), 11692);
    assert_eq!(bytes(b.total), "91.9 GB");
    assert_eq!(b.route.parent(lib), Route::Folder(0));
    b.visit(Route::All, lib, true);
    assert_eq!(b.entries[0], Entry::Book(0));
    assert_eq!(number(b.files), "128,640");
    assert_eq!(bytes(b.total), "5.7 TB");
    assert_eq!(b.back, [Route::Dashboard, Route::Folder(0), Route::Folder(2)]);
    assert!(b.expanded.contains(&0) && !b.expanded.contains(&2));
}

#[test]
fn notes_are_distinct_searchable_and_keep_the_source_book() {
    let lib = demo();
    let mut browser = Browser::default();
    browser.visit(Route::Notes, lib, false);
    assert_eq!(browser.entries.len(), lib.notes.len());
    for (ix, (id, note)) in lib.notes.iter().enumerate() {
        let item = Entry::Note(ix);
        assert_eq!(item.book(lib), Some(*id));
        browser.query = note.snippet();
        browser.rebuild(lib);
        assert!(browser.entries.contains(&item));
        assert!(browser.entries.iter().all(|e| matches!(e, Entry::Note(_))));
    }
}

#[test]
fn combined_selection_and_navigation_reset() {
    let lib = demo();
    let mut b = Browser::default();
    b.visit(Route::All, lib, false);
    b.selection.choose(3, false, false, &b.entries, lib);
    b.selection.choose(7, true, false, &b.entries, lib);
    assert_eq!(b.selection.indices.len(), 5);
    b.selection.choose(6, false, true, &b.entries, lib);
    assert_eq!(b.selection.indices.len(), 4);
    assert_eq!(b.selection.bytes, [3, 4, 5, 7].iter().map(|&i: &usize| b.entries[i].size(lib)).sum::<u64>());
    b.all(lib);
    assert_eq!(b.selection.indices.len(), COUNT);
    assert_eq!(b.selection.bytes, b.total);
    b.visit(Route::Folder(2), lib, true);
    assert!(b.selection.indices.is_empty() && b.selection.active.is_none());
    b.visit(Route::Dashboard, lib, true);
    assert!(b.entries.is_empty());
}

#[test]
fn bulk_selection_keeps_the_shift_anchor_and_modifier_clicks_follow_click_order() {
    let lib = demo();
    let mut b = Browser { entries: (0..10).map(Entry::Book).collect(), ..Default::default() };
    b.all(lib);
    assert_eq!((b.selection.active, b.selection.anchor), (Some(9), None));
    b.selection.choose(4, true, false, &b.entries, lib);
    assert_eq!(b.selection.indices, [4].into_iter().collect());
    b.selection.choose(7, false, true, &b.entries, lib);
    b.selection.choose(1, false, true, &b.entries, lib);
    b.selection.choose(4, false, true, &b.entries, lib);
    assert_eq!((b.selection.active, b.selection.anchor), (Some(1), Some(4)));
    b.invert(lib);
    assert_eq!((b.selection.active, b.selection.anchor), (Some(9), Some(4)));
    b.all(lib);
    assert_eq!((b.selection.active, b.selection.anchor), (Some(9), Some(4)));
    b.selection.choose(2, true, true, &b.entries, lib);
    assert_eq!(b.selection.indices, [2, 3, 4].into_iter().collect());
    assert_eq!(b.selection.active, Some(2));
}

#[test]
fn resort_keeps_modifier_click_order_and_the_shift_anchor_after_deselecting_everything() -> anyhow::Result<()> {
    let home = tempfile::tempdir()?;
    let root = home.path().canonicalize()?;
    for name in ["a.txt", "b.txt", "c.txt", "d.txt"] { fs::write(root.join(name), "책")?; }
    let lib = Library::local(vec![root])?;
    let mut b = Browser { route: Route::All, sort: Sort::from_key("name"), descending: false, ..Default::default() };
    b.rebuild(&lib);
    let original = b.entries.clone();
    assert_eq!(original.len(), 4);
    for i in [0, 3, 1] { b.selection.choose(i, false, true, &b.entries, &lib); }
    b.descending = true;
    b.update_stats(&lib);
    assert_eq!(b.entries, original.iter().rev().copied().collect::<Vec<_>>());
    assert_eq!((b.selection.active, b.selection.anchor), (Some(2), Some(2)));
    for (row, active) in [(2, Some(0)), (0, Some(3)), (3, None)] {
        b.selection.choose(row, false, true, &b.entries, &lib);
        assert_eq!(b.selection.active, active);
    }
    b.descending = false;
    b.update_stats(&lib);
    assert_eq!((b.selection.active, b.selection.anchor), (None, Some(0)));
    b.selection.choose(2, true, false, &b.entries, &lib);
    assert_eq!(b.selection.indices, [0, 1, 2].into_iter().collect());
    b.selection = Default::default();
    b.all(&lib);
    b.descending = true;
    b.update_stats(&lib);
    assert_eq!((b.selection.active, b.selection.anchor), (Some(0), None));
    b.selection.choose(0, false, true, &b.entries, &lib);
    assert_eq!(b.selection.active, Some(1));
    Ok(())
}

#[test]
fn folding_the_active_group_returns_to_the_previous_click_and_starts_a_new_range() -> anyhow::Result<()> {
    let home = tempfile::tempdir()?;
    let root = home.path().canonicalize()?;
    for name in ["first.epub", "a.txt", "b.txt", "c.txt", "d.txt"] {
        fs::write(root.join(name), "책")?;
    }
    let lib = Library::local(vec![root])?;
    let mut b = Browser {
        route: Route::Folder(lib.roots[0]), sort: Sort::from_key("name"), descending: false,
        group: Group::Format, ..Default::default()
    };
    b.rebuild(&lib);
    assert_eq!(b.groups, [(0, ".epub".into(), 1), (1, ".txt".into(), 4)]);
    for i in [4, 2, 0] { b.selection.choose(i, false, true, &b.entries, &lib); }
    b.folded.insert(".epub".into());
    b.project_groups(&lib);
    assert_eq!((b.selection.active, b.selection.anchor), (Some(1), Some(1)));
    assert_eq!(b.selection.indices, [1, 3].into_iter().collect());
    b.selection.choose(0, true, false, &b.entries, &lib);
    assert_eq!(b.selection.indices, [0, 1].into_iter().collect());
    b.folded.clear();
    b.project_groups(&lib);
    assert_eq!((b.selection.active, b.selection.anchor), (Some(1), Some(2)));
    assert_eq!(b.selection.indices, [1, 2].into_iter().collect());
    Ok(())
}

#[test]
fn mixed_selection_tracks_only_file_size_and_updates_folder_count_on_toggle_and_invert() {
    let lib = demo();
    let mut b = Browser {
        entries: vec![Entry::Book(0), Entry::Folder(1), Entry::Book(1)],
        ..Default::default()
    };
    let files = lib.books[0].size + lib.books[1].size;
    b.all(lib);
    assert_eq!((b.selection.directories, b.selection.file_bytes), (1, files));
    b.selection.choose(1, false, true, &b.entries, lib);
    assert_eq!((b.selection.directories, b.selection.file_bytes), (0, files));
    b.invert(lib);
    assert_eq!((b.selection.directories, b.selection.file_bytes), (1, 0));
    b.selection.choose(2, true, false, &b.entries, lib);
    assert_eq!((b.selection.directories, b.selection.file_bytes), (1, lib.books[1].size));
    b.selection.choose(0, false, false, &b.entries, lib);
    assert_eq!((b.selection.directories, b.selection.file_bytes), (0, lib.books[0].size));
}

#[test]
fn shift_selection_grows_shrinks_and_crosses_the_anchor_with_mixed_entries() {
    let lib = demo();
    let entries = (0..240).map(|i| match i % 8 {
        0 => Entry::Folder(i % lib.folders.len()),
        1 => Entry::Note(i % lib.notes.len()),
        2 => Entry::Author(i),
        _ => Entry::Book(i),
    }).collect::<Vec<_>>();
    let mut selection = crate::browser::Selection::default();
    selection.choose(125, false, false, &entries, lib);
    for i in [126, 220, 219, 227, 141, 125, 124, 21, 24, 25, 23, 192, 195, 195] {
        selection.choose(i, true, false, &entries, lib);
        let expected = crate::browser::Selection::from_indices((125.min(i)..=125.max(i)).collect(), Some(i), &entries, lib);
        assert_eq!((selection.active, selection.anchor), (Some(i), Some(125)));
        assert_eq!(selection.indices, expected.indices);
        assert_eq!((selection.bytes, selection.file_bytes, selection.directories, selection.unknown_sizes, selection.unsupported_covers),
            (expected.bytes, expected.file_bytes, expected.directories, expected.unknown_sizes, expected.unsupported_covers));
    }
    // A toggle may leave a hole, or append the first item of the range last.
    selection.choose(130, false, true, &entries, lib);
    selection.choose(133, true, false, &entries, lib);
    assert_eq!(selection.indices, (130..=133).collect());
    selection.choose(129, false, true, &entries, lib);
    selection.choose(134, true, false, &entries, lib);
    selection.choose(134, false, true, &entries, lib);
    assert_eq!(selection.active, Some(133));
}

#[test]
fn filtering_grouping_and_title_search_work_together() {
    let lib = demo();
    assert_eq!(initial("…깊은 숲"), '#');
    assert_eq!(initial(" 껍질"), 'ㄱ');
    assert_eq!(initial("쌍"), 'ㅅ');
    assert_eq!(initial("ガラス"), 'か');
    assert_eq!(initial("ぢ"), 'た');
    assert_eq!(initial("Élan"), 'E');
    assert_eq!(initial("Ёж"), 'Ё');
    assert_eq!(initial("123권"), '0');
    assert_eq!(initial("SF·판타지"), 'S');
    assert!(lib.books[0].matches("ㅂㅇ ㅎㅎㅈ"));
    assert!(lib.books[0].matches("윤서린 epub"));
    assert!(lib.books[0].matches("별의 항해자.epub"));
    let mut b = Browser::default();
    b.visit(Route::Folder(1), lib, false);
    b.query = "별의 항해자".into();
    b.rebuild(lib);
    assert_eq!(b.entries, [Entry::Book(0)]);
    b.global_search = false;
    b.rebuild(lib);
    assert!(b.entries.is_empty());
    b.visit(Route::Folder(0), lib, false);
    b.recursive = true;
    b.group = Group::Format;
    b.rebuild(lib);
    let all = b.entries.len();
    assert_eq!(all, 35091);
    let (_, label, count) = b.groups[0].clone();
    b.folded.insert(label);
    b.rebuild(lib);
    assert_eq!(b.entries.len(), all - count);
    b.folded.clear();
    b.formats.insert("EPUB".to_owned());
    b.filter = Filter::Reading;
    b.rebuild(lib);
    assert!(b.entries.contains(&Entry::Book(0)));
    assert!(b.entries.iter().all(|&e| e.format(lib) == "EPUB"));
    b.reset_filters();
    b.group = Group::Off;
    b.sort = Sort::Size;
    b.rebuild(lib);
    assert!(b.entries.windows(2).all(|pair| pair[0].size(lib) >= pair[1].size(lib)));
}

struct Scratch(PathBuf);
impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("bm-test-{}-{name}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn local_folder_uses_real_paths_and_does_not_modify_books() {
    let dir = Scratch::new("files");
    let root = dir.0.clone();
    let nested = root.join("SF");
    fs::create_dir(&nested).unwrap();
    let filename = nested.join("한글 책.TXT");
    fs::write(&filename, "원본 본문").unwrap();
    fs::write(root.join("readme.bin"), b"ignored").unwrap();
    fs::create_dir(root.join(".hidden")).unwrap();
    fs::write(root.join(".hidden/other.txt"), b"ignored").unwrap();
    fs::write(root.join("one.pdf"), b"pdf").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&root, nested.join("loop")).unwrap();
    let lib = Library::local(vec![nested.clone(), root.clone(), root]).unwrap();
    assert_eq!(lib.roots.len(), 1);
    assert_eq!(lib.folders.len(), 2);
    assert_eq!(lib.books.len(), 2);
    let mut b = Browser::default();
    b.visit(Route::Folder(0), &lib, false);
    assert_eq!(b.entries, [Entry::Folder(1), Entry::Book(0)]);
    assert_eq!(lib.books[1].title, "한글 책");
    assert_eq!(lib.books[1].format.as_ref(), "TXT");
    assert_eq!(lib.books[1].file.as_deref(), Some(filename.canonicalize().unwrap().as_path()));
    assert_eq!(fs::read_to_string(filename).unwrap(), "원본 본문");
    assert!(lib.reading.is_empty() && lib.notes.is_empty());
    let dotted = nested.join(".volume.txt");
    fs::write(&dotted, "본문").unwrap();
    let reopened = Library::restore(lib.connections()).unwrap();
    assert_eq!(reopened.books.len(), 3);
    assert!(reopened.lookup(&dotted.canonicalize().unwrap()).is_some());
    assert!(Library::local(vec![]).is_err());
}

#[test]
fn local_doc_previews_read_just_a_page_without_touching_the_library() {
    let root = std::env::current_dir().unwrap().join("examples/books");
    for path in [root.join("01 Coast.pdf"), root.join("02 바다를 걷는 시간.epub")] {
        assert!(crate::art::local_cover(&path).is_some());
    }
}

#[test]
fn first_page_of_epub_with_large_unreferenced_asset_matches_the_original() -> anyhow::Result<()> {
    use zip::{ZipWriter,write::SimpleFileOptions};
    let root=std::env::current_dir()?.join("examples/books");
    let original=root.join("02 바다를 걷는 시간.epub");
    let temp=tempfile::tempdir()?;
    let large=temp.path().join("large.epub");
    fs::copy(&original,&large)?;
    let f=fs::OpenOptions::new().read(true).write(true).open(&large)?;
    let mut archive=ZipWriter::new_append(f)?;
    archive.start_file("OPS/extra.dat",SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored))?;
    std::io::copy(&mut std::io::Read::take(std::io::repeat(0),17<<20),&mut archive)?;
    drop(archive.finish()?);
    assert!(large.metadata()?.len()>leaf::preview_bytes::SMALL);
    let a=crate::art::local_cover(&original).unwrap();
    let b=crate::art::local_cover(&large).unwrap();
    assert_eq!(a.size(0),b.size(0));
    assert!(a.as_bytes(0).unwrap()==b.as_bytes(0).unwrap());
    Ok(())
}

#[test]
fn declared_epub_cover_takes_priority_over_a_misleading_file_name() {
    use zip::{ZipWriter, write::SimpleFileOptions};
    let dir = Scratch::new("manifest-cover");
    let file = dir.0.join("book.epub");
    let mut output = ZipWriter::new(fs::File::create(&file).unwrap());
    for (name, data) in [
        ("META-INF/container.xml", br#"<container><rootfile full-path="OPS/book.opf"/></container>"#.as_slice()),
        ("OPS/book.opf", br#"<package><manifest><item id="j" media-type="image/png" href="jacket%20image.png" properties="cover-image"/></manifest></package>"#),
        ("OPS/cover.png", b"incorrect image"),
        ("OPS/jacket image.png", include_bytes!("../assets/app.png")),
    ] {
        output.start_file(name, SimpleFileOptions::default()).unwrap();
        output.write_all(data).unwrap();
    }
    output.finish().unwrap();
    assert!(crate::art::local_cover(&file).is_some());
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
}

#[test]
fn local_cover_checks_the_archive_without_extracting() {
    use zip::{ZipWriter, write::SimpleFileOptions};
    let dir = Scratch::new("art");
    let file = dir.0.join("zip-test.cbz");
    let mut output = ZipWriter::new(fs::File::create(&file).unwrap());
    output.start_file("0001.png", SimpleFileOptions::default()).unwrap();
    output.write_all(b"bad image").unwrap();
    output.start_file("image/cover.png", SimpleFileOptions::default()).unwrap();
    output.write_all(include_bytes!("../assets/app.png")).unwrap();
    output.finish().unwrap();
    assert!(crate::art::local_cover(&file).is_some());
    fs::write(dir.0.join("bad.epub"), b"invalid file").unwrap();
    assert!(crate::art::local_cover(&dir.0.join("bad.epub")).is_none());
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
}
