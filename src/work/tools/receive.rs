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
            || self.menu==Menu::ToolReceive || self.work.tools.choosing_covers {
            if self.work.tools.queue.len()<64 {self.work.tools.queue.push_back(launch);}
            else {self.message("대기 중인 파일 요청이 많습니다. 작업이 끝난 뒤 다시 시도하세요.",cx);}
            return;
        }
        // A file picker opened by this toolbar returns to its trigger.
        // Reselecting Tools first would erase it before the job can restore it.
        let from_toolbar = !launch.folder && self.queue_tool_open() && self.work.tools.current == launch.tool
            && self.menu == Menu::None && self.toolbar_target(w).is_some_and(|(id, _)| matches!(id, "work-add-dir" | "work-add-file"));
        if !from_toolbar { self.select_tab(Tab::Tools, w, cx); }
        if self.work.tools.current==Tool::Writer && self.work.tools.writer.active() {
            self.writer_transfer(launch,w,cx);
            return;
        }
        if launch.tool.cbz() && self.work.tools.current.cbz() {
            self.tag_intake(launch,w,cx);
            return;
        }
        if self.work.tools.current == Tool::Cleaner && launch.tool != Tool::Cleaner && self.work.tools.cleaner.active() {
            self.switch_from_txt(launch, w, cx);
            return;
        }
        self.enter_tool(launch,w,cx);
    }

    pub(super) fn enter_tool(&mut self,launch:Launch,w:&mut Window,cx:&mut Context<Self>) {
        if self.work.tools.current!=launch.tool {
            if launch.tool == Tool::Home { self.remember_tool_card(); }
            self.clear_tool_workspace(w,cx);
            self.work.tools.welcome = ScrollHandle::new();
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
            for item in &mut batch.items { covers::prepare_cover(item); }
            Ok((batch,images,only_images))
        },move |s,(batch,mut images,only_images),w,cx|{
            let count=images.len();
            let image=if count==1 {images.pop()} else {None};
            if only_images {
                if let Some(path)=image {s.import_tool_image(images::Input::Path(path),w,cx);}
            } else if launch.folder && !batch.items.is_empty() && !s.work.queues[SLOT].files.is_empty() {
                s.choose_cover_addition(batch, image, w, cx);
            } else {
                // A replace-zone drop starts a new job, even for the same book.
                // Dropping only a cover image above must keep its book target.
                if launch.replace && !batch.items.is_empty() {
                    s.work.tools.covers.reset(w, cx);
                    s.work.queues[SLOT] = Queue::default();
                }
                s.finish_receive(batch, image, false, w, cx);
            }
            if count>1 {s.message("이미지 파일 한 개를 끌어 놓아 주세요.",cx);}
        });
    }

    fn choose_cover_addition(&mut self, batch: Batch, image: Option<PathBuf>, w: &mut Window, cx: &mut Context<Self>) {
        if !self.automated && let Some(reply) = popup::primary_choice(w, interface::tr("추가 방식 선택"),
            interface::tr(COVER_ADD_MESSAGE), &COVER_ADD_BUTTONS, cx) {
            self.work.tools.choosing_covers = true;
            let generation = self.generation;
            cx.spawn_in(w, async move |view, cx| {
                let choice = reply.await;
                let _ = view.update_in(cx, |s, w, cx| {
                    s.work.tools.choosing_covers = false;
                    if matches!(choice, 1 | 2) && s.generation == generation && s.menu == Menu::None
                        && s.work.tab == Tab::Tools && s.work.tools.current == Tool::Cover && !s.transfer_locked() {
                        s.finish_receive(batch, image, choice == 2, w, cx);
                    }
                    cx.notify();
                });
            }).detach();
        } else {
            self.work.tools.receive = Some((batch, image));
            self.pop(Menu::ToolReceive, w, cx);
        }
    }

    pub(super) fn receive_choice(&mut self,replace:bool,w:&mut Window,cx:&mut Context<Self>) {
        let Some((batch,image))=self.work.tools.receive.take() else {return;};
        self.dismiss_tool_menu(w,cx);
        self.finish_receive(batch,image,replace,w,cx);
    }

    fn finish_receive(&mut self, mut data: Batch, image: Option<PathBuf>, replace: bool, w: &mut Window, cx: &mut Context<Self>) {
        let q = &mut self.work.queues[SLOT];
        let valid = !data.items.is_empty();
        let total = data.omitted.len();
        data.omitted.retain(|(_, reason)| reason != "지원하지 않는 형식");
        let unsupported = total - data.omitted.len();
        q.omitted = data.omitted;
        q.duplicates = 0;

        if valid {
            let previous = q.files.iter().enumerate().map(|(i, f)| (key(&f.path), i)).collect::<HashMap<_, _>>();
            let mut selected = None;
            if replace {
                for (i, file) in data.items.iter_mut().enumerate() {
                    if let Some(&old) = previous.get(&key(&file.path)) {
                        file.checked = q.files[old].checked;
                        if q.active == Some(old) { selected = Some(i); }
                    }
                }
            } else {
                data.items.retain(|f| !previous.contains_key(&key(&f.path)));
                selected = q.active;
            }
            if !data.items.is_empty() {
                if replace { q.files = data.items; } else { q.files.extend(data.items); }
                q.active = selected.or(Some(0));
                q.checked = q.files.iter().filter(|f| f.checked).count();
                q.revision += 1;
                self.work.tools.covers.added_books(selected.is_some());
            }
        }

        let report = !q.omitted.is_empty();
        if valid && let Some(path) = image { self.import_tool_image(images::Input::Path(path), w, cx); }
        if report { self.pop(Menu::WorkReport, w, cx); }
        else if unsupported > 0 { self.message(interface::translated!("지원하지 않는 파일 {}개를 제외했습니다.", unsupported), cx); }
        else if !valid { self.message("지원하는 파일이 없어 기존 작업 목록을 유지합니다.", cx); }
        cx.notify();
    }
}
