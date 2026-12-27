use super::*;
use interface::row_height;

pub(super) fn path_text(path: &Path) -> String { path.to_string_lossy().nfc().collect() }

impl MoveDialog {
    fn rows(&self) -> usize {
        if self.folder { self.draft.folder_plans.len() } else { self.draft.rows.len() }
    }

    fn preview(&self, index: usize) -> Option<(&Path, &Path)> {
        if self.folder {
            let (source, dest) = self.draft.folder_plans.get(index)?;
            Some((source, dest))
        } else {
            let change = &self.draft.rows.get(index)?.change;
            Some((&change.from, &change.to))
        }
    }
}

impl Desk {
    fn move_dropdown(&self, d: &MoveDialog, target: usize, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let h = row_height(32.);
        let field = row().w_full().h(px(h)).px(px(10.)).rounded(px(4.)).bg(rgb(c.panel))
            .border_1().border_color(rgb(c.line)).gap(px(7.))
            .child(line(path_text(&self.lib.folders[target].path), 12., 450., c.ink).flex_1())
            .child(icon("ChevronDown", 14., c.ink));
        let mut slot = row().relative().flex_none().w_full().child(click(field, "move-destination", cx, Self::toggle_destinations)
            .hover(move |n| n.border_color(rgb(c.accent))));
        let Some(selected) = d.selection else { return slot };
        let step = row_height(30.);
        let visible = (self.height * 0.36 / step).floor().clamp(3., 9.);
        let mut list = col().w_full().flex_none().max_h(px(visible * step)).id("move-library-list")
            .track_scroll(&self.keys.inner).overflow_y_scroll();
        for (i, &id) in d.libraries.iter().enumerate() {
            let title = path_text(&self.lib.folders[id].path);
            let node = row().w_full().flex_none().h(px(step)).px(px(8.)).gap(px(6.)).rounded(px(4.))
                .child(center().w(px(14.)).when(id == target, |n| n.child(icon("Check", 14., c.accent))))
                .child(line(title.clone(), 12., 480., if selected == i { c.accent } else { c.ink }))
                .when(selected == i, |n| n.bg(rgb(c.tint)))
                .id(("move-library", i)).cursor_pointer().hover(move |n| n.bg(rgb(c.hover)))
                .on_mouse_down(MouseButton::Left, cx.listener(move |s,_,_,cx| {
                    s.set_destination(i,cx);
                    cx.stop_propagation();
                }));
            list = list.child(explain(node,title,c));
        }
        let popup = col().w(px(width)).p(px(4.)).bg(rgb(c.card)).border_1().border_color(rgb(c.line))
            .rounded(px(8.)).occlude().shadow(c.floating_shadow()).child(list);
        slot = slot.child(div().absolute().left_0().top(px(h + 2.)).child(gpui::deferred(
            gpui::anchored().snap_to_window_with_margin(px(6.)).child(popup)
        ))).on_mouse_down_out(cx.listener(|s,_,_,cx| {
            if let Some(d) = s.files.movement.as_mut() { d.selection = None; }
            cx.notify();
        }));
        slot
    }

