use leaf::{Size, Source, comic::{Document, natural}, epub::{Layout, PlainText}};
use std::{fs::File, io::{Cursor, Write}, path::Path};

fn png(w: u32, h: u32, color: [u8; 4]) -> Vec<u8> {
    let mut file = Cursor::new(Vec::new());
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba(color));
    img.write_to(&mut file, image::ImageFormat::Png).unwrap();
    file.into_inner()
}

fn zip(path: &Path, entries: &[(&str, &[u8])]) {
    let mut writer = zip::ZipWriter::new(File::create(path).unwrap());
    for &(name, data) in entries {
        writer.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap();
}

#[test]
fn read_cbz_in_natural_order_skip_sidecars_and_update_only_observed_sizes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("책.CBZ");
    let wide = png(36, 24, [123, 45, 67, 255]);
    let tall = png(12, 24, [30, 60, 90, 0]);
    zip(&path, &[
        ("10/끝.png", &tall), ("2/10.PNG", &wide), ("2/2.png", &tall),
        ("../밖.png", &tall), ("__MACOSX/x.png", &tall), ("2/.숨김.png", &wide),
        ("2/._2.png", &wide), ("ComicInfo.xml", b"metadata"), ("2/3.png", b"corrupt"),
    ]);
    let mut doc = Document::open(&path).unwrap();
    let old = doc.meta();
    assert_eq!(old.sizes.len(), 4);
    assert_eq!(old.toc.iter().map(|t| t.page).collect::<Vec<_>>(), [0, 3]);
    assert_eq!(doc.text(0).unwrap().value, "2.png");
    let initial = doc.measure(0).unwrap().unwrap();
    assert_eq!(initial, Size { w: 12., h: 24. });
    assert_eq!(doc.measure(0).unwrap(), None);
    assert_eq!(&doc.render(0, initial).unwrap().pixels[..4], &[255; 4]);
    assert!(doc.measure(1).is_err());
    assert!(doc.render(1, initial).is_err());
    let next = doc.measure(2).unwrap().unwrap();
    assert_eq!(next, Size { w: 36., h: 24. });
    assert_eq!(&doc.render(2, next).unwrap().pixels[..4], &[67, 45, 123, 255]);
    assert_eq!(old.sizes[2], doc.meta().sizes[3]);
    assert_ne!(old.sizes[2], doc.meta().sizes[2]);
    assert!(!dir.path().join("2").exists());
    File::options().append(true).open(&path).unwrap().write_all(b"changed").unwrap();
    assert!(doc.render(2, next).is_err());
}

#[test]
fn skip_non_books_and_bad_archives() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.zip");
    zip(&path, &[("text.txt", b"text"), ("notes.cbz", b"no recursion")]);
    assert!(Document::open(&path).is_err());
    std::fs::write(&path, b"not a zip").unwrap();
    assert!(Document::open(&path).is_err());
    assert!(natural("1/9999999999999999999999999", "2/1").is_lt());
    assert!(natural("1/000000000000000000000002", "1/11").is_lt());
}

#[test]
fn text_archives_become_chapters_but_sidecar_text_never_replaces_comics() {
    use leaf::comic::Content;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("책.zip");
    let cp949 = encoding_rs::EUC_KR.encode("새벽").0;
    zip(&path, &[("10.txt", "밤".as_bytes()), ("2.txt", &cp949)]);
    let Content::Text(bytes) = Document::open_book(&path).unwrap() else { panic!() };
    let mut doc = PlainText::new(bytes, Layout::default()).unwrap();
    assert_eq!(doc.meta().toc.len(), 2);
    assert_eq!(doc.text(0).unwrap().value, "# 2.txt\n\n새벽\n\n# 10.txt\n\n밤");
    zip(&path, &[("readme.txt", b"credits"), ("p.png", &png(5, 5, [255; 4]))]);
    assert_eq!(Document::open(&path).unwrap().meta().sizes.len(), 1);
}

#[test]
fn tall_strip_uses_streamed_png_reduction_with_alpha() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("toon.zip");
    zip(&path, &[("1.png", &png(4, 17001, [255, 0, 0, 128]))]);
    let mut doc = Document::open(&path).unwrap();
    assert_eq!(doc.measure(0).unwrap().unwrap().h, 17001.);
    let raster = doc.render(0, Size { w: 3., h: 133. }).unwrap();
    assert_eq!(raster.pixels, [127, 127, 255, 255].repeat(3 * 133));
}

