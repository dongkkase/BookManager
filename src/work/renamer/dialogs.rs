use super::*;
use panel::{PATTERNS,flag};

const SOURCE_ACTIONS: [(&str, &str); 3] = [
    ("FolderSearch", "경로 찾기"), ("PencilOutline", "파일 이름 변경"), ("RefreshCw", "다시 불러오기"),
];

impl Desk {
    pub(crate) fn archive_pattern_width(&self, w: &Window) -> f32 {
        let trigger = self.keys.anchor().map_or(0., |r| f32::from(r.size.width));
        let text = PATTERNS.iter().map(|title| caption_width(w, title, 13., 450.)).fold(0., f32::max);
        // Two borders, 5px pane and 10px row padding on each side, check mark and gap.
        trigger.max(text + 2. + 10. + 20. + 14. + 10.)
    }

    pub(crate) fn archive_source_width(w: &Window) -> f32 {
        let text = SOURCE_ACTIONS.iter().map(|(_, title)| caption_width(w, title, 13., 550.)).fold(0., f32::max);
        (text + 2. + 12. + 20. + 15. + 8.).clamp(170., 222.)
    }

    pub(in crate::work) fn renamer_report(&self) -> Option<crate::work::results::Report> {
        self.work.rename.result.clone()
    }

    pub(super) fn rename_report(&self, r: engine::ResultSet) -> crate::work::results::Report {
        use crate::work::results::{LogEntry,Outcome,Report};
        let entries = r.outputs.iter().map(|item| match item {
            engine::ArchiveOutput::Saved { source, path } => LogEntry::renamed_archive(source, path),
            engine::ArchiveOutput::Kept(path) => LogEntry::new(path, Outcome::Skipped, interface::tr("원본 유지")),
        }).collect();
        let mut report=Report::archive("내부 파일명 변경 완료",entries);
        report.summary=interface::translated!("이미지 변경 {}쪽 · WebP 변환 {}쪽",number(r.modified),number(r.webp));
        report.warn(r.log_warning,"파일은 저장했지만 작업 로그를 남기지 못했습니다.");
        report.warn(r.warning,"저장은 끝났습니다. 서재에서 표지와 기록을 새로 고쳐 주세요.");
        report.warn(r.map.cleanup_warning,"임시 파일과 outputs.pending.json을 확인하세요.");
        let include=self.pass_skipped();
        if r.forward_count(include)>0{report.forward(Tab::Metadata,r.metadata_paths(include));}
        report
    }

    pub(in crate::work) fn retire_renamer_result(&mut self){self.work.rename.result=None;}

    pub(super) fn cancel_archive_name(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.work.rename.editing = None;
        self.menu = Menu::None;
        self.work.after_queue.focus(w, cx);
        cx.notify();
    }

