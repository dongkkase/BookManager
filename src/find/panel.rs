use super::*;
use super::update::{Progress, eligible};
use std::sync::{Arc, atomic::Ordering::Relaxed};

#[derive(Default)]
pub struct Index {
    progress: Option<Arc<Progress>>,
    status: Option<database::Status>,
    error: Option<String>,
    copied: Option<(std::time::Instant, bool)>,
    confirm_clear: bool,
    loading: bool,
    request: usize,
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
        if !self.lib.local {
            self.message("내용을 검색할 서재를 먼저 연결해 주세요.",cx);
            return;
        }
        self.menu = Menu::Index;
        self.focus.focus(w,cx);
        self.find.index.copied = None;
        self.find.index.confirm_clear = false;
        cx.notify();
        self.check_index(w,cx);
    }

    pub fn check_index(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let panel = &mut self.find.index;
        if panel.busy() { return; }
        panel.confirm_clear = false;
        panel.error = None;
        panel.loading = true;
        panel.request += 1;
        let request = panel.request;
        let generation = self.generation;
        let source = Source::new(&self.lib);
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
                if panel.request != request { return; }
                panel.loading = false;
                if s.generation != generation { return; }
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
        if action != Action::Clear && self.lib.roots.is_empty() { return; }
        if action == Action::Clear && !panel.confirm_clear {
            panel.confirm_clear = true;
            cx.notify();
            return;
        }
        if action == Action::Clear && panel.status.as_ref().is_some_and(|s| s.total == 0) {
            self.check_index(w, cx);
            return;
        }
        let progress = Arc::new(Progress::default());
        let job = progress.clone();
        let source = Source::new(&self.lib);
        let docs = if action == Action::Clear { Vec::new() } else { eligible(&self.lib) };
        let expected = panel.status.as_ref().map(|s| s.total);
        progress.total.store(docs.len(),Relaxed);
        panel.confirm_clear = false;
        panel.progress = Some(progress.clone());
        panel.error = None;
        let checking = progress.clone();
        let task = cx.background_spawn(async move { source?.run(action,docs,expected,job) });
        cx.spawn(async move |desk,cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(200)).await;
                let running = desk.update(cx, |s,cx| {
                    if !s.find.index.owns(&checking) { return false; }
                    if s.menu == Menu::Index { cx.notify(); }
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
                s.message(value, cx);
                if s.browser.target != Target::Metadata && s.browser.full_search() {
                    s.find.invalidate(&mut s.browser);
                    s.browser.rebuild(&s.lib);
                }
                s.check_index(w,cx);
            });
        }).detach();
        cx.notify();
    }

    fn copy_index_path(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let panel = &mut self.find.index;
        if panel.path.is_empty() { return; }
        cx.write_to_clipboard(ClipboardItem::new_string(panel.path.clone()));
        let ok = cx.read_from_clipboard().and_then(|i| i.text()).as_ref() == Some(&panel.path);
        let token = (std::time::Instant::now(), ok);
        panel.copied = Some(token);
        cx.spawn(async move |desk, cx| {
            cx.background_executor().timer(Duration::from_millis(2200)).await;
            let _ = desk.update(cx, |s, cx| {
                if s.find.index.copied == Some(token) {
                    s.find.index.copied = None;
                    cx.notify();
                }
            });
        }).detach();
    }

    fn index_path(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let panel = &self.find.index;
        let mut path = row().w_full().flex_none().gap(px(10.))
            .child(label("저장 경로", 12., 400., c.ink));
        let location = text_style(12., 400., c.ink).flex_1().min_w_0().truncate()
            .font_family(if cfg!(target_os = "macos") { "Menlo" } else { "Consolas" })
            .line_height(px(interface::size(18.))).px(px(8.)).py(px(6.)).rounded(px(4.))
            .bg(rgb(c.bg)).border_1().border_color(rgb(c.line));
        let text = if panel.path.is_empty() { "-" } else { &panel.path };
        path = path.child(self.selectable(location, Passage::DataPath, 0, text.to_owned(), cx));
        let mut actions = row().flex_none();
        let copied = panel.copied.is_some_and(|(_, ok)| ok);
        if panel.copied.is_some() {
            actions = actions.child(if copied { label("복사됨", 11., 400., c.good) }
                else { label("복사 실패", 11., 400., c.danger) });
        }
        let glyph = if copied { icon("Check", 16., c.good) } else { icon("Copy", 16., c.muted) };
        let copy = center().size(px(30.)).rounded(px(6.)).child(glyph);
        path.child(if panel.path.is_empty() { actions.child(copy.opacity(0.45)) } else {
            actions.child(explain(button(copy, "copy-index-path", c, cx, Self::copy_index_path), "저장 경로 복사", c))
        })
    }

    fn index_summary(&self, status: &database::Status) -> Div {
        let c = self.c;
        let failed = self.find.index.progress.as_ref().map_or(0, |p| p.failed.load(Relaxed));
        let stat = |name: &'static str, count: String| col().flex_1().gap(px(5.)).px(px(10.)).py(px(9.))
            .bg(rgb(c.panel)).rounded(px(5.)).border_1().border_color(rgb(c.line))
            .child(line(name, 11., 400., c.muted).line_height(px(interface::size(16.5))))
            .child(line(count, 14., 700., c.ink).line_height(px(interface::size(21.))));
        col().w_full().flex_none().gap(px(8.))
            .child(row().w_full().gap(px(8.))
                .child(stat("처리 문서", status.total.to_string()))
                .child(stat("검색 가능", status.searchable.to_string()))
                .child(stat("고유 단어", number(status.tokens as usize))))
            .child(row().w_full().gap(px(8.))
                .child(stat("사용 용량", bytes(status.bytes)))
                .child(stat("OCR/암호 등 제외", status.count(&["ocr_required","encrypted","unsupported"]).to_string()))
                .child(stat("실패", failed.max(status.count(&["failed","error"])).to_string())))
    }
}

