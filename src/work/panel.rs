use super::*;

pub(super) fn tree_branch(left: f32, height: f32, last: bool, c: Colors) -> Div {
    div().absolute().left(px(left)).top_0().w(px(10.)).h_full().border_l_1().border_color(rgb(c.line))
        .when(last, |n| n.h(px(height / 2. + 1.)).border_b_1().rounded_bl(px(4.)))
        .when(!last, |n| n.child(div().absolute().top(relative(0.5)).w_full().h(px(1.)).bg(rgb(c.line))))
}

#[derive(Clone, Copy)]
pub(super) enum QueuePlacement<'a> {
    Toolbar(&'a Window),
    Empty(&'a Window),
    ToolEmpty,
}

pub(super) fn queue_label(text: &'static str) -> &'static str {
    match text {
        "전체 해제" => ["전체 해제", "Uncheck all", "全て解除"][interface::current()],
        "전체 펼치기" if interface::current() == 2 => "全て展開",
        "전체 접기" if interface::current() == 2 => "全て折りたたむ",
        _ => interface::tr(text),
    }
}

fn archive_output_count(organizer: bool, count: usize) -> String {
    match (organizer, interface::current()) {
        (true, 1) => format!("{} entries", number(count)),
        (true, 2) => format!("{}項目", number(count)),
        (true, _) => interface::translated!("{}개 항목", number(count)),
        (false, 2) => format!("{}ページ", number(count)),
        (false, _) => interface::page_count(count),
    }
}

#[::core::prelude::v1::test]
fn archive_counts_distinguish_entries_from_pages_and_keep_the_toolbar_wording() {
    interface::with_language(0, || assert_eq!(archive_output_count(true, 9), "9개 항목"));
    interface::with_language(1, || {
        assert_eq!(archive_output_count(true, 9), "9 entries");
        assert_eq!(archive_output_count(false, 1), "1 page");
        assert_eq!(archive_output_count(false, 9), "9 pages");
    });
    interface::with_language(2, || {
        assert_eq!(archive_output_count(true, 9), "9項目");
        assert_eq!(archive_output_count(false, 9), "9ページ");
        assert_eq!(queue_label("전체 펼치기"), "全て展開");
        assert_eq!(queue_label("전체 접기"), "全て折りたたむ");
    });
}

pub(super) fn archive_caption(text: &'static str, ink: u32) -> Div {
    // CSS averages the two sizes after applying the user's scale to each.
    let size = (interface::size(12.) + interface::size(13.)) * 0.5;
    label(queue_label(text), 12., interface::list_weight(600.), ink)
        .text_size(px(size)).line_height(px((size * 1.44).round()))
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

    pub(super) fn page_archive_scroll(&self, index: usize, viewport: Pixels, up: bool, w: &Window, cx: &mut Context<Self>) {
        let scroll = self.archive_scroll(index);
        let step = keyboard::page_step(viewport);
        crate::style::scroll::step(&scroll, if up { step } else { -step }, w, cx);
        cx.notify();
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

    pub(super) fn queue_button(&self, name: &'static str, text: &'static str, primary: bool,
        placement: QueuePlacement<'_>, index: Option<usize>) -> Div {
        let empty = !matches!(placement, QueuePlacement::Toolbar(_));
        let c = self.c;
        let t = index.map_or(0., |i| self.bar_hover.amount(shell::BarButton::Queue(i)));
        let danger = matches!(index, Some(3 | 4));
        let ink = if primary { c.button } else if danger { mix(c.ink, c.danger, t) } else { c.ink };
        let bg = if primary { mix(c.accent, c.ink, t * 0.14) }
            else if danger { mix(c.card, c.danger, t * 0.1) } else { mix(c.card, c.hover, t) };
        let archive = matches!(self.work.tab, Tab::Organizer | Tab::Renamer);
        let meta_empty = empty && self.work.tab == Tab::Metadata;
        let small = !empty && self.queue_compact();
        let padding = if small { 8. } else if archive { 11. } else { 12. };
        let caption = if let QueuePlacement::Toolbar(w) | QueuePlacement::Empty(w) = placement {
            let size = if meta_empty {
                interface::size(12.)
            } else if self.work.tab == Tab::Metadata || archive && !small {
                (interface::size(12.) + interface::size(13.)) * 0.5
            } else {
                interface::size(if small { 12. } else { 13. })
            };
            let weight = if archive { interface::list_weight(600.) } else { 580. };
            let face = Lettering::workspace_at_size(size, weight, ink);
            shaped_caption(face.shape(queue_label(text), w), leading(size, if archive && !empty { 1.4 } else { 1.25 }))
        } else {
            label(queue_label(text), 13., 580., ink)
        };
        let height = if small && archive || meta_empty { 30. } else { 34. };
        outline(c).gap(px(if meta_empty { 7. } else { 6. })).px(px(padding)).h(px(interface::size(28.).max(height)))
            .bg(rgb(bg)).when(primary, |n| n.border_color(rgb(c.accent)))
            .when(empty || self.width > 920., |n| n.child(icon(name, 16., ink)))
            .child(caption)
    }

    pub(super) fn add_work_buttons(&self, placement: QueuePlacement<'_>, cx: &Context<Self>) -> Div {
        let empty = !matches!(placement, QueuePlacement::Toolbar(_));
        let c = self.c;
        let gap = if empty { 8. } else if self.queue_compact() { 5. } else { 7. };
        let folder = if empty { 5 } else { 0 };
        let dir = click(self.queue_button("FolderPlus", "폴더 추가", empty, placement, Some(folder)),
            if empty { "work-empty-folder" } else { "work-add-dir" }, cx, |s, w, cx| s.choose_work_files(true, w, cx));
        let file = click(self.queue_button("FilePlus2", "파일 추가", false, placement, Some(folder + 1)),
            if empty { "work-empty-file" } else { "work-add-file" }, cx, |s, w, cx| s.choose_work_files(false, w, cx));
        row().gap(px(gap)).flex_none()
            .child(self.bar_button(dir, shell::BarButton::Queue(folder), cx)
                .when(!empty, |n| n.active(move |v| v.bg(rgb(c.tint)).border_color(rgb(c.tint)))))
            .child(self.bar_button(file, shell::BarButton::Queue(folder + 1), cx)
                .active(move |v| if empty { v.bg(rgb(c.hover)).border_color(rgba(0)) }
                    else { v.bg(rgb(c.tint)).border_color(rgb(c.tint)) }))
    }

    pub(super) fn queue_action(&self, action: Stateful<Div>, index: usize, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let action = self.bar_button(action, shell::BarButton::Queue(index + 2), cx).active(move |v| {
            if index == 0 { v.bg(rgb(c.tint)).border_color(rgb(c.tint)) }
            else { v.bg(rgb(mix(c.card, c.danger, 0.1))).border_color(rgba(0)) }
        });
        match index {
            0 => title_hint(action, "전체 선택/해제", c),
            1 => explain(action, "체크한 파일을 목록에서 제거합니다", c),
            _ => action,
        }
    }

    pub(super) fn work_toolbar(&self, slot: usize, w: &Window, cx: &Context<Self>) -> Div {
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
        bar = bar.child(self.add_work_buttons(QueuePlacement::Toolbar(w), cx));
        let check_icon = if all { "SquareCheck" } else if q.checked > 0 { "SquareMinus" } else { "Square" };
        for (i, (name, title, enabled)) in [
            (check_icon, if all { "전체 해제" } else { "전체 체크" }, !q.files.is_empty()),
            ("Trash2", "체크 삭제", q.checked > 0),
            ("X", "전체 비우기", !q.files.is_empty()),
        ].into_iter().enumerate() {
            if tab == Tab::Metadata && i == 0 { continue; }
            let child = self.queue_button(name, title, false, QueuePlacement::Toolbar(w), enabled.then_some(i + 2));
            if !enabled {
                bar = bar.child(child.opacity(0.4).when(tab == Tab::Metadata && i == 1, |n| {
                    n.track_focus(&self.work.metadata.remove_anchor)
                }));
                continue;
            }
            let action = click(child, ("work-btn", i), cx, move |s, w, cx| {
                let q = &mut s.work.queues[slot];
                match i {
                    0 => q.check_all(!all),
                    1 if tab == Tab::Organizer => s.organizer_remove_checked(cx),
                    1 if tab == Tab::Metadata => s.remove_metadata_checked(w, cx),
                    1 => q.remove_checked(tab),
                    _ => {
                        s.clear_previews(w, cx);
                        s.reset_task_queue(tab, cx);
                        s.focus.focus(w, cx);
                    }
                }
            });
            bar = bar.child(self.queue_action(action, i, cx));
        }
        self.drop_boundary(bar)
    }

    pub(super) fn archive_empty(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let tab = self.work.tab;
        let size = (self.height * 0.11).clamp(78., 105.);
        let mut content = col().items_center().flex_none().w_full().p(px(14.));
        if tab == Tab::Renamer {
            content = content.child(center().size(px(73.)).rounded(px(18.)).bg(rgb(c.tint)).mb(px(16.))
                .child(icon("FolderInput", 35., c.accent)));
        } else {
            content = content.child(img(self.art.drop_illustration.clone()).size(px(size)).mb(px(12.)));
        }
        let detail = if tab == Tab::Metadata { "만화 · 도서 · 오디오북" } else { "ZIP · CBZ · CBR · 7Z · RAR" };
        let (inset, bottom) = if tab == Tab::Metadata {
            self.metadata_insets()
        } else {
            (if self.archive_compact() { 13. } else { 21. }, 0.)
        };
        let width = self.width - 2. * (14. + inset);
        let title = Lettering::listing(16., 700., c.ink);
        let hint = Lettering::workspace(13., 520., c.muted);
        let note = Lettering { spacing: 0.04, ..Lettering::workspace(11., 520., c.muted) };
        content = content.child(title.centered_lines(interface::tr(tab.caption()), width, w))
            .child(hint.centered_lines(interface::tr("폴더 및 파일을 이 화면으로 드래그 앤 드롭하세요"), width, w)
                .mt(px(6.)).mb(px(14.)))
            .child(self.add_work_buttons(QueuePlacement::Empty(w), cx))
            .child(note.centered_lines(interface::tr(detail), width, w).mt(px(12.)));
        center().min_h_0().w_full().flex_1().pb(px(bottom)).child(crate::style::scroll::Area(
            div().id("archive-empty").w_full().max_h_full().overflow_y_scroll().child(content)))
    }

    fn archive_note(&self, backup: &'static str, note: &'static str, w: &Window) -> Div {
        let c = self.c;
        let narrow = self.width <= 920.;
        let padding = if self.archive_compact() { 12. + 11. } else { 20. + 16. };
        let inner = self.width - 2. * (padding + 1.);
        let fraction = if narrow { 0.36 } else if self.width <= 1150. || self.height <= 760. { 0.44 } else { 1. };
        let face = style::Lettering::workspace(11., 500., c.muted);
        let height = leading(face.size, 1.45);
        let backup = interface::tr(backup);
        let note = interface::tr(note);
        let backup_line = face.shape(backup, w);
        let note_line = face.shape(note, w);
        let first = f32::from(backup_line.width);
        let second = f32::from(note_line.width);
        // The icon, two gaps and the divider do not shrink. Round each
        // paragraph as a whole so a fractional leading survives wrapping.
        let available = (inner * fraction - 14. - 2. * 6. - 11.).max(1.);
        let total = (first + second).min(available);
        let width = if narrow || total >= first + second { first } else { total * first / (first + second) };
        let paragraph = |text: &str, line: ShapedLine, width: f32| {
            // Use the measured line when it fits. Korean paragraph spacing
            // differs slightly from the single-line caption on macOS.
            let lines = if line.width <= px(width + 0.01) { vec![line] }
                else { face.normal_lines(text, px(width + 0.01), None, w) };
            style::shaped_paragraph(lines, width, height)
        };
        row().flex_none().gap(px(6.)).child(icon("Info", 14., c.muted))
            .child(div().flex_none().w(px(width + 11.)).pr(px(10.)).border_r_1().border_color(rgb(c.line))
                .child(paragraph(backup, backup_line, width)))
            .child(div().flex_none().w(px(total - width)).child(paragraph(note, note_line, total - width)))
    }

    pub(super) fn archive_run_bar(&self, ready: bool, w: &Window, cx: &Context<Self>,
        run: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static) -> Div {
        let c = self.c;
        let organizer = self.work.tab == Tab::Organizer;
        let q = &self.work.queues[usize::from(!organizer)];
        let totals = q.archive_totals(organizer);
        let mb = totals.bytes as f64 / (1024. * 1024.);
        let size = if mb >= 1024. { format!("{:.1} GB", mb / 1024.) } else { format!("{mb:.1} MB") };
        let units = archive_output_count(organizer, totals.output);
        let note = if organizer { "실행 시 내부 파일명 변경·메타데이터 목록 초기화" } else { "실행 시 구조 정리·메타데이터 목록 초기화" };
        let backup = if self.work.rename.opts.backup { "원본 백업 켜짐" } else { "원본 백업 꺼짐" };
        let compact = self.archive_compact();
        let gap = 10.;
        let action_size = (interface::size(12.) + interface::size(13.)) * 0.5;
        let caption = Lettering::workspace_at_size(action_size, interface::list_weight(650.), c.button);
        let key = shell::BarButton::Archive("run", usize::from(!organizer));
        let effect = self.comic_effect(key, ready, cx);
        let bg = mix(c.accent, c.ink, 0.13 * effect.over);
        let action = center().min_w(px(114.)).h(px(interface::size(28.).max(37.))).px(px(17.)).gap(px(6.))
            .rounded(c.round(8.)).flex_none().bg(rgb(bg));
        let text = caption.shape(queue_label("최적화 실행"), w);
        let title = shaped_caption(text.clone(), leading(action_size, 1.44));
        let style = comic_button::Face { ink: c.button, bg, split: 36. };
        let action = effect.face(action, title, None, style, move |_| (text, None));
        // Include inherited letter spacing in the flex measurements. A few
        // extra pixels here wrap the action and shrink both tables.
        let count = |text: String, weight: f32, ink: u32| {
            let face = Lettering::listing(13., weight, ink);
            shaped_caption(face.shape(&text, w), leading(face.size, 1.45))
        };
        let counts = row().flex_wrap().gap(px(gap)).min_w_0()
            .child(row().flex_none().pr(px(10.)).border_r_1().border_color(rgb(c.line))
                .child(count(interface::translated!("{}개 파일 체크", number(q.checked)), 700., c.accent)))
            .child(count(units, 400., c.muted)).child(count(size, 400., c.muted))
            .when(totals.deleted > 0, |v| v.child(count(interface::translated!("삭제 예정 {}개", number(totals.deleted)), 700., c.danger)));
        let info = self.archive_note(backup, note, w);
        let mut bar = row().flex_none().w_full().flex_wrap().gap(px(gap))
            .px(px(if compact { 11. } else { 16. })).py(px(if compact { 8. } else { 12. }))
            .bg(c.surface(c.card)).border_1().border_color(rgb(c.line)).rounded(c.round(14.)).shadow(c.card_shadow())
            .child(counts.mr_auto())
            .child(explain(keyboard::focusable(info, "archive-info", cx),
                format!("{} {}", interface::tr("성공 시 출력 파일로 원본을 대체합니다."),
                    interface::tr("중복된 경로는 저장 시 다시 확인합니다.")), c));
        if ready {
            bar = bar.child(self.comic_click(action, "archive-run", key, cx, run));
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
        self.controls(keyboard::Area::Toolbar, |s| {
            let body = body.child(s.work_toolbar(slot, w, cx));
            // In legacy2 the queue dialogs follow the list, before the
            // archive run bar or, for metadata, the application footer.
            let anchor = div().absolute().size_0().track_focus(&s.work.after_queue);
            if tab == Tab::Metadata {
                if s.work.queues[slot].files.is_empty() { return body.child(s.archive_empty(w, cx)); }
                return s.metadata_screen(body, w, cx).child(anchor);
            }
            let compact = s.archive_compact();
            let inset = px(if compact { 12. } else { 20. });
            let content = col().min_h_full().flex_none().w_full().px(inset).pb(px(12.));
            let (content, run) = if tab == Tab::Renamer { s.rename_screen(content, w, cx) }
                else { s.organizer_screen(content, w, cx) };
            let viewport = col().size_full().id(("archive-workspace", slot)).overflow_y_scroll().child(content);
            let region = s.scroll_region(viewport, &s.work.queues[slot].viewport, 78 + slot, cx);
            let region = if tab == Tab::Renamer { s.renamer_skipped(region, cx) } else { region };
            body.child(region).child(anchor).child(div().w_full().flex_none().px(inset)
                .pb(px(if compact { 9. } else { 14. })).child(run))
        })
    }

    pub fn work_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut body=col().w_full().gap(px(9.)).p(px(10.));
        if menu==Menu::MetadataScope {
            let cancel=button(outline(c).child(label("취소",13.,590.,c.muted)),"work-back",c,cx,|s,w,cx|{
                s.menu=Menu::None;
                s.focus.focus(w,cx);
            });
            let Some(request)=&self.work.incoming else {return body;};
            return body.child(label(crate::interface::translated!("선택한 파일 {}개가 있는 폴더도 분석할까요?",number(request.files.len())),14.,620.,c.ink))
                .child(line("선택한 폴더는 하위 파일까지 확인합니다.",12.,530.,c.muted))
                .child(row().w_full().gap(px(7.)).mt(px(9.)).child(grow()).child(cancel)
                    .child(button(outline(c).child(label("파일만",13.,600.,c.ink)),"meta-files",c,cx,|s,w,cx|s.apply_scope(false,w,cx)))
                    .child(button(chip("FolderOpen","폴더 전체",c),"meta-dirs",c,cx,|s,w,cx|s.apply_scope(true,w,cx))));
        }
        let Some(slot)=self.work.tab.slot() else {return body;};
        let queue=&self.work.queues[slot];
        body=body.child(line(crate::interface::translated!("중복 {}개 · 제외 {}개",number(queue.duplicates),number(queue.omitted.len())),13.,640.,c.ink));
        if !queue.omitted.is_empty() {
            let nested=queue.omitted.iter().filter(|(_, why)| exclusions::nested(why)).count();
            if nested>0 {body=body.child(line(crate::interface::translated!("중첩 압축 {}개  ·  그 외 {}개",number(nested),number(queue.omitted.len()-nested)),12.,580.,c.muted));}
            let item_height = (interface::size(12.) * 1.44).round() + (interface::size(11.) * 1.44).round() + 15.;
            let visible = (self.height - 280.).clamp(item_height, 336.);
            let height = (item_height * queue.omitted.len() as f32).min(visible);
            let handle = UniformListScrollHandle::new();
            handle.0.borrow_mut().base_handle = self.keys.inner.clone();
            let rows = uniform_list("work-report", queue.omitted.len(), cx.processor(move |s, range: std::ops::Range<usize>, _, _| {
                let c = s.c;
                range.map(|i| {
                    let (path, why) = &s.work.queues[slot].omitted[i];
                    let reason = interface::tr(why);
                    let item = col().h(px(item_height)).w_full().justify_center().pr(px(15.))
                        .child(line(filename(path), 12., 610., c.ink))
                        .child(line(reason.to_owned(), 11., 500., c.muted));
                    title_hint(item.id(("work-report-item", i)), format!("{}\n{reason}", path.display()), c)
                }).collect::<Vec<_>>()
            })).size_full().smooth_scroll(&handle);
            body = body.child(self.scroll_layer(rows, &self.keys.inner, 90, cx)
                .flex_none().h(px(height)).on_scroll(cx.listener(|_, _, _, cx| cx.notify())));
        }
        body.child(row().child(grow()).child(button(chip("Check","확인",c),"work-report-ok",c,cx,|s,_,_|s.menu=Menu::None)))
    }
}
