use super::*;
use super::recipe::{MAX_PIXELS,limited};
use image::{ImageFormat,Rgba,RgbaImage};

fn input(w:u32,h:u32,transparent:bool)->RgbaImage {
    let mut seed=1039u32;
    RgbaImage::from_fn(w,h,|x,y|{
        seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let [a,b,c,_]=seed.to_be_bytes();
        Rgba([a,b,c,if transparent && x==y {0} else {255}])
    })
}

fn candidate(image:RgbaImage)->Result<Candidate> {
    let data=crate::publication::artwork::encode(image.into(),ImageFormat::Png,90)?;
    Candidate::new(&data)
}

#[::core::prelude::v1::test]
fn rotation_moves_masks_and_crop_as_a_unit_and_scales_the_output() {
    let mut s=Recipe::new((900,1200));
    s.recrop(Area{x:0.25,y:0.,w:0.5,h:0.5});
    s.masks.push(Mask{area:s.crop,..Mask::default()});
    let before=s.clone();
    s.transform(Transform::Turn);
    assert_eq!(s.size,(600,450));
    assert_eq!(s.crop,Area{x:0.5,y:0.25,w:0.5,h:0.5});
    assert_eq!(s.masks[0].area,s.crop);
    for _ in 0..3 {s.transform(Transform::Turn);}
    assert_eq!(s,before);
    for op in [Transform::Horizontal,Transform::Vertical] {
        s.transform(op);
        s.transform(op);
        assert_eq!(s,before);
    }
    let aspect=Some(s.size);
    for n in [3,30,300] {s.resize(0,n,aspect);}
    assert_eq!(s.size,(300,400));
    s.resize(1,120,None);
    assert_eq!(s.size,(300,120));
    for dimensions in [(u32::MAX,1),(20000,23000),(8192,8192),(0,0)] {
        let (x,y)=limited(dimensions);
        assert!(x>=1 && y>=1 && x<=MAX_SIDE && y<=MAX_SIDE && u64::from(x)*u64::from(y)<=MAX_PIXELS);
    }
    assert_eq!(Area::FULL.fit(1.,(600,1200)),Area{x:0.,y:0.25,w:1.,h:0.5});
}

#[::core::prelude::v1::test]
fn originals_are_immutable_masks_stay_local_and_transparency_survives()->Result<()> {
    let raster=input(80,100,true);
    let asset=candidate(raster.clone())?;
    let original=asset.bytes()?;
    let mut s=Recipe::new(asset.dimensions());
    let p=Progress::default();
    for blur in [true,false] {
        s.masks=vec![Mask{area:Area{x:0.25,y:0.25,w:0.5,h:0.5},blur,ellipse:true,strength:95}];
        let updated=render::save(&asset,&s,Output::COVER,&p)?;
        assert_eq!(updated.format(),ImageFormat::Png);
        let image=image::load_from_memory(&updated.bytes()?)?.into_rgba8();
        assert_eq!(raster.get_pixel(20,25),image.get_pixel(20,25));
        assert_eq!(raster.get_pixel(0,0),image.get_pixel(0,0));
        assert_ne!(raster.get_pixel(40,50),image.get_pixel(40,50));
        assert_eq!(asset.bytes()?,original);
    }
    s.masks.clear();
    s.filter=13;
    s.transform(Transform::Turn);
    s.recrop(Area{x:0.,y:0.,w:0.5,h:0.5});
    let updated=render::save(&asset,&s,Output::COVER,&p)?;
    assert_eq!(updated.dimensions(),(50,40));
    let gray=image::load_from_memory(&updated.bytes()?)?.into_rgba8();
    let px=gray.get_pixel(13,13);
    assert_eq!((px[0],px[1]),(px[1],px[2]));
    p.cancel();
    assert!(render::save(&asset,&s,Output::COVER,&p).is_err());
    Ok(())
}

