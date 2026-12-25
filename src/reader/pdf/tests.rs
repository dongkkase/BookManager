use super::*;
use lopdf::{Document as File,Stream,dictionary};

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
