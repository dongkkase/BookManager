use super::*;

impl Desk {
    pub(crate) fn cleaner_label_center(&self, target: &str, cx: &App) -> Point<Pixels> {
        let t = self.txt();
        let (field, inset) = match target {
            "tool-txt-before" => (&t.session.as_ref().unwrap().samples[0], 17.),
            "tool-txt-after" => (&t.session.as_ref().unwrap().samples[1], 17.),
            "tool-txt-term" => (&t.searches[1].term, 34.),
            "tool-txt-fill" => (&t.searches[1].fill, 34.),
            _ => unreachable!(),
        };
        let bounds = field.read(cx).rendered_bounds().unwrap();
        point(bounds.left() + px(18.), bounds.top() - px(inset))
    }

    pub(crate) fn cleaner_quote_center(&self, w: &Window, cx: &App, last: bool) -> gpui::Point<gpui::Pixels> {
        self.txt().doc(1).expect("result editor").read(cx).quote_center(w, if last { 5 } else { 0 })
            .expect("visible selection toolbar")
    }

    pub(in crate::work::tools) fn cleaner_report(&self,w:&Window,cx:&App)->serde_json::Value {
        let t=self.txt();
        let data=t.session.as_ref();
        let sample = data.filter(|s| !s.quote && !s.changes.is_empty()).map(|s| {
            let fields = &s.samples;
            serde_json::json!({
                "focus": fields.iter().position(|field| field.focus_handle(cx).is_focused(w)),
                "selection": fields.each_ref().map(|field| field.read(cx).selection_offsets()),
                "text": fields.each_ref().map(|field| field.read(cx).content.chars().take(48).collect::<String>()),
                "visible": fields.each_ref().map(|field| field.read(cx).rendered_bounds().is_some_and(|bounds| {
                    let view = self.cleaner_scroll(27).bounds();
                    bounds.top() >= view.top() && bounds.bottom() <= view.bottom()
                })),
            })
        });
        serde_json::json!({"dirty":t.dirty(cx),"backup":t.backup,"presets":t.prefs.presets.len(),
            "sample": sample,
            "presetName":t.name.read(cx).content.as_ref(),"presetSelected":t.preset,
            "presetMessage":t.preset_status.as_ref().map(|s| s.text),
            "presetFocused":t.name.focus_handle(cx).is_focused(w),
            "settingsScroll":f32::from(-self.cleaner_scroll(25).offset().y),
            "trimLeading":t.prefs.options.trim_leading_whitespace,
            "optionFocus":(0..6usize).find(|&i|self.keys.page_focus(w) == Some(("txt-option", i).into())),
            "loadError": data.is_none() && !t.error.is_empty(),
            "fileError": !t.error.is_empty(), "settingsError": t.settings_error,
            "afterSave": t.after_save.is_focused(w),
            "recent":t.prefs.recent.len(),"count":data.map(|d|d.count),"quotes":data.map(|d|d.review.total),
            "hits":t.searches.each_ref().map(|f|f.total),"failed":t.searches[1].error,
            "quote":data.map(|s|s.quote),"at":data.map(|s|s.active_index()),"changes":data.map(|s|s.items()),
            "picker":matches!(self.menu, Menu::TxtSymbols(_)).then(|| t.symbols.report(self, w)),
            "expanded":if self.menu == Menu::TxtFind { t.dialog_replace } else { t.replace },
            "searchFocus":t.search_focus,"searchButton":t.search_button,"searchIndex":t.searches[1].current,
            "marked":t.searches[1].term.read(cx).marked_range.is_some(),
            "manual":data.is_some_and(|d|d.manual),
            "findButton":self.keys.page_focus(w).is_some_and(|id|id == ElementId::from("txt-find")),
            "docFocus":t.focused,
            "resultBytes":data.map(|s| s.docs[1].read(cx).text().len_bytes()),
            "quoteToolbar":t.doc(1).is_some_and(|doc| doc.read(cx).quote_center(w, 0).is_some()),
            "symbolButton":self.keys.page_focus(w).is_some_and(|id|id == ElementId::from(("txt-pick", 0usize))),
            "confirm":t.pending.is_some(),"open":data.is_some(),"menu":format!("{:?}",self.menu)})
    }

