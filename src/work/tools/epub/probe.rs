use super::*;
impl Desk {
    pub(crate) fn epub_label_point(&self, target: &str, cx: &App) -> Point<Pixels> {
        let t = &self.work.tools.epub;
        let (bounds, offset) = match target {
            "tool-epub-books-find" => (t.filters.books.read(cx).rendered_bounds().unwrap(), 15.),
            "tool-epub-assets-find" => (t.filters.assets.read(cx).rendered_bounds().unwrap(), 15.),
            "tool-epub-quality-label" => (t.quality_bounds.get().unwrap(), 32.),
            "tool-epub-edge-label" => (t.dimension.read(cx).rendered_bounds().unwrap(), 30.),
            _ => unreachable!(),
        };
        point(bounds.left() - px(offset), bounds.center().y)
    }

    pub(in crate::work::tools) fn epub_report(&self, w: &Window, cx: &App)->serde_json::Value {
        let t=&self.work.tools.epub;
        let mut report = serde_json::json!({"count":t.count(),"selected":t.active,"checked":t.checked,
            "ready":t.estimates.2, "savings":t.estimates.1,
            "max":t.books.iter().filter(|b| b.checked).map(|b|b.estimate.maximum).sum::<u64>(),
            "comparing":t.compare,"quality":t.selected().map(|b|b.settings.general.quality),
            "dimensionDraft":t.dimension.read(cx).content.to_string(),"dimensionFocus":t.dimension.focus_handle(cx).is_focused(w),
            "dimensionSelected":t.dimension.read(cx).selected_all(),
            "dimension":t.selected().map(|b|b.settings.general.dimension),
            "images":t.selected().map(|b|b.settings.general.images),"excludeCover":t.selected().map(|b|b.settings.general.cover_excluded),
            "sliderFocus":t.quality.is_focused(w),"bodyOffset":f32::from(-t.body.offset().y),"settingsOffset":f32::from(-t.settings.offset().y),
            "modeFocus":matches!(self.keys.page_focus(w), Some(ElementId::NamedInteger(name, _)) if name == "epub-set-mode"),
            "tableVisible":t.table.bounds().top() >= t.body.bounds().top() && t.table.bounds().bottom() <= t.body.bounds().bottom(),
            "tableFocused":t.table_focus.is_focused(w),"tableScrolled":t.assets.offset().y < px(0.),
            "warnings":t.warnings, "warningCount":t.selected().and_then(|b|b.data.as_ref()).map(|d|d.warnings.len()),
            "tableHeight":f32::from(t.table.bounds().size.height),
            "queueHeight":f32::from(t.scroll.0.borrow().base_handle.bounds().size.height),
            "queueVisible":t.scroll.0.borrow().base_handle.bounds().top() < t.queue_panel.bounds().bottom(),
            "queueScrolled":t.compare_table.offset().x < px(0.),
            "tableWide":t.table.max_offset().x > px(0.),"tableHorizontal":t.table.offset().x < px(0.),"queueFocus":t.mounted_button().filter(|_| t.queue_focus.is_focused(w)), "kind":t.filters.kind, "overrides":t.overrides.len(),
            "showResources":t.show_resources,"matches":t.visible.len(),
            "rows":t.resources.len(),"exception":t.selected().and_then(|b|b.settings.resources.get("inside.png")).and_then(|v|v.dimension),"logs":t.logs.len(),"ok":t.logs.iter().filter(|l|l.good).count()});
        report["stepping"] = self.number_repeat.as_ref().map(|(_, up, _)| *up).into();
        report["queueOffset"] = f32::from(-t.scroll.0.borrow().base_handle.offset().y).into();
        report["queueUnit"] = t.queue_row_height().into();
        report["bodyLimit"] = f32::from(t.body.max_offset().y).into();
        report["resourceFilter"] = t.filters.kind.into();
        report["assetsOffset"] = f32::from(-t.assets.offset().y).into();
        report["assetsLimit"] = f32::from(t.assets.max_offset().y).into();
        report["assetsLeft"] = f32::from(-t.table.offset().x).into();
        report["assetPage"] = t.page.into();
        report["backup"] = t.backup.into();
        report["manual"] = t.selected().is_some_and(|b| b.settings.general.manual).into();
        report["bookQueryFocus"] = t.filters.books.focus_handle(cx).is_focused(w).into();
        report["bookQuerySelection"] = serde_json::json!(t.filters.books.read(cx).selection_offsets());
        report["assetQueryFocus"] = t.filters.assets.focus_handle(cx).is_focused(w).into();
        report
    }

