use super::*;

const CHAPTER:&str=r##"<html><head><meta name="viewport" content="height=800; WIDTH = 600, initial-scale=1"/>
    <style>body {margin:0;background-color:#e8f4f8}
    .heading {position:absolute;top:5%;left:10%;width:80%;font-size:40px;line-height:48px;margin:0}
    .stamp {position:absolute;right:60px;bottom:40px;width:160px;height:80px}
    .panel {position:absolute;left:120px;top:210px;width:300px;height:200px;background:#ffeedd}
    .panel div {position:absolute;inset:20% 10% 20% 10%;font-size:24px}
    </style></head><body>
    <a class="heading" href="b.xhtml#target">해안 산책</a>
    <div class="panel"><div>두 번째 문장</div></div>
    <a href="https://example.org"><img class="stamp" src="../Art.svg"/></a>
    <div style="page-break-before:always;position:absolute;top:850px;width:50px;height:40px;background:red"></div>
    <a href="https://example.invalid"><img src="../Art.svg" style="position:absolute;top:830px;width:40px"/></a>
    </body></html>"##;

fn make(meta:&str,properties:&str,html:&str)->Vec<u8> {
    let opf=format!(r#"<package><metadata>{meta}</metadata><manifest>
        <item id="a" href="text/a.xhtml" media-type="application/xhtml+xml"/>
        <item id="b" href="text/b.xhtml" media-type="application/xhtml+xml"/>
        <item id="empty" href="empty.xhtml" media-type="application/xhtml+xml"/>
        <item id="art" href="Art.svg" media-type="image/svg+xml"/>
        </manifest><spine>
        <itemref idref="a" properties="{properties}"/>
        <itemref idref="empty"/>
        <itemref idref="b" properties="rendition:layout-reflowable"/>
        </spine></package>"#);
    let flowing=format!(r#"<head><meta name="viewport" content="width=480,height=600"/></head>
        <body><h1 id="target">새 장</h1>{}</body>"#,"<p>산책길은 숲속으로 이어졌다.</p>".repeat(33));
    archive(&[
        ("META-INF/container.xml",br#"<container><rootfile full-path="O/book.opf"/></container>"#),
        ("O/book.opf",opf.as_bytes()),("O/text/a.xhtml",html.as_bytes()),
        ("O/text/b.xhtml",flowing.as_bytes()),("O/Art.svg",ART),
        ("O/empty.xhtml",br#"<meta name="viewport" content="width=500 height=810"/><body></body>"#),
    ])
}

fn layout()->Layout {
    Layout{width:520.,height:440.,pad_x:20.,pad_y:20.,..Default::default()}
}

#[test]
fn fixed_spreads_use_author_viewport_and_transform_links_images_and_text() {
    let raw=make(r#"<meta property="rendition:layout">pre-paginated</meta>"#,"",CHAPTER);
    let mut doc=Document::new(raw,layout()).unwrap();
    let p=&doc.pages[0];
    let frame=p.frame.unwrap();
    near(frame.x,110.);
    near(frame.y,20.);
    near(frame.w,300.);
    near(frame.h,400.);
    assert!(doc.pages[1].frame.is_some() && doc.pages[1].empty());
    assert_eq!(doc.pages[2].loc,(2,0));
    assert!(doc.pages.len()>3 && doc.pages[2..].iter().all(|p|p.frame.is_none()));
    let text=p.text();
    assert_eq!(text.value.trim(),"해안 산책\n두 번째 문장");
    near(p.glyphs[0].size,20.);
    near(p.glyphs[0].x,140.);
    let offset=p.value.find("두 번째").unwrap();
    let letter=text.letters.iter().find(|l|l.start==offset).unwrap();
    near(letter.rect.x,185.);
    assert!((144.0..158.0).contains(&letter.rect.y));
    assert!(text.links.iter().any(|(r,i)|*i==2 && r.contains(142.,48.)));
    assert_eq!(text.illustrations.len(),1);
    assert_eq!(text.sites.len(),1);
    let rect=text.illustrations[0].0;
    near(rect.x,300.);
    near(rect.y,360.);
    near(rect.w,80.);
    near(rect.h,40.);
    assert!(text.sites.iter().any(|(r,site)|site.as_ref()=="https://example.org/" && r.contains(325.,375.)));
    let raster=doc.render(0,Size{w:520.,h:440.}).unwrap();
    let pixel=|x:usize,y:usize|&raster.pixels[(520*y+x)*4..][..4];
    assert_eq!(pixel(99,100),[255,255,255,255]);
    assert_eq!(pixel(120,150),[248,244,232,255]);
    assert_eq!(pixel(172,118),[248,244,232,255]);
    assert_eq!(pixel(172,128),[221,238,255,255]);
    assert_eq!(pixel(325,375),[39,81,186,255]);
    assert_eq!(pixel(120,430),[255,255,255,255]);
}

#[test]
fn layout_override_resolution_fallback_and_optimized_reflow_keep_locations() {
    let raw=make(r#"<meta name="fixed-layout" content="yes"/><meta name="original-resolution" content="600 × 800"/>"#,
        "rendition:layout-pre-paginated", &CHAPTER.replace("height=800","height=device-height"));
    let mut doc=Document::new(raw,layout()).unwrap();
    let reference=doc.text(0).unwrap();
    assert_eq!(doc.pages[0].frame.unwrap().w,300.);
    doc.reflow(Layout{width:1040.,height:880.,pad_x:40.,pad_y:40.,..layout()}).unwrap();
    let larger=doc.text(0).unwrap();
    assert_eq!(larger.value,reference.value);
    near(larger.illustrations[0].0.x,2.*reference.illustrations[0].0.x);
    near(larger.letters[0].rect.y,2.*reference.letters[0].rect.y);
    assert_eq!(doc.positions().paths.len(),3);
    doc.reflow(Layout{optimized:true,..layout()}).unwrap();
    assert!(doc.pages.iter().all(|p|p.frame.is_none()));
    assert!(doc.pages.iter().any(|p|p.value.contains("두 번째 문장")));
    let middle=doc.meta().resolve((2,0));
    assert!(doc.text(middle).unwrap().value.contains("새 장"));
    doc.reflow(layout()).unwrap();
    assert_eq!(doc.meta().resolve((2,0)),2);
    assert_eq!(doc.text(0).unwrap().value,reference.value);
}

#[test]
fn malformed_or_reflowable_viewports_are_not_forced_and_blank_leaves_are_preserved() {
    for (meta,properties,chapter,fixed) in [
        ("","",CHAPTER,false),
        ("","rendition:layout-pre-paginated",CHAPTER,true),
        (r#"<meta name="fixed-layout" content="TRUE"/>"#,"",CHAPTER,true),
        (r#"<meta name="fixed-layout" content="yes"/>"#,"rendition:layout-reflowable",CHAPTER,false),
        (r#"<meta property="rendition:layout">reflowable</meta><meta name="fixed-layout" content="yes"/>"#,"",CHAPTER,false),
        ("","rendition:layout-pre-paginated",r#"<meta name="viewport" content="width=50001,height=500"/><p>글</p>"#,false),
        ("","rendition:layout-pre-paginated",r#"<meta name="viewport" content="width=0,height=100"/><p>글</p>"#,false),
        ("","rendition:layout-pre-paginated",r#"<meta name="viewport" content="width=NaN,height=500"/><p>글</p>"#,false),
    ] {
        let doc=Document::new(make(meta,properties,chapter),layout()).unwrap();
        assert_eq!(doc.pages[0].frame.is_some(),fixed);
    }
}

const WALL:&str=r#"<html><head><meta name="viewport" content="width=600,height=800"/></head>
    <body style="margin:0;background-image:url('../Art.svg');background-position:center;background-size:contain;background-repeat:no-repeat"></body></html>"#;

fn check_paint(doc:&mut Document) {
    let size=doc.meta.sizes[0];
    let page=doc.render(0,size).unwrap();
    let center=((page.height/2*page.width+page.width/2)*4) as usize;
    assert_eq!(&page.pixels[center..center+4],&[0x27,0x51,0xba,0xff]);
    assert!(doc.text(0).unwrap().value.is_empty());
}

#[test]
fn artwork_only_chapters_do_not_disappear_in_optimized_or_dark_themes() {
    let data=make(r#"<meta property="rendition:layout">pre-paginated</meta>"#,"",WALL);
    let mut doc=Document::new(data,layout()).unwrap();
    check_paint(&mut doc);
    for (optimized,vertical) in [(false,false),(true,false),(true,true)] {
        let text=Typography{vertical,header:true,footer:true,..Default::default()};
        doc.reflow(Layout{optimized,typography:Some(text),paper:0x141415,ink:0xeeeeee,tint:true,..layout()}).unwrap();
        assert_eq!(doc.layout().optimized,optimized);
        let first=doc.meta.resolve((2,0));
        assert_eq!(first,if optimized {1}else{2});
        assert_eq!(doc.positions().paths.len(),3);
        assert!(doc.text(first).unwrap().value.contains("새 장"));
        assert!(doc.pages[0].furniture.is_empty());
        near(doc.pages[0].frame.unwrap().w,300.);
        check_paint(&mut doc);
    }
}

#[test]
fn a_book_with_only_background_art_reports_its_effective_style() {
    let requested=Layout{optimized:true,tint:true,paper:0x101315,ink:0xffffff,..layout()};
    let mut d=Document::new(book(WALL,"",&[]),requested).unwrap();
    assert!(!d.layout().optimized && !d.layout().tint);
    check_paint(&mut d);
    d.reflow(layout()).unwrap();
    d.reflow(requested).unwrap();
    assert!(!d.layout().optimized);
    check_paint(&mut d);
    let blank=Document::new(book("<body>   </body>","",&[]),requested);
    assert!(blank.err().is_some_and(|e|e.is::<EmptyContent>()));
}