    pub(in crate::work::tools) fn exercise_cleaner(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        let path=folder.join("Manuscript.txt");
        match op.trim_start_matches("organize-tool-txt-") {
            "home"=>self.open_tool(Tool::Cleaner,vec![],w,cx),
            "open"=>self.open_tool(Tool::Cleaner,vec![path],w,cx),
            "invalid" => self.active_tool_files(vec![folder.join("Fifth.pdf")], false, w, cx),
            "double"=>self.active_tool_files(vec![folder.join("Fifth.pdf"),path,folder.join("First 3.txt")],true,w,cx),
            "mixed"=>self.active_tool_files(vec![folder.join("Fifth.pdf"),path,folder.join("First 3.txt")],false,w,cx),
            "preset"=>{
                self.txt_mut().presets = true;
                self.txt().name.update(cx,|v,cx|v.set("문단 정리",w,cx));
                self.txt_save_preset(w,cx);
            }
            "preset-name" => {
                assert!(self.txt().presets && self.txt().name.focus_handle(cx).is_focused(w));
                self.txt().name.update(cx, |input, cx| input.set("  문단 정리  ", w, cx));
            }
            "focus-option" => self.focus_tool_control(("txt-option", 0usize).into(), w, cx),
            "focus-query" => self.txt().searches[1].term.focus_handle(cx).focus(w, cx),
            "focus-defaults" => self.focus_tool_control(("txt-preset", 2usize).into(), w, cx),
            "focus-preset" => self.focus_tool_control(("txt-choice", 2usize).into(), w, cx),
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
            "mark-query" => {
                let input = self.txt().searches[1].term.clone();
                input.focus_handle(cx).focus(w, cx);
                input.update(cx, |field, cx| {
                    field.highlight_all(w, cx);
                    for text in ["ㅂ", "바", "바ㄷ", "바다"] {
                        field.replace_and_mark_text_in_range(None, text, None, w, cx);
                    }
                });
            }
            "finish-query" => self.txt().searches[1].term.update(cx, |field, cx| {
                field.replace_text_in_range(None, "바다", w, cx);
            }),
            "next"=>self.txt_find_move(1,true,w,cx),
            "previous"=>self.txt_find_move(1,false,w,cx),
            "find"=>self.txt_find_dialog(w,cx),
            "one"=>self.replace_txt(false,w,cx),
            "all"=>self.replace_txt(true,w,cx),
            "undo"=>self.txt_history(false,w,cx),
            "redo"=>self.txt_history(true,w,cx),
            "symbol-jamo" => self.character_query("ㅁ+한자", w, cx),
            "symbol-query" => self.character_query("말줄임표", w, cx),
            "symbol-clear" => self.click_symbol_cancel(w, cx),
            "symbol-empty" => self.character_query("!no-such-character!", w, cx),
            "symbol-smile" => self.character_query("U+1F600", w, cx),
            "emoji" => self.show_symbols(true, w, cx),
            "symbols"=>self.show_symbols(false,w,cx),
            "focus-symbols" => self.focus_tool_control(("txt-pick", 0usize).into(), w, cx),
            "focus-result" => self.txt().doc(1).unwrap().focus_handle(cx).focus(w, cx),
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
            "reset"=>self.request_txt(Request::Reanalyze(txt::Options::default(), PresetAction::Reset),w,cx),
            "save" => self.save_txt(true, w, cx),
            "back"=>self.request_txt(Request::Home,w,cx),
            "close"=>self.tool_back(w,cx),
            _=>panic!("unknown text tool operation"),
        }
    }
}
