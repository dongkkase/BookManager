use super::*;

impl Desk {
    pub(crate) fn metadata_dropdown_moving(&self) -> bool {
        self.discovery_opening() || self.work.metadata.dropdown.as_ref().is_some_and(|menu|
            (self.menu == Menu::None || self.menu == menu.popup.field.menu()) && menu.popup.motion.running())
    }

    pub(crate) fn metadata_query_focused(&self, w: &Window, cx: &App) -> bool {
        self.metadata_query().focus_handle(cx).is_focused(w)
    }

    pub(crate) fn metadata_option_input_focused(&self, w: &Window, cx: &App) -> bool {
        self.work.metadata.filter.focus_handle(cx).is_focused(w)
    }

    pub(crate) fn metadata_probe(&self, w: &Window, cx: &App)->serde_json::Value {
        let state=&self.work.metadata;
        let q=&self.work.queues[2];
        let mut result = serde_json::json!({
            "rows":state.tree.rows.len(),"current":q.active,"group":state.tree.selected,
            "source":self.provider_source(self.metadata_active().map_or(Media::Comic, Source::media)).name(),
            "section":self.metadata_active().map_or(Media::Comic, Source::media).sections().iter()
                .position(|(_, keys)| fields::section_id(keys) == state.section),
            "results":self.visible_results(),"search":self.discovery_status(w),
            "coverCount":state.covers.images.len(),
            "coverLabel":self.metadata_active().map(|f|&f.meta.as_ref().unwrap().cover_label),
            "coverEntry":state.covers.current.as_ref().and_then(|(data,_)|data.entry()),
            "hasCover":state.covers.current.is_some(),
            "artwork":self.metadata_active().is_some_and(|f|f.meta.as_ref().unwrap().change.changed()),
            "draft":self.metadata_active().is_some_and(|f|f.meta.as_ref().unwrap().dirty(&f.fields)),
            "status":self.metadata_operation_status(),
            "batch":self.metadata_active().map(|v|v.values(true).len()),
            "result":state.result.as_ref().map(|r|[r.saved,r.failed,r.skipped,r.cancelled]),
            "editing":state.editing.as_ref().map(|e|e.key),
            "pick":state.picks.choices.len(),
            "option":state.picking.map(|(key,_)|key),
            "optionCount":state.picks.visible.len(),
            "optionCursor":state.picks.cursor,
            "language":self.metadata_active().map(|f|get(&f.fields,"language")),
            "publisher":self.metadata_active().map(|f|get(&f.fields,"publisher")),
            "treePanel":state.tree_panel.is_focused(w),
            "treeFocused":state.tree_focus.is_focused(w),
            "treeCursor":state.tree.cursor,
            "fieldSelected":state.field.read(cx).selected_all(),
            "fieldVisible":state.field.read(cx).rendered_bounds().is_some_and(|r|r.top()>=state.scroll.bounds().top() && r.bottom()<=state.scroll.bounds().bottom()),
            "fieldCursor":state.field.read(cx).cursor_offset(),
            "summaryHeight":state.summary.each_ref().map(|s|s.height),
            "rightsHeight":([false,true].map(|bulk|state.multiline_height("rights",bulk))),
            "fieldScroll":state.field.read(cx).paragraph_scroll(),
            "fieldFocused":state.field.focus_handle(cx).is_focused(w),
            "queryFocused":self.metadata_query_focused(w, cx),
            "querySelected":self.metadata_query().read(cx).selected_all(),
            "bulk":state.editing.as_ref().map(|e|e.bulk),
            "scroll":-f32::from(state.scroll.offset().y),
            "tags":self.metadata_active().map(|file|[false, true].map(|bulk| lookup::chips(file,"genre",bulk).len())),
            "checked":q.checked,
            "series":q.active.filter(|i| *i < state.tree.len && !state.tree.invalid).map(|i|
                state.tree.groups[state.tree.parent(i)].targets(q.files[i].media())),
            "applyEmpty":state.apply_empty,
        });
        result["selection"] = serde_json::json!(state.field.read(cx).selection_offsets());
        result["queueButtons"] = serde_json::json!(["meta-select-all", "meta-fold-all", "meta-summary-cover", "meta-exact"]
            .map(|id| self.keys.toolbar_field(id).map(|(_, field)| {
                let rect = self.content_bounds(field.inset(px(-1.)));
                [rect.left(), rect.top(), rect.size.width, rect.size.height].map(f32::from)
            })));
        result["toolbarCheck"] = self.keys.toolbar_field(("work-btn", 0usize)).is_some().into();
        result["allClosed"] = state.tree.all_closed().into();
        result["queryBounds"] = serde_json::json!(state.query.read(cx).rendered_bounds().map(|field| {
            let rect = self.content_bounds(field);
            [rect.left(), rect.top(), rect.size.width, rect.size.height].map(f32::from)
        }));
        {
            let bounds = |(id, i): (&'static str, usize)| self.keys.toolbar_field((id, i)).map(|(_, field)| {
                let rect = self.content_bounds(field.inset(px(-1.)));
                [rect.left(), rect.top(), rect.size.width, rect.size.height].map(f32::from)
            });
            result["actionButtons"] = serde_json::json!((0..5).map(|i| bounds(("meta-action", i))).collect::<Vec<_>>());
            result["saveButtons"] = serde_json::json!([0, 1].map(|i| bounds(("meta-save", i))));
            let buttons = ["meta-art-save", "meta-art-select", "meta-art-embedded"];
            result["audioCoverButtons"] = serde_json::json!(buttons.map(|id| self.keys.toolbar_field(id).map(|(_, field)| {
                let rect = self.content_bounds(field.inset(px(-1.)));
                [rect.left(), rect.top(), rect.size.width, rect.size.height].map(f32::from)
            })));
        }
        if let Some((_, field)) = self.keys.toolbar_field("meta-art-images") {
            let rect = self.content_bounds(field.inset(px(-1.)));
            result["pictureField"] = serde_json::json!([rect.left(), rect.top(), rect.size.width, rect.size.height].map(f32::from));
        }
        result["selectFocus"] = self.keys.page_focus(w).is_some_and(|id|
            matches!(id, ElementId::NamedInteger(name, _) if name == "meta-pick")).into();
        if let Some(menu) = state.dropdown.as_ref().filter(|m| !m.popup.motion.closing) {
            let popup = &menu.popup;
            match popup.field {
                dropdown::Trigger::Source | dropdown::Trigger::ResultSource => {
                    result["sourceCursor"] = popup.cursor.into();
                    result["sourceSelected"] = menu.selected.into();
                    result["optionPosition"] = serde_json::json!(popup.position(w));
                }
                dropdown::Trigger::FilterType => {
                    result["optionPosition"] = serde_json::json!(popup.position(w));
                }
                dropdown::Trigger::Pictures => {
                    result["pictureCursor"] = popup.cursor.into();
                    result["pictureSelected"] = menu.selected.into();
                    result["picturePosition"] = serde_json::json!(popup.position(w));
                }
                dropdown::Trigger::Field { key, .. } => {
                    result["option"] = key.into();
                    result["optionCount"] = menu.values.len().into();
                    result["optionCursor"] = popup.cursor.into();
                    result["optionPosition"] = serde_json::json!(popup.position(w));
                }
            }
        }
        result["queryText"] = serde_json::json!(self.metadata_query().read(cx).content.as_ref());
        result["editorQuery"] = serde_json::json!(state.query.read(cx).content.as_ref());
        result["optionFocus"] = self.metadata_option_input_focused(w, cx).into();
        result["afterOptions"] = state.picks.after_options.as_ref().is_some_and(|(_, h)| h.is_focused(w)).into();
        if self.menu == Menu::MetaPick && let Some(anchor) = state.option_anchor() {
            let options = state.picks.scroll.0.borrow();
            let list = options.base_handle.bounds();
            result["optionTop"] = serde_json::json!(-f32::from(options.base_handle.offset().y));
            result["optionListOffset"] = serde_json::json!(f32::from(list.top() - anchor.bottom()));
        }
        result["optionSelection"] = serde_json::json!(state.filter.read(cx).selection_offsets());
        result["optionInput"] = serde_json::json!(state.picking.map(|_| state.filter.read(cx).content.as_ref()));
        result["title"] = serde_json::json!(self.metadata_active().map(|file| get(&file.fields, "title")));
        result["batchWriter"] = serde_json::json!(self.metadata_active().map(|file| get(file.values(true), "writer")));
        result["editorTop"] = serde_json::json!(-f32::from(state.scroll.offset().y));
        result["volumeCount"] = serde_json::json!(
            self.metadata_active().map(|f| [false, true].map(|bulk| get(f.values(bulk), "volume_count")))
        );
        let m = tree::Metrics::new();
        let tree = &state.tree;
        let offset = m.offset(tree);
        result["treeScroll"] = serde_json::json!({
            "top": offset, "height": f32::from(tree.scroll.bounds().size.height), "content": m.height(tree),
            "cursorTop": tree.rows.get(tree.cursor).map(|_| 10. + m.top(tree, tree.cursor) - offset),
            "header": m.header, "file": m.file,
        });
        result
    }

    pub(crate) fn metadata_editor_corner(&self, cx: &App) -> Point<Pixels> {
        self.work.metadata.field.read(cx).rendered_bounds().expect("visible metadata field").bottom_right()
    }

    pub(crate) fn metadata_row_center(&self, index: usize) -> Point<Pixels> {
        let tree = &self.work.metadata.tree;
        let m = tree::Metrics::new();
        let bounds = tree.scroll.bounds();
        let center = (m.top(tree, index) + m.top(tree, index + 1)) / 2.;
        point(bounds.center().x, bounds.top() + px(10. + center - m.offset(tree)))
    }

    pub(crate) fn metadata_checkbox_center(&self, index: usize) -> Point<Pixels> {
        let mut center = self.metadata_row_center(index);
        let indent = tasks::FILE_INDENT;
        center.x = self.metadata_tree_scroll().bounds().left() + px(7. + indent + interface::size(15.) / 2.);
        center
    }

    pub(crate) fn exercise_metadata(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        match op {
            "organize-meta-comics" => {
                assert!(runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
                let folder = profile::root().parent().unwrap().join("books");
                let files = (1..=3).map(|i| folder.join(format!("Saved_{i}.cbz"))).collect();
                self.add_work(Tab::Metadata, files, true, w, cx);
            }
            "organize-meta-add"=>{
                assert!(runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
                let folder=profile::root().parent().unwrap().join("books");
                let paths=["Saved_1.cbz","Saved_2.cbz","First 3.txt","Fourth.epub","Fifth.pdf"].map(|v|folder.join(v));
                self.add_work(Tab::Metadata,paths.to_vec(),true,w,cx);
            }
            "organize-meta-art-book" | "organize-meta-art-text" | "organize-meta-art-comic" | "organize-meta-art-audio" => {
                let media = match op {
                    "organize-meta-art-text" => Media::Text,
                    "organize-meta-art-comic" => Media::Comic,
                    "organize-meta-art-audio" => Media::Audio,
                    _ => Media::Book,
                };
                let i=self.work.queues[2].files.iter().position(|f|f.media()==media).unwrap();
                self.metadata_select(tree::Row::File(i),false,w,cx);
            }
            "organize-meta-art-local" => {
                let image = profile::root().join("qa-cover.png");
                self.import_artwork(super::super::images::Input::Path(image),covers::Origin::Local,w,cx);
            }
            "organize-meta-art-gallery"=>self.open_metadata_dropdown(dropdown::Trigger::Pictures,w,cx),
            "organize-meta-show-language" => {
                let (_, bounds) = self.keys.toolbar_field(("meta-pick", 410usize)).expect("language field");
                keyboard::reveal_nearest(&self.work.metadata.scroll, bounds.inset(px(-1.)), px(0.));
                cx.notify();
            }
            "organize-meta-art-choose"=>self.choose_picture(0,w,cx),
            "organize-meta-art-reset"=>self.change_artwork(Change::Keep,w,cx),
            "organize-meta-filter-compose" | "organize-meta-filter-type" | "organize-meta-filter-many" => self.exercise_filter_input(op,w,cx),
            "organize-meta-type-publisher" => {
                self.work.metadata.filter.update(cx, |f,cx| f.set("나래출판", w, cx));
            }
            "organize-meta-many-tags" => {
                let text = (1..=103).map(|n|format!("자료{n}")).collect::<Vec<_>>().join(", ");
                self.work.metadata.field.update(cx,|f,cx|f.set(&text,w,cx));
            }
            "organize-meta-type-tags" => {
                self.work.metadata.field.update(cx, |f,cx| f.set("밤, 겨울, 밤", w, cx));
            }
            "organize-meta-first"=>self.metadata_select(tree::Row::File(0),false,w,cx),
            "organize-meta-second"=>self.metadata_select(tree::Row::File(1),false,w,cx),
            "organize-meta-group"=>self.metadata_select(tree::Row::Group(0),true,w,cx),
            "organize-meta-pick"=>self.metadata_picker("publisher",true,w,cx),
            "organize-meta-genre"=>self.metadata_picker("genre",true,w,cx),
            "organize-meta-choice"=>self.metadata_pick("소설",w,cx),
            "organize-meta-type-query" | "organize-meta-type-title" => {
                let term = if op.ends_with("-title") { "톰 소여" } else { "Sample" };
                self.metadata_query().update(cx, |input,cx| input.set(term, w, cx));
            }
            "organize-meta-query"=>self.metadata_lookup(false,w,cx),
            op if op.starts_with("organize-meta-api")=>self.exercise_discovery(op,w,cx),
            "organize-meta-number" => self.work.metadata.field.update(cx, |f,cx| f.set("00027", w, cx)),
            "organize-meta-long" | "organize-meta-short" => {
                let count = if op.ends_with("long") { 14 } else { 2 };
                let text = (1..=count).map(|i|format!("바다의 노래 {i}")).collect::<Vec<_>>().join("\n");
                self.work.metadata.field.update(cx,|f,cx|f.set(&text,w,cx));
            }
            "organize-meta-edit"=>{
                self.edit_metadata("summary",true,5,w,cx);
                self.work.metadata.field.update(cx,|f,cx|f.set("첫 번째 문장 & 설명\n두 번째 줄",w,cx));
                self.flush_metadata(cx);
            }
            "organize-meta-related-title" => {
                self.edit_metadata("title", false, 0, w, cx);
                self.work.metadata.field.update(cx, |field, cx| field.set("Saved_1 2권", w, cx));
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
                state.section = "genre";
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
