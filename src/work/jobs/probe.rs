//! QA drives the regular panel and worker lock using packaged sample covers.
use super::*;
use serde_json::Value;

impl Desk{
    pub(in crate::work) fn stop_during_first_cover(&self, cx: &mut Context<Self>) {
        assert!(self.automated);
        let job = self.work.job.as_ref().unwrap().signal.clone();
        cx.background_spawn(async move {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(5) {
                let state = job.snapshot();
                if state.finishing || state.stopped { return; }
                if state.phase == "표지 저장" && state.total > 1 {
                    job.cancel();
                    return;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        }).detach();
    }

    pub(crate) fn exercise_writer_progress(&mut self, op: &str, w: &mut Window, cx: &mut Context<Self>) -> Option<Keystroke> {
        assert!(self.automated && self.in_studio());
        match op {
            "output" | "preview" => {
                assert!(!self.work_busy());
                let task = if op == "preview" { WriterTask::Preview } else { WriterTask::Output };
                let kind = view::Kind::Writer(task, self.footer_height());
                self.drive_job(kind, w, cx, true, move |signal, cx| {
                    if task == WriterTask::Preview { signal.mark("", "", 1, 3); }
                    cx.spawn(async move |_, cx| {
                        let start = Instant::now();
                        while !signal.stopped() && start.elapsed() < Duration::from_secs(15) {
                            cx.background_executor().timer(Duration::from_millis(25)).await;
                        }
                        Ok(())
                    })
                }, Self::on_success(|_, _, _, _| {}));
            }
            "tab" | "space" => return Some(Keystroke::parse_with_os(op, OperatingSystem::Mac).unwrap()),
            "release" => self.stop_work(),
            _ => panic!("invalid writer progress action"),
        }
        None
    }

    pub(crate) fn exercise_tag_job(&mut self, action: &str, w: &mut Window, cx: &mut Context<Self>,
        operation: impl FnOnce(Progress) -> anyhow::Result<()> + Send + 'static) {
        let task = match action {
            "tags-scan" => TagJob::Scan,
            "tags-add" => TagJob::Add,
            "tags-remove" => TagJob::Remove,
            "tags-preview" => TagJob::Preview,
            _ => panic!("invalid tag job"),
        };
        self.tag_job(task, w, cx, operation, |_, _, _, _| {});
    }

    pub(crate) fn job_probe(&self,cx:&App)->Value{
        let Some(job)=&self.work.job else{return Value::Null;};
        let mut report = job.panel.read(cx).report(cx);
        report["versionLabel"] = Value::String(self.footer_version_label(cx));
        if let Some(status) = self.active_tag_progress(cx) {
            report["stage"] = Value::String(status.stage.to_owned());
            report["canCancel"] = Value::Bool(status.cancellable);
        }
        report
    }

    pub(crate) fn exercise_lock(&mut self,action:&str,w:&mut Window,cx:&mut Context<Self>){
        assert!(self.automated);
        match action{
            "reduced"|"full"=>{
                assert!(self.work.job.is_none());
                cx.set_global(if action=="reduced"{settings::Motion::Reduced}else{settings::Motion::Full});
            }
            "focus"=>{
                let prior=self.search.focus_handle(cx);
                assert!(prior.is_rendered(w));
                prior.focus(w,cx);
            }
            "restored"=>assert!(self.search.focus_handle(cx).is_focused(w)),
            "blocked"=>{
                let tab=self.work.tab;
                self.pop(Menu::Help,w,cx);
                self.select_tab(Tab::Organizer,w,cx);
                self.navigate_mouse(false,w,cx);
                self.external_drop(&[profile::root().join("sample.cbz")],w,cx);
                assert!(self.menu==Menu::None && self.work.tab==tab && self.transfer_locked());
            }
            "over" | "away" | "blank" | "down" | "outside" | "click" => {
                let job = self.work.job.as_ref().unwrap();
                let panel = job.panel.read(cx);
                assert!(!panel.preparing_install() && !job.signal.snapshot().stopped);
                let mut position = panel.stop_center.get().unwrap();
                if matches!(action, "away" | "blank" | "outside") { position.y -= px(44.); }
                let press = matches!(action, "blank" | "down" | "click");
                let release = matches!(action, "blank" | "outside" | "click");
                w.on_next_frame(move |w, cx| {
                    w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent {
                        position, pressed_button: (release && !press).then_some(MouseButton::Left), ..Default::default()
                    }), cx);
                    if press {
                        w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                            position, button: MouseButton::Left, click_count: 1, ..Default::default()
                        }), cx);
                    }
                    if release {
                        w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                            position, button: MouseButton::Left, click_count: 1, ..Default::default()
                        }), cx);
                    }
                });
            }
            "long" | "short" => {
                let job = self.work.job.as_ref().unwrap();
                let name = if action == "long" {
                    "겨울. 숲에서 만난 여우와 여름 바다 산책 · The journey across the ocean (완전판) 아주오래전부터계속이어지는아무띄어쓰기도없는여러줄짜리긴파일명새벽길따라서다시마을로돌아가는여우의마지막이야기와부록 001.cbz"
                } else { "00 씨앗 여행 01권.cbz" };
                job.signal.archive_file(name, 38, 100, false);
                job.panel.update(cx, |panel, cx| panel.sync_probe(w, cx));
            }
            "move-photos" => {
                let p = self.work.job.as_ref().unwrap().signal.clone();
                p.library_move("서재 A".into(), 1);
                self.move_preview_sample(p, cx);
            }
            "move-check" | "move-copy" | "move-verify" | "move-place" | "move-index" | "move-refresh" => {
                let job = self.work.job.as_ref().unwrap();
                let p = &job.signal;
                let name = "Sample.epub";
                match action {
                    "move-check" => {
                        p.library_move("서재 A".into(), 4);
                        p.mark("변경 전 확인", name, 1, 5);
                    }
                    "move-copy" => {
                        p.move_copy(1);
                        p.mark("다른 디스크로 복사", name, 512, 1024);
                    }
                    "move-verify" => p.mark("복사 내용 확인", name, 512, 1024),
                    "move-place" => p.mark("새 경로 적용", name, 2, 4),
                    "move-index" => p.mark("이력 및 서재 저장", "", 5, 5),
                    _ => p.mark("목록 갱신 중...", "", 0, 0),
                }
                job.panel.update(cx, |panel, cx| panel.sync_probe(w, cx));
            }
            "index"|"indexed"|"metadata"|"placeholder"|"card"|"broken"|"wait"|"empty"|"download"=>{
                let job=self.work.job.as_ref().unwrap();
                let p=job.signal.clone();
                match action{
                    "download" => p.download(4 * 1048576, 10 * 1048576),
                    "index"=>{
                        p.library_stage(false);
                        p.searching(Path::new("Books/Sample.pdf"), 245, 234);
                    }
                    "indexed" => p.indexing("Books/Sample.pdf", 40, 234),
                    "placeholder" => {
                        for i in 1..=5 {
                            p.preview(Path::new(&format!("Sample-{i:02}.epub")), None);
                        }
                    }
                    "metadata"=>{
                        p.library_stage(true);
                        p.optimizing("Books/Sample.pdf", 12, 80);
                    }
                    "empty"=>p.mark("서재에 저장 중","",0,0),
                    "card"=>{
                        for (i,cover) in self.art.covers.iter().take(12).enumerate(){
                            let size=cover.size(0);
                            let mut pixels=cover.as_bytes(0).unwrap().to_vec();
                            for pixel in pixels.as_chunks_mut::<4>().0{pixel.swap(0,2);}
                            let mut data=Vec::new();
                            let image=image::RgbaImage::from_raw(size.width.0 as u32,size.height.0 as u32,pixels).unwrap();
                            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data,80).encode_image(&image::DynamicImage::ImageRgba8(image)).unwrap();
                            p.preview(Path::new(&format!("Sample-{:02}.epub", i + 1)), Some(data.clone()));
                            if matches!(i, 1 | 4) {
                                // Repeated jackets must not consume a slide interval per JPEG comment.
                                data.splice(2..2, [0xff, 0xfe, 0x00, 0x04, b'B', 0]);
                                for n in 1..=12 {
                                    data[7] = n;
                                    p.preview(Path::new(&format!("Sample-copy-{i}-{n}.epub")), Some(data.clone()));
                                }
                            }
                        }
                    }
                    "broken"=>p.preview(Path::new("Sample-01.epub"),Some(vec![1,2,3])),
                    _=>{}
                }
                job.panel.update(cx,|panel,cx|panel.sync_probe(w,cx));
            }
            _=>panic!("invalid lock action")
        }
    }
}
