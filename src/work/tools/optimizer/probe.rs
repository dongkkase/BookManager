use super::*;

impl Desk {
    pub(in crate::work::tools) fn optimizer_report(&self)->serde_json::Value {
        let t=&self.work.tools.optimizer;
        serde_json::json!({"checked":t.checked,"scanned":t.list.scanned,"count":t.list.rows.len(),"ready":t.ready,
            "stale":t.modified(),"page":t.page,"pages":t.pages(),"groups":t.groups.len(),"undo":t.undo.is_some(),
            "success":t.report.as_ref().map(|r|r.logs.iter().filter(|v|v.2).count()),
            "review":t.list.rows.iter().filter(|r|r.review).count()})
    }

    pub(in crate::work::tools) fn exercise_optimizer(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        let tool=&mut self.work.tools.optimizer;
        match op {
            "organize-tool-opt-start"=>self.open_tool(Tool::Names,vec![folder.join("Names")],w,cx),
            "organize-tool-opt-more"=>self.open_tool(Tool::Names,vec![folder.join("Many")],w,cx),
            "organize-tool-opt-hidden"=>tool.rules.hidden = !tool.rules.hidden,
            "organize-tool-opt-check"=>self.start_name_scan(vec![],false,w,cx),
            "organize-tool-opt-edit"=>{
                let i=tool.list.rows.iter().position(|r|r.name=="ㄱㅣ.txt").unwrap();
                self.rename_one(i,w,cx);
            }
            "organize-tool-opt-type"|"organize-tool-opt-invalid"=>{
                let text=if op.ends_with("invalid") {"변경.pdf"} else {"직접 수정.txt"};
                tool.edit.update(cx,|t,cx|t.set(text,w,cx));
            }
            "organize-tool-opt-next"=>tool.show(tool.page+1),
            "organize-tool-opt-remove"=>{tool.exclude(Some(Line::Folder(0)));},
            _=>panic!("unknown filename exercise"),
        }
    }
}
