use super::*;
use image::{ImageFormat,Rgba,RgbaImage};

fn photo_sample(i: usize) -> RgbaImage {
    RgbaImage::from_fn(160, 190, |x, y| Rgba([(67 + i * 19) as u8, (x / 2 + 67) as u8, (y + 42) as u8, 255]))
}

impl Desk {
    pub(crate) fn author_source_moving(&self) -> bool {
        self.portraits.editor.as_ref().and_then(|edit| edit.source_picker.as_ref()).is_some_and(|p| p.motion.running())
    }

    pub(crate) fn author_dialog_probe(&self, w: &Window, cx: &App) -> serde_json::Value {
        let Some(edit) = &self.portraits.editor else { return serde_json::Value::Null; };
        serde_json::json!({
            "profileTab": navigation::TABS.iter().position(|item| item.0 == edit.tab),
            "field": edit.inputs.iter().position(|text| text.focus_handle(cx).is_focused(w)),
            "query": edit.query.focus_handle(cx).is_focused(w),
            "biographyHeight": edit.biography_height,
            "biographyBounds": [f32::from(edit.positions[4].get().right()), f32::from(edit.positions[4].get().bottom())],
            "biographyDragging": matches!(self.drag, Some(crate::Drag::AuthorBiography(..))),
            "queryLimit": edit.query.read(cx).max_length,
            "profileLimits": edit.inputs.each_ref().map(|field| field.read(cx).max_length),
            "provider": edit.source, "providerMenu": edit.source_cursor(),
            "providerBounds": edit.source_picker.as_ref().map(|p| p.position(w)),
            "choice": edit.pending_profile.is_some(), "candidate": edit.selected,
            "photo": edit.photo_edit.as_ref().map(|p| p.asset.dimensions()),
            "pictureMenu": self.picture_cursor(), "scroll": f32::from(-edit.scroll.offset().y),
        })
    }