    fn move_rows(&self, d: &MoveDialog, height: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let series = d.target.is_none();
        let header = row_height(35.);
        let h = if series { row_height(63.) } else { header };
        let viewport = (height - 2. - if series { 0. } else { header }).max(h);
        let mut list = col().w_full().flex_none().rounded(px(9.)).border_1().border_color(rgb(c.line))
            .overflow_hidden().bg(rgb(c.panel));
        if !series {
            let column = |title| line(title, 12., 540., c.ink).flex_1().px(px(10.));
            list = list.child(row().w_full().h(px(header)).flex_none().border_b_1().border_color(rgb(c.line))
                .child(column("Source (현재 경로)")).child(rule(c.line, header))
                .child(column("Destination (이동할 경로)")));
        }
        if let Some(msg) = &d.error {
            return list.child(center().h(px(viewport)).p(px(12.)).child(label(msg.clone(),12.,480.,c.danger).whitespace_normal()));
        }
        if d.rows() == 0 {
            let msg = if d.loading { "라이브러리 이동 준비 중..." } else { "이동할 수 있는 항목이 없습니다. 다른 위치를 선택하세요." };
            return list.child(center().h(px(viewport)).child(label(msg,12.,500.,c.muted).whitespace_normal()));
        }
        let content = uniform_list("move-preview-list", d.rows(), cx.processor(move |s, range:std::ops::Range<usize>, _, _| {
            range.filter_map(|i| {
                let d = s.files.movement.as_ref()?;
                let (from, to) = d.preview(i)?;
                let source = path_text(from);
                let dest = path_text(to);
                let cell = |title:String, id, weight, tone| {
                    let node = line(title.clone(),12.,weight,tone).flex_1().px(px(if series { 12. } else { 10. }))
                        .id(("move-path",id));
                    explain(node,title,c)
                };
                let item = div().w_full().h(px(h)).flex().border_b_1().border_color(rgb(c.line))
                    .when(i % 2 != 0, |n| n.bg(rgb(mix(c.panel,c.line,0.16))));
                let item = if series {
                    item.flex_col().gap(px(6.)).py(px(10.)).child(cell(source,i*2,650.,c.ink))
                        .child(cell(format!("→ {dest}"),i*2+1,480.,c.muted))
                } else {
                    item.items_center().child(cell(source,i*2,480.,c.ink)).child(rule(c.line,h))
                        .child(cell(dest,i*2+1,500.,c.accent))
                };
                Some(item.id(("move-row",i)).hover(move |n| n.bg(rgb(c.hover))))
            }).collect::<Vec<_>>()
        })).w_full().h(px(viewport)).track_scroll(&d.scroll);
        list.child(content)
    }

    fn move_body(&self, d: &MoveDialog, target: usize, width: f32, height: f32, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let stacked = self.width <= 680.;
        let summary = |title, value:String, ink| {
            col().gap(px(5.)).py(px(10.)).px(px(12.)).rounded(px(9.)).bg(rgb(c.panel))
                .border_1().border_color(rgb(c.line)).min_w_0()
                .when(stacked, |n| n.w_full()).when(!stacked, |n| n.flex_1())
                .child(label(title,11.,500.,c.muted).line_height(px(interface::size(16.5))))
                .child(line(value,14.,620.,ink).line_height(px(interface::size(21.))))
        };
        let headings = div().w_full().flex_none().flex().gap(px(8.)).when(stacked, |n| n.flex_col())
            .child(summary("대상",interface::translated!("{}개",number(d.paths.len())),c.accent))
            .child(summary("방식",interface::tr(if d.folder { "폴더 이동" } else { "파일 이동" }).to_owned(),c.ink))
            .child(summary("대상 라이브러리",path_text(&self.lib.folders[target].path),c.ink));
        let caption = |glyph, title| row().w_full().h(px(interface::size(18.))).gap(px(7.)).flex_none()
            .child(icon(glyph,12.,c.gold)).child(label(title,12.,620.,c.ink));
        let mut body = col().w_full().p(px(16.)).min_h_0().flex_1().gap(px(12.)).id("move-form")
            .track_scroll(&self.keys.scroll).overflow_y_scroll().child(headings)
            .child(col().w_full().flex_none().gap(px(8.))
                .child(caption("ToolFolder","이동할 라이브러리 선택:"))
                .child(self.move_dropdown(d,target,width - 34.,cx)));
        if !d.folder {
            let option = row().w_full().px(px(12.)).py(px(9.)).flex_none().rounded(px(4.))
                .gap(px(10.)).bg(rgb(c.panel)).border_1().border_color(rgb(c.line))
                .child(move_check(d.parent,c))
                .child(col().gap(px(3.)).child(label("옵션",12.,620.,c.ink).line_height(px(interface::size(18.))))
                    .child(label("현 폴더 이름으로 폴더 생성하고 이동",12.,460.,c.muted).line_height(px(interface::size(18.)))));
            body = body.child(click(option, "move-parent", cx, |s,_,cx| {
                if let Some(d) = &mut s.files.movement { d.parent = !d.parent; s.build_moves(cx); }
            }).hover(move |n| n.border_color(rgb(c.accent))).active(move |n| n.bg(rgb(c.tint))));
        }
        let excluded = d.draft.excluded.len();
        let summary = caption("ToolList","이동 경로 미리보기:").child(grow())
            .when(excluded > 0, |n| {
                let reason = if d.draft.excluded.iter().all(|(_,why)| why == "같은 위치 또는 자기 하위 경로") {
                    interface::translated!("동일한 경로나 하위 경로 {}개 제외",number(excluded))
                } else { interface::translated!("{}개 제외",number(excluded)) };
                n.child(line(reason,11.,540.,c.gold))
            })
            .child(label(interface::translated!("{}개 경로",number(d.rows())),11.,500.,c.muted));
        let extra = (interface::size(18.) - 18.).max(0.);
        let preview = (height - 397.5 + if d.folder { 71. } else { 0. } - 7. * extra).max(109.);
        body.child(col().gap(px(8.)).w_full().flex_none().child(summary).child(self.move_rows(d,preview,cx)))
    }

