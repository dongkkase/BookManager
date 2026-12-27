use super::*;

impl Desk {
    pub(in crate::work::tools) fn cleaner_report(&self,w:&Window,cx:&App)->serde_json::Value {
        let t=self.txt();
        let data=t.session.as_ref();
        serde_json::json!({"dirty":t.dirty(cx),"backup":t.backup,"presets":t.prefs.presets.len(),
            "recent":t.prefs.recent.len(),"count":data.map(|d|d.count),"quotes":data.map(|d|d.review.total),
            "hits":t.searches.each_ref().map(|f|f.total),"failed":t.searches[1].error,
            "quote":data.map(|s|s.quote),"at":data.map(|s|s.active_index()),"changes":data.map(|s|s.items()),
            "picker":matches!(self.menu, Menu::TxtSymbols(_)).then(|| t.symbols.report(w)),
            "expanded":if self.menu == Menu::TxtFind { t.dialog_replace } else { t.replace },
            "searchFocus":t.search_focus,"searchIndex":t.searches[1].current,
            "confirm":t.pending.is_some(),"open":data.is_some(),"menu":format!("{:?}",self.menu)})
    }

    pub(in crate::work::tools) fn exercise_cleaner(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        let path=folder.join("Manuscript.txt");
        match op.trim_start_matches("organize-tool-txt-") {
            "home"=>self.open_tool(Tool::Cleaner,vec![],w,cx),
            "open"=>self.open_tool(Tool::Cleaner,vec![path],w,cx),
            "double"=>self.active_tool_files(vec![folder.join("Fifth.pdf"),path,folder.join("First 3.txt")],true,w,cx),
            "mixed"=>self.active_tool_files(vec![folder.join("Fifth.pdf"),path,folder.join("First 3.txt")],false,w,cx),
            "preset"=>{
                self.txt_mut().presets = true;
                self.txt().name.update(cx,|v,cx|v.set("문단 정리",w,cx));
                self.txt_save_preset(w,cx);
            }
            "focus-join" => self.focus_tool_control(("txt-choice", 0usize).into(), w, cx),
            "focus-backup" => self.focus_tool_control("txt-backup".into(), w, cx),
            "row"=>self.txt_row(0,w,cx),
            "next-change"=>self.txt_next_change(true,w,cx),
            "previous-change"=>self.txt_next_change(false,w,cx),
            "quotes"=>self.txt_review_tab(true),
            "presets"=>self.txt_mut().presets = true,
            "settings"=>self.cleaner_scroll(24).set_offset(point(px(0.), -self.cleaner_scroll(24).max_offset().y)),
            "discard"=>{assert_eq!(self.menu, Menu::TxtConfirm);self.accept_txt(w,cx);}
            "search"=>{
                self.txt_mut().replace=true;
                for (i,query) in ["작은 섬","바다"].into_iter().enumerate() {
                    let f=&self.txt().searches[i];
                    f.term.update(cx,|v,cx|v.set(query,w,cx));
                    f.fill.update(cx,|v,cx|v.set("강물",w,cx));
                }
            }
            "next"=>self.txt_find_move(1,true,w,cx),
            "find"=>self.txt_find_dialog(w,cx),
            "one"=>self.replace_txt(false,w,cx),
            "all"=>self.replace_txt(true,w,cx),
            "undo"=>self.txt_history(false,w,cx),
            "redo"=>self.txt_history(true,w,cx),
            "emoji" => self.show_symbols(true, w, cx),
            "symbols"=>self.show_symbols(false,w,cx),
            "edit"=>{
                let doc=self.txt().doc(1).unwrap();
                doc.focus_handle(cx).focus(w,cx);
                doc.update(cx,|m,cx|{
                    m.show(0..0,true,w,cx);
                    m.replace_and_mark_text_in_range(None,"ㅎ",None,w,cx);
                    m.replace_and_mark_text_in_range(None,"한",None,w,cx);
                    m.replace_text_in_range(None,"한",w,cx);
                    m.insert("글\n",w,cx);
                });
            }
            "reset"=>self.request_txt(Request::Reanalyze(txt::Options::default()),w,cx),
            "save"=>self.save_txt(w,cx),
            "back"=>self.request_txt(Request::Home,w,cx),
            "close"=>self.tool_back(w,cx),
            _=>panic!("unknown text tool operation"),
        }
    }
}
