use super::*;
impl Desk {
    pub(in crate::work::tools) fn epub_report(&self)->serde_json::Value {
        let t=&self.work.tools.epub;
        serde_json::json!({"count":t.count(),"selected":t.active,"checked":t.checked,
            "ready":t.estimates.2, "savings":t.estimates.1,
            "max":t.books.iter().filter(|b| b.checked).map(|b|b.estimate.maximum).sum::<u64>(),
            "comparing":t.compare,"quality":t.selected().map(|b|b.settings.general.quality),
            "dimension":t.selected().map(|b|b.settings.general.dimension),
            "queueFocus":t.queue_button, "kind":t.filters.kind, "overrides":t.overrides.len(),
            "showResources":t.show_resources,"matches":t.visible.len(),
            "backup":t.backup,"manual":t.selected().is_some_and(|b|b.settings.general.manual),
            "rows":t.resources.len(),"exception":t.selected().and_then(|b|b.settings.resources.get("inside.png")).and_then(|v|v.dimension),"logs":t.logs.len(),"ok":t.logs.iter().filter(|l|l.good).count()})
    }

    pub(in crate::work::tools) fn exercise_epub(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        let t=&mut self.work.tools.epub;
        match op.trim_start_matches("organize-tool-epub-") {
            "open"=>self.open_tool(Tool::Epub,vec![folder.join("Optimize")],w,cx),
            "show" => t.show_resources = true,
            "mode" => t.mode(true, cx),
            "bottom" => { t.body.scroll_to_bottom(); t.assets.scroll_to_bottom(); }
            "settings" => t.settings.scroll_to_bottom(),
            "original" => t.preset(2, w, cx),
            "queue" => { t.queue_focus.focus(w, cx); t.queue_button = None; }
            "slider" => t.quality.focus(w, cx),
            "edge" => {
                t.dimension.focus_handle(cx).focus(w, cx);
                t.dimension.update(cx, |v, cx| v.set("75", w, cx));
            }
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
            "more"=>self.active_tool_files(vec![folder.join("Compare")],false,w,cx),
            "compare"=>t.compare_books(!t.compare),
            "filter"=>t.filters.books.update(cx,|v,cx|v.set("Compare",w,cx)),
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
