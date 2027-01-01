use super::*;

impl Desk {
    pub(crate) fn tag_search_icon(&self, scope: bool, cx: &App) -> Point<Pixels> {
        let t = &self.work.tools.tags;
        let input = if scope { &t.search } else { &t.query };
        let bounds = input.read(cx).rendered_bounds().unwrap();
        point(bounds.left() - px(13.), bounds.center().y)
    }

    pub(in crate::work::tools) fn cbz_report(&self, w: &Window, cx: &App)->serde_json::Value {
        let t=&self.work.tools.tags;
        let scan=t.scan.as_ref();
        let summary=t.result.as_ref();
        let body = t.body.bounds();
        let filters = t.filters.get();
        let pinned = filters.shift(&t.body) > px(0.);
        let visible = self.toolbar_target(w).is_some_and(|(id, bounds)| {
            let inset = if pinned { filters.height } else { px(0.) };
            id == "tag-remove-value" && bounds.top() >= body.top() + inset && bounds.bottom() <= body.bottom()
        });
        let mut report = serde_json::json!({"add":t.add,"checked":t.checked(),"provided":t.provided.len(),"library":t.library,"visible":t.visible.len(),
            "found":scan.map(|v|v.found),"scanned":scan.map(|v|v.count()),"skips":scan.map(|v|v.errors.len()),
            "genres":scan.map(|v|v.labels[0].len()),"tags":scan.map(|v|v.labels[1].len()),"selected":t.selected(),
            "auto":t.auto,"backup":t.backup,"pages":t.pages(),"page":t.page,"preview":t.plan.as_ref().map(|v|v.len()),
            "saved":summary.map(|v|v.saved),"errors":summary.map(|v|v.errors),"warnings":summary.map(|v|v.warnings),
            "field":t.filter, "committed": t.raw[0], "draft":t.values[0].read(cx).content.as_ref(),
            "journals":summary.map(|r|r.lines.iter().filter(|l|l.journal.as_ref().is_some_and(|p|p.is_file())).count()),
            "queryFocus":t.query.focus_handle(cx).is_focused(w),"query":t.query.read(cx).content,
            "scopeFocus":t.search.focus_handle(cx).is_focused(w),"scopeQuery":t.search.read(cx).content,
            "bodyOffset":f32::from(-t.body.offset().y),
            "inputOffset":t.values[0].read(cx).rendered_bounds().map(|bounds| f32::from(bounds.center().y - body.center().y)),
            "inputFocus":t.values[0].focus_handle(cx).is_focused(w),
            "targetsOffset": f32::from(-t.targets.offset().y), "targetsFocused": t.targets_focus.is_focused(w), "targetsScrolled": t.targets.offset().y < px(0.),
            "pinned":pinned, "focusedValueVisible":visible,
            "sampleScrollable":t.samples.max_offset().y > px(0.), "sampleFocused":t.samples_focus.is_focused(w),
            "sampleEnd":t.samples.max_offset().y > px(0.) && -t.samples.offset().y == t.samples.max_offset().y,
            "pendingVisible":t.pending_visible, "pending":t.recovery.len()});
        report["scopeOffset"] = f32::from(-t.scope.offset().y).into();
        report["scopeLimit"] = f32::from(t.scope.max_offset().y).into();
        report["details"] = t.details.into();
        report["editorCount"] = t.raw[0].split(", ").filter(|v| !v.is_empty()).count().into();
        report["bodyLimit"] = f32::from(t.body.max_offset().y).into();
        report["tagInputFocus"] = t.values[1].focus_handle(cx).is_focused(w).into();
        report["sampleOffset"] = f32::from(-t.samples.offset().y).into();
        report["sampleLimit"] = f32::from(t.samples.max_offset().y).into();
        report["sampleHeight"] = f32::from(t.samples.bounds().size.height).into();
        report
    }