    pub(crate) fn move_view(&self, cx: &Context<Self>) -> Div {
        let Some(d) = &self.files.movement else { return div() };
        if d.reviewing { return self.conflict_view(d,cx); }
        let c = self.c;
        let active = !d.loading && d.error.is_none() && !d.draft.rows.is_empty() && self.lib.shared.is_some();
        let btn = || center().min_w(px(80.)).h(px(row_height(33.))).rounded(px(8.)).px(px(14.));
        let cancel = btn().bg(rgb(c.soft)).border_1().border_color(rgb(c.line)).child(label("취소",12.,600.,c.ink));
        let mut footer = row().w_full().min_h(px(63.)).py(px(14.)).px(px(20.)).flex_none().gap(px(8.))
            .rounded_b(px(13.)).bg(rgb(c.panel)).border_t_1().border_color(rgb(c.line)).child(grow())
            .child(button(cancel,"move-cancel",c,cx,Self::close_folder_dialog));
        if active {
            footer = footer.child(click(btn().bg(rgb(c.accent)).child(label("확인",12.,620.,c.button)),
                "move-now",cx,Self::confirm_moves).hover(|n| n.opacity(0.91)).active(|n| n.opacity(0.8)));
        } else {
            footer = footer.child(btn().bg(rgb(c.soft)).child(label("확인",12.,620.,c.muted)));
        }
        if let Some(target) = d.target {
            let width = (self.width - 32.).min(860.);
            let height = if self.width <= 680. { (self.height - 24.).min(620.) } else { (self.height - 32.).min(560.) };
            self.folder_card("라이브러리로 이동",width,cx).w(px(width)).h(px(height))
                .child(self.move_body(d,target,width,height,cx)).child(footer)
        } else {
            let h = ((d.rows().max(1) as f32 * row_height(63.)) + 2.).min(self.height * 0.54).min(432.);
            let label_text = interface::translated!("총 {}개의 파일을 다음 폴더로 이동합니다. 진행하시겠습니까?",number(d.rows()));
            self.folder_card("책 제목 기반 시리즈 분류",760.,cx).max_h(px((self.height - 40.).min(620.)))
                .child(col().p(px(16.)).w_full().min_h_0().gap(px(12.)).id("series-summary")
                    .track_scroll(&self.keys.scroll).overflow_y_scroll()
                    .child(label(label_text,12.,500.,c.ink).whitespace_normal()).child(self.move_rows(d,h,cx)))
                .child(footer)
        }
    }
}

pub(super) fn move_check(selected: bool, c: Colors) -> Div {
    center().size(px(15.)).flex_none().border_1().rounded(px(2.))
        .border_color(rgb(if selected { c.accent } else { c.muted })).bg(rgb(if selected { c.accent } else { c.card }))
        .when(selected, |n| n.child(icon("Check",13.,c.button)))
}