    pub(crate) fn archive_name_window(&mut self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let field = &self.work.rename.input;
        let focused = field.focus_handle(cx).is_focused(w);
        let height = interface::size(28.).max(32.);
        let confirm = |primary| center().h(px(interface::size(28.).max(36.))).px(px(14.))
            .rounded(px(4.)).border_1().border_color(rgb(c.edge))
            .bg(rgb(if primary { c.accent } else { c.card }))
            .child(label(if primary { "확인" } else { "취소" }, 13., interface::list_weight(600.), if primary { c.button } else { c.ink }));
        let form = self.controls(keyboard::Area::Options, |s| {
            let close = center().size(px(height)).flex_none().border_1().border_color(rgb(c.edge)).rounded(px(4.))
                .child(icon("X", 17., c.ink));
            let input = row().w_full().h(px(height)).flex_none().px(px(9.)).pb(px(2.))
                .rounded(px(4.)).border_1().border_color(rgb(c.edge)).bg(rgb(c.card))
                .when(focused, |n| n.relative().child(div().absolute().inset(px(-5.))
                    .border_2().border_color(rgb(c.accent)).rounded(px(8.))));
            let input = TextInput::padded(&s.work.rename.input, input);
            col().w_full().p(px(20.))
                .child(row().w_full().mb(px(16.)).child(line("파일 이름 변경", 14., interface::list_weight(700.), c.ink)).child(grow())
                    .child(click(close, "archive-name-close", cx, Self::cancel_archive_name)))
                .child(TextInput::label(&s.work.rename.input,
                    label("새로운 파일 이름을 입력하세요 (확장자 포함):", 13., 500., c.ink).mb(px(8.)).whitespace_normal(), cx))
                .child(input)
                .child(row().w_full().mt(px(16.)).gap(px(8.)).child(grow())
                    .child(button(confirm(false), "archive-cancel", c, cx, Self::cancel_archive_name))
                    .child(crate::style::primary_button(confirm(true), "archive-source-go", c, cx, Self::rename_archive)))
        });
        let card = col().relative().w(px(480f32.min(self.width-32.))).border_1().border_color(rgb(c.line))
            .bg(rgb(c.card)).rounded(px(14.)).shadow(shadow(0x00000066, 12., 32.)).occlude()
            .child(div().id("archive-name-content").max_h(px(self.height-34.)).overflow_y_scroll()
                .smooth_scroll(&self.keys.scroll).child(form));
        center().absolute().inset_0().size_full()
            .child(div().absolute().inset_0().size_full().bg(rgba(0x00000099)).occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                    cx.stop_propagation();
                    s.cancel_archive_name(w,cx);
                })))
            .child(self.keys.wrap_dialog(card))
    }

    pub(crate) fn archive_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        let c=self.c;
        let state=&self.work.rename;
        let opts=&state.opts;
        let q=&self.work.queues[1];
        let mut body=col().w_full().p(px(9.)).gap(px(10.));
        let close=|text:&'static str|button(outline(c).child(label(text,13.,600.,c.muted)),
            "archive-cancel",c,cx,|s,w,cx|{s.menu=Menu::None;s.focus.focus(w,cx);});
        match menu {
            Menu::ArchivePattern=>{
                body = col().w_full();
                for (i, &title) in PATTERNS.iter().enumerate() {
                    let active = opts.pattern == i;
                    let key = shell::BarButton::Context(menu, "archive-pattern", i);
                    let hover = self.bar_hover.amount(key);
                    let ink = if active { c.accent } else { mix(c.ink, c.accent, hover) };
                    let option = row().w_full().h(px(interface::size(28.).max(35.))).flex_none()
                        .px(px(10.)).gap(px(10.)).rounded(px(6.))
                        .bg(rgb(if active { c.tint } else { mix(c.card, c.hover, hover) }))
                        .child(icon(if active { "Check" } else { "Type" },14.,if active { c.accent } else { c.muted }))
                        .child(line(title, 13., 450., ink));
                    let option = click(option, ("option", i), cx, move |s, w, cx| {
                        let custom = i == 4 && s.work.rename.opts.pattern != i;
                        if s.work.rename.opts.pattern != i {
                            s.work.rename.opts.pattern = i;
                            s.work.queues[1].regenerate_page_names();
                        }
                        s.menu = Menu::None;
                        if custom { s.focus_custom_pattern(w, cx); }
                        else { s.focus.focus(w,cx); }
                        cx.notify();
                    });
                    body = body.child(self.bar_button(option, key, cx));
                    keyboard::checked(active);
                }
            }
            Menu::ArchiveSource => {
                body = col().w_full();
                for (i, (symbol, text)) in SOURCE_ACTIONS.into_iter().enumerate() {
                    let option = row().w_full().flex_none().h(px(interface::size(28.).max(35.)))
                        .px(px(10.)).gap(px(8.)).rounded(px(4.)).child(icon(symbol, 15., c.ink))
                        .child(line(text, 13., 550., c.ink));
                    body = body.child(button(option, ("option", i), c, cx, move |s, w, cx| {
                        s.close_pointer_context();
                        s.focus.focus(w, cx);
                        let Some(index) = s.archive_source_index() else { return; };
                        match i {
                            0 => s.reveal_book(s.work.queues[1].files[index].path.clone(), w, cx),
                            1 => s.edit_source(w, cx),
                            _ => s.reload_archive(index, w, cx),
                        }
                    }));
                }
            }
            Menu::ArchiveConfirm=>{
                let selected=q.files.iter().filter(|f|f.checked);
                let removed=selected.clone().map(|f|f.pages.deleted).sum::<usize>();
                let invalid=if selected.clone().any(|f|f.pages.count()==0) {
                    Some("내부 이미지를 전부 삭제할 수 없습니다.".to_owned())
                } else if selected.clone().map(|f|f.pages.count()).sum::<usize>()<=4096 {
                    selected.clone().find_map(|f|engine::names(f,opts).err().map(|v|format!("{} · {v}",filename(&f.path))))
                } else {None};
                let size=selected.map(|f|f.pages.size).sum::<u64>();
                body=body.child(label(crate::interface::translated!("압축 파일 {}개를 변경할까요?",number(q.checked)),15.,700.,c.ink))
                    .child(line(crate::interface::translated!("내부 이미지 {} · 삭제 예정 {}쪽",bytes(size),number(removed)),13.,590.,c.muted))
                    .child(label("완료하면 평탄화와 메타데이터 작업 목록이 비워집니다.",12.,540.,c.muted).whitespace_normal())
                    .child(button(flag("원본을 bak 폴더에 보관",opts.backup,c),"archive-confirm-bak",c,cx,
                        |s,_,_|s.work.rename.opts.backup = !s.work.rename.opts.backup))
                    .when(!opts.backup,|n|n.child(label("저장이 끝나면 원본 파일은 남지 않습니다.",13.,650.,c.gold).whitespace_normal()))
                    .when(opts.format=="cbr",|n|n.child(button(flag("이번에만 CBR에 ZIP 사용 (기존 앱)",state.legacy_cbr,c),
                        "archive-confirm-cbr",c,cx,|s,_,_|s.work.rename.legacy_cbr = !s.work.rename.legacy_cbr))
                        .child(label(if state.legacy_cbr {"확장자는 .cbr, 내부 형식은 ZIP입니다."} else {"CBR은 RAR로 저장합니다."},
                            12.,550.,if state.legacy_cbr {c.gold} else {c.muted}).whitespace_normal()));
                let mut footer=row().gap(px(8.)).mt(px(7.)).child(grow()).child(close("취소"));
                if let Some(message)=invalid {body=body.child(label(message,12.,640.,c.gold).whitespace_normal());}
                else if q.checked>0 {footer=footer.child(button(chip("Play","변경 시작",c),"archive-confirm-run",c,cx,|s,w,cx|s.run_renamer(w,cx)));}
                body=body.child(footer);
            }
            _=>{}
        }
        body
    }
}