#[::core::prelude::v1::test]
fn opaque_cover_can_fall_back_to_jpeg_but_never_flatten_alpha_or_book_assets()->Result<()> {
    let p=Progress::default();
    let mut s=Recipe::new((320,224));
    let opaque=candidate(input(320,224,false))?;
    let transparent=candidate(input(320,224,true))?;
    let cap=Output{png_only:false,max:135_000};
    let result=render::save(&opaque,&s,cap,&p)?;
    assert_eq!(result.format(),ImageFormat::Jpeg);
    assert!(result.size()<=cap.max as u64);
    assert!(render::save(&transparent,&s,cap,&p).is_err());
    assert!(render::save(&opaque,&s,Output{png_only:true,..cap},&p).is_err());
    s.border=2;
    assert!(render::save(&opaque,&s,cap,&p).is_err());
    let result=render::save(&opaque,&s,Output::COVER,&p)?;
    assert_eq!(result.format(),ImageFormat::Png);
    assert_eq!(image::load_from_memory(&result.bytes()?)?.into_rgba8().get_pixel(0,0)[3],0);
    Ok(())
}

#[::core::prelude::v1::test]
fn every_border_works_on_extreme_aspects_and_region_count_is_bounded()->Result<()> {
    let p=Progress::default();
    for size in [(1,1),(120,2),(7,390),(120,120)] {
        let mut s=Recipe::new(size);
        s.width=512;
        for (i,_) in recipe::BORDERS.iter().enumerate() {
            s.border=i;
            assert_eq!(render::apply(input(size.0,size.1,false),&s,true,false,&p)?.dimensions(),size);
        }
        s.masks=vec![Mask::default();MAX_MASKS+1];
        assert!(render::apply(input(size.0,size.1,false),&s,true,false,&p).is_err());
    }
    Ok(())
}

#[::core::prelude::v1::test]
fn masks_are_edited_in_cropped_coordinates_and_circles_follow_output_pixels() {
    let mut s = Recipe::new((1600, 1000));
    s.recrop(Area { x: 0.125, y: 0.25, w: 0.625, h: 0.5 });
    let mid = s.add_area(false);
    assert_eq!(mid.relative_to(s.crop).percentages(), [25., 25., 50., 50.]);
    assert_eq!(mid.pixels(s.source), (450, 375, 500, 250));
    let circle = s.add_area(true);
    assert_eq!(circle.pixels(s.source), (575, 375, 250, 250));
    s.masks.push(Mask { area: circle, ellipse: true, ..Mask::default() });
    s.adjust_mask(0, 3, 25.2);
    let rect = s.masks[0].area.relative_to(s.crop);
    assert_eq!(rect.percentages(), [37.5, 25., 12.6, 25.2]);
    assert_eq!(rect.pixels(s.size), (375, 125, 126, 126));
    s.adjust_mask(0, 2, 100.);
    let rect = s.masks[0].area.relative_to(s.crop);
    assert_eq!(rect.pixels(s.size), (375, 0, 500, 500));
    s.adjust_mask(0, 0, 92.);
    assert_eq!(s.masks[0].area.relative_to(s.crop).percentages(), [50., 0., 50., 100.]);
    s.recrop(Area::FULL);
    assert_eq!(s.masks[0].area.pixels(s.size), (700, 250, 500, 500));
}

#[::core::prelude::v1::test]
fn edge_crops_do_not_accumulate_pixel_errors_on_the_other_axis() {
    let mut recipe = Recipe::new((1182, 1330));
    for w in [0.9, 0.8, 0.7, 0.55] {
        recipe.recrop(Area { w, ..Area::FULL });
        recipe.recrop(Area::FULL);
        assert_eq!(recipe.size, (1182, 1330));
    }
    recipe.recrop(Area { h: 0.75, ..Area::FULL });
    assert_eq!(recipe.size, (1182, 998));
    recipe.resize(1, 450, None);
    recipe.transform(Transform::Turn);
    recipe.recrop(Area::FULL);
    assert_eq!(recipe.size, (600, 1182));
}

#[::core::prelude::v1::test]
fn oversized_edits_keep_a_bounded_preview_and_do_not_allocate_an_output() -> Result<()> {
    let mut s = Recipe::new((80, 120));
    s.resize(0, MAX_SIDE, Some(s.size));
    assert_eq!(s.size, (80, 120));
    s.resize(0, MAX_SIDE, None);
    s.resize(1, MAX_SIDE, None);
    assert!(s.oversized());
    let p = Progress::default();
    assert_eq!(render::apply(input(80, 120, true), &s, true, false, &p)?.dimensions(), (1000, 1000));
    assert!(render::apply(input(80, 120, true), &s, false, false, &p).is_err());
    s.resize(1, MAX_SIDE / 2, None);
    assert!(!s.oversized());
    Ok(())
}
