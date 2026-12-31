use super::*;

impl Desk {
    pub(in crate::work) fn asset_gesture(&self,mode:&str,cx:&App)->Vec<PlatformInput> {
        assert!(runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
        let position=self.studio().body.read(cx).check_insertion(mode);
        if mode.contains("internal-") {
            if mode.starts_with("end-") {
                return vec![PlatformInput::MouseUp(MouseUpEvent{position,button:MouseButton::Left,click_count:1,..Default::default()})];
            }
            let start = self.control_center(keyboard::Area::Toolbar, ("asset-title", 0usize));
            assert!(self.writer_panel_scroll(53).bounds().contains(&start), "visible asset tile");
            let moved=|position|PlatformInput::MouseMove(MouseMoveEvent{
                position,pressed_button:Some(MouseButton::Left),modifiers:Default::default()});
            return vec![
                PlatformInput::MouseDown(MouseDownEvent{position:start,button:MouseButton::Left,click_count:1,..Default::default()}),
                moved(start+point(px(15.),px(2.))),moved(position),
            ];
        }
        if mode.starts_with("end-") {
            return vec![
                PlatformInput::MouseUp(MouseUpEvent{position,button:MouseButton::Left,click_count:1,..Default::default()}),
                PlatformInput::FileDrop(FileDropEvent::Ended),
            ];
        }
        let file=if mode.ends_with("text") {"Voice.mp3"}else{"sample.png"};
        let path=profile::root().parent().unwrap().join("books").join(file);
        let paths=ExternalPaths([path.clone(),path].into_iter().collect());
        vec![PlatformInput::FileDrop(FileDropEvent::Entered{position,paths}),
            PlatformInput::FileDrop(FileDropEvent::Pending{position})]
    }

    pub(in crate::work::tools::writer) fn resource_report(&self,cx:&App)->serde_json::Value {
        let t=self.studio();
        let Some(s)=&t.session else {return serde_json::Value::Null;};
        let r=&t.resources;
        let mut images=0;
        s.current().content.visit(&mut |n|images+=usize::from(n.kind=="image"));
        let preview=r.preview.as_ref().map(|p|json!({
            "kind":s.project().asset(&p.id).map(|a|a.kind.as_str()),
            "loading":p.loading,"picture":p.size,"font":p.font.is_some(),"audio":p.sample.ready,
            "time":p.sample.position.as_millis(),"length":p.sample.length.as_millis(),
            "gain":p.gain,"failed":!p.warning.is_empty(),
        }));
        json!({"imported":r.imported,"rejected":r.rejected.len(),"unsupported":r.rejected.iter().any(|(_,s)|s=="지원하지 않는 이미지, 글꼴 또는 오디오입니다."),
            "querySelected":r.query.read(cx).selected_all(),
            "count":r.results(s.project(),cx).len(),"thumbnails":r.thumbs.iter().filter(|(_,pic)|pic.is_some()).count(),
            "blocks":s.current().content.content.iter().take(6).map(|n|n.kind.as_str()).collect::<Vec<_>>(),
            "images":images,"selection":t.body.read(cx).range().start,"preview":preview})
    }

    pub(in crate::work::tools::writer) fn exercise_assets(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        let query=|v:&str,cx:&mut Context<Self>,w:&mut Window,d:&Desk|{
            let f=&d.studio().resources.query;
            f.focus_handle(cx).focus(w,cx);
            f.update(cx,|f,cx|f.set(v,w,cx));
        };
        match op {
            "asset-reveal" => {
                let scroll = self.writer_panel_scroll(53);
                scroll.set_offset(point(px(0.), -scroll.max_offset().y));
                cx.notify();
            }
            "asset-picture" => self.register_writer_files(vec![folder.join("sample.png")], None, AssetUse::Images, w, cx),
            "asset-files"=>self.register_writer_assets(["sample.png","Type.ttf","Voice.mp3"].map(|n|folder.join(n)).into(),None,w,cx),
            "asset-search"=>query("  SAMple. ",cx,w,self),
            "asset-clear"=>query("",cx,w,self),
            "asset-all"=>self.filter_assets(0,cx),
            "asset-images"=>self.filter_assets(1,cx),
            "asset-audio"=>self.filter_assets(2,cx),
            "asset-fonts"=>self.filter_assets(3,cx),
            "asset-open"|"asset-immediate-close"=>{
                let t=self.studio();
                let session=t.session.as_ref().unwrap();
                let p=session.project();
                let rows=t.resources.results(p,cx);
                assert_eq!(rows.len(),1);
                let id=p.assets[rows[0]].id.clone();
                self.show_writer_asset(&id,w,cx);
                if op=="asset-immediate-close" {self.close_writer_prompt(w,cx);}
            }
            "asset-audition"=>{
                self.control_asset(Action::Volume(0.5),cx);
                self.control_asset(Action::Toggle,cx);
                self.control_asset(Action::Seek(0.5),cx);
            }
            "asset-dismiss"=>self.close_writer_prompt(w,cx),
            "asset-web-font"=>self.register_writer_assets(vec![folder.join("Reader.woff2")],None,w,cx),
            "asset-show-woff"=>{}
            "asset-web-save"=>self.writer_target(folder.join("WebFont.bmepub"),true,w,cx),
            "asset-drop-save"=>self.writer_target(folder.join("Drop.bmepub"),true,w,cx),
            "asset-save"=>self.writer_target(folder.join("Mixed.bmepub"),true,w,cx),
            "asset-wait"|"asset-show-font"|"asset-show-image"|"asset-show-audio"=>{}
            _=>panic!("unknown asset check"),
        }
    }
}
