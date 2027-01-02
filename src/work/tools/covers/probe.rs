use super::*;

impl Desk {
    pub(crate) fn capture_art_arrival(&self, w: &Window) {
        if let Some(frame) = self.work.tools.covers.new.arrival.phase()
            && let Some(root) = std::env::var_os("BM_GPUI_PICTURES") {
            let path = PathBuf::from(root).join(format!("art-arrival-{frame}.png"));
            if !path.exists() { w.render_to_image().expect("surface").save(path).expect("png"); }
        }
    }

    pub(in crate::work::tools) fn cover_status(&self, w: &Window, cx: &App)->serde_json::Value {
        let v=&self.work.tools.covers;
        let mut report = serde_json::json!({"groups":v.groups.items.len(),"active":self.work.queues[SLOT].active,
            "zone":v.transfer.zone.is_some(),"origin":v.transfer.origin(),"catalog":v.search.catalog,
            "rows":v.groups.rows.len(),"missing":v.missing,"candidates":v.candidates.len(),
            "queueFocus":v.queue_focus.is_focused(w),"source":if v.archive { 2 } else { usize::from(v.search.catalog) }, "queue":v.queue_button,
            "query":v.picker.read(cx).content, "queryFocus":v.picker.focus_handle(cx).is_focused(w),
            "querySelected":v.picker.read(cx).selected_all(), "helpFocus":v.help_focus, "group":v.by_group,
            "tableWide":v.table.max_offset().x > px(0.), "tableHorizontal":v.table.offset().x < px(0.),
            "dropFocus":v.drop_focus.is_focused(w), "dropRing":v.drop_ring, "splitFocus":v.split_focus.is_focused(w),
            "sourceOffset":f32::from(-v.sources.offset().y),"sourceHeight":f32::from(v.sources.bounds().size.height),
            "galleryOffset":f32::from(-v.gallery_scroll.offset().y),"galleryHeight":f32::from(v.gallery_scroll.bounds().size.height),
            "dropOffset":f32::from(v.drop_scroll.offset().y), "tableOffset":f32::from(self.work.queues[SLOT].scroll.0.borrow().base_handle.offset().y),
            "tableHeight":f32::from(v.table.bounds().size.height),
            "body":f32::from(v.body.offset().y),"helpScroll":f32::from(v.help_scroll.offset().y),
            "namesScroll":f32::from(v.names_scroll.max_offset().y),
            "append":v.policy().prepend,"canAppend":v.capability.append,"numbered":v.policy().renumber,"backup":v.options.backup,
            "range":self.art_search_range(),"hits":v.search.stats(),"size":v.new.content.as_ref().map(|(v,_)|v.dimensions()),"view":[v.old.content.is_some(),v.new.content.is_some()],"gallery":v.gallery.items.len(),
            "results":v.report.as_ref().map(|r|[r.saved,r.failed,r.skipped])});
        report["innerName"] = match v.current_origin() {
            Some(Origin::Archive(path, name)) if v.current.as_ref().is_some_and(|book| &book.path == path) => name.as_str().into(),
            _ => serde_json::Value::Null,
        };
        report["suggestedOnly"] = v.new.automatic().into();
        report["searchCount"] = v.search_count.into();
        report["engine"] = v.search.engine.name().into();
        report["api"] = v.source().name().into();
        report["queueOutline"] = v.queue_ring.into();
        report["helpOutline"] = (v.help_focus.is_some() && self.workspace_focus_visible()).into();
        report
    }

