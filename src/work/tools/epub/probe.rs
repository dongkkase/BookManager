use super::*;
impl Desk {
    pub(in crate::work::tools) fn epub_report(&self)->serde_json::Value {
        let t=&self.work.tools.epub;
        serde_json::json!({"count":t.count(),"selected":t.active,"checked":t.checked,
            "ready":t.estimates.2,"max":t.estimates.1,"matches":t.visible.len(),
            "backup":t.backup,"manual":t.selected().is_some_and(|b|b.settings.general.manual),
            "rows":t.resources.len(),"exception":t.selected().and_then(|b|b.settings.resources.get("inside.png")).and_then(|v|v.dimension),"logs":t.logs.len(),"ok":t.logs.iter().filter(|l|l.good).count()})
    }

    pub(in crate::work::tools) fn exercise_epub(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        let t=&mut self.work.tools.epub;
        match op.trim_start_matches("organize-tool-epub-") {
            "open"=>self.open_tool(Tool::Epub,vec![folder.join("Optimize")],w,cx),
            "manual"=>{t.mode(true,cx);t.preset(1,w,cx);}
            "remove"=>t.option(4,w,cx),
            "copy"=>t.copy(cx),
            "size"=>if let Some((i,_))=t.selected().and_then(|b|b.data.as_ref()).and_then(|d|d.resources.iter().enumerate()
                .find(|(_,r)|r.name=="inside.png" && !r.cover && r.dimensions.is_some())) {
                self.edit_epub_size(i,w,cx);
                assert!(matches!(self.menu,Menu::EpubSize(_)));
            },
            "dimension"=>if let Menu::EpubSize(i)=self.menu {
                t.exception[1].update(cx,|v,cx|v.set("256",w,cx));
                self.commit_epub_size(i,false,w,cx);
            }
            "more"=>self.active_tool_files(vec![folder.join("Compare")],false,w,cx),
            "compare"=>t.compare = !t.compare,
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
