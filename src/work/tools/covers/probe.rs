use super::*;

impl Desk {
    pub(in crate::work::tools) fn cover_status(&self)->serde_json::Value {
        let v=&self.work.tools.covers;
        serde_json::json!({"groups":v.groups.items.len(),"active":self.work.queues[SLOT].active,
            "rows":v.groups.rows.len(),"missing":v.missing,"candidates":v.candidates.len(),
            "hits":v.search.stats(),"size":v.new.content.as_ref().map(|(v,_)|v.dimensions()),"view":[v.old.content.is_some(),v.new.content.is_some()],"gallery":v.gallery.items.len(),
            "results":v.report.as_ref().map(|r|[r.saved,r.failed,r.skipped])})
    }

    pub(in crate::work::tools) fn exercise_art(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        match op {
            "organize-tool-edit"=>self.edit_tool_image(true,w,cx),
            "organize-tool-api"=>{
                let v=&mut self.work.tools.covers;
                v.search.mock(v.new.content.as_ref().unwrap().0.clone(),w,cx);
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