    pub(in crate::work::tools) fn exercise_art(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        match op {
            "organize-tool-edit"=>self.edit_tool_image(true,w,cx),
            "organize-tool-api" | "organize-tool-api-many" | "organize-tool-web" => {
                let v=&mut self.work.tools.covers;
                v.switch_search(op != "organize-tool-web", w, cx);
                let term=web::query(&v.picker.read(cx).content).unwrap();
                let count = if op == "organize-tool-api-many" { 64 } else { 14 };
                v.search.mock(v.new.content.as_ref().unwrap().0.clone(), term, count, w, cx);
            }
            "organize-tool-local-tab"=>self.art_tab(0, w, cx),
            "organize-tool-api-tab"=>self.art_tab(1, w, cx),
            "organize-tool-web-close"=>self.work.tools.covers.search.reset(w,cx),
            "organize-tool-web-link"|"organize-tool-web-drop"=>{
                use base64::{Engine as _,engine::general_purpose::STANDARD};
                let html=if op.ends_with("-link") {
                    "<img src='https://covers.example.org/cover.jpg?code=private#abc'>".to_owned()
                } else {
                    let mut png=std::io::Cursor::new(Vec::new());
                    let image=image::RgbImage::from_pixel(113,167,image::Rgb([64,116,234]));
                    image.write_to(&mut png,image::ImageFormat::Png).unwrap();
                    format!("<img src='data:image/png;base64,{}'>",STANDARD.encode(png.into_inner()))
                };
                #[cfg(target_os="macos")]
                self.work.tools.covers.transfer.zone.as_ref().unwrap().exercise(&html);
                #[cfg(not(target_os="macos"))]
                self.import_tool_image(images::web::clipboard(&html).unwrap(),w,cx);
            }
            "organize-tool-sources"=>self.pop(Menu::ToolChoice(ToolChoice::Cover(3)),w,cx),
            "organize-tool-choose"=>self.choose_art_hit(0,w,cx),
            "organize-tool-file"=>self.set_art_scope(false,w,cx),
            "organize-tool-group"=>self.set_art_scope(true,w,cx),
            "organize-tool-collapse" => self.work.tools.covers.groups.fold(0),
            "organize-tool-check" => {
                let q = &mut self.work.queues[SLOT];
                q.check_all(q.checked != q.files.len());
            }
            "organize-tool-art-help" => self.pop(Menu::ArtHelp, w, cx),
            "organize-tool-art-number" => {
                let o = &mut self.work.tools.covers.options;
                o.renumber = !o.renumber;
            }
            "organize-tool-art-names" => self.art_row_command(1, 1, false, w, cx),
            "organize-tool-art-list" => self.work.tools.covers.queue_focus.focus(w, cx),
            "organize-tool-art-clear" | "organize-tool-art-padding" | "organize-tool-art-row" => {
                let t = &self.work.tools.covers;
                let at = if op.ends_with("-clear") {
                    self.control_center(keyboard::Area::Toolbar, "art-source-clear")
                } else if op.ends_with("-row") {
                    let view = self.work.queues[SLOT].scroll.0.borrow().base_handle.bounds();
                    let geometry = t.groups.geometry();
                    point(view.left() + px(105.), view.top() + px(geometry.group + geometry.file * 0.5))
                } else {
                    let field = t.picker.read(cx).rendered_bounds().unwrap();
                    point(field.left() - px(7.), field.center().y)
                };
                w.on_next_frame(move |w, cx| crate::runcheck::click_at(at.x.into(), at.y.into(), 1, Default::default(), w, cx));
            }
            "organize-tool-art-disabled-preview" => {
                assert!(!self.work.tools.covers.can_preview(&self.work.queues[SLOT].files[0]));
                let at = self.art_preview_point(0);
                w.on_next_frame(move |w, cx| crate::runcheck::click_at(at.x.into(), at.y.into(), 1, Default::default(), w, cx));
            }
            "organize-tool-art-split" => self.work.tools.covers.split_focus.focus(w, cx),
            "organize-tool-art-folder" => self.choose_cover_folder(0, w, cx),
            "organize-tool-art-restart" => self.reset_cover_job(w, cx),
            "organize-tool-art-remove" => self.remove_art_file(0, w, cx),
            "organize-tool-art-second" => self.gallery_choice(1, w, cx),
            "organize-tool-art-bottom" => self.work.tools.covers.body.scroll_to_bottom(),
            "organize-tool-art-name-mode" => self.focus_tool_control(("tool-choice", 7usize).into(), w, cx),
            "organize-tool-art-search-last" => {
                let end = self.art_search_range().end;
                let last = self.work.tools.covers.search.stats()[0].saturating_sub(1);
                if end > 0 { self.focus_tool_control(("art-source-card", last).into(), w, cx); }
            }
            "organize-tool-art-search-first" => self.focus_tool_control(("art-source-card", 0usize).into(), w, cx),
            "organize-tool-art-select-page" => self.focus_tool_control(("art-gallery-item", 0usize).into(), w, cx),
            "organize-tool-art-check-format" | "organize-tool-art-check-rest" => {
                let q = &mut self.work.queues[SLOT];
                for i in 0..q.files.len() {
                    let append = matches!(Media::of(&q.files[i].path), Media::Comic | Media::Book);
                    if q.files[i].checked != (append == op.ends_with("format")) { q.toggle(i); }
                }
            }
            "organize-tool-first"=>self.tool_select_file(0,true,w,cx),
            "organize-tool-gallery"=>self.art_tab(2,w,cx),
            "organize-tool-art-clear-choice" => self.clear_tool_image(w, cx),
            "organize-tool-append"=>{
                self.work.tools.covers.options.prepend=true;
                self.work.tools.covers.options.renumber=true;
            }
            "organize-tool-confirm"=>self.art_confirm(w,cx),
            "organize-tool-confirm-stop" => {
                self.art_confirm(w, cx);
                self.stop_during_first_cover(cx);
            }
            "organize-tool-result"=>self.pop(Menu::ArtDone,w,cx),
            _=>panic!("unhandled cover fixture"),
        }
    }
}
