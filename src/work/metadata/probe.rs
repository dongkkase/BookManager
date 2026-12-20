use super::*;

impl Desk {
    pub(crate) fn metadata_probe(&self)->serde_json::Value {
        let state=&self.work.metadata;
        let q=&self.work.queues[2];
        serde_json::json!({
            "rows":state.tree.rows.len(),"current":q.active,"group":state.tree.selected,
            "section":state.section,"results":self.visible_results(),"search":self.discovery_status(),
            "artwork":self.metadata_active().is_some_and(|f|f.meta.as_ref().unwrap().change.changed()),
            "draft":self.metadata_active().is_some_and(|f|f.meta.as_ref().unwrap().dirty(&f.fields)),
            "batch":self.metadata_active().map(|v|v.values(true).len()),
            "result":state.result.as_ref().map(|r|[r.saved,r.failed,r.skipped,r.cancelled]),
            "editing":state.editing.as_ref().map(|e|e.key),
            "pick":state.picks.choices.len(),
        })
    }

    pub(crate) fn exercise_metadata(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        match op {
            "organize-meta-add"=>{
                assert!(runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
                let folder=profile::root().parent().unwrap().join("books");
                let paths=["Saved_1.cbz","Saved_2.cbz","First 3.txt","Fourth.epub","Fifth.pdf"].map(|v|folder.join(v));
                self.add_work(Tab::Metadata,paths.to_vec(),true,w,cx);
            }
            "organize-meta-art-book"|"organize-meta-art-text"=>{
                let media=if op.ends_with("text") {Media::Text} else {Media::Book};
                let i=self.work.queues[2].files.iter().position(|f|f.media()==media).unwrap();
                self.metadata_select(tree::Row::File(i),false,w,cx);
            }
            "organize-meta-art-gallery"=>self.picture_page(0,w,cx),
            "organize-meta-art-choose"=>self.choose_picture(0,w,cx),
            "organize-meta-art-reset"=>self.change_artwork(Change::Keep,w,cx),
            "organize-meta-first"=>self.metadata_select(tree::Row::File(0),false,w,cx),
            "organize-meta-second"=>self.metadata_select(tree::Row::File(1),false,w,cx),
            "organize-meta-group"=>self.metadata_select(tree::Row::Group(0),true,w,cx),
            "organize-meta-pick"=>self.metadata_picker("publisher",true,w,cx),
            "organize-meta-genre"=>self.metadata_picker("genre",true,w,cx),
            "organize-meta-choice"=>self.metadata_pick("소설",w,cx),
            "organize-meta-query"=>self.metadata_lookup(false,w,cx),
            op if op.starts_with("organize-meta-api")=>self.exercise_discovery(op,w,cx),
            "organize-meta-edit"=>{
                self.edit_metadata("summary",true,5,w,cx);
                self.work.metadata.field.update(cx,|f,cx|f.set("첫 번째 문장 & 설명\n두 번째 줄",w,cx));
                self.flush_metadata(cx);
            }
            "organize-meta-series"=>{
                let q=&mut self.work.queues[2];
                let v=q.files[0].values_mut(true);
                v.insert("writer","연필".into());
                v.insert("rating","3".into());
                self.metadata_action(Action::ApplySeries,w,cx);
            }
            "organize-meta-edit-books"=>{
                let q=&mut self.work.queues[2];
                for (i,v) in q.files.iter_mut().enumerate().skip(1) {
                    v.fields.insert("title",format!("북매니저 {i}권"));
                    v.fields.insert("writer","잉크".into());
                    v.fields.insert("rating","9".into());
                }
            }
            "organize-meta-keywords"=>{
                let state=&mut self.work.metadata;
                state.section=3;
                state.scroll.scroll_to_top_of_item(3);
            }
            "organize-meta-retry"=>{
                let q=&mut self.work.queues[2];
                q.check_all(false);
                for i in [1,3] {q.toggle(i);q.files[i].fields.insert("writer","완료".into());}
            }
            _=>panic!("unknown metadata probe"),
        }
    }
}
