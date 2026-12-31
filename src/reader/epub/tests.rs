use super::*;
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

const ART:&[u8]=br##"<svg width="160" height="80" xmlns="http://www.w3.org/2000/svg"><rect width="160" height="80" fill="#ba5127"/></svg>"##;

fn archive(files:&[(&str,&[u8])])->Vec<u8> {
    let mut zip=ZipWriter::new(Cursor::new(Vec::new()));
    for (name,data) in files {
        zip.start_file(*name,SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn book(html:&str,items:&str,extra:&[(&str,&[u8])])->Vec<u8> {
    let opf=format!(r#"<package><manifest>
        <item id="missing" href="gone.xhtml" media-type="application/xhtml+xml"/>
        <item id="a" href="text/a.xhtml" media-type="application/xhtml+xml"/>{items}
        </manifest><spine><itemref idref="missing"/><itemref idref="a"/></spine></package>"#);
    let mut files:Vec<(&str,&[u8])>=vec![
        ("META-INF/container.xml",br#"<container><rootfile full-path="O/book.opf"/></container>"#),
        ("O/book.opf",opf.as_bytes()),("O/text/a.xhtml",html.as_bytes()),("O/Art.svg",ART),
    ];
    files.extend_from_slice(extra);
    archive(&files)
}

fn read(html:&str)->Document {
    Document::new(book(html,"",&[]),Layout::default()).unwrap()
}

#[test]
fn search_inks_all_selected_words_without_changing_text_or_cached_glyphs() {
    fn check(mut doc: impl Source, optimized: bool) {
        let bounds = doc.meta().sizes[0];
        let value = doc.text(0).unwrap().value.clone();
        let hits = value.match_indices("바다").map(|(start, word)| start..start + word.len()).collect::<Vec<_>>();
        assert_eq!(hits.len(), 2);
        let plain = doc.render(0, bounds).unwrap();
        let marks = hits.iter().cloned().map(|bytes| crate::TextMark {
            bytes, paint: crate::TextPaint::Search,
        }).collect::<Vec<_>>();
        let marked = doc.render_marked(0, bounds, &marks).unwrap();
        let selected = doc.selection_layer(0, bounds, 0x1557c0, 0xffffff).unwrap();
        assert_eq!(&selected.pixels[..4], &[0xc0, 0x57, 0x15, 255]);
        assert!(selected.pixels.as_chunks::<4>().0.iter().any(|p| p[0] > 235 && p[1] > 225 && p[2] > 225));
        let text = doc.text(0).unwrap();
        for range in &hits {
            let area = text.boxes(range.start, range.end)[0];
            let mut ink = 0;
            for y in area.y.ceil() as usize..(area.y + area.h).floor() as usize {
                for x in area.x.ceil() as usize..(area.x + area.w).floor() as usize {
                    let start = (y * marked.width as usize + x) * 4;
                    let (b, _, r) = (marked.pixels[start], marked.pixels[start + 1], marked.pixels[start + 2]);
                    if if optimized { b.saturating_sub(r) > 90 } else { r.saturating_sub(b) > 110 } { ink += 1; }
                }
            }
            assert!(ink > 10, "missing mark at {range:?}");
        }
        assert_eq!(text.value, value);
        assert!(plain.pixels == doc.render(0, bounds).unwrap().pixels);
    }
    let html = "<html><body><p>바다로 가자. 푸른 바다!</p></body></html>";
    check(read(html), false);
    let layout = Layout { optimized: true, ..Layout::default() };
    check(Document::new(book(html, "", &[]), layout).unwrap(), true);
    check(PlainText::new("바다로 가자. 푸른 바다!".as_bytes().to_vec(), layout).unwrap(), true);
}

fn near(a:f32,b:f32) {
    assert!((a-b).abs()<0.05,"expected {b}, got {a}");
}

#[test]
fn break_all_keeps_hangul_punctuation_and_handles_latin_hyphens() {
    let split=|s:&str,width:u32| {
        let doc=read(&format!(r#"<style>p{{width:{width}px;font-size:16px;line-height:28px;word-break:break-all;text-align:left;margin:0}}</style><p>{s}</p>"#));
        let glyphs=&doc.pages[0].glyphs;
        let count=glyphs.iter().take_while(|g|(g.y-glyphs[0].y).abs()<7.).count();
        s.chars().take(count).collect::<String>()
    };
    assert_eq!(split("가나-다",33),"가");
    assert_eq!(split("가나'다",33),"가");
    assert_eq!(split("가나다……라",49),"가나");
    assert_eq!(split("가나”다",44),"가");
    assert_eq!(split("가H-가",29),"가H");
}

#[test]
fn break_all_releases_the_kerning_pair_across_a_line_boundary() {
    let shape=|s:&str,width:f32|Document::new(book(&format!(r#"<style>
        @font-face{{font-family:Pair;src:url(../pair.ttf)}}
        p{{font-family:Pair;width:{width}px;font-size:32px;line-height:40px;text-align:left;word-break:break-all;margin:0}}
        </style><p>{s}</p>"#),"",&[("O/pair.ttf",include_bytes!("../../../assets/Reader500.ttf"))]),Layout::default()).unwrap();
    let single=shape("HA",240.);
    let pairs=shape("HAV",240.);
    let g=&single.pages[0].glyphs;
    let gain=g[1].advance-pairs.pages[0].glyphs[1].advance;
    assert!(gain>0.1,"test font should kern AV, gain {gain}");
    let width=g[0].advance+g[1].advance;
    let narrow=shape("HAV",width-gain*0.5);
    near(narrow.pages[0].glyphs[1].y-narrow.pages[0].glyphs[0].y,40.);
    let wide=shape("HAV",width+0.2);
    assert_eq!(wide.pages[0].value,"HAV\n");
    near(wide.pages[0].glyphs[1].y,wide.pages[0].glyphs[0].y);
    near(wide.pages[0].glyphs[1].advance,g[1].advance);
    near(wide.pages[0].glyphs[2].y-wide.pages[0].glyphs[0].y,40.);
}

#[test]
fn only_unambiguous_local_zip_resources_are_repaired() {
    let raw=archive(&[("O/i/A.svg",ART),("O/i/a.svg",ART),("O/i/B.svg",ART),("O/i/C#3.svg",ART)]);
    let a=container::Archive::new(raw).unwrap();
    assert_eq!(a.canonical("O/i/A.svg"),Some("O/i/A.svg"));
    assert_eq!(a.canonical("O/I/A.SVG"),None);
    assert_eq!(a.picture("O/text/page.xhtml","../i/b.SVG?x=1#ref").as_deref(),Some("O/i/B.svg"));
    assert_eq!(a.picture("O/text/page.xhtml","../i/C%233.svg").as_deref(),Some("O/i/C#3.svg"));
    for bad in ["file:///tmp/1.svg","https://example.org/1","//elsewhere","%2F%2Fserver",
        "%2e%2e/%2e%2e/%2e%2e/O/i/A.svg","..\\..\\..\\i\\A.svg","data:image/svg+xml,x"] {
        assert_eq!(a.picture("O/text/page.xhtml",bad),None);
    }
}

#[test]
fn preview_respects_opf_cover_and_skips_large_later_chapters() {
    let opf = br#"<package><metadata><meta name="cover" content="old"/></metadata>
        <manifest>
            <item id="cover" href="incorrect.svg" media-type="image/svg+xml" properties="cover-image"/>
            <item id="old" href="Art%20page.svg" media-type="image/svg+xml"/>
            <item id="a" href="large.xhtml" media-type="application/xhtml+xml"/>
        </manifest><spine><itemref idref="a"/></spine></package>"#;
    let large = "테스트".repeat(90_000);
    let file = archive(&[
        ("META-INF/container.xml", br#"<container><rootfile full-path="OPS/book.opf"/></container>"#),
        ("OPS/book.opf", opf), ("OPS/Art page.svg", ART), ("OPS/incorrect.svg", b"bad"),
        ("OPS/large.xhtml", large.as_bytes()),
    ]);
    let mut zip = zip::ZipArchive::new(Cursor::new(&file)).unwrap();
    assert_eq!(declared_cover(&mut zip).as_deref(), Some("OPS/Art page.svg"));
    let page = Document::first_page(file, Size { w: 240., h: 280. }).unwrap();
    assert!(page.width <= 240 && page.height <= 280);
    assert!(page.pixels.as_chunks::<4>().0.iter().any(|p| p[2] > 120 && p[0] < 100));
}

#[test]
fn missing_spine_item_and_metadata_cover_keep_the_body_addressable() {
    let cover=r#"<item id="cover" href="Art.svg" media-type="image/svg+xml" properties="cover-image"/>"#;
    let doc=Document::new(book("<p>본문</p>",cover,&[]),Layout::default()).unwrap();
    assert!(doc.meta.added_cover);
    assert_eq!(&*doc.meta.locators,&[(0,0),(1,0)]);
    assert_eq!(doc.pages[0].pictures.len(),1);
    let r=doc.pages[0].pictures[0].rect;
    near(r.w,446.);
    near(r.h,223.);
    // The reference pins a generated cover to the top of its column.
    near(r.y,40.);
    assert_eq!(doc.pages[1].value.trim(),"본문");
    let actual=Document::new(book(r#"<img src="art.svg"/><p>이미 있는 표지</p>"#,cover,&[]),Layout::default()).unwrap();
    assert!(!actual.meta.added_cover);
    assert_eq!(actual.pages.len(),1);
    assert_eq!(actual.pages[0].pictures.len(),1);
}

#[test]
fn indexed_cascade_keeps_specificity_source_order_and_important() {
    let mut css=(0..36).map(|i|format!(".test{i} {{ font-size: {i}px; }}")).collect::<String>();
    css.push_str("p {color: #121212;} .x {color: #aabbcc!important;} .x {color: #305080!important;} ");
    css.push_str("p.x {font-size:17px} article > p {font-size:13px} #last {font-size:22px}");
    let html=r##"<link rel="stylesheet" href="../theme.css"/><style>
        @media print {p {font-size:60px !important}}
        @media screen and (max-width: 350px) {#last {font-size:18px}}
        </style><article><p class="x test13" style="color:#222;">가</p>
        <p style="visibility:hidden;display:block">삭제</p><p id="last">나</p>
        <button>버튼</button><p hidden>숨김</p></article>"##;
    let mut doc=Document::new(book(html,"",&[("O/Theme.CSS",css.as_bytes())]),Layout::default()).unwrap();
    assert_eq!(doc.pages[0].value,"가\n나\n");
    assert_eq!(doc.pages[0].glyphs[0].ink,0x305080);
    near(doc.pages[0].glyphs[0].size,17.);
    near(doc.pages[0].glyphs[1].size,22.);
    doc.reflow(Layout{width:382.,height:566.,pad_x:30.,pad_y:30.,..Layout::default()}).unwrap();
    near(doc.pages[0].glyphs[1].size,18.);
}

#[test]
fn shared_epub_text_counts_ruby_and_inline_nodes_without_changing_selection() {
    let html = r#"<body><p>  새<strong>벽</strong>에  <i>𠀀</i> </p>
        <p>산과 <ruby>海<rt>바다</rt></ruby>를</p>
        <p style="break-before:page">다음 쪽 첫 문장은 여기에서 시작합니다.</p>
        <p style="break-before:page">끝</p></body>"#;
    let doc = read(html);
    let positions = doc.positions();
    let first = "새 벽 에 𠀀 산과 海 바다 를".encode_utf16().count() as u32;
    let second = "다음 쪽 첫 문장은 여기에서 시작합니다.".encode_utf16().count() as u32;
    assert_eq!(positions.utf16, [0, first, first + second]);
    assert_eq!(positions.interior.len(), 3);
    assert_eq!(positions.interior[0], 0);
    assert!((1..=6).contains(&positions.interior[1]));
    assert_eq!(positions.interior[2], 0);
    assert!(doc.pages[0].value.contains("새벽에"));
    assert!(doc.pages[0].value.contains("산과 海를"));
    assert!(!doc.pages[0].value.contains("바다"));
}

#[test]
fn shared_epub_text_does_not_add_spaces_on_visual_line_breaks() {
    let text = "긴문단에서줄만바뀌는것을검사합니다".repeat(96);
    let mut doc = read(&format!("<p>{text}</p>"));
    for width in [526., 382.] {
        doc.reflow(Layout {width, height:566., ..Layout::default()}).unwrap();
        let positions = doc.positions();
        assert!(doc.pages.len() > 1);
        let mut total = 0;
        for (i, page) in doc.pages.iter().enumerate() {
            assert_eq!(positions.utf16[i], total);
            assert!(u32::from(positions.interior[i]) < page.shared_text.units);
            total += page.shared_text.units;
        }
        assert_eq!(total, text.encode_utf16().count() as u32);
    }
}

#[test]
fn original_chapters_expose_only_the_outer_links_of_each_sheet() {
    let html = r##"<body><p id="start">First</p>
        <p style="break-before:page"><a href="#start">Top</a></p>
        <p><a href="#end">Middle</a></p>
        <p><a href="#start">Bottom</a></p>
        <p id="end" style="break-before:page">End</p></body>"##;
    let mut doc = read(html);
    assert_eq!(doc.pages.len(), 3);
    assert_eq!(doc.chapter_links(), vec![
        ChapterLink { page: 1, slot: 0, target: 0 },
        ChapterLink { page: 1, slot: 2, target: 0 },
    ]);
    doc.reflow(Layout { optimized: true, ..Layout::default() }).unwrap();
    assert!(doc.chapter_links().is_empty());
    assert!(read(r##"<p id="top"><a href="#top">Top</a></p>"##).chapter_links().is_empty());
}

#[test]
fn reading_marks_and_inline_illustrations_keep_text_and_links() {
    let html=r##"<body style="margin:0;line-height:32px"><a href="#last">앞<img src="../Art.svg"
        style="width:24px;vertical-align:middle"/>뒤</a><p id="last" style="break-before:page">
        <ruby>海岸<rp>(</rp><rt>해안</rt><rp>)</rp></ruby>으로</p></body>"##;
    let doc=read(html);
    assert_eq!(doc.pages.len(),2);
    let start=&doc.pages[0];
    assert_eq!(start.value,"앞뒤\n");
    let rect=start.pictures[0].rect;
    near(rect.w,24.);
    near(rect.h,12.);
    assert!(!start.links.is_empty());
    assert!(start.links.iter().all(|(_,target)|*target==1));
    assert!(start.links.iter().any(|(r,_)|r.contains(rect.x+10.,rect.y+6.)));
    let text=start.text();
    assert_eq!(text.letters.len(),2);
    assert_eq!(text.letters[1].start,3);
    assert_eq!(&text.value[text.letters[1].start..text.letters[1].end],"뒤");
    let end=&doc.pages[1];
    assert_eq!(end.value,"海岸으로\n");
    assert_eq!(end.furniture.len(),2);
    assert!(end.furniture[0].y<end.glyphs[0].y);
}

#[test]
fn woff2_normal_and_italic_are_retained_with_a_broken_first_source() {
    let data=book(r#"<style>
        @font-face{font-family:Project;src:url(../bad.woff2),url(../regular.woff2) format('woff2')}
        @font-face{font-family:Project;src:url(../italic.woff2);font-style:italic}
        p{font-family:Project}
        </style><p>A<i>A</i>A</p>"#,"",&[
            ("O/bad.woff2",b"wOF2"),
            ("O/regular.woff2",include_bytes!("../../../docs/home/fonts/fraunces.woff2")),
            ("O/italic.woff2",include_bytes!("../../../docs/home/fonts/fraunces-italic.woff2")),
        ]);
    let mut doc=Document::new(data,Layout::default()).unwrap();
    let normal=doc.pages[0].glyphs[0].font;
    let italic=doc.pages[0].glyphs[1].font;
    assert_ne!(normal,italic);
    assert_eq!(doc.families(),["Project"]);
    // The reader enables the automatic or named typeface when optimizing.
    // The bare engine layout deliberately ignores the book's font family.
    for (optimized,name) in [(true,""),(true,"Project"),(false,"")] {
        doc.reflow(Layout{optimized,typeface:Typeface::selected(name),..Layout::default()}).unwrap();
        let fonts=doc.pages[0].glyphs.iter().map(|g|g.font).collect::<Vec<_>>();
        assert_eq!(fonts,[normal,italic,normal]);
        assert!(doc.render(0,Size{w:420.,h:640.}).is_ok());
    }
}

#[test]
fn normal_leading_uses_the_fallback_face_only_on_lines_that_contain_it() {
    let rows=|height:&str| {
        let data=book(&format!(r#"<style>
            @font-face{{font-family:Prose;src:url(../latin.woff2)}}
            @font-face{{font-family:Hangul;src:url(../hangul.ttf)}}
            body,p{{font-family:Prose,Hangul;font-size:24px;margin:0;line-height:{height}}}
            </style><p>A<br>A<br>A가<br>A<br>A</p>"#),"",&[
                ("O/latin.woff2",include_bytes!("../../../docs/home/fonts/fraunces.woff2")),
                ("O/hangul.ttf",include_bytes!("../../../assets/Reader500.ttf")),
            ]);
        let doc=Document::new(data,Layout::default()).unwrap();
        let g=&doc.pages[0].glyphs;
        assert_eq!(g.len(),6);
        assert_ne!(g[2].font,g[3].font);
        near(g[2].y,g[3].y);
        [g[1].y-g[0].y,g[2].y-g[1].y,g[4].y-g[2].y,g[5].y-g[4].y]
    };
    let gaps=rows("normal");
    near(gaps[0],gaps[3]);
    assert!(gaps[1]>gaps[0]);
    for gap in rows("26px") {near(gap,26.);}
}

#[test]
fn matching_classes_use_their_own_embedded_weight_and_unicode_range() {
    let raw=book(r#"<style>
        @font-face{font-family:Local;src:url(../M.ttf);font-weight:400;unicode-range:U+AC00-D7A3}
        @font-face{font-family:Local;src:url(../B.ttf);font-weight:700;unicode-range:U+AC00-D7A3}
        @font-face{font-family:Local;src:url(../B.ttf);font-weight:400;unicode-range:U+0041}
        p{font-family:'Local';font-size:16px;line-height:1.75;letter-spacing:.28em;margin:0}
        </style><p>가<b>나</b>A</p><p>가</p>"#,"",&[
            ("O/M.ttf",include_bytes!("../../../assets/Reader500.ttf")),
            ("O/B.ttf",include_bytes!("../../../assets/Reader700.ttf")),
        ]);
    let mut doc=Document::new(raw,Layout::default()).unwrap();
    let glyphs=&doc.pages[0].glyphs;
    assert_eq!(glyphs.len(),4);
    assert_ne!(glyphs[0].font,glyphs[1].font);
    assert_eq!(glyphs[2].font,glyphs[1].font);
    near(glyphs[3].y-glyphs[0].y,28.);
    let old=glyphs[0].advance;
    doc.reflow(Layout{optimized:true,sans:true,font_size:16.,..Layout::default()}).unwrap();
    assert_ne!(doc.pages[0].glyphs[0].font,doc.pages[0].glyphs[1].font);
    assert!(old>doc.pages[0].glyphs[0].advance+2.);
}

#[test]
fn optimized_font_selection_keeps_embedded_faces_and_repaints_reused_slots() {
    let raw=book(r#"<style>@font-face{font-family:'Local Serif';src:url(../M.ttf)}</style>
        <p>아침 바다 The morning sea</p>"#,"",&[("O/M.ttf",include_bytes!("../../../assets/Reader500.ttf"))]);
    let mut doc=Document::new(raw,Layout::default()).unwrap();
    assert_eq!(doc.families(),["Local Serif"]);
    let layout=|name:&str|Layout{optimized:true,sans:true,typeface:Typeface::selected(name),..Layout::default()};
    doc.reflow(layout("")).unwrap();
    let matched=doc.pages[0].glyphs[0].font;
    let bounds=Size{w:500.,h:700.};
    let original=doc.render(0,bounds).unwrap().pixels;
    let mut render=|name:&str|{
        doc.reflow(layout(name)).unwrap();
        doc.render(0,bounds).unwrap().pixels
    };
    let first=render(BUNDLED[0]);
    let second=render(BUNDLED[1]);
    assert!(first!=second);
    assert!(second!=render(BUNDLED[2]));
    assert!(first!=render(BUNDLED[3]));
    assert!(first==render(BUNDLED[0]));
    assert!(original==render("Local Serif"));
    assert_eq!(matched,doc.pages[0].glyphs[0].font);
    let mut txt=PlainText::new("가나다 ABC 123".as_bytes().to_vec(),layout("Jua")).unwrap();
    let first=txt.render(0,bounds).unwrap().pixels;
    txt.reflow(layout("Nanum Gothic")).unwrap();
    assert!(first!=txt.render(0,bounds).unwrap().pixels);
}

#[test]
fn very_deep_content_is_rejected_on_a_normal_worker_stack() {
    let content=format!("{}본문{}","<div>".repeat(162),"</div>".repeat(162));
    assert!(Document::new(book(&content,"",&[]),Layout::default()).is_err());
}

fn short(html:&str)->Document {
    let markup=format!("<style>body,p,div{{margin:0;line-height:20px}}</style><body>{html}</body>");
    Document::new(book(&markup,"",&[]),Layout{
        width:220.,height:120.,pad_x:10.,pad_y:10.,..Layout::default()
    }).unwrap()
}

#[test]
fn keep_next_and_border_insets_are_preserved_across_columns() {
    let doc=short(r##"<p>가</p><p>나</p><p>다</p><p>라</p>
        <p>이름</p><p style="break-before:avoid">설명</p>"##);
    assert_eq!(doc.pages.len(),2);
    assert_eq!(doc.pages[1].value,"이름\n설명\n");
    let doc=short(r##"<p>가</p><p>나</p><p>다</p><p>라</p><p>마</p>
        <div style="border:solid 1px#737373;padding:4px;border-radius:6px;background:#f8f8f8">
        <p><img src="../Art.svg" style="display:block;width:100px"/></p></div>"##);
    let page=&doc.pages[1];
    near(page.pictures[0].rect.y,15.);
    near(page.pictures[0].rect.x,15.);
    assert!(page.decor.iter().any(|(_,s)|matches!(s,decor::Surface::Round(0x737373,_,1.))));
}

#[test]
fn a_standalone_inline_label_wraps_inside_its_own_padding() {
    let source=r##"<style>
        body,p,div{margin:0;line-height:22px}
        div{width:200px;text-align:right;break-inside:avoid}
        a{display:inline-block;max-width:60%;box-sizing:border-box;padding:6px 10px;
          background:#abcdef;text-align:left}
        </style><div><p><a href="#end">파란등대곁에서바람을기다립니다</a></p></div><p id="end">끝</p>"##;
    for html in [source.to_string(),source.replace("break-inside:avoid","break-inside:auto")] {
        let d=read(&html);
        let p=&d.pages[0];
        let rect=p.decor.iter().find(|(_,s)|matches!(s,decor::Surface::Solid(0xabcdef))).unwrap().0;
        near(rect.x,120.);
        near(rect.w,120.);
        near(p.glyphs[0].x,130.);
        assert!(rect.h>=56.);
        assert_eq!(p.value.replace('\n',""),"파란등대곁에서바람을기다립니다끝");
        assert!(p.glyphs[..p.glyphs.len()-1].iter().all(|g|
            g.x>=rect.x+9.99 && g.x+g.advance<=rect.x+rect.w-9.99));
        assert!(p.glyphs.last().unwrap().y>rect.y+rect.h);
        assert!(p.links.len()>=2);
        assert!(p.links.iter().all(|(r,_)|r.x>=rect.x && r.x+r.w<=rect.x+rect.w+0.01));
    }
    let d=read(&source.replace("파란등대곁에서바람을기다립니다","섬"));
    let rect=d.pages[0].decor.iter().find(|(_,s)|matches!(s,decor::Surface::Solid(0xabcdef))).unwrap().0;
    assert!(rect.w<60.);
    near(rect.x+rect.w,240.);
}

#[test]
fn long_inline_label_continues_on_later_pages_with_links_intact() {
    let text="나무와숲".repeat(850);
    let d=read(&format!(r##"<style>
        body,p{{margin:0;text-align:right}}
        a{{display:inline-block;max-width:50%;text-align:left}}
        </style><p><a href="#end">{text}</a></p><p id="end">끝</p>"##));
    assert!(d.pages.len()>3);
    let joined=d.pages.iter().map(|p|p.value.replace('\n',"")).collect::<String>();
    assert_eq!(joined,format!("{text}끝"));
    assert!(d.pages.iter().take(d.pages.len()-1).all(|p|
        !p.links.is_empty() && p.links.iter().all(|(r,_)|r.x>=262.99 && r.x+r.w<=486.05)));
}

#[test]
fn padded_inline_blocks_reserve_vertical_space_once_and_keep_the_link() {
    let doc=|display:&str,edges:&str|read(&format!(r##"<style>
        body,p{{margin:0;line-height:26px}}
        .mark{{display:{display};{edges}}}
        .larger{{font-size:1.3em}}
        </style><p>가</p><p><a href="#end"><span class="mark">나<span class="larger">다</span>라</span></a></p>
        <p id="end">마</p>"##));
    let base=doc("inline-block","");
    let edges="margin:2px 0 3px;padding:7px 4px 5px;border:1px solid";
    let padded=doc("inline-block",edges);
    let normal=doc("inline",edges);
    let original=&base.pages[0];
    let p=&padded.pages[0];
    assert_eq!(p.value.replace('\n',""),"가나다라마");
    assert_eq!(p.links.len(),1);
    assert_eq!(p.glyphs.len(),5);
    for i in 0..5 {
        near(normal.pages[0].glyphs[i].y,original.glyphs[i].y);
        let shift=match i {0=>0.,4=>19.,_=>10.};
        near(p.glyphs[i].y,original.glyphs[i].y+shift);
    }
    near(p.glyphs[1].x,original.glyphs[1].x+5.);
}

#[test]
fn adjacent_inline_labels_and_surrounding_text_stay_on_one_line() {
    let d=read(r#"<style>body,p{margin:0}span{display:inline-block;max-width:30%;padding:2px}</style>
        <p>가<span>나</span><span>다</span>라</p>"#);
    let p=&d.pages[0];
    assert_eq!(p.value.trim(),"가나다라");
    assert!(p.glyphs.iter().all(|g|g.y==p.glyphs[0].y));
}

#[test]
fn kept_groups_collapse_their_margins_like_normal_flow() {
    let html=r#"<style>body,div,p{margin:0;line-height:20px}
        div{break-inside:avoid;margin:5px 0 8px}
        div p{margin:17px 0 14px}</style>
        <p style="margin-bottom:12px">가</p><div><p>나</p></div>
        <div><p>다</p></div><p style="margin-top:6px">라</p>"#;
    let normal=read(&html.replace("break-inside:avoid","break-inside:auto"));
    let kept=read(html);
    let a=&normal.pages[0].glyphs;
    let b=&kept.pages[0].glyphs;
    assert_eq!(b.len(),4);
    for (x,y) in a.iter().zip(b) {near(x.y,y.y);}
    near(b[1].y-b[0].y,37.);
    near(b[2].y-b[1].y,37.);
    near(b[3].y-b[2].y,34.);
}

#[test]
fn kept_block_drops_the_leading_gap_only_at_an_automatic_break() {
    let label=r##"<div style="break-inside:avoid;margin:12px 0;padding:5px;background:#228866"><p>다음</p></div>"##;
    let before="<p>가</p><p>나</p><p>다</p><p>라</p>";
    for (prefix,y) in [("",22.),(before,10.),("<p style=\"break-after:page\">끝</p>",22.)] {
        let doc=short(&format!("{prefix}{label}<p>마</p>"));
        assert_eq!(doc.pages.len(),if prefix.is_empty() {1}else{2});
        let p=doc.pages.last().unwrap();
        let rect=p.decor.iter().find(|(_,s)|matches!(s,decor::Surface::Solid(0x228866))).unwrap().0;
        near(rect.y,y);
        near(rect.h,30.);
        near(p.glyphs[2].y-p.glyphs[0].y,37.);
    }
}

#[test]
fn horizontal_rule_uses_both_default_edges_or_the_specified_height() {
    let d=read(r##"<style>body,p,hr{margin:0;line-height:20px}</style>
        <p>가</p><hr/><p>나</p><hr style="border:0;height:4px;background:#345678"/>
        <p>다</p><hr style="border:none"/><p>라</p>"##);
    let p=&d.pages[0];
    let g=&p.glyphs;
    assert_eq!(g.len(),4);
    near(g[1].y-g[0].y,22.);
    near(g[2].y-g[1].y,24.);
    near(g[3].y-g[2].y,20.);
    assert!(p.decor.iter().any(|(r,s)|r.h==4. && matches!(s,decor::Surface::Solid(0x345678))));
}

#[test]
fn separator_longhands_respect_order_and_restore_width_when_visible() {
    let d=read(r##"<style>body,p,hr{margin:0;line-height:20px}
        hr{border-width:4px 0 3px;border-style:none;border-bottom-style:solid;
           border-color:rgb(16, 32, 48) #555 #456;border-bottom-width:2px}
        </style><p>가</p><hr/><p>나</p><hr style="border:0"/><p>다</p>
        <hr style="border-top-style:solid;border-bottom:0"/><p>라</p>"##);
    let p=&d.pages[0];
    let g=&p.glyphs;
    near(g[1].y-g[0].y,22.);
    near(g[2].y-g[1].y,20.);
    near(g[3].y-g[2].y,24.);
    assert!(p.decor.iter().any(|(r,s)|r.h==2. && matches!(s,decor::Surface::Solid(0x445566))));
    assert!(p.decor.iter().any(|(r,s)|r.h==4. && matches!(s,decor::Surface::Solid(0x102030))));
}

#[test]
fn dotted_and_dashed_edges_preserve_gaps_at_each_scale() {
    let doc=read(r##"<style>body,p{margin:0}
        p{width:100px;height:100px;border:0;border-top:4px dotted #123456;
          border-left-style:dashed;border-left-width:4px;border-left-color:#456789}
        </style><p>선</p>"##);
    let p=&doc.pages[0];
    let mut edges=0;
    for (rect,surface) in &p.decor {
        let decor::Surface::Dashed{ink,dots}=*surface else {continue;};
        edges+=1;
        assert_eq!(ink,if dots {0x123456}else{0x456789});
        let horizontal=rect.w>rect.h;
        assert_eq!(dots,horizontal);
        for step in [1usize,2] {
            let (w,h)=((rect.w as usize)*step,(rect.h as usize)*step);
            let mut out=tiny_skia::Pixmap::new(w as u32,h as u32).unwrap();
            surface.paint(&mut out,Rect{x:0.,y:0.,..*rect},step as f32,&picture::Pictures::default());
            let alpha=|n:usize| {
                let index=if horizontal {(h/2)*w+n}else{n*w+w/2};
                out.data()[index*4+3]
            };
            let samples=(0..w.max(h)).map(|i|alpha(i)>127).collect::<Vec<_>>();
            assert!(samples[step] && samples[samples.len()-step-1]);
            let gaps=samples.windows(2).filter(|pair|pair[0] && !pair[1]).count();
            assert_eq!(gaps,if dots {13}else{5});
        }
    }
    assert_eq!(edges,2);
}

#[test]
fn rounded_dashes_turn_the_corner_without_filling_it() {
    let doc=read(r##"<div style="width:120px;height:60px;border:3px dashed #aabbcc;border-radius:16px">가</div>"##);
    let (r,s)=doc.pages[0].decor.iter().find(|(_,s)|matches!(s,decor::Surface::Outline{..})).unwrap();
    let mut out=tiny_skia::Pixmap::new(r.w as u32,r.h as u32).unwrap();
    s.paint(&mut out,Rect{x:0.,y:0.,..*r},1.,&picture::Pictures::default());
    let alpha=|x:usize,y:usize|out.data()[4*(y*out.width() as usize+x)+3];
    assert_eq!(alpha(1,1),0);
    let top=(20..100).filter(|x|alpha(*x,1)>127).count();
    assert!((25..68).contains(&top));
}

#[test]
fn double_rules_have_an_unpainted_gap_with_no_extra_line() {
    let d=read(r##"<style>
        body,p{margin:0;line-height:20px}
        hr{margin:0;border:0;border-top:3px double #334455}
        </style><p>시작</p><hr/><p>끝</p>"##);
    let p=&d.pages[0];
    let lines=p.decor.iter().filter_map(|(r,s)|matches!(s,decor::Surface::Solid(0x334455)).then_some(r)).collect::<Vec<_>>();
    assert_eq!(lines.len(),2);
    near(lines[0].h,1.);
    near(lines[1].h,1.);
    near(lines[1].y-lines[0].y,2.);
    near(p.glyphs[2].y-p.glyphs[0].y,23.);
}

#[test]
fn a_table_already_started_beside_a_float_keeps_its_width_on_continuation() {
    let doc=short(r##"<p>가</p><p>나</p>
        <div style="float:left;width:48px">옆</div>
        <div style="display:table;margin:4px auto 5px 10px;padding:3px 4px">
            <p><a href="#end">월<br>화<br>수</a></p></div>
        <p id="end">마</p>"##);
    assert_eq!(doc.pages.len(),2);
    let (first,second)=(&doc.pages[0],&doc.pages[1]);
    assert_eq!(first.value.replace('\n',""),"가나옆월화");
    assert_eq!(second.value.replace('\n',""),"수마");
    near(first.glyphs.last().unwrap().x,62.);
    near(second.glyphs[0].x,62.);
    assert_eq!(first.links.len(),2);
    assert_eq!(second.links.len(),1);
    near(second.links[0].0.x,second.glyphs[0].x);
}

#[test]
fn a_table_moving_to_the_next_column_uses_its_full_width_and_no_leading_gap() {
    let html=r##"<p>가</p><p>나</p><p>다</p><p>라</p>
        <div style="float:left;width:80px">옆</div>
        <div style="display:table;margin:8px auto 6px 10px;padding:4px">
            <p><a href="#target">가나다라마바사아자차</a></p></div>
        <p id="target">끝</p>"##;
    let doc=short(html);
    assert_eq!(doc.pages.len(),2);
    assert!(doc.pages[0].value.contains('옆'));
    let page=&doc.pages[1];
    assert_eq!(page.links.len(),1);
    near(page.glyphs[0].x,24.);
    let expected=short("<div style='display:table;margin:0 auto 0 10px;padding:4px'><p>가</p></div>");
    near(page.glyphs[0].y,expected.pages[0].glyphs[0].y);
    assert_eq!(page.value.replace('\n',""),"가나다라마바사아자차끝");
    let stays=short("<p>가</p><p>나</p><p>다</p><p>라</p><div style='display:table;margin:0 auto 8px 0'><p>마</p></div>");
    assert_eq!(stays.pages.len(),1);
}

#[test]
fn table_number_stays_with_wrapped_anonymous_cell() {
    let row=|s:&str|short(&format!(r##"<style>
        div{{display:table;word-break:break-all}}
        a{{display:table-cell;width:25px}}
        </style><p id="top">가<br>나<br>다<br>라</p><div><a href="#top">1</a>{s}</div>"##));
    let one=row("한 줄");
    assert_eq!(one.pages.len(),1);
    assert!(one.pages[0].value.ends_with("1\n한 줄\n"));
    let two=row("가나다라마바사아자차카타파하");
    assert_eq!(two.pages.len(),2);
    assert_eq!(two.pages[0].value,"가\n나\n다\n라\n");
    let next=&two.pages[1];
    assert!(next.value.starts_with("1\n가나다"));
    assert_eq!(next.links.len(),1);
    assert_eq!(next.links[0].1,0);
    near(next.glyphs[0].y,next.glyphs[1].y);
    near(next.glyphs[1].x-next.glyphs[0].x,25.);
}

#[test]
fn table_cells_shift_their_links_along_with_the_text() {
    let html=r##"<style>
        body,div{margin:0;line-height:20px}
        div{display:table}
        a,span{display:table-cell;width:90px}
        a{vertical-align:middle}
        </style><div><a href="#next">별</a><span>봄<br/>여름<br/>가을</span></div><div id="next">끝</div>"##;
    for (alignment,dy) in [("top",0.),("middle",20.),("bottom",40.)] {
        let d=read(&html.replace("middle",alignment));
        let p=&d.pages[0];
        near(p.glyphs[0].y-p.glyphs[1].y,dy);
        let rect=p.links[0].0;
        assert!(rect.y<=p.glyphs[0].y && p.glyphs[0].y<=rect.y+rect.h);
        assert!(p.glyphs.last().unwrap().y>p.glyphs[5].y);
    }
}

#[test]
fn inline_cells_and_flex_captions_follow_their_columns() {
    let doc=read(r#"<style>
        body,p{margin:0} p{display:table;margin-left:8px}
        span{display:table-cell;width:64px}
        div{display:flex;width:calc(100% - 46px)}
        figure{width:50%;margin:0} img{width:100%;display:block}
        </style><p><span>날짜</span>첫째 <em>날</em></p>
        <div><figure><img src="../Art.svg"/><figcaption>항구</figcaption></figure>
        <figure><img src="../Art.svg"/><figcaption>등대</figcaption></figure></div>"#);
    let p=&doc.pages[0];
    assert_eq!(p.pictures.len(),2);
    near(p.glyphs[0].x,48.);
    near(p.glyphs[2].x,112.);
    near(p.glyphs[0].y,p.glyphs[2].y);
    let a=p.pictures[0].rect;
    let b=p.pictures[1].rect;
    near(a.w,200.);
    near(b.x,240.);
    near(b.y,a.y);
    let len=p.glyphs.len();
    near(p.glyphs[len-4].x,a.x);
    near(p.glyphs[len-2].x,b.x);
    assert!(p.glyphs[len-4].y>a.y+a.h);
    assert!(p.value.contains("첫째 날"));
}

#[test]
fn floated_picture_and_its_label_move_together_without_losing_text() {
    let doc=short(r#"<p>가</p><p>나</p><p>다</p>
        <div style="float:right;width:80px"><img style="display:block;width:100%" src="../Art.svg"/>주석</div>
        <p>라</p><p>마</p><p>바</p><p>사</p>"#);
    assert_eq!(doc.pages.len(),2);
    assert!(doc.pages[0].pictures.is_empty());
    assert_eq!(doc.pages[0].value,"가\n나\n다\n라\n마\n");
    let page=&doc.pages[1];
    near(page.pictures[0].rect.x,130.);
    near(page.pictures[0].rect.y,10.);
    assert_eq!(page.value,"주석\n바\n사\n");
    assert!(page.glyphs[0].y>50.);
    near(page.glyphs[2].x,10.);
}

#[test]
fn a_hanging_indent_and_the_body_bom_use_the_same_line_metrics() {
    let body="<style>body,p{margin:0;font-size:16px;line-height:24px}p{margin-left:2em;text-indent:-1em}</style><p>하늘<br/>바다</p>";
    let plain=read(body);
    let bom=read(&format!("\u{feff}{body}"));
    let letters=&bom.pages[0].glyphs;
    near(letters[0].y-plain.pages[0].glyphs[0].y,24.);
    near(letters[0].x,56.);
    near(letters[2].x,72.);
    near(letters[2].y-letters[0].y,24.);
    assert_eq!(bom.pages[0].value,plain.pages[0].value);
}

#[test]
fn backgrounds_are_painted_at_two_scales_and_never_add_text() {
    let mut doc=read(r#"<body style="margin:0;background-image:url('../Art.svg');background-position:center;background-size:contain;background-repeat:no-repeat"><p>물결</p>"#);
    assert_eq!(doc.pages[0].value,"물결\n");
    for scale in [1.,2.] {
        let image=doc.render(0,Size{w:526.*scale,h:779.*scale}).unwrap();
        let pixel=|x:usize,y:usize| {
            let i=(y*image.width as usize+x)*4;
            &image.pixels[i..i+4]
        };
        assert_eq!(pixel(image.width as usize/2,image.height as usize/2),[0x27,0x51,0xba,0xff]);
        assert_eq!(pixel(1,1),[255;4]);
    }
    doc.reflow(Layout{paper:0x182030,ink:0xddeaff,tint:true,..Layout::default()}).unwrap();
    assert!(doc.pages[0].wall.is_none());
    assert_eq!(doc.pages[0].paper,0x182030);
}

#[test]
fn wide_art_stays_inside_the_paper_and_remote_urls_are_not_loaded() {
    let doc=short(r#"<img style="width:980px" src="../Art.svg"/>
        <img src="https://example.invalid/Art.svg" alt="연결 안 됨"/>"#);
    assert_eq!(doc.pages.iter().map(|p|p.pictures.len()).sum::<usize>(),1);
    let r=doc.pages[0].pictures[0].rect;
    assert!(r.x>=10. && r.x+r.w<=210. && r.y>=10. && r.y+r.h<=110.);
    near(r.w/r.h,2.);
    assert!(doc.pages.iter().any(|p|p.value.contains("연결 안 됨")));
}

#[test]
fn demo_reflow_retains_all_searchable_glyphs_and_visual_assets() {
    let source=include_bytes!("../../../examples/typography/방파제의 작은 기록.epub");
    let mut doc=Document::new(source.to_vec(),Layout::default()).unwrap();
    let content=|doc:&Document|doc.pages.iter().flat_map(|p|p.value.chars())
        .filter(|c|!c.is_whitespace()).collect::<String>();
    let first=content(&doc);
    assert_eq!(doc.pages.len(),4);
    assert_eq!(doc.pages.iter().map(|p|p.pictures.len()).sum::<usize>(),3);
    doc.reflow(Layout{width:382.,height:566.,pad_x:30.,pad_y:30.,..Layout::default()}).unwrap();
    assert_eq!(doc.pages.len(),6);
    assert_eq!(content(&doc),first);
    assert_eq!(doc.pages.iter().map(|p|p.pictures.len()).sum::<usize>(),3);
    assert!(doc.meta.locators.is_sorted());
    for (i,p) in doc.pages.iter().enumerate() {
        assert_eq!(doc.meta.resolve(p.loc),i);
        for ch in p.text().letters {assert!(p.value.get(ch.start..ch.end).is_some());}
    }
}

#[test]
fn inline_float_moves_its_link_and_anchor_but_leaves_room_for_prose() {
    let doc=short(r##"<p>가</p><p>나</p><p>다</p><p><a href="#picture">라</a></p>
        <a href="#picture"><img id="picture" style="float:right;width:80px" src="../Art.svg"/></a>
        <p>마</p><p>바</p><p>사</p>"##);
    assert_eq!(doc.pages.len(),2);
    assert_eq!(doc.pages[0].value,"가\n나\n다\n라\n마\n");
    assert!(doc.pages[0].links.iter().any(|(_,page)|*page==1));
    let p=&doc.pages[1];
    near(p.pictures[0].rect.x,130.);
    near(p.pictures[0].rect.y,10.);
    assert!(p.links.iter().any(|(r,page)|*page==1 && r.contains(140.,20.)));
    assert_eq!(p.value,"바\n사\n");
}

#[test]
fn long_latin_words_do_not_stretch_when_justified() {
    let make=|align:&str|short(&format!(r#"<p style="text-align:{align};word-break:break-all">abcdefghijklmnopqrstuvwxyzabcdefghijklmn/slide</p>"#));
    let left=make("left");
    let justify=make("justify");
    let glyphs=&justify.pages[0].glyphs;
    assert!(glyphs.last().unwrap().y>glyphs[0].y);
    for (a,b) in left.pages[0].glyphs.iter().zip(glyphs) {
        near(a.x,b.x);
        near(a.advance,b.advance);
    }
}

#[test]
fn heading_shadow_uses_a_separate_paint_layer_without_changing_glyphs() {
    let html=|effect:&str|format!(r#"<h2 style="text-shadow:{effect}">그림자<span> 한글</span></h2>
        <p>몸글</p><div style="float:left;text-shadow:{effect}">주석</div>"#);
    let mut a=read(&html("1px 1px 1px rgba(88, 88, 88, 0.8)"));
    let mut b=read(&html("none"));
    assert_eq!(a.pages[0].value,b.pages[0].value);
    assert_eq!(a.pages[0].shadows.len(),2);
    assert_eq!(a.pages[0].shadows[0].1.alpha,204);
    assert!(b.pages[0].shadows.is_empty());
    for (g,h) in a.pages[0].glyphs.iter().zip(&b.pages[0].glyphs) {near(g.x,h.x);near(g.y,h.y);}
    let size=Size{w:526.,h:779.};
    let shadow=a.render(0,size).unwrap();
    let flat=b.render(0,size).unwrap();
    assert_ne!(shadow.pixels,flat.pixels);
    let delta=shadow.pixels.iter().zip(flat.pixels).filter(|(x,y)|**x!=*y).count();
    assert!((20..12000).contains(&delta));
}

#[test]
fn later_duplicate_sheets_in_long_series_keep_their_styles() {
    let paths=(0..810).map(|n|format!("O/Styles/part{n:04}.css")).collect::<Vec<_>>();
    let extra=paths.iter().map(|name|(name.as_str(),b"p{font-size:23px}".as_slice())).collect::<Vec<_>>();
    let raw=book(r#"<link rel="stylesheet" href="../Styles/part0808.css"><p>글꼴</p>"#,"",&extra);
    let doc=Document::new(raw,Layout::default()).unwrap();
    assert_eq!(doc.package.styles.len(),810);
    assert!(Arc::ptr_eq(&doc.package.styles[0].1,&doc.package.styles[808].1));
    near(doc.pages[0].glyphs[0].size,23.);
}

#[test]
fn a_forced_column_after_an_explicit_blank_line_keeps_the_spread() {
    let doc=short(r#"<p>하나</p><p>둘</p><p>셋</p><p>넷</p><p>다섯</p>
        <p style="break-after:column"><br></p><img src="../Art.svg">"#);
    assert_eq!(doc.pages.len(),3);
    assert!(doc.pages[1].value.trim().is_empty());
    assert_eq!(doc.pages[2].pictures.len(),1);
    assert!(doc.pages[1].loc<doc.pages[2].loc);
    let doc=short(r#"<p>하나</p><p style="break-after:column"><br></p><p>둘</p>"#);
    assert_eq!(doc.pages.len(),2);
}

#[test]
fn a_manual_break_keeps_the_opening_lines_of_a_paragraph_together() {
    let html="<p>가</p><p>나</p><p>다</p><p>라</p><p>하나<br>둘</p>";
    let moved=short(html);
    assert_eq!(moved.pages.len(),2);
    assert_eq!(moved.pages[0].value.replace('\n',""),"가나다라");
    assert_eq!(moved.pages[1].value,"하나\n둘\n");
    let split=short(&html.replace("<p>하나","<p style='orphans:1'>하나"));
    assert_eq!(split.pages[1].value,"둘\n");
    let final_break=short(&html.replace("<br>둘","<br>"));
    assert_eq!(final_break.pages.len(),1);
    let earlier=short(&html.replace("라</p><p>하나","라<br>하나"));
    assert_eq!(earlier.pages[1].value,"둘\n");
    let padded=short("<p>가</p><p>나</p><p>다</p><p style='padding-bottom:16px'>하나<br>둘</p>");
    assert_eq!(padded.pages[0].value.replace('\n',""),"가나다하나");
    assert_eq!(padded.pages[1].value,"둘\n");
}

#[test]
fn explicit_line_breaks_continue_the_paragraph_across_a_page() {
    let doc=short(r#"<p>하나<br>둘<br>셋<br>넷<br>가나다라마바 사아자차카타 파하가나다라 마바사아자차</p>"#);
    assert_eq!(doc.pages.len(),2);
    assert!(doc.pages[0].value.contains("가나다"));
    assert!(doc.pages[1].value.contains("아자차"));
}

#[test]
fn line_breaks_count_earlier_lines_but_leave_two_at_the_end() {
    let html=r#"<p style="width:53px;word-break:break-all">하<br>늘<br>길<br>가나다라마바사아자</p>"#;
    let doc=short(html);
    assert_eq!(doc.pages.len(),2);
    assert_eq!(doc.pages[0].value.replace('\n',""),"하늘길가나다");
    assert_eq!(doc.pages[1].value.replace('\n',""),"라마바사아자");
    let doc=short(&html.replace("width:53px","width:53px;widows:1"));
    assert_eq!(doc.pages[1].value.replace('\n',""),"사아자");
}

#[test]
fn explicit_breaks_only_count_lines_that_follow_them() {
    let html=r#"<p style="width:53px;word-break:break-all">하<br>늘<br>길<br>가나다라마바사아자<br></p>"#;
    let end=short(html);
    assert_eq!(end.pages[0].value.replace('\n',""),"하늘길가나다");
    let middle=short(&html.replace("아자<br>","아자<br>끝"));
    assert_eq!(middle.pages[0].value.replace('\n',""),"하늘길가나다라마바");
    assert_eq!(middle.pages[1].value,"사아자\n끝\n");
}

#[test]
fn only_unbreakable_dividers_fit_without_changing_text_or_prose() {
    let chars=|ch:&str|ch.repeat(66);
    for ch in ["-","="] {
        let rule=chars(ch);
        let doc=read(&format!(r#"<p style="width:220px">{rule}</p>"#));
        let p=&doc.pages[0];
        assert_eq!(p.value,format!("{rule}\n"));
        let g=&p.glyphs;
        assert_eq!(g.len(),66);
        if ch=="-" {
            assert!(g[65].y>g[0].y);
        } else {
            near(g[0].y,g[65].y);
            near(g[65].x+g[65].advance,g[0].x+220.);
        }
        assert_eq!(p.text().letters.len(),66);
        let mixed=read(&format!(r#"<p style="width:300px">a{rule}b</p>"#));
        let text=&mixed.pages[0].glyphs;
        assert!(text.last().unwrap().y>text[0].y);
    }
}

#[test]
fn tight_line_heights_can_have_a_negative_descent() {
    let test=read(r#"<style>p{margin:0;line-height:4px;font-size:20px}</style><p>가</p><p>나</p>"#);
    let g=&test.pages[0].glyphs;
    near(g[1].y-g[0].y,4.);
}

#[test]
fn inline_ancestor_with_only_a_superscript_still_sets_line_height() {
    let html=r#"<style>
        body,p{line-height:20px;margin:0}
        span{font-size:15px;line-height:40px}
        sup{font-size:10px;line-height:12px}
        </style><p>가<span><sup>1</sup></span>나</p><p>다</p>"#;
    let reference=read(&html.replace("<sup>1</sup>","1"));
    let doc=read(html);
    let a=&reference.pages[0].glyphs;
    let b=&doc.pages[0].glyphs;
    assert_eq!(b.len(),4);
    near(a[0].y,b[0].y);
    near(a[3].y,b[3].y);
    assert!(b[1].y<b[0].y);
}

#[test]
fn a_wide_cell_keeps_the_inner_margin_inside_the_table() {
    let doc=read(r#"<style>
        body,p{margin:0;line-height:20px}
        body{width:220px}
        table{border-collapse:collapse;border-width:medium;border-style:double}
        td{width:300pt;height:3pt;border-width:1pt;border-style:double}
        td p{margin:16px 0}
        </style><table><tr><td><p>가나다라마바사아자차카타파하거너더</p></td></tr></table><p>끝</p>"#);
    let p=&doc.pages[0];
    let (last,cell)=p.glyphs.split_last().unwrap();
    near(cell[0].x,44.);
    assert!(cell.iter().all(|g|g.x+g.advance<=256.01));
    near(cell.last().unwrap().y-cell[0].y,20.);
    near(last.y-cell.last().unwrap().y,40.);
}

#[test]
fn a_wide_inline_picture_keeps_its_baseline_when_fitted() {
    let make=|width:u16|read(&format!(r#"<style>body,p{{margin:0;line-height:25px}}</style>
        <p><img src="../Art.svg" style="width:{width}px;height:256px"></p><p>글</p>"#));
    let wide=make(512);
    let fitting=make(400);
    let rect=wide.pages[0].pictures[0].rect;
    near(rect.w,446.);
    near(rect.h,223.);
    near(rect.y,56.5);
    near(wide.pages[0].glyphs[0].y,fitting.pages[0].glyphs[0].y);
}

#[test]
fn a_third_font_family_can_supply_hangul_after_two_latin_faces() {
    let doc=read(r#"<p style="font-family:'Times New Roman', Georgia, serif">A가</p>"#);
    let glyphs=&doc.pages[0].glyphs;
    assert_eq!(glyphs.len(),2);
    assert_ne!(glyphs[0].id,0);
    assert_ne!(glyphs[1].id,0);
    #[cfg(target_os="macos")]
    assert_eq!(glyphs[1].font,4);
}

#[test]
fn optimized_preview_is_decided_per_placement_before_converting_relative_units() {
    let html = r#"<style>.small {width:155px}</style><body>
        <img alt="inline40" src="../Art.svg" style="width:40%"/>
        <img alt="inline95" src="../Art.svg" style="width:95%"/>
        <img alt="attribute" src="../Art.svg" width="124"/>
        <img alt="inlinePx" src="../Art.svg" style="height:40px"/>
        <div style="max-width:50%"><img alt="parent" src="../Art.svg"/></div>
        <img alt="classed" src="../Art.svg" class="small"/>
        <img alt="styleMax" src="../Art.svg" style="max-width:60%"/>
        <img alt="styleMax100" src="../Art.svg" style="max-width:100%"/>
        <p style="width:45%">길 <img alt="inside" src="../Art.svg"/> 풍경</p>
        <img alt="block" src="../Art.svg" style="width:100%;max-height:50vh"/>
        <img alt="free" src="../Art.svg"/>
        <img alt="normal" src="../Art.svg" style="width:calc(100% - 45px)"/>
    </body>"#;
    let layout = Layout { optimized:true, typography:Some(Typography::default()), ..Layout::default() };
    let mut doc = Document::new(book(html, "", &[]), layout).unwrap();
    let pictures = doc.pages.iter().flat_map(|p| &p.pictures).collect::<Vec<_>>();
    assert_eq!(pictures.iter().map(|p| p.preview.is_some()).collect::<Vec<_>>(),
        [false, true, false, false, false, false, false, true, false, false, true, true]);
    assert!(pictures.iter().all(|p| p.asset == pictures[0].asset));
    assert_eq!(doc.pages.iter().map(|p| p.text().illustrations.len()).sum::<usize>(), 4);
    let captions = doc.pages.iter().enumerate().flat_map(|(i, page)| {
        page.text().illustrations.into_iter().map(move |(_, slot)| (i, slot))
    }).map(|(i, slot)| doc.illustration(i, slot).unwrap().1).collect::<Vec<_>>();
    assert_eq!(captions, ["inline95", "styleMax100", "free", "normal"]);
    assert!(doc.illustration_size(0, 0).is_none() && doc.illustration(0, 0).is_err());
    let value = doc.pages.iter().map(|p| p.value.as_str()).collect::<String>();
    assert!(value.contains("inline40") && !value.contains("parent") && !value.contains("inside"));
    doc.reflow(Layout { optimized:false, ..layout }).unwrap();
    assert_eq!(doc.pages.iter().map(|p| p.text().illustrations.len()).sum::<usize>(), 12);
}

#[test]
fn optimized_chapter_heading_uses_the_first_navigation_title_for_the_spine_item() {
    let nav = br##"<nav role="doc-toc"><a href="text/a.xhtml#top">Pier</a>
        <a href="text/a.xhtml#end">End</a></nav>"##;
    let bytes = book(r#"<title>Different</title><p id="top">A</p><p id="end">B</p>"#,
        r#"<item id="nav" href="nav.html" media-type="application/xhtml+xml" properties="nav"/>"#,
        &[("O/nav.html",nav)]);
    let layout = Layout { optimized:true, typography:Some(Typography::default()), ..Layout::default() };
    let doc = Document::new(bytes, layout).unwrap();
    let reference = Document::new(book("<title>Pier</title><p>A</p><p>B</p>", "", &[]), layout).unwrap();
    assert_eq!(doc.pages[0].furniture.iter().map(|g|g.id).collect::<Vec<_>>(),
        reference.pages[0].furniture.iter().map(|g|g.id).collect::<Vec<_>>());
}

#[test]
fn thumbnail_title_covers_continuations_without_adding_text_or_following_inner_links() {
    let nav = br##"<nav role="doc-toc"><a href="text/a.xhtml#top">Pier</a>
        <a href="text/a.xhtml#end">End</a></nav>"##;
    let html = format!(r#"<title>Different</title><p id="top">A</p>{}<p id="end">B</p>"#,
        "<p>Across the shore.</p>".repeat(32));
    let bytes = book(&html,
        r#"<item id="nav" href="nav.html" media-type="application/xhtml+xml" properties="nav"/>"#,
        &[("O/nav.html",nav)]);
    let layout = Layout { width: 340., height: 280., ..Layout::default() };
    let mut doc = Document::new(bytes, layout).unwrap();
    for height in [280., 510.] {
        doc.reflow(Layout { height, ..layout }).unwrap();
        assert_eq!(doc.meta.toc[1].title, "End");
        assert!(doc.meta.toc[1].page > 0);
        assert!((0..doc.pages.len()).all(|page| doc.chapter_title(page) == Some("Pier")));
        assert_eq!(doc.chapter_title(doc.pages.len()), None);
        assert!(!doc.search_text(1).unwrap().value.contains("Pier"));
    }
    let fallback = Document::new(book(&html, "", &[]), layout).unwrap();
    assert_eq!(fallback.chapter_title(1), Some("Different"));
}

#[test]
fn illustration_requires_a_visible_source_and_has_an_independent_raster() {
    let doc=read(r#"<body><p>본문</p><img src="../Art.svg" alt=" 색상  " style="width:64px"/></body>"#);
    let text=doc.pages[0].text();
    let (rect,asset)=text.illustrations[0];
    assert_eq!(doc.illustration_size(0, asset), Some(Size { w: 160., h: 80. }));
    assert_eq!(doc.illustration_size(1, asset), None);
    let (image,caption)=doc.illustration(0,asset).unwrap();
    assert!(rect.w<image.width as f32 && image.width==image.height*2 && image.width<=2800);
    assert_eq!(caption,"색상");
    assert!(doc.illustration(0,asset+1).is_err() && doc.illustration(50,asset).is_err());
}

#[test]
fn internal_sites_and_external_video_have_disjoint_destinations() {
    let doc=read(r##"<body>
        <p><a href="#주석">주석</a> <a href="https://example.org/index?t=2">웹</a>
        <a href="mailto:test@example.org">메일</a> <a href="https://a:b@example.org/">가입</a></p>
        <iframe src="https://www.youtube.com/embed/qwertyuiopa?start=20"></iframe>
        <iframe src="https://example.org/no"></iframe>
        <p style="break-before:page" id="주석">각주</p></body>"##);
    let text=doc.pages[0].text();
    assert_eq!(text.links[0].1,1);
    let urls:std::collections::HashSet<_>=text.sites.iter().map(|(_,u)|u.as_ref()).collect();
    assert_eq!(urls,std::collections::HashSet::from(["https://example.org/index?t=2","https://www.youtube.com/watch?v=qwertyuiopa&t=20"]));
    assert!(text.value.contains("YouTube"));
    for target in ["//site.test","javascript:alert(0)","file:///temp","data:,x","https://www.tld/\na"] {
        assert!(Target::resolve("OPS/1.html",target).is_none());
    }
}

#[test]
fn only_resolved_local_inline_tracks_and_visible_text_activate_a_cue() {
    let html=r##"<body><audio controls="controls" title="표시" src="https://example.org/remote.mp3" loop="loop"
        data-bookmanager-audio-volume="0.65"><source src="../one.mp3"/><source src="../two.wav"/></audio>
        <audio hidden="hidden" data-bookmanager-audio-range="rain" src="../one.mp3"/>
        <span data-bookmanager-audio-range="rain"><a href="#end">소리</a>가 <strong>이어집니다.</strong></span>
        <p style="break-before:page"><span data-bookmanager-audio-range="rain">끝</span></p>
        <p id="end" style="break-before:page">조용합니다.<audio src="file:///tmp/no.wav"></audio></p></body>"##;
    let mut doc=Document::new(book(html,"",&[("O/one.mp3",b"one"),("O/two.wav",b"two")]),Layout::default()).unwrap();
    assert!(doc.has_audio());
    assert_eq!(doc.pages.len(),3);
    let start=doc.pages[0].text();
    assert!(start.value.contains("소리") && !start.value.contains("표시"));
    assert_eq!(start.images,0);
    assert_eq!(start.links[0].1,2);
    let button=start.cues.iter().find(|v|v.button).unwrap();
    assert!(button.rect.w>=100. && button.rect.h>10.);
    let track=&button.tracks[0];
    assert_eq!(track.title,"표시");
    assert!(track.repeat && track.volume==0.65);
    assert_eq!(track.sources,vec!["O/one.mp3","O/two.wav"]);
    for _ in 0..2 {assert_eq!(doc.audio(0,track.id,1).unwrap(),b"two");}
    assert!(doc.audio(1,track.id,0).is_err());
    let range=start.cues.iter().find(|v|!v.button).unwrap().tracks[0].id;
    assert_eq!(doc.pages[1].cues[0].tracks[0].id,range);
    assert!(doc.pages[2].cues.is_empty());
    assert_eq!(doc.audio(1,range,0).unwrap(),b"one");
    doc.reflow(Layout{optimized:true,..Default::default()}).unwrap();
    assert!(doc.pages.iter().any(|p|p.cues.iter().any(|c|c.button)));
}

#[test]
fn smil_clock_and_story_sounds_match_text_fragments_across_layouts() {
    let html=r#"<body><audio id="bell" src="../bell.wav"></audio><p>첫 쪽</p>
        <p id="s" style="break-before:page" data-story-sound="bell">둘째 쪽</p>
        <p id="express" style="break-before:page">마지막 쪽</p></body>"#;
    let overlay=br#"<smil><body><seq>
        <par><text src="text/a.xhtml#express"/><audio src="bell.wav" clipBegin="npt=1:02.5" clipEnd="63400ms"/></par>
        <par><text src="text/a.xhtml#s"/><audio src="bell.wav" clipBegin="1:71"/></par>
        <par><text src="text/a.xhtml#s"/><audio src="bell.wav" clipBegin="3" clipEnd="1"/></par>
        </seq></body></smil>"#;
    let items=r#"<item id="sm" href="c.smil" media-type="application/smil+xml"/>"#;
    let doc=Document::new(book(html,items,&[("O/bell.wav",b"bell"),("O/c.smil",overlay)]),Layout::default()).unwrap();
    assert!(doc.pages[0].cues.is_empty());
    assert_eq!(doc.pages[1].cues.len(),1);
    assert_eq!(doc.pages[1].cues[0].tracks[0].begin,0.);
    let cue=&doc.pages[2].cues[0].tracks[0];
    assert_eq!((cue.begin,cue.end),(62.5,Some(63.4)));
}

#[test]
#[ignore = "requires a private EPUB copy with embedded sound"]
fn embedded_audio_copy_without_playback() -> Result<()> {
    let source=std::env::var_os("BM_AUDIT_EPUB_SOUND").context("an EPUB copy is required")?;
    let mut document=Document::new(std::fs::read(source)?,Layout::default())?;
    let mut previous=None;
    for (optimized,expand) in [(false,false),(true,false),(false,true),(true,true)] {
        if expand && !optimized {
            for index in 0..document.pages.len() {
                let toggles=document.pages[index].toggles.clone();
                for (_,t) in toggles {if !t.checked {document.toggle(index,t.id);}}
            }
            previous=None;
        }
        document.reflow(Layout{optimized,..Default::default()})?;
        let mut entries=std::collections::BTreeMap::new();
        let mut assets=std::collections::HashSet::new();
        let mut regions=0;
        for (i,page) in document.pages.iter().enumerate() {
            for c in &page.cues {
                if !c.active {continue;}
                regions+=1;
                assert!(c.rect.h>0. && c.rect.w>0.);
                for track in c.tracks.iter() {
                    entries.entry(track.id).or_insert(i);
                    assets.insert(track.sources[0].clone());
                }
            }
        }
        let mut decoded=0;
        for (&id,&page) in &entries {
            let data=document.audio(page,id,0)?;
            if rodio::Decoder::try_from(Cursor::new(data)).ok().and_then(|mut d|d.next()).is_some() {decoded+=1;}
        }
        if expand && let Ok(n)=std::env::var("BM_AUDIT_EPUB_CUES") {assert_eq!(entries.len(),n.parse::<usize>()?);}
        println!("expanded={expand} optimized={optimized} pages={} regions={regions} clips={} assets={} decoded={decoded}",
            document.pages.len(),entries.len(),assets.len());
        assert!(!entries.is_empty() && entries.len()==decoded);
        let ids=entries.keys().copied().collect::<Vec<_>>();
        if let Some(other)=previous {assert_eq!(ids,other);}
        previous=Some(ids);
    }
    Ok(())
}

#[test]
fn checkbox_triggers_are_bound_to_one_document_and_reflow_both_ways() {
    let html=r##"<head><style>.hide{visibility:hidden} .details{display:none}
        input:checked + label .details{display:block}</style></head><body>
        <p>항상 표시</p><input id="show" type="checkbox"/><label for="show"><p class="details">설명</p>
        <div class="hide"><p data-story-sound="bell">본문</p></div></label>
        <audio hidden="hidden" id="bell" src="../bell.wav"/></body>"##;
    let mut doc=Document::new(book(html,"",&[("O/bell.wav",b"bell")]),Layout::default()).unwrap();
    assert!(doc.pages[0].cues.is_empty());
    let (_,t)=doc.pages[0].toggles[0];
    assert!(!t.checked && !doc.pages[0].value.contains("설명"));
    doc.toggle(1,t.id);
    assert!(doc.changed.is_empty());
    doc.toggle(0,t.id);
    doc.reflow(Layout::default()).unwrap();
    assert!(doc.pages[0].toggles[0].1.checked);
    assert!(doc.pages[0].value.contains("설명") && doc.pages[0].value.contains("본문"));
    assert_eq!(doc.pages[0].cues.len(),1);
    doc.toggle(0,t.id);
    doc.reflow(Layout::default()).unwrap();
    assert!(doc.pages[0].cues.is_empty() && !doc.pages[0].value.contains("본문"));
}

#[test]
fn optimized_chapter_collapses_running_header_and_paragraph_margins() {
    let html = "<title>등대</title><p>여행　/　02</p><p>바다와 섬</p>";
    let layout = Layout {
        width: 360., height: 460., pad_x: 12., pad_y: 12., font_size: 16.,
        optimized: true, leading: 1.4, paper: 0x181818, ink: 0xededed,
        typography: Some(Typography::default()), ..Layout::default()
    };
    let mut doc = Document::new(book(html, "", &[]), layout).unwrap();
    let page = &doc.pages[0];
    let first = page.glyphs[0].y;
    assert!(page.value.contains("여행 / 02"));
    assert_eq!(page.furniture[0].ink, 0xb1b1b1);
    assert_eq!(page.furniture.last().unwrap().ink, 0xa0a0a0);
    let small = Typography { paragraph: 4., ..Typography::default() };
    doc.reflow(Layout { typography: Some(small), ..layout }).unwrap();
    near(first - doc.pages[0].glyphs[0].y, 28. - 14.);
    let off = Typography { header: false, ..small };
    doc.reflow(Layout { typography: Some(off), ..layout }).unwrap();
    near(first - doc.pages[0].glyphs[0].y, 18. * layout.leading + 28.);
    doc.reflow(Layout { optimized: false, ..layout }).unwrap();
    assert!(doc.pages[0].value.contains("여행　/　02"));
}

#[test]
fn custom_spacing_wrap_and_running_labels_are_limited_to_reader_mode() {
    let raw=book(r#"<title>파도</title><style>p{text-align:left;word-break:normal}</style>
        <p>하늘을 보며 바다를 따라가자</p><p>aa bb</p>"#,"",&[]);
    let layout=Layout{width:360.,height:460.,pad_x:12.,pad_y:12.,font_size:16.,
        optimized:true,typography:Some(Typography::default()),..Layout::default()};
    let mut doc=Document::new(raw,layout).unwrap();
    let page=&doc.pages[0];
    let advance=page.glyphs[0].advance;
    let before=page.glyphs.last().unwrap().y-page.glyphs[0].y;
    assert!(page.furniture.len()>1);
    let typo=Typography{spacing:2.,paragraph:4.,header:false,footer:false,align:2,..Typography::default()};
    doc.reflow(Layout{typography:Some(typo),..layout}).unwrap();
    let page=&doc.pages[0];
    assert!(page.furniture.is_empty());
    near(page.glyphs[0].advance,advance+2.);
    assert!(page.glyphs[0].x>layout.pad_x+30.);
    assert!(page.glyphs.last().unwrap().y-page.glyphs[0].y<before-15.);
    let original=Layout{optimized:false,typography:Some(typo),..layout};
    doc.reflow(original).unwrap();
    let image=doc.render(0,doc.meta.sizes[0]).unwrap().pixels;
    doc.reflow(Layout{typography:None,..original}).unwrap();
    assert!(image==doc.render(0,doc.meta.sizes[0]).unwrap().pixels);
}

#[test]
fn plain_text_wraps_with_the_viewer_language_and_the_painted_space_width() {
    let sentence = "아직 가게들이 문을 열기 전이었다. 지도를 접어 주머니에 넣고, 방파제 끝을 향해 천천히 걷기 시작했다.";
    let layout = |language| Layout {
        pad_x: 42., pad_y: 36., leading: 1.4, sans: true, typeface: Typeface::selected(""),
        typography: Some(Typography { character_wrap: true, language: Some(language), ..Typography::default() }),
        ..Layout::default()
    };
    let mut doc = PlainText::new(sentence.as_bytes().to_vec(), layout("ko")).unwrap();
    for (language, first, space) in [("ko", "파제", 4.48), ("en", "제 끝", 3.584), ("ja", "제 끝", 3.584)] {
        doc.reflow(layout(language)).unwrap();
        let page = doc.text(0).unwrap();
        let line = page.letters[0].rect.y;
        let next = page.letters.iter().find(|g| g.rect.y > line + 10.).unwrap();
        assert!(sentence[next.start..].starts_with(first), "{language} {}", &sentence[next.start..]);
        near(page.letters[2].rect.w, space);
        assert!(page.letters.iter().all(|l| l.rect.x + l.rect.w <= 484.1));
    }
}

#[test]
fn vertical_txt_keeps_paragraph_spacing_above_the_column_and_resets_it_at_page_breaks() {
    // Compare the same first glyph so its vertical bearing is constant.
    let input = "가1\n가2\n\n가3\n가4\n\n가5\n가6\n\n가7\n가8\n\n가9\n가10\n\n가11\n가12";
    let layout = Layout {
        width: 240., height: 400., pad_x: 24., pad_y: 24., leading: 1.5,
        typography: Some(Typography { vertical: true, paragraph: 28., footer: false, ..Typography::default() }),
        ..Layout::default()
    };
    let mut doc = PlainText::new(input.as_bytes().to_vec(), layout).unwrap();
    let first = doc.text(0).unwrap();
    let column = |i: usize| first.letters.iter()
        .filter(|letter| first.value[letter.start..].starts_with('가')).nth(i).unwrap().rect;
    near(column(1).x - column(2).x, 24.);
    near(column(2).y - column(0).y, 28.);
    near(column(3).y, column(2).y);
    let next = doc.text(1).unwrap();
    near(next.letters[0].rect.y, column(0).y);
    let mut source = String::new();
    for i in 0..doc.meta().sizes.len() { source.push_str(&doc.text(i).unwrap().value); }
    assert_eq!(source, input);
}

#[test]
fn text_only_separates_paragraphs_on_blank_lines_and_keeps_source_offsets() {
    let input = "\n  First  \n   Second   \n \n\n  Third\n\n";
    let layout = Layout {
        width: 420., height: 500., pad_x: 20., pad_y: 20., font_size: 16., leading: 1.5,
        typography: Some(Typography::default()), ..Layout::default()
    };
    let mut doc = PlainText::new(input.as_bytes().to_vec(), layout).unwrap();
    let page = doc.text(0).unwrap();
    assert_eq!(page.value, input);
    let line = |word| page.letters.iter().find(|l| l.start == input.find(word).unwrap()).unwrap().rect;
    near(line("First").x, layout.pad_x);
    near(line("Second").y - line("First").y, 24.);
    near(line("Third").y - line("Second").y, 24. + 28.);
    assert_eq!(doc.meta().locators.as_ref(), &[(0, 0)]);
}

#[test]
fn scrolling_text_uses_one_article_with_dividers_and_preserves_selection_coordinates() {
    let input = "Alpha 한글\n".repeat(20);
    let layout = Layout {
        width: 382., height: 332., pad_x: 20., pad_y: 20., font_size: 16., leading: 1.5,
        typography: Some(Typography::default()), scroll: Some(ScrollLayout { width: 420., ..Default::default() }), ..Layout::default()
    };
    let mut doc = PlainText::new(input.as_bytes().to_vec(), layout).unwrap();
    let meta = doc.meta();
    assert_eq!(meta.sizes.as_ref(), &[
        Size { w: 420., h: 269. }, Size { w: 420., h: 249. }, Size { w: 420., h: 229. },
    ]);
    let starts = doc.positions().utf16;
    let mut content = String::new();
    let mut first_y = 0.;
    for (i, &size) in meta.sizes.iter().enumerate() {
        let text = doc.text(i).unwrap();
        assert_eq!(meta.locators[i].1, content.len());
        assert_eq!(starts[i] as usize, content.encode_utf16().count());
        content.push_str(&text.value);
        let rect = text.letters[0].rect;
        if i == 0 { first_y = rect.y; } else { near(first_y - rect.y, layout.pad_y); }
        let paint = doc.render(i, size).unwrap();
        let selection = doc.selection_layer(i, size, layout.paper, layout.ink).unwrap();
        let y = if i == 2 { 124 } else { paint.height as usize - 29 };
        let stride = paint.width as usize * 4;
        let line = &paint.pixels[y * stride..(y + 1) * stride];
        assert_eq!(&line[..80], &[255; 80]);
        assert!(line[80..stride - 80].as_chunks::<4>().0.iter().all(|&c| c == [48, 48, 48, 255]));
        assert_eq!(&paint.pixels[..y * stride], &selection.pixels[..y * stride]);
        assert!(paint.pixels[(y + 1) * stride..].iter().all(|&v| v == 255));
    }
    assert_eq!(content, input);
    doc.reflow(Layout { scroll: None, ..layout }).unwrap();
    assert_eq!(doc.meta().sizes[0], Size { w: 382., h: 332. });
    assert_eq!(doc.positions().utf16, starts);
}

#[test]
fn scrolling_original_keeps_the_chapter_together_and_only_pads_the_outer_edges() {
    let layout = Layout {
        width: 382., height: 220., pad_x: 20., pad_y: 30., scroll: Some(ScrollLayout { width: 382., ..Default::default() }), ..Layout::default()
    };
    let source = |count| book(&format!(r#"<style>
        body,p {{ padding:0; margin:0; line-height:24px; }}
        p {{ page-break-before:always; }}
        </style><body id="first">{}</body>"#, r##"<p><a href="#first">Line</a></p>"##.repeat(count)), "", &[]);
    let mut doc = Document::new(source(2), layout).unwrap();
    assert_eq!(doc.meta().sizes.as_ref(), &[Size { w: 382., h: 220. }]);
    doc = Document::new(source(12), layout).unwrap();
    assert_eq!(doc.meta().sizes.as_ref(), &[Size { w: 382., h: 348. }]);
    let first = doc.text(0).unwrap().letters[0].rect;
    let mut long = Document::new(source(212), layout).unwrap();
    let meta = long.meta();
    assert!(meta.sizes.len() > 1);
    let mut offset = 0.;
    let mut lines = 0;
    for (i, size) in meta.sizes.iter().enumerate() {
        let text = long.text(i).unwrap();
        let rect = text.letters[0].rect;
        assert!(text.links.iter().any(|(r, page)| *page == 0 && r.y <= rect.y + rect.h && r.y + r.h >= rect.y));
        near(offset + rect.y, first.y + lines as f32 * 24.);
        assert!(text.letters.iter().all(|c| c.rect.y + c.rect.h <= size.h + 1.));
        lines += text.value.matches("Line").count();
        offset += size.h;
    }
    assert_eq!(lines, 212);
    near(offset, 212. * 24. + 60.);
    doc.reflow(Layout { scroll: None, ..layout }).unwrap();
    assert!(doc.meta().sizes.len() > 1);
    assert!(doc.meta().sizes.iter().all(|s| s.h == layout.height));
}

#[test]
fn optimized_scrolling_groups_text_and_pictures_before_laying_out_the_full_article() {
    let bytes = include_bytes!("../../../examples/books/02 바다를 걷는 시간.epub");
    let layout = Layout {
        width: 772., height: 404., pad_x: 42., pad_y: 36., leading: 1.4,
        optimized: true, typography: Some(Typography::default()),
        scroll: Some(ScrollLayout { width: 810., screen_height: 560., height_fit: false }),
        ..Layout::default()
    };
    let mut doc = Document::new(bytes.to_vec(), layout).unwrap();
    assert_eq!(doc.meta().sizes.len(), 18);
    assert!(doc.meta().sizes.iter().all(|size| size.w == 810.));
    assert!(doc.pages.iter().all(|page| page.furniture.is_empty()));
    let picture = doc.text(1).unwrap();
    assert_eq!(picture.images, 1);
    near(picture.illustrations[0].0.y, 34.515625);
    near(picture.illustrations[0].0.w, 726.);
    assert_eq!(doc.text(2).unwrap().links[0].1, 3);
    let wide = Layout {
        width: 900., height: 821.,
        scroll: Some(ScrollLayout { width: 900., screen_height: 900., height_fit: false }),
        ..layout
    };
    doc.reflow(wide).unwrap();
    assert_eq!(doc.meta().sizes.len(), 6);
    assert_eq!(doc.text(0).unwrap().links[0].1, 1);
    near(doc.text(0).unwrap().illustrations[0].0.y, 151.5625);
    doc.reflow(Layout { scroll: None, ..wide }).unwrap();
    assert!(doc.pages.iter().all(|page| !page.furniture.is_empty()));
    assert!(doc.meta().sizes.iter().all(|size| size.h == wide.height));
}

#[test]
fn text_rows_flow_across_gaps_without_skipping_any_source_bytes() {
    let input="하늘을 보며 오늘의 바다를 떠올렸다.\n\n제2장\n끝없는 파도를 따라 걸었다.\n".repeat(23);
    let typo=Typography{paragraph:0.,footer:false,..Typography::default()};
    let layout=Layout{width:160.,height:190.,pad_x:14.,pad_y:10.,font_size:16.,
        optimized:true,typography:Some(typo),..Layout::default()};
    let mut doc=PlainText::new(input.as_bytes().to_vec(),layout).unwrap();
    let pages=doc.meta().sizes.len();
    let first=doc.text(0).unwrap();
    let line_y=first.letters[0].rect.y;
    let line=first.letters.iter().take_while(|l|(l.rect.y-line_y).abs()<1.).count();
    assert!(line>0);
    doc.reflow(Layout{typography:Some(Typography{character_wrap:true,..typo}),..layout}).unwrap();
    let other=doc.text(0).unwrap();
    assert!(other.letters.iter().take_while(|l|(l.rect.y-line_y).abs()<1.).count()>=line);
    doc.reflow(Layout{typography:Some(Typography{paragraph:44.,align:2,spacing:1.,footer:true,..typo}),..layout}).unwrap();
    let meta=doc.meta();
    assert!(meta.sizes.len()>pages);
    let mut reconstructed=String::new();
    for i in 0..meta.sizes.len() {
        let text=doc.text(i).unwrap();
        assert_eq!(meta.locators[i],(0,reconstructed.len()));
        assert_eq!(text.value,doc.search_text(i).unwrap().value);
        for ch in &text.letters {
            assert!(text.value.get(ch.start..ch.end).is_some());
            assert!(ch.rect.y>=0. && ch.rect.y<layout.height-50.);
        }
        reconstructed.push_str(&text.value);
    }
    assert_eq!(reconstructed,input);
    for section in meta.toc.iter() {assert!(doc.text(section.page).unwrap().value.contains("제2장"));}
}

#[test]
fn vertical_korean_and_sideways_latin_keep_order_links_images_and_selection() {
    let raw=book(r##"<title>바다와 바람</title><body><p><a href="#last">바다 위로</a> 작은
        Boat가 지나갔다.</p><p>두 번째 줄의 물결은 조금 더 잔잔했다.</p>
        <p id="last">푸른 海岸에서 12:30</p><img src="../Art.svg"/></body>"##,"",&[]);
    let layout=Layout{width:424.,height:540.,pad_x:22.,pad_y:24.,font_size:20.,leading:1.6,
        typeface:Typeface::selected("Noto Sans KR"),optimized:true,
        typography:Some(Typography{vertical:true,..Typography::default()}),..Layout::default()};
    let mut doc=Document::new(raw,layout).unwrap();
    let page=&doc.pages[0];
    let text=page.text();
    assert!(text.vertical);
    let a=text.letters[0].rect;
    let b=text.letters[1].rect;
    assert!(a.x>layout.width*0.6 && a.y<layout.height*0.25);
    near(a.x,b.x);
    assert!(b.y>a.y+16.);
    let x=b.x+b.w/2.;
    let y=b.y+b.h/2.;
    assert_eq!(text.hit(x,y),Some(1));
    assert!(text.links.iter().any(|(link,_)|link.contains(x,y)));
    let first=text.boxes(0,"바다".len());
    assert_eq!(first.len(),1);
    assert!(first[0].h>first[0].w);
    let latin=text.value.find("Boat").unwrap();
    assert!(page.glyphs.iter().any(|g|g.offset as usize==latin && g.flags&vertical::SIDEWAYS!=0));
    let picture=doc.pages.iter().flat_map(|p|&p.pictures).next().unwrap().rect;
    near(picture.w/picture.h,2.);
    let content=doc.pages.iter().map(|page|page.value.as_str()).collect::<String>();
    let pixels=doc.render(0,doc.meta.sizes[0]).unwrap();
    assert!(pixels.pixels.as_chunks::<4>().0.iter().filter(|p|p[0]<128).count()>300);
    let mut plain=PlainText::new(content.as_bytes().to_vec(),layout).unwrap();
    let first=plain.text(0).unwrap();
    assert!(first.vertical && first.letters[0].rect.y<first.letters[1].rect.y);
    assert_eq!(plain.meta().sizes[0].w,layout.width);
    let normal=Layout{typography:Some(Typography::default()),..layout};
    doc.reflow(normal).unwrap();
    assert_eq!(doc.pages.iter().map(|page|page.value.as_str()).collect::<String>(),content);
    assert!(!doc.text(0).unwrap().vertical);
    plain.reflow(normal).unwrap();
    assert!(!plain.text(0).unwrap().vertical);
}

#[path="fixed_tests.rs"]
mod fixed_tests;

#[test]
fn nested_contents_keep_the_next_line_and_respect_list_style() {
    let html=r#"<style>body{margin:0;font-size:16px;line-height:20px}ul{list-style:none}</style>
        <ol type="I"><li>A<ul><li>B</li><li>C</li></ul></li><li>D</li></ol>"#;
    let doc=read(html);
    let p=&doc.pages[0];
    assert_eq!(p.value,"A\nB\nC\nD\n");
    assert_eq!(p.glyphs.len(),4);
    for pair in p.glyphs.windows(2) {near(pair[1].y-pair[0].y,20.);}
    near(p.glyphs[1].x-p.glyphs[0].x,40.);
    near(p.glyphs[3].x,p.glyphs[0].x);
    assert!(p.furniture.iter().any(|g|g.y==p.glyphs[0].y));
    assert!(p.furniture.iter().all(|g|g.y==p.glyphs[0].y || g.y==p.glyphs[3].y));
    let other=read(&html.replace("list-style:none","margin-top:5px"));
    near(other.pages[0].glyphs[1].y-other.pages[0].glyphs[0].y,25.);
}

#[test]
fn absolute_corners_wait_for_the_padded_box_and_do_not_displace_prose() {
    let html=r#"<style>
        body{margin:0;font-size:16px;line-height:24px}
        .note{position:relative;width:180px;padding:10px;margin:12px 0 0 20px}
        .frame{position:absolute;inset:0}
        .frame i{display:block;position:absolute;width:2px;height:76px;background:#182030}
        .end{bottom:0;right:0}
        </style><div class="note"><span class="frame"><i></i><i class="end"></i></span>AB<br/>CD<br/>EF</div>"#;
    let doc=read(html);
    let bare=read(&html.replace("<span class=\"frame\"><i></i><i class=\"end\"></i></span>",""));
    let page=&doc.pages[0];
    assert_eq!(page.value,bare.pages[0].value);
    near(page.glyphs[0].y,bare.pages[0].glyphs[0].y);
    assert_eq!(page.decor.len(),2);
    let a=page.decor[0].0;
    let b=page.decor[1].0;
    near(a.x,60.);
    near(a.y,52.);
    near(b.x,258.);
    near(b.y,68.);
    let linked=read(&html.replace("<i></i>",r##"<a href="#x">link</a>"##));
    assert!(linked.pages[0].value.contains("link"));
    assert!(!linked.pages[0].links.is_empty());
}

#[test]
fn only_the_last_block_accounts_for_its_ancestors_bottom_padding() {
    let content="<p>A</p><p>B</p><p>C</p><p>D</p>";
    let html=format!(r#"<main style="padding-bottom:13px"><section style="border-bottom:8px solid">{content}</section></main>"#);
    let d=short(&html);
    assert_eq!(d.pages.len(),2);
    assert_eq!(d.pages[0].value,"A\nB\nC\n");
    assert_eq!(d.pages[1].value,"D\n");
    let exact=short(&html.replace("13px","12px"));
    assert_eq!(exact.pages.len(),1);
    let trailing=short(&html.replace("</main>","<p>E</p></main>"));
    assert_eq!(trailing.pages[0].value,"A\nB\nC\nD\n");
}

#[test]
fn an_invisible_leading_line_does_not_crop_or_offset_a_full_size_illustration() {
    let html="\u{feff}<style>body{margin:8px;line-height:19px}</style><body><div><img src='../Art.svg' style='width:160px;height:90px;vertical-align:middle'></div></body>";
    let d=Document::new(book(html,"",&[]),Layout{width:220.,height:120.,pad_x:10.,pad_y:10.,..Layout::default()}).unwrap();
    assert_eq!(d.pages.len(),1);
    let r=d.pages[0].pictures[0].rect;
    near(r.x,18.);
    near(r.y,10.);
    near(r.h,90.);
}

#[test]
fn lazy_sources_recover_inside_the_book_without_adding_a_duplicate_cover() {
    let cover=r#"<item id="cover" properties="cover-image" href="Art.svg" media-type="image/svg+xml"/>"#;
    for attr in ["data-original","data-src","data-href","data-lazy-src","data-srcset","srcset"] {
        let html=format!(r#"<img src="gone.bmp" {attr}="../Art.svg" alt="새 그림"/>"#);
        let d=Document::new(book(&html,cover,&[]),Layout::default()).unwrap();
        assert!(!d.meta.added_cover,"{attr}");
        assert_eq!(d.pages.len(),1);
        assert_eq!(d.pages[0].pictures.len(),1);
        assert!(!d.pages[0].value.contains("새 그림"));
        let (_,caption)=d.illustration(0,d.pages[0].text().illustrations[0].1).unwrap();
        assert_eq!(caption,"새 그림");
    }
    let d=read(r#"<picture><source media="print" srcset="bad.png"/>
        <source srcset="https://example.invalid/Art.svg 1x, ../Art.svg 2x"/>
        <img src="bad.png" alt="그림"/></picture>"#);
    assert_eq!(d.pages[0].pictures.len(),1);
    near(d.pages[0].pictures[0].rect.w,160.);
    let d=Document::new(book(r#"<img src="../damaged.jpg" data-srcset="bad.bmp, ../Art.svg 2x"/>"#,
        "",&[("O/damaged.jpg",b"not a picture")]),Layout::default()).unwrap();
    assert_eq!(d.pages[0].pictures.len(),1);
}

#[test]
fn filename_repairs_are_local_unique_and_lower_priority_than_supplied_paths() {
    let other=br#"<svg width="60" height="60" xmlns="http://www.w3.org/2000/svg"><rect width="60" height="60"/></svg>"#;
    let d=Document::new(book(r#"<img src="wrong/Art.svg" data-src="../other.svg"/>
        <img src="wrong/art.SVG"/><img src="wrong/dupe.svg" alt="모호한 그림"/>"#,
        "",&[("O/other.svg",other),("O/a/dupe.svg",ART),("O/b/Dupe.svg",other)]),Layout::default()).unwrap();
    let photos=&d.pages[0].pictures;
    assert_eq!(photos.len(),2);
    near(photos[0].rect.w,60.);
    near(photos[1].rect.w,160.);
    assert!(d.pages[0].value.contains("모호한 그림"));
    let a=&d.package.archive;
    for bad in ["file:///tmp/Art.svg","//remote/Art.svg","https://example.invalid/Art.svg",
        "%2F%2Fhost/Art.svg","%2e%2e/../../Art.svg","mailto:a#Art.svg","data:image/png;base64,Art.svg","#Art.svg"] {
        assert!(a.image_by_name("O/text/ch.xhtml",bad).is_none());
    }
}

#[test]
fn embedded_rasters_survive_reflow_keep_alts_and_reject_spoofed_media() {
    use base64::{Engine as _,engine::general_purpose::STANDARD};
    let mut png=Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(6,4,image::Rgba([0x48,0x79,0x9a,255]))
        .write_to(&mut png,image::ImageFormat::Png).unwrap();
    let base=STANDARD.encode(png.into_inner());
    let html=format!(r#"<img src="data:image/png;base64, {base}" alt="한 장"/>
        <img src="data:image/png;base64, {base}"/><img src="data:image/jpeg;base64,{base}" alt="형식 오류"/>
        <img src="data:image/png;base64,!!" alt="손상"/>
        <img src="data:image/png;base64,{base}" data-lazy-src="../Art.svg"/>"#);
    let mut d=read(&html);
    let p=&d.pages[0];
    assert_eq!(p.pictures.len(),3);
    let asset=p.pictures[0].asset;
    assert_eq!(p.pictures[1].asset,asset);
    near(p.pictures[0].rect.w,6.);
    near(p.pictures[2].rect.w,160.);
    assert!(p.value.contains("손상") && p.value.contains("형식 오류"));
    let (raster,alt)=d.illustration(0,p.text().illustrations[0].1).unwrap();
    assert_eq!(alt,"한 장");
    assert_eq!(&raster.pixels[..4],&[0x9a,0x79,0x48,255]);
    d.reflow(Layout{optimized:true,..Layout::default()}).unwrap();
    assert_eq!(d.pages[0].pictures[0].asset,asset);
    assert!(d.pages[0].value.contains("한 장"));
}

#[test]
fn recognized_video_frames_keep_titles_timestamps_and_normalized_links() {
    let html=r##"<body><a href="#clip">보기</a>
        <iframe id="clip" src="//www.youtube.com/embed/jNQXAC9IVRw?start=&amp;t=1m30s" title="제목 A"></iframe>
        <object data="https://player.vimeo.com/video/123456789?h=a1b2c3d4e5" title="두 번째"></object>
        <embed src="https://www.youtube-nocookie.com/embed/jNQXAC9IVRw"/>
        <iframe src="https://www.youtube.com.evil.test/embed/jNQXAC9IVRw" title="숨김"></iframe>
        <figure data-media-url="https://vimeo.com/12345" data-title="세 번째"></figure>
        <figure data-media-url="https://vimeo.com/45678"><figcaption>다른 설명</figcaption>
            <a href="https://example.org/info">추가 정보</a></figure>
        <figure class="external-media"><figcaption>내보낸 영상</figcaption>
            <p><a href="https://www.youtube.com/watch?v=jNQXAC9IVRw&amp;t=9">YouTube · url</a></p></figure>
        <figure class="external-media"><img src="../Art.svg"/><p><a href="https://vimeo.com/222">그림도 보이기</a></p></figure>
        </body>"##;
    let mut d=read(html);
    for optimized in [false,true] {
        d.reflow(Layout{optimized,..Default::default()}).unwrap();
        let all=d.pages.iter().map(|p|p.value.as_str()).collect::<String>();
        for title in ["제목 A","두 번째","세 번째","내보낸 영상","그림도 보이기","다른 설명","추가 정보"] {assert!(all.contains(title),"{title}");}
        assert!(!all.contains("숨김"));
        assert_eq!(all.contains("YouTube · url"),!optimized);
        assert_eq!(d.pages.iter().map(|p|p.pictures.len()).sum::<usize>(),1);
        let targets=d.pages.iter().flat_map(|p|p.sites.iter().map(|(_,url)|url.as_ref())).collect::<std::collections::HashSet<_>>();
        assert_eq!(targets,std::collections::HashSet::from([
            "https://www.youtube.com/watch?v=jNQXAC9IVRw&t=90","https://vimeo.com/123456789/a1b2c3d4e5",
            "https://www.youtube.com/watch?v=jNQXAC9IVRw","https://vimeo.com/12345",
            "https://www.youtube.com/watch?v=jNQXAC9IVRw&t=9","https://vimeo.com/222","https://example.org/info",
        ]));
    }
}

#[test]
fn editable_video_addresses_match_provider_rules() {
    for path in ["shorts","embed","live"] {
        let url=format!("https://m.youtube.com/{path}/abcdefghijk/");
        assert_eq!(video(&format!("{url}?start=&t=2h1m2s")).as_deref(),Some("https://www.youtube.com/watch?v=abcdefghijk&t=7262"));
        assert!(video(&format!("{url}/")).is_none());
    }
    assert!(video("//youtu.be/abcdefghijk").is_none());
    assert!(video(&format!("{}https://youtu.be/abcdefghijk"," ".repeat(2048))).is_none());
    assert_eq!(video("https://youtu.be/abcdefghijk?start=30&t=99").as_deref(),
        Some("https://www.youtube.com/watch?v=abcdefghijk&t=30"));
    assert!(embedded_video("//youtube.com.evil.test/embed/abcdefghijk").is_none());
    assert!(video("https://vimeo.com/123456/invalid").is_none());
}