    pub(crate) fn drag_biography(&self, op: &str, w: &mut Window) {
        let edit = self.portraits.editor.as_ref().unwrap();
        assert!(edit.tab == Tab::Edit);
        let start = edit.positions[4].get().bottom_right() - point(px(7.), px(7.));
        let press = op == "bio-press";
        let moving = op == "bio-move";
        let delta = match op { "bio-short" => -48., "bio-move" => -6., _ => 32. };
        let position = start + point(px(0.), px(delta));
        w.on_next_frame(move |w, cx| {
            if press {
                w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: start, ..Default::default() }), cx);
                w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                    position: start, button: MouseButton::Left, click_count: 1, ..Default::default()
                }), cx);
                return;
            }
            w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent {
                position, pressed_button: Some(MouseButton::Left), ..Default::default()
            }), cx);
            if !moving {
                w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                    position, button: MouseButton::Left, click_count: 1, ..Default::default()
                }), cx);
            }
        });
    }

    pub(super) fn sample_author_picture(&mut self, p: Profile, i: usize, cx: &mut Context<Self>) {
        if p.photo_url != format!("https://example.org/image/{i}") { return; }
        let mut png = std::io::Cursor::new(Vec::new());
        photo_sample(i).write_to(&mut png, ImageFormat::Png).unwrap();
        self.read_portrait(Some(p), move || Ok(png.into_inner()), cx);
    }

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
                self.open_preference_page(6,w,cx);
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
            "organize-author-dialog"=>self.edit_author(id,Tab::Find,w,cx),
            "organize-author-portrait"=>self.edit_author(id,Tab::Pictures,w,cx),
            "organize-author-edit-result"=>self.edit_selected_profile(w,cx),
            "organize-author-find"=>{
                self.author_tab(Tab::Find,w,cx);
                let editor=self.portraits.editor.as_mut().unwrap();
                let e_query=editor.query.read(cx).content.trim().to_owned();
                editor.report=Some(search::Report {
                    items:vec![Profile {
                        name:"한 바다".into(),birth_date:"1987".into(),provider:"openlibrary".into(),
                        source_url:"https://openlibrary.org/".into(),top_work:"작은 파도".into(),
                        works:vec!["작은 파도".into(),"함께 걷는 해안".into()],
                        description:"바다 가까운 곳에서 살며 소설과 산문을 씁니다.".into(),
                        alternate_names:vec!["테스트 작가".into()],..Default::default()
                    }],failures:vec!["Wikipedia"],query:e_query,..Default::default()
                });
                editor.report_notice();
            }
            "organize-author-web"=>{
                self.author_tab(Tab::Find,w,cx);
                let editor=self.portraits.editor.as_mut().unwrap();
                editor.source="google";
                let query=editor.query.read(cx).content.trim().to_owned();
                editor.report=Some(search::Report {
                    items:vec![Profile{name:"한 바다".into(),provider:"google".into(),
                        description:"한 바다 작가 · 소설과 산문".into(),source_url:"https://example.org/author".into(),
                        top_work:"작은 파도".into(),works:vec!["작은 파도".into(),"함께 걷는 해안".into()],
                        ..Default::default()}],query,..Default::default()
                });
                editor.report_notice();
            }
            "organize-author-images" => {
                let e = self.portraits.editor.as_mut().unwrap();
                assert!(self.automated && e.google() && self.lib.shared.is_none());
                let mut report = search::Report { query: e.query.read(cx).content.to_string(), ..Default::default() };
                for i in 0..9 {
                    let url = format!("https://example.org/image/{i}");
                    self.portraits.thumbnails.insert(url.clone(), Some(crate::art::texture(photo_sample(i))));
                    report.items.push(Profile {
                        name: format!("테스트 작가 {}", i + 1), provider: "google".into(),
                        photo_url: url.clone(), source_url: url, ..Default::default()
                    });
                }
                e.shown = 24;
                e.report = Some(report);
            }
            "organize-author-stale"=>{
                let edit=self.portraits.editor.as_mut().unwrap();
                edit.query.update(cx,|v,cx|v.set("바뀐 검색어",w,cx));
                assert!(edit.current(cx).is_none());
                self.use_candidate(0,w,cx);
                assert!(self.portraits.editor.as_ref().unwrap().pending_profile.is_none());
            }
            "organize-author-replace" => {
                self.use_candidate(0, w, cx);
                let e = self.portraits.editor.as_ref().unwrap();
                assert!(e.pending_profile.is_none() && e.selection(cx).is_some() && !e.original.photo.is_empty());
                self.author_save(w, cx);
                assert!(self.portraits.editor.as_ref().unwrap().pending_profile.is_some());
            }
            "organize-author-keep" => self.resolve_candidate(true, w, cx),
            "organize-author-kept"=>{
                let p=self.lib.profiles.current("테스트 작가").unwrap();
                assert_eq!(p.provider,"google");
                assert_eq!(p.source_url,"https://example.org/author");
                assert!(!p.photo.is_empty());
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
            "organize-author-local-photo" => {
                assert!(self.automated && profile::source().is_none() && std::env::var_os("BM_NATIVE_PROFILE").is_some());
                let path = profile::root().join("저자 사진 1.png");
                RgbaImage::from_pixel(260, 190, Rgba([71, 109, 162, 255])).save(&path).unwrap();
                self.author_drop(&[path], cx);
            }
            "organize-author-file-name" => {
                let photo = self.portraits.editor.as_ref().unwrap().photo_edit.as_ref().unwrap();
                assert_eq!(photo.file_name.as_deref(), Some("저자 사진 1.png"));
            }
            "organize-author-crop" => {
                let photo = self.portraits.editor.as_ref().unwrap().photo_edit.as_ref().unwrap();
                assert_eq!(photo.asset.dimensions(), (260, 190));
                self.adjust_portrait(w, cx);
            }
            "organize-author-rotate" | "organize-author-apply" => {
                self.exercise_portrait_adjustment(op.ends_with("rotate"), w, cx);
            }
            "organize-author-rotated" => {
                let photo = self.portraits.editor.as_ref().unwrap().photo_edit.as_ref().unwrap();
                assert!(photo.modified);
                assert_eq!(photo.asset.dimensions(), (190, 260));
            }
            "organize-author-save" => self.author_save(w, cx),
            "organize-author-cancel"=>self.author_key("escape",false,false,w,cx),
            "organize-author-reload"=>{
                assert_eq!(self.author_probe(),[1,1,1,1]);
                self.go(Route::Author(id),w,cx);
            }
            _=>panic!("unknown author check"),
        }
    }
}
