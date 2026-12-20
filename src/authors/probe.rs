use super::*;
use image::{ImageFormat,Rgba,RgbaImage};

impl Desk {
    pub fn author_probe(&self)->[usize;4] {
        let records=&self.lib.profiles;
        let current=records.current("테스트 작가");
        [self.lib.authors.len(),records.manual.len(),usize::from(current.is_some_and(|p|
            p.name=="한 바다" && p.top_work=="작은 파도" && p.works.len()==2 && !p.photo.is_empty())),
            self.portraits.cache.values().filter(|v|v.is_some()).count()]
    }

    pub fn probe_author(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        let id=self.lib.author_id("테스트 작가").expect("writer");
        match op {
            "organize-author-library"=>{
                self.go(Route::Authors,w,cx);
                self.detail=true;
                self.choose(0,false,false,w,cx);
            }
            "organize-author-auto"=>{
                assert!(self.automated && profile::source().is_none() && std::env::var_os("BM_NATIVE_PROFILE").is_some());
                self.lib.profiles.scope=Some([23;32]);
                self.portraits.queue.sample=true;
                self.pop(Menu::AuthorAuto,w,cx);
            }
            "organize-author-enable"|"organize-author-disable"=>{
                assert!(self.portraits.queue.sample);
                assert_eq!(self.automatic_authors(),op=="organize-author-disable");
                self.configure_authors(w,cx);
            }
            "organize-author-cached"=>{
                let profiles=&self.lib.profiles;
                assert_eq!(profiles.automatic[&key("테스트 작가")].info.as_ref().unwrap().description,"자동 조회 예시");
                assert!(profiles.current("테스트 작가").is_some());
            }
            "organize-author-profile"=>self.go(Route::Author(id),w,cx),
            "organize-author-edit"=>self.edit_author(id,Tab::Edit,w,cx),
            "organize-author-find"=>{
                self.author_tab(Tab::Find,w,cx);
                let editor=self.portraits.editor.as_mut().unwrap();
                editor.report=Some(search::Report {
                    items:vec![Profile {
                        name:"한 바다".into(),birth_date:"1987".into(),provider:"openlibrary".into(),
                        source_url:"https://openlibrary.org/".into(),top_work:"작은 파도".into(),
                        works:vec!["작은 파도".into(),"함께 걷는 해안".into()],
                        description:"바다 가까운 곳에서 살며 소설과 산문을 씁니다.".into(),
                        alternate_names:vec!["테스트 작가".into()],..Default::default()
                    }],failures:vec!["Wikipedia"],
                });
                editor.notice=Some("검색 결과 1건 · 연결 실패  Wikipedia".into());
            }
            "organize-author-use"=>self.use_candidate(0,w,cx),
            "organize-author-photos"=>self.author_tab(Tab::Pictures,w,cx),
            "organize-author-drop"=>self.author_tab(Tab::Upload,w,cx),
            "organize-author-upload"=>{
                use base64::{Engine as _,engine::general_purpose::STANDARD};
                let mut png=std::io::Cursor::new(Vec::new());
                let image=RgbaImage::from_fn(260,190,|x,y|Rgba([32,(x/2+67) as u8,(y+42) as u8,255]));
                image.write_to(&mut png,ImageFormat::Png).unwrap();
                let html=format!("<img src='data:image/png;base64,{}'>",STANDARD.encode(png.into_inner()));
                #[cfg(target_os="macos")]
                self.portraits.drop_zone.as_ref().unwrap().exercise(&html);
                #[cfg(not(target_os="macos"))]
                self.receive_portrait(crate::work::image_address(&html).unwrap(),cx);
            }
            "organize-author-crop"=>{
                let photo=self.portraits.editor.as_mut().unwrap().photo_edit.as_mut().unwrap();
                assert_eq!(photo.raster.dimensions(),(260,190));
                photo.zoom=1.4;
                photo.rotate();
                self.apply_portrait(cx);
            }
            "organize-author-save"=>self.author_key("enter",false,true,w,cx),
            "organize-author-cancel"=>self.author_key("escape",false,false,w,cx),
            "organize-author-reload"=>{
                assert_eq!(self.author_probe(),[1,1,1,1]);
                self.go(Route::Author(id),w,cx);
            }
            _=>panic!("unknown author check"),
        }
    }
}