#[test]
fn seven_zip_random_access_reads_images_without_extracting() {
    use sevenz_rust2::{ArchiveEntry, ArchiveWriter};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("권.7z");
    let mut writer = ArchiveWriter::create(&path).unwrap();
    for (n, w) in [("10.png", 45), ("2.png", 78)] {
        let data = png(w, 90, [0, 1, 2, 255]);
        writer.push_archive_entry(ArchiveEntry::new_file(n), Some(data.as_slice())).unwrap();
    }
    writer.finish().unwrap();
    let mut doc = Document::open(&path).unwrap();
    assert_eq!(doc.meta().sizes.len(), 2);
    for (i, w) in [(1, 45), (0, 78)] {
        let size = doc.measure(i).unwrap().unwrap();
        assert_eq!(doc.render(i, size).unwrap().width, w);
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn plain_text_supports_korean_encodings_and_treats_markup_literally() {
    let text = "제1장 여행\r\n\r\n  한글과 ABC\t<script>문자</script>";
    let mut utf16 = vec![255, 254];
    utf16.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    for data in [text.as_bytes().to_vec(), utf16, encoding_rs::EUC_KR.encode(text).0.to_vec()] {
        let mut doc = PlainText::new(data, Layout::default()).unwrap();
        let first = doc.text(0).unwrap();
        assert_eq!(first.value, text.replace("\r\n", "\n").replace('\t', "    "));
        assert_eq!(doc.meta().toc[0].title, "제1장 여행");
        assert_eq!(first.matches("abc").len(), 1);
        assert!(!first.boxes(0, 3).is_empty());
        assert!(doc.render(0, doc.meta().sizes[0]).unwrap().pixels.iter().any(|&c| c < 160));
    }
    assert!(PlainText::new(vec![0, 1], Layout::default()).is_err());
    assert!(PlainText::new(b"  \n\n ".to_vec(), Layout::default()).is_err());
}

#[test]
fn txt_navigation_uses_short_first_lines_of_the_laid_out_pages() {
    let layout = Layout { width: 512., height: 320., ..Layout::default() };
    let mut doc = PlainText::new("\n  작은 바다  \n# 같은 쪽의 제목\n".repeat(1400).into_bytes(), layout).unwrap();
    let meta = doc.navigation_meta();
    assert!(meta.sizes.len() > 80);
    assert_eq!(meta.toc.len(), 80);
    assert_eq!(meta.toc[0].title, "작은 바다");
    for (page, item) in meta.toc.iter().enumerate() {
        let text = doc.search_text(page).unwrap();
        assert_eq!(item.page, page);
        assert_eq!(item.title, text.value.lines().map(str::trim).find(|s| !s.is_empty()).unwrap());
    }
    let long = format!("{}\n제2장 같은 쪽", "𠀀".repeat(41));
    let wide = Layout { width: 2048., height: 640., ..Layout::default() };
    assert!(PlainText::new(long.into_bytes(), wide).unwrap().navigation_meta().toc.is_empty());
}

#[test]
fn text_pages_and_reflow_preserve_graphemes_and_byte_locators() {
    use unicode_segmentation::UnicodeSegmentation;
    let text = "# 첫 장\n\n여름 바다 a\u{0301} 가 아침이에요. 여러 글자와 줄바꿈.\n".repeat(600);
    let mut doc = PlainText::new(text.as_bytes().to_vec(), Layout::default()).unwrap();
    let before = doc.meta();
    let anchor = before.locators[before.sizes.len() / 2];
    let layout = Layout { width: 268., height: 305., font_size: 24., ..Layout::default() };
    doc.reflow(layout).unwrap();
    let changed = doc.meta();
    assert!(changed.sizes.len() > before.sizes.len());
    let page = changed.resolve(anchor);
    assert!(changed.locators[page] <= anchor && changed.locators[page + 1] > anchor);
    let mut joined = String::new();
    let offsets: std::collections::HashSet<_> = text.grapheme_indices(true).map(|p| p.0).collect();
    for (index, &(_, offset)) in changed.locators.iter().enumerate() {
        assert!(offsets.contains(&offset));
        joined.push_str(&doc.search_text(index).unwrap().value);
    }
    assert_eq!(joined, text);
    assert_eq!(doc.text(page).unwrap().value, doc.search_text(page).unwrap().value);
    assert!(doc.text(changed.sizes.len()).is_err());
}
