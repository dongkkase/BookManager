use super::*;
use super::update::{Progress, eligible};
use std::sync::{Arc, atomic::Ordering::Relaxed};

#[derive(Default)]
pub struct Index {
    progress: Option<Arc<Progress>>,
    status: Option<database::Status>,
    error: Option<String>,
    result: Option<String>,
    confirmation: Option<Action>,
    loading: bool,
    request: usize,
    by_kind: [usize;3],
    path: String,
    offline: usize,
}

impl Index {
    pub fn busy(&self) -> bool { self.progress.is_some() }
    pub fn waiting(&self) -> bool { self.loading || self.busy() }
    pub fn cancel(&self) {
        if let Some(p) = &self.progress { p.stop.store(true,Relaxed); }
    }
    fn owns(&self, p: &Arc<Progress>) -> bool {
        self.progress.as_ref().is_some_and(|job| Arc::ptr_eq(job,p))
    }
}
impl Drop for Index {
    fn drop(&mut self) { self.cancel(); }
}

impl Desk {
    pub fn open_index(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.lib.local || self.lib.roots.is_empty() {
            self.message("내용을 검색할 서재를 먼저 연결해 주세요.",cx);
            return;
        }
        self.menu = Menu::Index;
        self.focus.focus(w,cx);
        self.find.index.result = None;
        self.check_index(w,cx);
    }

