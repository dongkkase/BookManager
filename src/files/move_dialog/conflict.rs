use super::*;
use super::view::{move_check, path_text};

impl Desk {
    fn move_file_card(&self, title: &'static str, path: &Path, face: Option<&Face>, source: bool) -> Div {
        let c = self.c;
        let h = (self.height * 0.28).clamp(120., 240.);
        let picture = if let Some(image) = face.and_then(|f| f.image.clone()) {
            center().w(px(200.)).max_w_full().h(px(h)).child(img(image).size_full().object_fit(ObjectFit::Contain))
        } else { self.file_art(200.,h,face.is_some_and(|f| f.folder)).max_w_full() };
        let fact = |label_text, value: &str| col().items_center().gap(px(4.))
            .child(label(label_text,11.,480.,c.muted)).child(line(value.to_owned(),12.,480.,c.ink));
        let facts = row().gap(px(24.)).child(fact("용량", face.map_or("-", |f| &f.size)))
            .child(fact("해상도", face.map_or("-", |f| &f.dimensions)));
        let text = path_text(path);
        let full_path = label(text.clone(),11.,450.,c.muted).whitespace_normal().line_height(px(interface::size(11.)*1.5))
            .w_full().id(if source { "move-source-path" } else { "move-dest-path" });
        col().min_w_0().flex_1().items_center().p(px(14.)).gap(px(12.)).rounded(px(4.))
            .border_1().border_color(rgb(c.line)).bg(rgb(c.panel))
            .child(label(title,12.,640.,if source { c.accent } else { c.ink }))
            .child(picture).child(facts).child(explain(full_path,text,c))
    }

    pub(super) fn conflict_view(&self, d: &MoveDialog, cx: &Context<Self>) -> Div {
        let Some(row_info) = d.draft.current() else { return div() };
        let Some(current) = row_info.conflict.as_ref() else { return div() };
        let c = self.c;
        let heading = row().w_full().min_h(px(54.5)).flex_none().px(px(20.)).border_b_1().border_color(rgb(c.line))
            .child(label("파일 이름 중복",17.,700.,c.ink));
        let files = row().w_full().gap(px(12.)).flex_none()
            .child(self.move_file_card("이동할 파일", &row_info.change.from, d.faces.as_ref().map(|v| &v[0]), true))
            .child(self.move_file_card(if current.planned { "먼저 이동할 파일" } else { "기존 파일" },
                &row_info.change.to, d.faces.as_ref().map(|v| &v[1]), false));
        let body = col().w_full().min_h_0().p(px(16.)).gap(px(18.)).id("move-comparison")
            .track_scroll(&self.keys.scroll).overflow_y_scroll()
            .child(col().w_full().gap(px(8.)).flex_none()
                .child(label(engine::label(&row_info.change.to),16.,650.,c.ink).whitespace_normal())
                .child(label("이동할 경로에 이미 같은 이름의 파일이 존재합니다. 작업을 선택하세요.",12.,480.,c.muted)
                    .whitespace_normal().line_height(px(interface::size(18.)))))
            .child(files);
        let check = row().w_full().gap(px(10.)).rounded(px(4.)).child(move_check(d.apply_all, c))
            .child(label("이번 이동의 모든 중복 항목에 같은 작업 적용",12.,480.,c.ink).whitespace_normal());
        let mut actions = row().w_full().gap(px(8.));
        for (choice, id, title, hint) in [
            (Choice::Replace, "move-overwrite", "덮어쓰기", "기존 파일을 교체합니다"),
            (Choice::Rename, "move-rename", "새 이름으로 저장", "이름에 번호를 붙여 둘 다 보관합니다"),
            (Choice::Skip, "move-skip", "건너뛰기", "이 파일은 이동하지 않습니다")
        ] {
            let (ink, bg, edge) = match choice {
                Choice::Replace => (c.danger,mix(c.card,c.danger,0.11),c.edge),
                Choice::Rename => (c.button,c.accent,c.accent),
                _ => (c.ink,c.soft,c.line),
            };
            let task = col().items_center().justify_center().min_w_0().min_h(px(66.)).flex_1()
                .p(px(10.)).gap(px(6.)).rounded(px(4.)).bg(rgb(bg)).border_1().border_color(rgb(edge))
                .child(label(title,12.,640.,ink).whitespace_normal())
                .child(label(hint,11.,460.,if choice == Choice::Rename { c.button } else { c.muted })
                    .whitespace_normal().text_center().line_height(px(interface::size(15.))));
            if current.allowed(choice) && (choice == Choice::Skip || d.faces.is_some()) {
                actions = actions.child(click(task,id,cx,move |s,w,cx| s.choose_move(choice,w,cx))
                    .hover(move |n| n.opacity(0.88).border_color(rgb(c.accent))).active(|n| n.opacity(0.77)));
            } else { actions = actions.child(task.opacity(0.5)); }
        }
        let footer = col().w_full().px(px(16.)).py(px(12.)).gap(px(16.)).flex_none().border_t_1().border_color(rgb(c.line))
            .child(click(check,"move-all",cx,|s,_,_| {
                if let Some(d) = &mut s.files.movement { d.apply_all = !d.apply_all; }
            }).hover(|n| n.opacity(0.85)))
            .child(actions);
        col().w(px(720f32.min(self.width - 32.))).max_h(px(self.height - 32.)).rounded(px(14.))
            .bg(rgb(c.card)).border_1().border_color(rgb(c.line)).shadow(c.floating_shadow()).occlude().overflow_hidden()
            .child(heading).child(body).child(footer)
    }
}