impl Desk {
    pub(crate) fn index_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let panel = &self.find.index;
        let empty = database::Status::default();
        let status = panel.status.as_ref().unwrap_or(&empty);
        let dialog = self.folder_card("내용 검색 인덱스", 680., cx).max_h(px(self.height - 40.));
        let mut body = col().id("content-index").w_full().track_scroll(&self.keys.scroll).overflow_y_scroll()
            .p(px(16.)).gap(px(12.))
            .child(label("등록 라이브러리의 EPUB, PDF, TXT에서 단어를 추출해 파일을 찾기 위한 로컬 인덱스를 만듭니다.",
                12., 400., c.muted).flex_none().whitespace_normal().line_height(px(interface::size(18.6))))
            .child(self.index_path(cx)).child(self.index_summary(status));
        let warning = |text: String| label(text, 12., 400., c.gold).flex_none().whitespace_normal()
            .line_height(px(interface::size(18.))).px(px(10.)).py(px(8.)).border_1()
            .bg(rgba(0x996c1229)).border_color(rgba(0xf0c86c59)).rounded(px(4.));
        if let Some(error) = &panel.error {
            body = body.child(warning(error.clone()));
        }
        if panel.offline > 0 {
            body = body.child(warning(interface::translated!("연결되지 않은 라이브러리 {}개는 기존 인덱스를 보존하고 이번 작업에서 제외합니다.", panel.offline)));
        }
        let truncated = status.count(&["truncated"]);
        if truncated > 0 {
            body = body.child(warning(interface::translated!("추출 제한에 도달한 파일 {}개는 일부 내용만 검색됩니다.", truncated)));
        }
        if let Some(p) = &panel.progress {
            let done = p.done.load(Relaxed);
            let total = p.total.load(Relaxed);
            let pct = ((100. * done as f32 / total.max(1) as f32).round() as u8).min(100);
            let current = p.current.lock().ok().filter(|v| !v.as_os_str().is_empty())
                .map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| "폴더 스캔 준비 중...".into());
            let progress = interface::translated!("내용 인덱싱 중 ({}/{})", done, total);
            body = body.child(col().w_full().flex_none().gap(px(6.))
                .child(row().w_full().gap(px(12.)).child(line(progress, 12., 400., c.ink)).child(grow())
                    .child(label(format!("{pct}%"), 12., 700., c.ink)))
                .child(div().w_full().h(px(9.)).bg(rgb(c.line)).rounded_full().overflow_hidden()
                    .child(div().h_full().w(relative(pct as f32 / 100.)).bg(rgb(c.accent))))
                .child(line(current, 11., 400., c.muted)));
        } else if panel.error.is_none() && status.total == 0 {
            body = body.child(warning("먼저 등록 라이브러리의 파일 인덱스를 갱신한 뒤 내용 인덱스를 생성하세요.".into()));
        }
        body = body.child(label("원문, 검색 위치, 출현 횟수는 저장하지 않습니다. 스캔 PDF와 이미지형 EPUB은 OCR을 지원하지 않아 제외됩니다.",
            11., 400., c.accent).flex_none().whitespace_normal().line_height(px(interface::size(17.05))));
        dialog.child(body).child(self.index_footer(cx))
    }

    fn index_footer(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let panel = &self.find.index;
        let footer = row().w_full().justify_end().flex_wrap().flex_none().rounded_b(px(13.))
            .py(px(14.)).px(px(20.)).gap(px(8.)).bg(rgb(c.panel)).border_t_1().border_color(rgb(c.line));
        let available = !panel.waiting() && panel.status.is_some() && !self.pending;
        let can_build = available && !self.lib.roots.is_empty();
        let mut items = Vec::new();
        let mut control = |id: &'static str, title: &'static str, enabled: bool, action: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let (bg, border, ink) = match id {
                "update-index" => (c.accent, c.accent, c.button),
                "clear-index" | "stop-index" => (mix(c.card, c.danger, 0.1), c.edge, c.danger),
                _ => (c.soft, c.line, c.ink),
            };
            let node = center().flex_none().min_w(px(80.)).h(px(interface::row_height(33.))).px(px(14.))
                .rounded(px(8.)).bg(rgb(bg)).border_1().border_color(rgb(border)).child(label(title, 12., 600., ink));
            let item = if enabled {
                click(node, id, cx, action)
                    .hover(move |n| n.bg(rgb(mix(bg, ink, 0.08))))
                    .active(move |n| n.bg(rgb(mix(bg, ink, 0.14)))).into_any_element()
            } else { node.opacity(0.45).into_any_element() };
            items.push(item);
        };
        control("index-refresh", "상태 새로고침", !panel.waiting(), Self::check_index);
        if let Some(p) = &panel.progress {
            control("stop-index", "중지", !p.stop.load(Relaxed), |s,_,_| s.find.index.cancel());
        } else {
            control("update-index", "변경 파일 갱신", can_build, |s,w,cx| s.index_action(Action::Changes, w, cx));
            control("rebuild-index", "전체 재구축", can_build, |s,w,cx| s.index_action(Action::All, w, cx));
        }
        let clear = if panel.confirm_clear { "한 번 더 눌러 삭제" } else { "인덱스 삭제" };
        control("clear-index", clear, available, |s,w,cx| s.index_action(Action::Clear, w, cx));
        control("index-close", "닫기", true, Self::close_folder_dialog);
        footer.children(items)
    }
}