    pub fn check_index(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let panel = &mut self.find.index;
        if panel.busy() { return; }
        panel.confirmation = None;
        panel.error = None;
        panel.loading = true;
        panel.request += 1;
        let request = panel.request;
        let generation = self.generation;
        let source = Source::new(&self.lib);
        panel.by_kind = [0;3];
        for b in self.lib.registered() {
            match b.format.as_ref() {
                "EPUB" => panel.by_kind[0] += 1, "PDF" => panel.by_kind[1] += 1,
                "TXT" => panel.by_kind[2] += 1, _ => {}
            }
        }
        let task = cx.background_spawn(async move {
            let source = source?;
            let status = source.status()?;
            let offline = source.roots.iter().filter(|p| !p.symlink_metadata().is_ok_and(|v| v.is_dir())).count();
            Ok::<_,anyhow::Error>((source.index, status, offline))
        });
        cx.spawn(async move |view,cx| {
            let result = task.await;
            let _ = view.update(cx, |s,cx| {
                let panel = &mut s.find.index;
                if s.generation != generation || panel.request != request { return; }
                panel.loading = false;
                panel.status = None;
                match result {
                    Ok((path,status,offline)) => {
                        panel.status = Some(status);
                        panel.path = path.display().to_string();
                        panel.offline = offline;
                    }
                    Err(e) => panel.error = Some(crate::interface::translated!("색인 상태를 확인할 수 없습니다. {}", crate::interface::tr(&e.to_string()))),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub fn index_action(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        let panel = &mut self.find.index;
        if self.menu != Menu::Index || panel.waiting() || panel.status.is_none() || self.pending { return; }
        if action != Action::Changes && panel.confirmation != Some(action) {
            panel.confirmation = Some(action);
            cx.notify();
            return;
        }
        let progress = Arc::new(Progress::default());
        let job = progress.clone();
        let source = Source::new(&self.lib);
        let docs = if action == Action::Clear { Vec::new() } else { eligible(&self.lib) };
        let expected = panel.status.as_ref().map(|s| s.total);
        progress.total.store(docs.len(),Relaxed);
        panel.confirmation = None;
        panel.progress = Some(progress.clone());
        panel.result = None;
        panel.error = None;
        let checking = progress.clone();
        let task = cx.background_spawn(async move { source?.run(action,docs,expected,job) });
        cx.spawn(async move |desk,cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(200)).await;
                let running = desk.update(cx, |s,cx| {
                    if !s.find.index.owns(&checking) { return false; }
                    cx.notify();
                    true
                });
                if !matches!(running, Ok(true)) { break; }
            }
        }).detach();
        cx.spawn_in(w,async move |desk,cx| {
            let result = task.await;
            let _ = desk.update_in(cx, |s,w,cx| {
                if !s.find.index.owns(&progress) { return; }
                s.find.index.progress = None;
                let value = match result {
                    Ok(()) => format!("{} · {}",if progress.stop.load(Relaxed) { "중지됨" } else { "완료" }, progress.report(action)),
                    Err(e) => crate::interface::translated!("색인 작업 실패 · {}", crate::interface::tr(&e.to_string())),
                };
                s.find.index.result = Some(value);
                if s.browser.target != Target::Metadata && s.browser.full_search() {
                    s.find.invalidate(&mut s.browser);
                    s.browser.rebuild(&s.lib);
                }
                s.check_index(w,cx);
            });
        }).detach();
        cx.notify();
    }

    pub fn index_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let panel = &self.find.index;
        let mut body = col().w_full().flex_none().gap(px(12.)).p(px(10.));
        let paragraph = |text: String| div().text_size(px(12.)).line_height(px(20.)).text_color(rgb(c.muted)).child(text);
        let Some(status) = panel.status.as_ref().filter(|_| !panel.loading) else {
            return body.child(paragraph(panel.error.clone().unwrap_or_else(|| "색인 상태를 확인하고 있습니다.".into())))
                .when(!panel.loading, |n| n.child(button(chip("RefreshCw","다시 확인",c),"retry-index",c,cx,Self::check_index)));
        };
        let location = if self.lib.shared.is_some() { "기존 앱과 공유" } else { "Rust 전용" };
        let total = panel.by_kind.iter().sum::<usize>();
        body = body.child(row().w_full().gap(px(7.)).child(icon("Database",16.,c.accent))
            .child(label(crate::interface::translated!("검색 가능 {}건  /  대상 {}건",number(status.searchable),number(total)),14.,670.,c.ink))
            .child(grow()).child(label(location,11.,600.,c.accent))
            .when(!panel.busy(), |n| n.child(button(square("RefreshCw",c),"index-refresh",c,cx,Self::check_index))));
        let mut formats = row().w_full().gap(px(9.));
        for (i,ext) in ["epub","pdf","txt"].into_iter().enumerate() {
            let n = status.formats.get(&format!(".{ext}")).copied().unwrap_or(0);
            formats = formats.child(col().flex_1().rounded(px(8.)).p(px(12.)).gap(px(5.)).bg(rgb(c.soft))
                .child(label(ext.to_uppercase(),12.,620.,c.muted))
                .child(label(format!("{} / {}",number(n),number(panel.by_kind[i])),15.,680.,c.ink)));
        }
        body = body.child(formats);
        let stat = |name:&'static str, text:String| row().flex_1().gap(px(8.)).child(label(name,12.,530.,c.muted))
            .child(grow()).child(label(text,12.,640.,c.ink));
        let value = |name:&'static str, keys:&[&str]| stat(name,number(status.count(keys)));
        for (a,b) in [
            (stat("색인 문서",number(status.total)),stat("저장 용량",bytes(status.bytes))),
            (stat("수록 단어", number(status.tokens as usize)), value("일부만 추출",&["truncated"])),
            (value("OCR 필요",&["ocr_required"]),value("암호화",&["encrypted"])),
            (value("빈 문서·지원 제외",&["empty","unsupported"]),value("추출 실패",&["failed","error"])),
            (value("대기 중",&["pending","indexing","queued"]),stat("연결 해제",crate::interface::translated!("{}곳",panel.offline))),
        ] { body = body.child(row().w_full().gap(px(30.)).child(a).child(b)); }
        body = body.child(hairline(c.line)).child(row().w_full().gap(px(6.))
            .child(line(crate::interface::translated!("저장 위치   {}",panel.path),11.5,540.,c.muted)).child(grow())
            .child(button(square("Copy",c),"copy-index-path",c,cx,|s,_,cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(s.find.index.path.clone()));
                s.message("색인 경로를 복사했습니다.",cx);
            })))
            .child(paragraph("원문은 저장하지 않습니다. TXT는 앞 32MB까지, PDF는 256MB 이하만 처리합니다. 한 문서당 단어 최대 10만 개·4MB를 저장하며 그림으로 된 글자는 인식하지 않습니다.".into()));
        if let Some(text) = &panel.result { body = body.child(paragraph(text.clone())); }
        if let Some(p) = &panel.progress {
            let n = p.done.load(Relaxed);
            let total = p.total.load(Relaxed);
            let stopping = p.stop.load(Relaxed);
            let action = if stopping { "중지 대기 중" } else { "중지" };
            return body.child(percentage((n*100/total.max(1)).min(100) as u8, 528., 5., c.accent, (c.line<<8)|255))
                .child(row().w_full().child(label(crate::interface::translated!("{} / {}건",number(n),number(total)),13.,640.,c.ink))
                    .child(grow()).child(button(chip("Square",action,c),"stop-index",c,cx,|s,_,_|s.find.index.cancel())));
        }
        if let Some(choice) = panel.confirmation {
            let (info,yes) = match choice {
                Action::Clear => (crate::interface::translated!("현재 등록한 서재의 내용 색인 {}건을 삭제합니다. 책과 독서 기록은 그대로 남습니다.",number(status.total)),"색인 삭제"),
                _ => ("연결된 서재의 모든 대상 파일을 다시 읽습니다. 완료 후 목록에서 빠진 문서의 색인을 정리합니다.".into(),"다시 만들기"),
            };
            return body.child(paragraph(info)).child(row().w_full().gap(px(8.)).child(grow())
                .child(button(chip("X","취소",c),"cancel-index",c,cx,|s,_,_|s.find.index.confirmation=None))
                .child(button(chip("Check",yes,c).bg(rgb(c.tint)),"confirm-index",c,cx,
                    move |s,w,cx| s.index_action(choice,w,cx))));
        }
        body.child(row().w_full().gap(px(8.))
            .when(status.total>0, |n| n.child(button(chip("Trash2","색인 삭제",c),"clear-index",c,cx,
                |s,w,cx|s.index_action(Action::Clear,w,cx))))
            .child(grow())
            .child(button(chip("RotateCcw","전체 재구축",c),"rebuild-index",c,cx,|s,w,cx|s.index_action(Action::All,w,cx)))
            .child(button(chip("RefreshCw","변경 파일 갱신",c).bg(rgb(c.tint)),"update-index",c,cx,
                |s,w,cx|s.index_action(Action::Changes,w,cx))))
    }
}
