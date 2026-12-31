use super::*;

impl Desk {
    pub(in crate::work::tools) fn optimizer_report(&self, w: &Window, cx: &App)->serde_json::Value {
        let t=&self.work.tools.optimizer;
        let mut headers = 0;
        let mut files = 0;
        for entry in t.visible() {
            match entry { Line::Folder(_) => headers += 1, Line::Item(_) => files += 1 }
        }
        let editor_visible = self.toolbar_target(w).is_some_and(|(id, bounds)| {
            let table = t.scroll.bounds();
            let options = t.options.bounds();
            id == "opt-name" && bounds.top() >= table.top() && bounds.bottom() <= table.bottom()
                && (self.width > panel::STACK_AT || bounds.top() >= options.top() && bounds.bottom() <= options.bottom())
        });
        serde_json::json!({"tableFocused":t.table_focus.is_focused(w),"tableScrolled":t.scroll.offset().y < px(0.),
            "tableOffset":f32::from(-t.scroll.offset().y),
            "editorVisible":editor_visible,"editing":t.editing,"headers":headers,"visible":files,"conflicts":t.conflicts,
            "invalid":t.list.rows.iter().filter(|r|r.state==State::Invalid).count(),
            "scope":format!("{:?}",t.rules.scope),"extensionsFocused":t.custom.focus_handle(cx).is_focused(w),
            "checked":t.checked,"scanned":t.list.scanned,"count":t.list.rows.len(),"ready":t.ready,
            "stale":t.modified(),"page":t.page,"pages":t.pages(),"groups":t.groups.len(),"undo":t.undo.is_some(),
            "success":t.report.as_ref().map(|r|r.entries.iter().filter(|v| v.kind == Outcome::Saved).count()),
            "review":t.list.rows.iter().filter(|r|r.review).count()})
    }

    pub(in crate::work::tools) fn exercise_optimizer(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        let tool=&mut self.work.tools.optimizer;
        match op {
            "organize-tool-opt-start"=>self.open_tool(Tool::Names,vec![folder.join("Names")],w,cx),
            "organize-tool-opt-more"=>self.open_tool(Tool::Names,vec![folder.join("Many")],w,cx),
            "organize-tool-opt-hidden"=>tool.change_rules(|r| r.hidden = !r.hidden),
            "organize-tool-opt-check"=>self.start_name_scan(vec![],false,w,cx),
            "organize-tool-opt-edit"=>{
                let i=tool.list.rows.iter().position(|r|r.name=="ㄱㅣ.txt").unwrap();
                self.rename_one(i,w,cx);
            }
            "organize-tool-opt-type"|"organize-tool-opt-invalid"=>{
                let text=if op.ends_with("invalid") {"변경.pdf"} else {"직접 수정.txt"};
                tool.edit.update(cx,|t,cx|t.set(text,w,cx));
            }
            "organize-tool-opt-rescan-focus" => self.focus_tool_control("name-rescan".into(), w, cx),
            "organize-tool-opt-last" => {
                let i = tool.visible().iter().rev().find_map(|line| match line {
                    Line::Item(i) => Some(*i),
                    _ => None,
                }).unwrap();
                self.focus_tool_control(("opt-name", i).into(), w, cx);
            }
            "organize-tool-opt-scope" => self.focus_tool_control(("tool-choice", 0usize).into(), w, cx),
            "organize-tool-opt-blur" => self.focus.focus(w, cx),
            "organize-tool-opt-run" => self.run_optimizer(false, w, cx),
            "organize-tool-opt-undo" => self.run_optimizer(true, w, cx),
            "organize-tool-opt-history" => self.focus_tool_control("opt-report".into(), w, cx),
            "organize-tool-opt-next"=>tool.show(tool.page+1),
            "organize-tool-opt-remove"=>{tool.exclude(Some(Line::Folder(0)));},
            _=>panic!("unknown filename exercise"),
        }
    }
}
