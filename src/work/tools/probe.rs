use super::*;

impl Desk {
    pub(in crate::work) fn tool_probe(&self,w:&Window,cx:&App)->serde_json::Value {
        let q=&self.work.queues[SLOT];
        serde_json::json!({"tool":format!("{:?}",self.work.tools.current),"count":q.files.len(),"checked":q.checked,
            "writer":self.writer_report(w, cx),"cleaner":self.cleaner_report(w,cx),"compact":self.epub_report(w,cx),"optimizer":self.optimizer_report(w,cx),"tags":self.cbz_report(w, cx),"art":self.cover_status(w,cx),"editor":self.image_report(cx)})
    }

    pub(crate) fn exercise_card_return(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        assert!(self.automated && self.lib.shared.is_none() && self.lib.snapshot.is_none());
        if self.work.tab==Tab::Tools {self.tool_back(w,cx);}
        else {self.select_tab(Tab::Tools,w,cx);}
    }

    pub(crate) fn exercise_tool_sample(&mut self, op: &str, w: &mut Window, cx: &mut Context<Self>) {
        assert!(self.automated && self.lib.shared.is_none() && self.lib.snapshot.is_none());
        let folder = profile::root().parent().unwrap().join("books");
        let op = op.replacen("organize-sample-", "organize-tool-", 1);
        match op.as_str() {
            "organize-tool-txt-open" | "organize-tool-txt-next-change" | "organize-tool-txt-find" =>
                self.exercise_cleaner(&op, folder, w, cx),
            "organize-tool-epub-open" | "organize-tool-epub-show" | "organize-tool-epub-bottom" | "organize-tool-epub-slider" =>
                self.exercise_epub(&op, folder, w, cx),
            "organize-tool-cbz-start" => self.exercise_cbz(&op, folder, w, cx),
            "organize-tool-writer-assets" | "organize-tool-writer-pic-first" | "organize-tool-writer-pic-select" =>
                self.exercise_writer(&op, folder, w, cx),
            _ => panic!("unknown sample tool operation"),
        }
        cx.notify();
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
            "organize-tool-art-many" => self.open_tool(Tool::Cover, vec![folder.join("Many")], w, cx),
            "organize-tool-offer"=>self.open_tool(Tool::Cover,vec![folder.join("First 3.txt"),folder.join("Fifth.pdf")],w,cx),
            "organize-tool-drop"=>self.active_tool_files(["Saved_2.cbz","Fourth.epub","sample.png"].map(|v|folder.join(v)).to_vec(),true,w,cx),
            "organize-tool-image"=>self.active_tool_files(vec![folder.join("sample.png")],true,w,cx),
            "organize-tool-replace"=>self.receive_choice(true,w,cx),
            "organize-tool-back" => self.tool_back(w, cx),
            "organize-tool-stage-bulk" => {
                let mut paths = vec![folder.join("02 바다를 걷는 시간.epub")];
                paths.extend((2..=7).map(|i| folder.join(format!("바다를 걷는 시간 {i}권.epub"))));
                self.open_tool(Tool::Epub, paths, w, cx);
            }
            "organize-tool-stage-epub" => self.open_tool(Tool::Epub, vec![folder.join("02 바다를 걷는 시간.epub")], w, cx),
            "organize-tool-stage-artbooks" | "organize-tool-stage-cover" | "organize-tool-stage-add" | "organize-tool-stage-remove" => {
                let mut paths = vec![folder.join("03 한 걸음 01권.cbz"), folder.join("03 한 걸음 02권.cbz")];
                let tool = if op.ends_with("cover") {
                    paths.insert(0, folder.join("01 Coast.pdf"));
                    paths.insert(0, folder.join("02 바다를 걷는 시간.epub"));
                    Tool::Cover
                } else if op.ends_with("artbooks") { Tool::Cover }
                else if op.ends_with("add") { Tool::AddTags } else { Tool::RemoveTags };
                self.open_tool(tool, paths, w, cx);
            }
            key if key.starts_with("organize-tool-edit-")=>self.exercise_image(op,w,cx),
            _=>self.exercise_art(op,w,cx),
        }
        cx.notify();
    }
}
