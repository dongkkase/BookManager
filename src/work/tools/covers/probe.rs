use super::*;

impl Desk {
    pub(in crate::work::tools) fn cover_status(&self)->serde_json::Value {
        let v=&self.work.tools.covers;
        serde_json::json!({"groups":v.groups.items.len(),"active":self.work.queues[SLOT].active,
            "zone":v.transfer.zone.is_some(),"origin":v.transfer.origin(),"catalog":v.search.catalog,
            "rows":v.groups.rows.len(),"missing":v.missing,"candidates":v.candidates.len(),
            "hits":v.search.stats(),"size":v.new.content.as_ref().map(|(v,_)|v.dimensions()),"view":[v.old.content.is_some(),v.new.content.is_some()],"gallery":v.gallery.items.len(),
            "results":v.report.as_ref().map(|r|[r.saved,r.failed,r.skipped])})
    }

    pub(in crate::work::tools) fn exercise_art(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        match op {
            "organize-tool-edit"=>self.edit_tool_image(true,w,cx),
            "organize-tool-api"|"organize-tool-web"=>{
                let v=&mut self.work.tools.covers;
                v.switch_search(op=="organize-tool-api",w,cx);
                let term=web::query(&v.picker.read(cx).content).unwrap();
                v.search.mock(v.new.content.as_ref().unwrap().0.clone(),term,w,cx);
            }
            "organize-tool-local-tab"=>self.work.tools.covers.switch_search(false,w,cx),
            "organize-tool-api-tab"=>self.work.tools.covers.switch_search(true,w,cx),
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
            "organize-tool-sources"=>self.pop(Menu::ArtSources,w,cx),
            "organize-tool-choose"=>self.choose_art_hit(0,w,cx),
            "organize-tool-file"=>self.set_art_scope(false,w,cx),
            "organize-tool-group"=>self.set_art_scope(true,w,cx),
            "organize-tool-collapse"=>self.tool_select_group(0,false,w,cx),
            "organize-tool-check"=>self.tool_select_group(0,true,w,cx),
            "organize-tool-first"=>self.tool_select_file(0,true,w,cx),
            "organize-tool-gallery"=>self.tool_gallery(0,w,cx),
            "organize-tool-append"=>{
                self.work.tools.covers.options.prepend=true;
                self.work.tools.covers.options.renumber=true;
            }
            "organize-tool-confirm"=>self.art_confirm(w,cx),
            "organize-tool-result"=>self.pop(Menu::ArtDone,w,cx),
            _=>panic!("unhandled cover fixture"),
        }
    }
}
