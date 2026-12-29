use super::*;

pub(super) fn check(count:usize,total:usize,c:Colors)->Div {
    let key=if count==0 {"Square"} else if count==total {"SquareCheck"} else {"SquareMinus"};
    center().size(px(22.)).flex_none().child(icon(key,17.,if count>0 {c.accent} else {c.muted}))
}

pub(super) fn queue_label(text: &'static str) -> &'static str {
    if text == "전체 해제" {
        ["전체 해제", "Uncheck all", "全て解除"][interface::current()]
    } else { interface::tr(text) }
}

pub(super) fn archive_check(count: usize, total: usize, c: Colors) -> Div {
    let mut node = center().size(px(interface::size(15.))).flex_none().rounded(px(2.)).border_1().bg(rgb(c.card)).border_color(rgb(c.muted));
    if count > 0 {
        node = node.bg(rgb(c.accent)).border_color(rgb(c.accent))
            .child(icon(if count == total { "Check" } else { "Minus" }, interface::size(13.), c.button));
    }
    node
}

#[derive(Default, Clone, Copy)]
pub(super) struct ArchiveTotals {
    bytes: u64,
    output: usize,
    deleted: usize,
}

impl Queue {
    fn archive_totals(&self, organizer: bool) -> ArchiveTotals {
        if let Some((revision, totals)) = self.totals.get() && revision == self.revision {
            return totals;
        }
        let mut totals = ArchiveTotals::default();
        for file in self.files.iter().filter(|file| file.checked) {
            totals.bytes = totals.bytes.saturating_add(file.stamp.size);
            if organizer {
                totals.output += file.org.volumes.len();
            } else {
                totals.output += file.pages.count();
                totals.deleted += file.pages.deleted;
            }
        }
        self.totals.set(Some((self.revision, totals)));
        totals
    }
}

impl Desk {
    pub(crate) fn archive_scroll(&self, index: usize) -> ScrollHandle {
        let handle = match index {
            78 | 79 => return self.work.queues[index - 78].viewport.clone(),
            19 => &self.work.queues[0].scroll,
            20 => &self.work.queues[1].scroll,
            21 => &self.work.queues[1].detail,
            _ => unreachable!(),
        };
        handle.0.borrow().base_handle.clone()
    }

    pub(crate) fn reveal_archive_control(&self, w: &Window) {
        let Some(slot @ 0..=1) = self.work.tab.slot() else { return; };
        let view = &self.work.queues[slot].viewport;
        if view.max_offset().y <= px(0.) { return; }
        if let Some((name, bounds)) = self.toolbar_target(w) {
            if matches!(name, "work-add-dir" | "work-add-file" | "work-btn") {
                view.set_offset(Point::default());
            } else if !matches!(name, "archive-run" | "archive-info") && (slot == 0 || name != "archive-skipped") {
                keyboard::reveal(view, bounds);
            }
        } else if slot == 0 && self.work.organizer.tree_focused(w) {
            keyboard::reveal(view, self.archive_scroll(19).bounds());
        }
    }

    pub(super) fn archive_compact(&self) -> bool {
        self.width <= 1200. || self.height <= 800.
    }

    fn queue_compact(&self) -> bool {
        match self.work.tab {
            Tab::Organizer | Tab::Renamer => self.archive_compact(),
            _ => self.width <= 1150. || self.height <= 760.,
        }
    }

    pub(super) fn work_button(&self, name: &'static str, text: &'static str, primary: bool, empty: bool) -> Div {
        self.queue_button(name, text, primary, empty, None)
    }

    pub(super) fn queue_button(&self, name: &'static str, text: &'static str, primary: bool, empty: bool, index: Option<usize>) -> Div {
        let c = self.c;
        let t = index.map_or(0., |i| self.bar_hover.amount(shell::BarButton::Queue(i)));
        let danger = matches!(index, Some(3 | 4));
        let ink = if primary { c.button } else if danger { mix(c.ink, c.danger, t) } else { c.ink };
        let bg = if primary { mix(c.accent, c.ink, t * 0.13) }
            else if danger { mix(c.card, c.danger, t * 0.1) } else { mix(c.card, c.hover, t) };
        let archive = matches!(self.work.tab, Tab::Organizer | Tab::Renamer);
        let small = !empty && self.queue_compact();
        let padding = if small { 8. } else if archive { 11. } else { 12. };
        let size = if small { 12. } else if archive { 12.5 } else { 13. };
        let height = if small && archive { 30. } else { 34. };
        outline(c).gap(px(6.)).px(px(padding)).h(px(interface::size(28.).max(height)))
            .bg(rgb(bg)).when(primary, |n| n.border_color(rgb(bg)))
            .when(empty || self.width > 920., |n| n.child(icon(name, 16., ink)))
            .child(label(queue_label(text), size, if archive { interface::list_weight(600.) } else { 580. }, ink))
    }

    pub(super) fn add_work_buttons(&self, empty: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let gap = if empty { 8. } else if self.queue_compact() { 5. } else { 7. };
        let folder = if empty { 5 } else { 0 };
        let dir = click(self.queue_button("FolderPlus", "폴더 추가", empty, empty, Some(folder)),
            if empty { "work-empty-folder" } else { "work-add-dir" }, cx, |s, w, cx| s.choose_work_files(true, w, cx));
        let file = click(self.queue_button("FilePlus2", "파일 추가", false, empty, Some(folder + 1)),
            if empty { "work-empty-file" } else { "work-add-file" }, cx, |s, w, cx| s.choose_work_files(false, w, cx));
        row().gap(px(gap)).flex_none()
            .child(explain(self.bar_button(dir, shell::BarButton::Queue(folder), cx)
                .when(!empty, |n| n.active(move |v| v.bg(rgb(c.tint)).border_color(rgb(c.tint)))), "폴더 추가", c))
            .child(explain(self.bar_button(file, shell::BarButton::Queue(folder + 1), cx)
                .active(move |v| v.bg(rgb(c.tint)).border_color(rgb(c.tint))), "파일 추가", c))
    }

    pub(super) fn work_toolbar(&self, slot: usize, cx: &Context<Self>) -> Div {
        let c = self.c;
        let q = &self.work.queues[slot];
        let tab = self.work.tab;
        let all = q.checked == q.files.len() && !q.files.is_empty();
        let archive = slot < 2;
        let small = self.width <= 1150. || self.height <= 760.;
        let (top,bottom,inset) = if archive {
            if self.archive_compact() { (10.,10.,12.) } else { (18.,15.,20.) }
        } else {
            let pad = if small { 8. } else { 14. };
            (pad,pad,(self.width * 0.015).clamp(12., 24.))
        };
        let mut bar = row().w_full().flex_none().flex_wrap().pt(px(top)).pb(px(bottom))
            .px(px(inset)).gap(px(if self.queue_compact() { 5. } else { 7. }));
        let count = if slot == 0 { interface::translated!("{}개 그룹", number(self.work.organizer.layout.groups.len())) }
            else { interface::translated!("{}개 파일", number(q.files.len())) };
        bar = bar.child(row().gap(px(if small { 7. } else { 10. })).min_w_0()
            .child(icon(tab.icon(), 22., c.accent))
            .child(c.heading(tab.caption(), if small { 17. } else { 20. }, if archive { interface::list_weight(700.) } else { 760. }).truncate())
            .child(label(count, 11., if archive { interface::list_weight(670.) } else { 670. }, c.accent).flex_none().rounded(px(6.))
                .bg(rgb(c.tint)).line_height(px(interface::size(11.) * 1.35))
                .px(px(interface::size(11.) * 0.6)).py(px(interface::size(11.) * 0.22))));
        bar = bar.child(grow());
        if !archive && (!q.omitted.is_empty() || q.duplicates > 0) {
            bar = bar.child(button(chip("AlertCircle", &interface::translated!("제외 {}", number(q.omitted.len() + q.duplicates)), c),
                "work-excluded", c, cx, |s, w, cx| s.pop(Menu::WorkReport, w, cx)));
        }
        bar = bar.child(self.add_work_buttons(false, cx));
        let check_icon = if all { "SquareCheck" } else if q.checked > 0 { "SquareMinus" } else { "Square" };
        for (i, (name, title, enabled)) in [
            (check_icon, if all { "전체 해제" } else { "전체 체크" }, !q.files.is_empty()),
            ("Trash2", "체크 삭제", q.checked > 0),
            ("X", "전체 비우기", !q.files.is_empty()),
        ].into_iter().enumerate() {
            let child = self.queue_button(name, title, false, false, enabled.then_some(i + 2));
            if !enabled { bar = bar.child(child.opacity(0.4)); continue; }
            let hint = match i { 0 => "전체 선택/해제", 1 => "체크한 파일을 목록에서 제거합니다", _ => title };
            let action = click(child, ("work-btn", i), cx, move |s, w, cx| {
                let q = &mut s.work.queues[slot];
                match i {
                    0 => q.check_all(!all),
                    1 => q.remove(false),
                    _ => s.pop(Menu::ClearWork, w, cx),
                }
            }).active(move |v| v.bg(rgb(c.tint)).border_color(rgb(c.tint)));
            bar = bar.child(explain(self.bar_button(action, shell::BarButton::Queue(i + 2), cx), hint, c));
        }
        self.drop_boundary(bar)
    }

    pub(super) fn archive_empty(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let tab = self.work.tab;
        let size = (self.height * 0.11).clamp(78., 105.);
        let mut content = col().items_center().flex_none().p(px(14.));
        if tab == Tab::Renamer {
            content = content.child(center().size(px(72.)).rounded(px(18.)).bg(rgb(c.tint)).mb(px(16.))
                .child(icon("FolderInput", 34., c.accent)));
        } else {
            content = content.child(img(self.art.drop_illustration.clone()).size(px(size)).mb(px(12.)));
        }
        let detail = if tab == Tab::Metadata { "만화 · 도서 · 오디오북" } else { "ZIP · CBZ · CBR · 7Z · RAR" };
        content = content.child(label(tab.caption(), 16., 690., c.ink))
            .child(label("폴더 및 파일을 이 화면으로 드래그 앤 드롭하세요", 13., 520., c.muted)
                .whitespace_normal().text_center().mt(px(6.)).mb(px(14.)))
            .child(self.add_work_buttons(true, cx))
            .child(label(detail, 11., 520., c.muted).mt(px(12.)));
        center().min_h_0().w_full().flex_1().child(div().id("archive-empty").max_h_full().overflow_y_scroll().child(content))
    }

    pub(super) fn archive_run_bar(&self, ready: bool, cx: &Context<Self>,
        run: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static) -> Div {
        let c = self.c;
        let organizer = self.work.tab == Tab::Organizer;
        let q = &self.work.queues[usize::from(!organizer)];
        let totals = q.archive_totals(organizer);
        let mb = totals.bytes as f64 / (1024. * 1024.);
        let size = if mb >= 1024. { format!("{:.1} GB", mb / 1024.) } else { format!("{mb:.1} MB") };
        let units = if organizer { interface::translated!("{}개 항목", number(totals.output)) }
            else { interface::page_count(totals.output) };
        let note = if organizer { "실행 시 내부 파일명 변경·메타데이터 목록 초기화" } else { "실행 시 구조 정리·메타데이터 목록 초기화" };
        let backup = if self.work.rename.opts.backup { "원본 백업 켜짐" } else { "원본 백업 꺼짐" };
        let compact = self.archive_compact();
        let tight = self.width < interface::size(13.) * 69.;
        let gap = if tight { 5. } else { 10. };
        let action = center().min_w(px(114.)).h(px(interface::size(28.).max(37.))).px(px(if tight { 14. } else { 17. })).gap(px(6.))
            .rounded(c.round(8.)).flex_none().bg(rgb(c.accent))
            .child(icon("Play", 16., c.button)).child(label("최적화 실행", 12.5, interface::list_weight(650.), c.button));
        let counts = row().flex_wrap().gap(px(gap)).min_w_0()
            .child(label(interface::translated!("{}개 파일 체크", number(q.checked)), 13., interface::list_weight(700.), c.accent))
            .child(rule(c.line, interface::size(19.))).child(label(units, 13., 500., c.muted)).child(label(size, 13., 500., c.muted))
            .when(totals.deleted > 0, |v| v.child(label(interface::translated!("삭제 예정 {}개", number(totals.deleted)), 13., interface::list_weight(700.), c.danger)));
        let narrow = self.width <= 920.;
        let info = row().gap(px(6.)).min_w_0()
            .when(narrow || self.width <= 1150. || self.height <= 760., |v| v.max_w(relative(if narrow { 0.36 } else { 0.44 })))
            .child(icon("Info", 14., c.muted))
            .child(label(backup, 11., 500., c.muted).flex_none().pr(px(gap)).border_r_1().border_color(rgb(c.line)))
            .child(label(note, 11., 500., c.muted).whitespace_normal().min_w_0());
        let mut bar = row().flex_none().w_full().flex_wrap().gap(px(gap))
            .px(px(if compact { 11. } else { 16. })).py(px(if compact { 8. } else { 12. }))
            .bg(c.surface(c.card)).border_1().border_color(rgb(c.line)).rounded(c.round(14.)).shadow(c.card_shadow())
            .child(counts.mr_auto())
            .child(explain(keyboard::focusable(info, "archive-info", cx),
                format!("{} {}", interface::tr("성공 시 출력 파일로 원본을 대체합니다."),
                    interface::tr("중복된 경로는 저장 시 다시 확인합니다.")), c));
        if ready {
            let key = shell::BarButton::Queue(7);
            let face = action.bg(rgb(mix(c.accent, c.ink, 0.13 * self.bar_hover.amount(key))));
            bar = bar.child(self.bar_button(click(face, "archive-run", cx, run), key, cx));
        } else { bar = bar.child(action.opacity(0.5)); }
        bar
    }

    pub fn work_screen(&mut self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let tab = self.work.tab;
        if tab == Tab::Sharing { return self.controls(keyboard::Area::Toolbar, |s| s.sharing_view(w, cx)); }
        if self.release_news_visible() { return self.controls(keyboard::Area::Toolbar, |s| s.releases_view(w,cx)); }
        if tab == Tab::Releases { return self.releases_view(w,cx); }
        if tab == Tab::Tools { return self.tools_screen(w, cx); }
        let slot = tab.slot().expect("active queue");
        let body = col().relative().size_full().when(!c.backdrop, |n| n.bg(rgb(c.panel)));
        if tab == Tab::Metadata {
            return self.controls(keyboard::Area::Toolbar, |s| {
                let body = body.child(s.work_toolbar(slot, cx));
                if s.work.queues[slot].files.is_empty() { return body.child(s.archive_empty(cx)); }
                s.metadata_screen(body, w, cx)
            });
        }
        self.controls(keyboard::Area::Toolbar, |s| {
            let body = body.child(s.work_toolbar(slot, cx));
            let compact = s.archive_compact();
            let inset = px(if compact { 12. } else { 20. });
            let content = col().min_h_full().flex_none().w_full().px(inset).pb(px(12.));
            let (content, run) = if tab == Tab::Renamer { s.rename_screen(content, cx) }
                else { s.organizer_screen(content, w, cx) };
            let viewport = col().size_full().id(("archive-workspace", slot)).overflow_y_scroll().child(content);
            let region = s.scroll_region(viewport, &s.work.queues[slot].viewport, 78 + slot, cx);
            let region = if tab == Tab::Renamer { s.renamer_skipped(region, cx) } else { region };
            body.child(region).child(div().w_full().flex_none().px(inset)
                .pb(px(if compact { 9. } else { 14. })).child(run))
        })
    }

    pub fn work_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut body=col().w_full().gap(px(9.)).p(px(10.));
        let cancel=button(outline(c).child(label("취소",13.,590.,c.muted)),"work-back",c,cx,|s,w,cx|{
            s.menu=Menu::None;
            s.focus.focus(w,cx);
        });
        if menu==Menu::MetadataScope {
            let Some(request)=&self.work.incoming else {return body;};
            return body.child(label(crate::interface::translated!("선택한 파일 {}개가 있는 폴더도 분석할까요?",number(request.files.len())),14.,620.,c.ink))
                .child(line("선택한 폴더는 하위 파일까지 확인합니다.",12.,530.,c.muted))
                .child(row().w_full().gap(px(7.)).mt(px(9.)).child(grow()).child(cancel)
                    .child(button(outline(c).child(label("파일만",13.,600.,c.ink)),"meta-files",c,cx,|s,w,cx|s.apply_scope(false,w,cx)))
                    .child(button(chip("FolderOpen","폴더 전체",c),"meta-dirs",c,cx,|s,w,cx|s.apply_scope(true,w,cx))));
        }
        let Some(slot)=self.work.tab.slot() else {return body;};
        let queue=&self.work.queues[slot];
        if menu==Menu::ClearWork {
            return body.child(line(crate::interface::translated!("{}개 항목을 작업 목록에서만 제외합니다.",number(queue.files.len())),13.,570.,c.ink))
                .child(row().gap(px(8.)).child(grow()).child(cancel)
                    .child(button(chip("Check","비우기",c),"work-remove",c,cx,move |s,_,_|{
                        s.work.queues[slot]=Queue::default();
                        s.menu=Menu::None;
                    })));
        }
        body=body.child(line(crate::interface::translated!("중복 {}개 · 제외 {}개",number(queue.duplicates),number(queue.omitted.len())),13.,640.,c.ink));
        if !queue.omitted.is_empty() {
            let nested=queue.omitted.iter().filter(|(_,why)|why.contains("내부 압축") || why.contains("중첩") || why.contains("다른 압축")).count();
            if nested>0 {body=body.child(line(crate::interface::translated!("중첩 압축 {}개  ·  그 외 {}개",number(nested),number(queue.omitted.len()-nested)),12.,580.,c.muted));}
            let rows=uniform_list("work-report",queue.omitted.len(),cx.processor(move |s,range:std::ops::Range<usize>,_,_|{
                let c=s.c;
                range.map(|i|{
                    let (path,why)=&s.work.queues[slot].omitted[i];
                    col().h(px(48.)).w_full().justify_center()
                        .child(line(filename(path),12.,610.,c.ink)).child(line(why.clone(),11.,500.,c.muted))
                }).collect::<Vec<_>>()
            })).w_full().h(px(48.*queue.omitted.len().min(7) as f32));
            body=body.child(rows);
        }
        body.child(row().child(grow()).child(button(chip("Check","확인",c),"work-report-ok",c,cx,|s,_,_|s.menu=Menu::None)))
    }
}
