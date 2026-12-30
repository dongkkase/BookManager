use super::*;
use lopdf::{Document as File,Stream,dictionary};

fn illustrated_page(ops: &[u8], rotation: i32, crop_left: i32, jpeg: bool) -> Pdf {
    let mut file = File::with_version("1.7");
    let pages = file.new_object_id();
    let mut image = |w: u32, h: u32, color: [u8; 3]| {
        let mut dict = dictionary! {
            "Type" => "XObject", "Subtype" => "Image", "Width" => w, "Height" => h,
            "BitsPerComponent" => 8, "ColorSpace" => "DeviceRGB"
        };
        let mut pixels = color.repeat((w * h) as usize);
        if jpeg {
            let mut data = vec![];
            image::codecs::jpeg::JpegEncoder::new(&mut data)
                .encode(&pixels, w, h, image::ExtendedColorType::Rgb8).unwrap();
            dict.set("Filter", "DCTDecode");
            pixels = data;
        }
        file.add_object(Stream::new(dict, pixels))
    };
    let logo = image(32, 32, [17, 23, 51]);
    let cover = image(100, 120, [90, 160, 220]);
    let unused = image(120, 160, [121, 84, 47]);
    let form = file.add_object(Stream::new(dictionary! {
        "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 100.into(), 120.into()],
        "Resources" => dictionary! { "XObject" => dictionary! { "Photo" => cover } }
    }, b"100 0 0 120 0 0 cm /Photo Do".to_vec()));
    let content = file.add_object(Stream::new(dictionary! {}, ops.to_vec()));
    let page = file.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "Contents" => content,
        "MediaBox" => vec![0.into(), 0.into(), 100.into(), 120.into()],
        "CropBox" => vec![crop_left.into(), 0.into(), 100.into(), 120.into()],
        "Rotate" => rotation,
    });
    file.objects.insert(pages, dictionary! {
        "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()],
        "Resources" => dictionary! { "XObject" => dictionary! {
            "Thumb" => logo, "Cover" => cover, "Banner" => form, "Unused" => unused,
        } }
    }.into());
    let root = file.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    file.trailer.set("Root", root);
    let mut bytes = vec![];
    file.save_to(&mut bytes).unwrap();
    Pdf::new(Arc::new(bytes)).unwrap()
}

#[test]
fn catalog_extracts_the_main_drawn_image_before_looking_at_unused_resources() {
    let doc = illustrated_page(b"q /Thumb Do Q /Banner Do", 0, 0, false);
    let image = catalog_cover(&doc, (300, 450)).unwrap().pixels;
    assert_eq!(image.dimensions(), (100, 120));
    assert_eq!(image[(0, 0)].0, [90, 160, 220, 255]);
    let missing = illustrated_page(b"0 0 20 20 re f", 0, 0, false);
    let fallback = catalog_cover(&missing, (300, 450)).unwrap().pixels;
    assert_eq!(fallback.dimensions(), (120, 160));
    assert_eq!(fallback[(2, 4)].0, [121, 84, 47, 255]);
}

#[test]
fn catalog_observes_pdf_crop_rotation_and_thumbnail_bounds() {
    let draw = b"q 100 0 0 120 0 0 cm /Cover Do Q";
    let doc = illustrated_page(draw, 90, 20, true);
    let cover = catalog_cover(&doc, (300, 450)).unwrap();
    assert_eq!(cover.original, (100, 120));
    assert_eq!(original_cover(&doc, (1400, 2000)).unwrap().dimensions(), (100, 120));
    assert_eq!(cover.pixels.dimensions(), (120, 80));
    assert_eq!(catalog_cover(&doc, (60, 90)).unwrap().pixels.dimensions(), (60, 40));
    let lossless = illustrated_page(draw, 90, 20, false);
    assert_eq!(catalog_cover(&lossless, (300, 450)).unwrap().pixels.dimensions(), (100, 120));
}

#[test]
fn text_only_page_can_be_read_without_becoming_a_catalog_cover() {
    let pdf = Pdf::new(Arc::new(four_directions())).unwrap();
    assert!(catalog_cover(&pdf, (300, 450)).is_none());
    assert!(original_cover(&pdf, (1400, 2000)).is_none());
    assert!(Document::first_page(&pdf, Size { w: 300., h: 450. }).is_ok());
}

fn four_directions()->Vec<u8> {
    let mut file=File::with_version("1.6");
    let pages=file.new_object_id();
    let font=file.add_object(dictionary!{"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica"});
    let resources=file.add_object(dictionary!{"Font"=>dictionary!{"F1"=>font}});
    let content=file.add_object(Stream::new(dictionary!{},b"BT /F1 20 Tf 60 350 Td (Reader) Tj 105 0 Td (Journal) Tj -105 -32 Td (Second) Tj ET
        q 0 -1 1 0 260 270 cm BT /F1 15 Tf (Margin) Tj ET Q".to_vec()));
    let mut kids=Vec::<lopdf::Object>::new();
    for rotation in [0,90,180,270] {
        let id=file.add_object(dictionary!{
            "Type"=>"Page","Parent"=>pages,"Contents"=>content,"Resources"=>resources,
            "MediaBox"=>vec![0.into(),0.into(),350.into(),450.into()],
            "CropBox"=>vec![25.into(),30.into(),325.into(),430.into()],
            "Rotate"=>rotation,
        });
        kids.push(id.into());
    }
    file.objects.insert(pages,dictionary!{"Type"=>"Pages","Kids"=>kids,"Count"=>4}.into());
    let root=file.add_object(dictionary!{"Type"=>"Catalog","Pages"=>pages});
    file.trailer.set("Root",root);
    let mut bytes=vec![];
    file.save_to(&mut bytes).unwrap();
    bytes
}

#[test]
fn cropped_quarter_turns_keep_search_terms_and_hit_boxes_in_display_coordinates() {
    let pdf=Pdf::new(four_directions()).unwrap();
    let mut doc=Document::new(&pdf).unwrap();
    for i in 0..4 {
        let text=doc.text(i).unwrap();
        let angle=i*90;
        assert_eq!(text.value,"Reader Journal\nSecond\nMargin","rotation {angle}");
        assert_eq!(text.matches("reader journal"),[(0,14)]);
        assert_eq!(text.orientations.len(),2);
        assert_eq!(text.orientation(0).vertical(),i%2==1);
        assert_eq!(text.orientation(22).vertical(),i%2==0);
        assert_eq!(text.boxes(22,text.value.len()).len(),1);
        let bounds=text.boxes(7,14);
        assert_eq!(bounds.len(),1,"rotation {angle}");
        let rect=bounds[0];
        let dim=doc.meta().sizes[i];
        assert!(rect.x>=0. && rect.y>=0. && rect.x+rect.w<=dim.w && rect.y+rect.h<=dim.h);
        assert_eq!(rect.w<rect.h,i%2==1);
        for (idx,letter) in text.letters.iter().enumerate() {
            let r=letter.rect;
            assert_eq!(text.hit(r.x+r.w*0.5,r.y+r.h*0.5),Some(idx),"rotation {angle}");
        }
        let raster=doc.render(i,dim).unwrap();
        let mut hits=0;
        let mut outside=0;
        for (p,pixel) in raster.pixels.as_chunks::<4>().0.iter().enumerate() {
            if pixel[0]>128 {continue;}
            let x=(p%raster.width as usize) as f32;
            let y=(p/raster.width as usize) as f32;
            if rect.contains(x+0.5,y+0.5) {hits+=1;} else {outside+=1;}
        }
        assert!(hits>90 && outside>hits,"rotation {angle}, inside {hits}, outside {outside}");
    }
}