    pub(in crate::work::tools) fn exercise_cbz(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        let t=&mut self.work.tools.tags;
        match op {
            "organize-tool-cbz-start"=>self.open_tool(Tool::RemoveTags,vec![folder.join("CBZ")],w,cx),
            "organize-tool-cbz-first" => self.focus_tool_control(("tag-remove-value", 0usize).into(), w, cx),
            "organize-tool-cbz-last" => {
                let i = t.scan.as_ref().unwrap().labels[1].len() - 1;
                self.focus_tool_control(("tag-remove-value", 2 * i + 1).into(), w, cx);
            }
            "organize-tool-cbz-registered"=>t.use_libraries(true),
            "organize-tool-cbz-given"=>t.use_libraries(false),
            "organize-tool-cbz-all"=>t.select(None,false),
            "organize-tool-cbz-scan"=>self.scan_cbz(w,cx),
            "organize-tool-cbz-genre"=>self.choose_label(0,"삭제",w,cx),
            "organize-tool-cbz-pick"=>self.choose_label(1,"TaG",w,cx),
            "organize-tool-cbz-preview" => self.preview_cbz(w, cx),
            "organize-tool-cbz-apply" => self.apply_cbz(w, cx),
            "organize-tool-cbz-scope" => t.search.focus_handle(cx).focus(w, cx),
            "organize-tool-cbz-focus" => {
                t.values[0].focus_handle(cx).focus(w, cx);
                self.reveal_tag_control(None, w, cx);
            }
            "organize-tool-cbz-draft" => t.values[0].update(cx, |v, cx| v.set("판타지, 액션, 판타지", w, cx)),
            "organize-tool-cbz-mixed-draft" => t.values[0].update(cx, |v, cx| v.set("Book, book, Ｂｏｏｋ, Book, 겨울, 봄", w, cx)),
            "organize-tool-cbz-long-draft" => {
                let values = (1..=30).map(|i| format!("도시의 장르 {i:02}")).collect::<Vec<_>>().join(", ");
                t.values[0].update(cx, |v, cx| v.set(&values, w, cx));
            }
            "organize-tool-cbz-help" => self.focus_tool_control("tag-scope-help".into(), w, cx),
            "organize-tool-cbz-kind" => self.focus_tool_control(("tool-choice", 1usize).into(), w, cx),
            "organize-tool-cbz-filter"=>t.query.update(cx,|v,cx|v.set("태그",w,cx)),
            "organize-tool-cbz-backup"=>{t.backup= !t.backup;t.plan=None;}
            "organize-tool-cbz-switch"=>self.open_tool(Tool::AddTags,vec![],w,cx),
            "organize-tool-cbz-add"=>{
                t.values[0].update(cx,|v,cx|v.set("판타지, 액션",w,cx));
                t.values[1].update(cx,|v,cx|v.set("TaG, 로맨스/일상, 완결",w,cx));
                t.query.update(cx,|v,cx|v.set("",w,cx));
            }
            "organize-tool-cbz-auto"=>{t.auto= !t.auto;t.plan=None;}
            "organize-tool-cbz-pending"=>self.cbz_pending(w,cx),
            "organize-tool-cbz-invalid"=>self.active_tool_files(vec![folder.join("Fifth.pdf")],true,w,cx),
            "organize-tool-cbz-many"=>self.active_tool_files((0..58).map(|i|folder.join("Boxes").join(format!("T{i}"))).collect(),true,w,cx),
            "organize-tool-cbz-page-button" => {
                let index = usize::from(t.page == 0);
                self.focus_tool_control(("tag-scope-page", index).into(), w, cx);
            }
            "organize-tool-cbz-next"=>t.page=(t.page+1).min(t.pages()-1),
            "organize-tool-cbz-search"=>t.search.update(cx,|v,cx|v.set("T55",w,cx)),
            "organize-tool-cbz-exclude"=>t.select(Some(t.visible[0]),true),
            _=>panic!("unknown CBZ tool exercise"),
        }
        cx.notify();
    }
}
