use super::*;

impl Desk {
    pub(super) fn intake_job<T:Send+'static>(&mut self,title:&'static str,w:&mut Window,cx:&mut Context<Self>,
        operation:impl FnOnce(Progress)->anyhow::Result<T>+Send+'static,
        done:impl FnOnce(&mut Desk,T,&mut Window,&mut Context<Self>)+'static) {
        if self.work_busy() {return;}
        self.run_job(title,w,cx,operation,done);
        if let Some(job)=&mut self.work.job {job.accepts_more=true;}
    }

    pub(in crate::work) fn open_tool(&mut self,tool:Tool,paths:Vec<PathBuf>,w:&mut Window,cx:&mut Context<Self>) {
        self.launch_tool(Launch{tool,paths,folder:true,replace:false},w,cx);
    }

    pub(in crate::work) fn active_tool_files(&mut self,paths:Vec<PathBuf>,replace:bool,w:&mut Window,cx:&mut Context<Self>) {
        let tool=self.work.tools.current;
        if tool.accepts_files() {self.launch_tool(Launch{tool,paths,folder:false,replace},w,cx);}
        else {self.message("파일을 받을 도구를 먼저 선택하세요.",cx);}
    }

    pub(in crate::work) fn tool_back(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.open_tool(Tool::Home,vec![],w,cx);
    }

    pub(super) fn launch_tool(&mut self,launch:Launch,w:&mut Window,cx:&mut Context<Self>) {
        if self.work_busy() || self.pending || self.saving_catalog || self.find.index.busy()
            || matches!(self.menu,Menu::ToolReceive|Menu::ToolLeave) {
            if self.work.tools.queue.len()<64 {self.work.tools.queue.push_back(launch);}
            else {self.message("대기 중인 파일 요청이 많습니다. 작업이 끝난 뒤 다시 시도하세요.",cx);}
            return;
        }
        self.select_tab(Tab::Tools,w,cx);
        if self.work.tools.current==Tool::Writer && self.work.tools.writer.active() {
            self.writer_transfer(launch,w,cx);
            return;
        }
        if launch.tool.cbz() && self.work.tools.current.cbz() {
            self.tag_intake(launch,w,cx);
            return;
        }
        if self.work.tools.current!=launch.tool && (!self.work.queues[SLOT].files.is_empty()
            || !self.work.tools.optimizer.paths.is_empty() || self.work.tools.tags.active(cx) || self.work.tools.epub.count()>0
            || self.work.tools.cleaner.active()) {
            self.work.tools.leave=Some(launch);
            self.pop(Menu::ToolLeave,w,cx);
            return;
        }
        self.enter_tool(launch,w,cx);
    }

    pub(super) fn confirm_leave(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(launch)=self.work.tools.leave.take() else {return;};
        self.dismiss_tool_menu(w,cx);
        self.enter_tool(launch,w,cx);
    }

    pub(super) fn enter_tool(&mut self,launch:Launch,w:&mut Window,cx:&mut Context<Self>) {
        if self.work.tools.current!=launch.tool {
            self.clear_tool_workspace(w,cx);
            self.work.tools.current=launch.tool;
            match launch.tool {
                Tool::Cleaner=>crate::telemetry::tool("text-cleaner"),
                Tool::Writer=>crate::telemetry::tool("epub-editor"),
                Tool::Names=>crate::telemetry::tool("filename-optimizer"),
                Tool::Cover=>crate::telemetry::tool("cover-editor"),
                Tool::Epub=>crate::telemetry::tool("epub-optimizer"),
                _=>{}
            }
        }
        if launch.tool.cbz() {self.tag_intake(launch,w,cx);return;}
        if launch.tool==Tool::Cleaner {self.cleaner_intake(launch.paths,w,cx);return;}
        if launch.tool==Tool::Writer {self.writer_intake(launch.paths,w,cx);return;}
        if launch.paths.is_empty() {cx.notify();return;}
        match launch.tool {
            Tool::Home|Tool::AddTags|Tool::RemoveTags|Tool::Cleaner|Tool::Writer=>{},
            Tool::Names=>self.optimizer_intake(launch,w,cx),
            Tool::Cover=>self.cover_intake(launch,w,cx),
            Tool::Epub=>self.epub_intake(launch,w,cx),
        }
    }

    fn clear_tool_workspace(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.work.queues[SLOT]=Queue::default();
        self.work.tools.covers.reset(w,cx);
        self.work.tools.optimizer.clear();
        self.work.tools.tags.clear(w,cx);
        self.work.tools.epub.clear(w,cx);
        self.work.tools.cleaner.clear(w,cx);
        self.work.tools.writer.clear(w,cx);
    }

    fn cover_intake(&mut self,launch:Launch,w:&mut Window,cx:&mut Context<Self>) {
        let paths=intake::unique(launch.paths,false);
        let link=self.lib.shared.clone();
        let threads=self.work.rename.opts.max_threads;
        self.intake_job("표지를 확인하고 있습니다",w,cx,move |p|{
            let mut images=vec![];
            let mut books=vec![];
            for path in paths {
                if images::supported(&filename(&path)) && path.symlink_metadata().is_ok_and(|v|v.is_file()) {
                    images.push(path);
                } else {books.push(path);}
            }
            let only_images=books.is_empty();
            let mut batch=intake::collect(Tab::Tools,books,HashSet::new(),p.clone(),threads)?;
            metadata::prepare(&mut batch,link.as_ref(),&p)?;
            Ok((batch,images,only_images))
        },move |s,(batch,mut images,only_images),w,cx|{
            let count=images.len();
            let image=if count==1 {images.pop()} else {None};
            if only_images {
                if let Some(path)=image {s.import_tool_image(images::Input::Path(path),w,cx);}
            } else if launch.folder && !batch.items.is_empty() && !s.work.queues[SLOT].files.is_empty() {
                s.work.tools.receive=Some((batch,image));
                s.pop(Menu::ToolReceive,w,cx);
            } else {
                s.finish_receive(batch,image,launch.replace,w,cx);
            }
            if count>1 {s.message("표지 이미지는 한 장만 선택하세요. 기존 후보를 유지합니다.",cx);}
        });
    }

    pub(super) fn receive_choice(&mut self,replace:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.work.tools.current==Tool::Epub {self.receive_epub_paths(replace,w,cx);return;}
        if self.work.tools.current==Tool::Names {self.receive_name_paths(replace,w,cx);return;}
        let Some((batch,image))=self.work.tools.receive.take() else {return;};
        self.dismiss_tool_menu(w,cx);
        self.finish_receive(batch,image,replace,w,cx);
    }

    fn finish_receive(&mut self,mut data:Batch,image:Option<PathBuf>,replace:bool,w:&mut Window,cx:&mut Context<Self>) {
        let valid=!data.items.is_empty();
        if replace && valid {self.clear_tool_workspace(w,cx);}
        if !replace {
            let mut seen=self.work.queues[SLOT].files.iter().map(|f|key(&f.path)).collect::<HashSet<_>>();
            let n=data.items.len();
            data.items.retain(|v|seen.insert(key(&v.path)));
            data.duplicates+=n-data.items.len();
        }
        let q=&mut self.work.queues[SLOT];
        let n=q.receive(data,false);
        let rejected=q.omitted.len();
        let duplicates=q.duplicates;
        self.work.tools.covers.changed();
        if valid && let Some(path)=image {self.import_tool_image(images::Input::Path(path),w,cx);}
        if rejected>0 || duplicates>0 {self.pop(Menu::WorkReport,w,cx);}
        else if !valid {self.message("지원하는 파일이 없어 기존 작업 목록을 유지합니다.",cx);}
        else {self.message(crate::interface::translated!("작업 목록에 {}개를 추가했습니다.",number(n)),cx);}
        cx.notify();
    }
}
