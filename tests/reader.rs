use leaf::{
    Meta, Raster, Rect, Size, Source, Text,
    curl::{self, Book, Leaf, Turn},
    epub::{Document as Epub, Layout},
    pdf::{Document as PdfDocument, Pdf},
};
use std::io::{Cursor, Write};

const PDF: &[u8] = include_bytes!("../examples/books/01 Coast.pdf");
const EPUB: &[u8] = include_bytes!("../examples/books/02 바다를 걷는 시간.epub");

fn solid(width: u32, height: u32, color: u8) -> Raster {
    let pixels = [color, color, color, 255].repeat((width * height) as usize);
    Raster { width, height, pixels }
}

fn html_book(body: &str) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for (name, text) in [
        ("META-INF/container.xml", r#"<container><rootfile full-path="O/book.opf"/></container>"#),
        ("O/book.opf", r#"<package><manifest><item id="p" href="chapter.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="p"/></spine></package>"#),
        ("O/chapter.xhtml", body),
    ] {
        zip.start_file(name, options).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn keyframe_endpoints_and_drags() {
    let src = [solid(101, 143, 15), solid(101, 143, 40), solid(101, 143, 185), solid(101, 143, 240)];
    let pages = std::array::from_fn(|i| Leaf::from_page(&src[i]));
    let scene = Book::new(101, 143, pages).unwrap();
    for left in [true, false] {
        for top in [true, false] {
            let turn = |p| Turn { progress: p, left, top, touch: if top { 0.13 } else { 0.87 } };
            for (p, a, b) in [(0., 15, 40), (0.98, 185, 240), (1., 185, 240)] {
                let image = scene.render(turn(p));
                assert_eq!((image.width, image.height), (202, 143));
                for row in image.pixels.as_chunks::<808>().0 {
                    assert!(row[..404].as_chunks::<4>().0.iter().all(|&c| c == [a,a,a,255]));
                    assert!(row[404..].as_chunks::<4>().0.iter().all(|&c| c == [b,b,b,255]));
                }
            }
            for p in [0.002, 0.1, 0.48, 0.86, 0.96] {
                let image = scene.render(turn(p));
                assert!(image.pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
            }
        }
    }
}

#[test]
fn ink_on_flat_paper_stays_on_its_pixel_grid_as_the_fold_moves() {
    let (width, height) = (307, 411);
    let mut sheet = solid(width, height, 255);
    for (i, pixel) in sheet.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = i as u32 % width;
        let y = i as u32 / width;
        *pixel = [255 * (x % 2) as u8, 255 * (y % 2) as u8, (x ^ y) as u8, 255];
    }
    let blank = solid(width, height, 50);
    let ink = Leaf::from_page(&sheet);
    let paper = Leaf::from_page(&blank);
    for spread in [true, false] {
        let book = if spread {
            Book::new(width, height, [ink, ink, paper, paper])
        } else {
            Book::single(width, height, ink, paper)
        }.unwrap();
        for left in [true, false] {
            let origin = if spread && !left { width } else { 0 };
            let x = if left { 3 * width / 4 } else { width / 8 };
            for top in [true, false] {
                for progress in [0.04, 0.08, 0.12] {
                    let turn = Turn { progress, left, top, touch: if top { 0.23 } else { 0.86 } };
                    let image = book.render_padded(turn, (11, 7)).unwrap();
                    for y in 0..height {
                        let from = ((y * width + x) * 4) as usize;
                        let to = (((y + 7) * image.width + 11 + origin + x) * 4) as usize;
                        let len = (width / 8 * 4) as usize;
                        assert!(image.pixels[to..to + len] == sheet.pixels[from..from + len],
                            "spread={spread} left={left} top={top} progress={progress} y={y}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_flat_turn_uses_one_image_until_the_fold_returns() {
    let sheets = [20, 80, 165, 230].map(|c| solid(95, 133, c));
    let [a, b, c, d] = sheets.each_ref().map(Leaf::from_page);
    for spread in [true, false] {
        let scene = if spread {
            Book::new(95, 133, [a, b, c, d])
        } else {
            Book::single(95, 133, a, c)
        }.unwrap();
        let draw = |turn| scene.render_padded(turn, (11, 7)).unwrap().pixels;
        let start = Turn::key(0., false);
        let end = Turn::key(1., false);
        let initial = draw(start);
        let target = draw(end);
        assert!(initial != target);
        for left in [true, false] {
            for top in [true, false] {
                let at = |progress| Turn { progress, left, top, touch: if top { 0.12 } else { 0.64 } };
                for p in [0., 0.0001] {
                    assert_eq!(at(p).raster_pose(spread), start);
                    assert!(draw(at(p)) == initial);
                }
                for p in [0.00011, 0.31, 0.97999, 0.98, 0.999, 1.] {
                    if p >= 1. || (spread && p >= 0.98) {
                        assert_eq!(at(p).raster_pose(spread), end);
                        assert!(draw(at(p)) == target);
                    } else {
                        assert_eq!(at(p).raster_pose(spread), at(p));
                    }
                }
            }
        }
    }
}

#[test]
fn single_sheet_exits_the_viewport() {
    let a = solid(134, 182, 254);
    let b = solid(134, 182, 73);
    let scene = Book::single(134, 182, Leaf::from_page(&a), Leaf::from_page(&b)).unwrap();
    for left in [true, false] {
        assert_eq!(scene.render(Turn::key(0., left)).pixels, a.pixels);
        assert_eq!(scene.render(Turn::key(1., left)).pixels, b.pixels);
        let halfway = scene.render(Turn::key(0.5, left));
        assert!(halfway.pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[0] > 200));
        assert!(halfway.pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[0] == 73));
    }
}

#[test]
fn equal_paper_colors_still_have_crease_lighting() {
    let a = solid(288, 406, 200);
    let scene = Book::new(288, 406, [Leaf::from_page(&a); 4]).unwrap();
    let frame = scene.render(Turn::key(0.4, false));
    let mut shadow = 0;
    let mut reflected = 0;
    for pixel in frame.pixels.as_chunks::<4>().0 {
        shadow += usize::from(pixel[0] < 190);
        reflected += usize::from(pixel[0] > 201);
    }
    assert!(shadow > 50 && reflected > 50);
    assert!(shadow < 288 * 406 / 3);
    let clean = scene.render(Turn::key(1., false));
    assert!(clean.pixels.as_chunks::<4>().0.iter().all(|p| p[0] == 200));
}

#[test]
fn duration_easing_and_threshold_match_the_original() {
    assert_eq!((curl::FLIP_MS, curl::FADE_MS, curl::SLIDE_MS), (600., 260., 220.));
    assert_eq!(curl::COMMIT_DISTANCE, 0.28);
    assert_eq!([0., 0.25, 0.5, 0.75, 1.].map(curl::ease), [0., 0.125, 0.5, 0.875, 1.]);
    for i in 0..100 {
        let x = i as f32 / 100.;
        assert!((curl::ease(x) + curl::ease(1.-x) - 1.).abs() < 0.00001);
    }
}

#[test]
fn invalid_textures_and_extreme_zoom() {
    let broken = Leaf { width: 3, height: 4, pixels: &[0; 4] };
    assert!(Book::new(3, 4, [broken; 4]).is_none());
    let page = solid(8, 10, 1);
    assert!(Book::new(9000, 90, [Leaf::from_page(&page); 4]).is_none());
    let (w, h) = Size { w: 12000., h: 24000. }.raster();
    assert!(w <= 4032 && h <= 4032 && w * h <= 8_010_000);
}

#[test]
fn unicode_search_highlight_and_hit_testing() {
    let mut text = Text::default();
    let r = Rect { x: 0., y: 0., w: 12., h: 14. };
    text.push("오늘", r);
    text.push("은", Rect { x: 12., ..r });
    text.push("\n   ", Rect { x: 24., ..r });
    text.push("Rust", Rect { y: 24., ..r });
    assert_eq!(text.matches("오늘은 rust"), [(0,text.value.len())]);
    assert_eq!(text.hit(13., 2.), Some(1));
    assert_eq!(text.hit(300., 300.), None);
    assert_eq!(text.boxes(0, text.value.len()).len(), 2);
    assert!(text.matches("   ").is_empty());
}

#[test]
fn offline_pdf_outlines_text_and_pixels() {
    let pdf = Pdf::new(PDF.to_vec()).unwrap();
    let mut doc = PdfDocument::new(&pdf).unwrap();
    let meta = doc.meta();
    assert_eq!(meta.sizes.len(), 7);
    assert_eq!(meta.toc[0].page, 1);
    for i in 0..7 {
        let text = doc.text(i).unwrap();
        assert!(!text.matches("journal").is_empty());
        let image = doc.render(i, Size { w: 270., h: 378. }).unwrap();
        assert_eq!((image.width, image.height), (270, 378));
        assert!(image.pixels.as_chunks::<4>().0.iter().any(|p| p[0] < 100 && p[2] > 180));
    }
    assert!(doc.text(7).is_err());
    assert!(doc.render(7, Size { w: 50., h: 50. }).is_err());
}

#[test]
fn epub_spine_toc_vector_and_link() {
    let mut doc = Epub::new(EPUB.to_vec(), Layout::default()).unwrap();
    assert_eq!(doc.meta().sizes.len(), 6);
    assert_eq!(doc.meta().toc.len(), 6);
    for i in 0..6 {
        let text = doc.text(i).unwrap();
        assert!(!text.matches("아침").is_empty());
        assert_eq!(text.images, 1);
        assert_eq!(text.links[0].1, (i+1) % 6);
        let raster = doc.render(i, Size { w:448., h:663. }).unwrap();
        assert!(raster.pixels.as_chunks::<4>().0.iter().any(|p|p[0] > 130 && p[2] < 110));
    }
}

#[test]
fn reflow_preserves_section_and_position() {
    let mut doc = Epub::new(EPUB.to_vec(), Layout::default()).unwrap();
    let before = doc.meta().locators[3];
    doc.reflow(Layout { width: 280., height: 340., font_size: 23., optimized: true, ..Layout::default() }).unwrap();
    let after = doc.meta();
    assert!(after.sizes.len() > 6);
    assert_eq!(after.locators[after.resolve(before)].0, before.0);
    assert!(after.locators.is_sorted());
    assert!(doc.reflow(Layout { width: f32::NAN, ..Layout::default() }).is_err());
}

#[test]
fn external_references_and_hidden_text() {
    let html = r#"<html><head><style>.skip{display:none}</style></head><body>
        <p>본문</p><p class="skip">invisible</p><script>unwanted()</script>
        <img src="file:///missing"/><img src="../%2e%2e/example.png"/>
        <a href="https://example.invalid/page">외부</a><img src="//example.invalid/image.jpg"/>
    </body></html>"#;
    let mut doc = Epub::new(html_book(html), Layout::default()).unwrap();
    let p = doc.text(0).unwrap();
    assert!(p.value.contains("본문") && !p.value.contains("unwanted") && !p.value.contains("invisible"));
    assert!(p.links.is_empty() && p.images == 0);
}

#[test]
fn narrow_long_chapter_is_searchable_and_reversible() {
    let many = (0..120).map(|i|format!("<p>문단 {i:03} / 현재 위치</p>")).collect::<String>();
    let mut doc = Epub::new(html_book(&format!("<body>{many}</body>")), Layout::default()).unwrap();
    let original = doc.meta().sizes.len();
    let middle = doc.meta().locators[original / 2];
    doc.reflow(Layout { width:229., height:302., ..Layout::default() }).unwrap();
    let meta: Meta = doc.meta();
    assert!(meta.sizes.len() > original);
    assert!(meta.locators.is_sorted());
    let index = meta.resolve(middle);
    assert!(index > 0 && index < meta.sizes.len()-1);
    let mut total = 0;
    for i in 0..meta.sizes.len() {
        total += doc.text(i).unwrap().matches("문단").len();
    }
    assert_eq!(total, 120);
    doc.reflow(Layout::default()).unwrap();
    assert_eq!(doc.meta().sizes.len(), original);
}

#[test]
fn malformed_documents_fail_cleanly() {
    assert!(Pdf::new(b"not a PDF".to_vec()).is_err());
    assert!(Epub::new(b"not a zip file".to_vec(), Layout::default()).is_err());
    assert!(Epub::new(html_book("<body></body>"), Layout::default()).is_err());
}

#[test]
fn css_slide_and_fade_are_distinct_from_curl() {
    for f in [curl::slide,curl::fade] {
        assert_eq!((f(0.), f(1.)), (0., 1.));
        for i in 1..=100 {
            assert!(f(i as f32/100.) >= f((i-1) as f32/100.));
        }
    }
    assert!((curl::fade(0.25) - 0.12916).abs() < 0.001);
    assert!((curl::fade(0.50) - 0.50).abs() < 0.0001);
    assert!((curl::slide(0.3425) - 0.875).abs() < 0.0001);
}

#[test]
fn folding_pdf_extends_past_the_paper_without_filling_the_margins() {
    let sheet = solid(218, 306, 230);
    let scene = Book::new(218, 306, [Leaf::from_page(&sheet); 4]).unwrap();
    for left in [true, false] {
        let mut turn = Turn {progress: 0.5, top: false, touch: 0.89, left};
        let padded = scene.render_padded(turn, (95,13)).unwrap();
        let standard = scene.render(turn);
        assert_eq!((padded.width, padded.height), (626,332));
        let rows = padded.pixels.as_chunks::<{626*4}>().0;
        assert!(rows[0..13].iter().any(|row| row.iter().any(|&b| b!=0)));
        assert!(rows.iter().all(|row| row[..40].iter().all(|&b| b==0)));
        let mut mismatches = 0;
        for (flat, wide) in standard.pixels.as_chunks::<{436*4}>().0.iter().zip(&rows[13..319]) {
            mismatches += flat.iter().zip(&wide[95*4..531*4]).filter(|(a,b)| a.abs_diff(**b)>3).count();
        }
        assert!(mismatches<64);
        turn.progress = 0.;
        let flat = scene.render_padded(turn,(95,13)).unwrap();
        assert!(flat.pixels[..626*4*13].iter().all(|&b| b==0));
        assert!(scene.render_padded(turn, (u32::MAX,4)).is_none());
    }
}
