use super::*;

impl Desk {
    pub(in crate::work) fn tool_probe(&self,cx:&App)->serde_json::Value {
        let q=&self.work.queues[SLOT];
        serde_json::json!({"tool":format!("{:?}",self.work.tools.current),"count":q.files.len(),"checked":q.checked,
            "writer":self.writer_report(cx),"cleaner":self.cleaner_report(cx),"compact":self.epub_report(),"optimizer":self.optimizer_report(),"tags":self.cbz_report(),"art":self.cover_status(),"editor":self.image_report()})
    }

    pub(crate) fn exercise_card_return(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        assert!(self.automated && self.lib.shared.is_none() && self.lib.snapshot.is_none());
        if self.work.tab==Tab::Tools {self.tool_back(w,cx);}
        else {self.select_tab(Tab::Tools,w,cx);}
    }

    pub(crate) fn exercise_tools(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        assert!(self.automated && runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
        let folder=profile::root().parent().unwrap().join("books");
        match op {
            "organize-tool-home"=>self.select_tab(Tab::Tools,w,cx),
            key if key.starts_with("organize-tool-writer-")=>self.exercise_writer(op,folder,w,cx),
            key if key.starts_with("organize-tool-txt-")=>self.exercise_cleaner(op,folder,w,cx),
            key if key.starts_with("organize-tool-epub-")=>self.exercise_epub(op,folder,w,cx),
            key if key.starts_with("organize-tool-cbz-")=>self.exercise_cbz(op,folder,w,cx),
            key if key.starts_with("organize-tool-opt-")=>self.exercise_optimizer(op,folder,w,cx),
            "organize-tool-covers"=>self.open_tool(Tool::Cover,vec![],w,cx),
            "organize-tool-offer"=>self.open_tool(Tool::Cover,vec![folder.join("First 3.txt"),folder.join("Fifth.pdf")],w,cx),
            "organize-tool-drop"=>self.active_tool_files(["Saved_2.cbz","Fourth.epub","sample.png"].map(|v|folder.join(v)).to_vec(),true,w,cx),
            "organize-tool-image"=>self.active_tool_files(vec![folder.join("sample.png")],true,w,cx),
            "organize-tool-replace"=>self.receive_choice(true,w,cx),
            "organize-tool-leave"=>self.confirm_leave(w,cx),
            key if key.starts_with("organize-tool-edit-")=>self.exercise_image(op,w,cx),
            _=>self.exercise_art(op,w,cx),
        }
        cx.notify();
    }
}