    pub(in crate::work::tools) fn exercise_epub(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        let t=&mut self.work.tools.epub;
        match op.trim_start_matches("organize-tool-epub-") {
            "blank" => self.open_tool(Tool::Epub, vec![], w, cx),
            "open"=>self.open_tool(Tool::Epub,vec![folder.join("Optimize")],w,cx),
            "show" => t.show_resources = true,
            "mode" => t.mode(true, cx),
            "bottom" => { t.body.scroll_to_bottom(); t.assets.scroll_to_bottom(); }
            "settings" => t.settings.scroll_to_bottom(),
            "original" => t.preset(2, w, cx),
            "queue" => {
                t.queue_focus.focus(w, cx);
                t.queue_button = None;
                self.reveal_epub_control(None, w, cx);
            }
            "slider" => {
                t.quality.focus(w, cx);
                self.reveal_epub_control(None, w, cx);
            }
            "step-press" | "step-back" | "step-release" => {
                let (input, _) = t.focused_number(w, cx).unwrap();
                Self::exercise_number_step(op, input.read(cx).rendered_bounds().unwrap(), w);
            }
            "edge" => {
                t.dimension.focus_handle(cx).focus(w, cx);
                t.dimension.update(cx, |v, cx| v.set("75", w, cx));
                self.reveal_epub_control(None, w, cx);
            }
            "composition" => self.focus_tool_control(("epub-info-group", 0usize).into(), w, cx),
            "warning" => self.focus_tool_control("epub-info-warnings".into(), w, cx),
            "mode-focus" => self.focus_tool_control(("epub-set-mode", 0usize).into(), w, cx),
            "resource-mode" => self.focus_tool_control("epub-res-mode".into(), w, cx),
            "table" => {
                t.table_focus.focus(w, cx);
                self.reveal_epub_control(None, w, cx);
            }
            "sort" => self.focus_tool_control(("tool-choice", 3usize).into(), w, cx),
            "filter-kind" => self.focus_tool_control(("tool-choice", 2usize).into(), w, cx),
            "images" => { t.show_resources = true; t.set_choice(0, 4, cx); }
            "fonts" => { t.show_resources = true; t.set_choice(0, 5, cx); }
            "manual"=>{t.mode(true,cx);t.preset(1,w,cx);}
            "remove"=>t.option(4,w,cx),
            "copy"=>t.copy(cx),
            "size"=>if let Some((i,_))=t.selected().and_then(|b|b.data.as_ref()).and_then(|d|d.resources.iter().enumerate()
                .find(|(_,r)|r.name=="inside.png" && !r.cover && r.dimensions.is_some())) {
                t.overrides[&i][1].focus_handle(cx).focus(w, cx);
            },
            "dimension" => {
                let field = t.overrides.values().find(|pair| pair[1].focus_handle(cx).is_focused(w)).unwrap();
                field[1].update(cx, |v, cx| v.set("256", w, cx));
            }
            "more" => self.active_tool_files(vec![folder.join("Compare")], false, w, cx),
            "add-dir" | "add-more" => {
                self.focus_tool_control("work-add-dir".into(), w, cx);
                let name = if op.ends_with("-add-dir") { "Optimize" } else { "Compare" };
                self.active_tool_files(vec![folder.join(name)], false, w, cx);
            }
            "compare"=>t.compare_books(!t.compare),
            "file-query" => t.filters.assets.update(cx, |v, cx| v.set("inside", w, cx)),
            "filter"=>t.filters.books.update(cx,|v,cx|v.set("Compare",w,cx)),
            "no-match" => t.filters.books.update(cx, |v, cx| v.set("missing", w, cx)),
            "clear-filter"=>t.filters.books.update(cx,|v,cx|v.set("",w,cx)),
            "only"=>t.check_all(true,true,cx),
            "drop"=>t.exclude(None,w,cx),
            "all"=>t.check_all(false,false,cx),
            "run"=>self.save_epubs(w,cx),
            "close"=>self.dismiss_tool_menu(w,cx),
            _=>panic!("unknown optimizer probe"),
        }
    }
}
