use super::*;
use super::view::path_text;
use crate::shell::BarButton;

fn caption(text: &str, face: Lettering, w: &Window) -> Div {
    shaped_caption(face.shape(text, w), leading(face.size, 1.5))
}

fn paragraph(text: &str, face: Lettering, width: f32, w: &Window) -> Div {
    let lines = face.wrap_lines(text, px(width), None, w);
    shaped_paragraph(lines, width, leading(face.size, 1.5))
}

fn brighten(color: u32, amount: f32) -> u32 {
    let channel = |shift: u32| {
        let value = ((color >> shift) & 255) as f32;
        ((value * (1. + 0.2 * amount)).round().min(255.) as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

impl Desk {
    fn move_file_card(&self, title: &'static str, path: &Path, face: Option<&Face>, source: bool,
        width: f32, w: &Window) -> Div {
        let c = self.c;
        let height = (self.height * 0.28).clamp(120., 240.);
        let directory = face.is_some_and(|f| f.folder);
        let image = face.and_then(|f| f.image.clone());
        let picture = center().w(px(200.)).max_w_full().h(px(height)).bg(rgb(c.bg))
            .when(image.is_none(), |n| n.bg(shelves::placeholder::surface(c)))
            .when_some(image.or_else(|| self.placeholders.picture(directory)), |n, image| {
                n.child(img(image).size_full().object_fit(ObjectFit::Contain))
            });
        let small = Lettering::listing(11., 400., c.muted);
        let fact = |label_text, value: &str| col().items_center().gap(px(4.))
            .child(caption(interface::tr(label_text), small, w))
            .child(caption(value, Lettering::listing(12., 600., c.ink), w));
        let facts = row().gap(px(24.)).child(fact("용량", face.map_or("-", |f| &f.size)))
            .child(fact("해상도", face.map_or("-", |f| &f.dimensions)));
        let path = path_text(path);
        let full_path = paragraph(&path, small, width - 30., w)
            .id(if source { "move-source-path" } else { "move-dest-path" });
        col().min_w_0().flex_1().items_center().p(px(14.)).gap(px(12.)).rounded(px(4.))
            .border_1().border_color(rgb(c.line)).bg(rgb(c.panel))
            .child(caption(interface::tr(title), Lettering::listing(12., 700., if source { c.accent } else { c.ink }), w))
            .child(picture.flex_none()).child(facts.flex_none()).child(title_hint(full_path, path, c))
    }

    pub(super) fn conflict_view(&self, d: &MoveDialog, w: &Window, cx: &Context<Self>) -> Div {
        let Some(row_info) = d.draft.current() else { return div() };
        let Some(current) = row_info.conflict.as_ref() else { return div() };
        let c = self.c;
        let width = (self.width - 32.).min(720.);
        let inner = width - 34.;
        let scroll = &self.keys.scroll;
        let metrics = |s: &ScrollHandle| (s.bounds().size.height, s.max_offset().y, s.offset().y);
        let measured = metrics(scroll);
        let gutter = if measured.1 > px(0.) { 10. } else { 0. };
        let card = (inner - gutter - 12.) * 0.5;
        let heading = row().w_full().py(px(14.)).flex_none().px(px(20.)).border_b_1().border_color(rgb(c.line))
            .child(caption(interface::tr("파일 이름 중복"), Lettering::listing(17., 700., c.ink), w));
        let files = row().items_stretch().w_full().gap(px(12.)).flex_none()
            .child(self.move_file_card("이동할 파일", &row_info.change.from, d.faces.as_ref().map(|v| &v[0]), true, card, w))
            .child(self.move_file_card(if current.planned { "먼저 이동할 파일" } else { "기존 파일" },
                &row_info.change.to, d.faces.as_ref().map(|v| &v[1]), false, card, w));
        let message = interface::tr("이동할 경로에 이미 같은 이름의 파일이 존재합니다. 작업을 선택하세요.");
        let body = col().w_full().min_h_0().p(px(16.)).gap(px(18.)).id("move-comparison")
            .smooth_scroll(scroll).overflow_y_scroll().on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
            .child(col().w_full().gap(px(8.)).flex_none()
                .child(paragraph(&engine::label(&row_info.change.to), Lettering::listing(16., 700., c.ink), inner - gutter, w))
                .child(paragraph(message, Lettering::listing(12., 400., c.muted), inner - gutter, w)))
            .child(files);
        let check = scroll.clone();
        let entity = cx.entity_id();
        let body = col().w_full().relative().pr(px(gutter))
            .on_children_prepainted(move |_, w, _| {
                if measured != metrics(&check) { w.on_next_frame(move |_, cx| cx.notify(entity)); }
            })
            .child(body).child(self.scroll_thumb(scroll, measured.0.into(), 77, cx));
        let check = row().group("checkbox-label").w_full().gap(px(10.)).rounded(px(4.))
            .child(native_checkbox(interface::size(15.), d.apply_all, c))
            .child(paragraph(interface::tr("이번 이동의 모든 중복 항목에 같은 작업 적용"),
                Lettering::listing(12., 400., c.ink), inner - 10. - interface::size(15.), w));
        let check = click(check, "move-all", cx, |s, _, cx| {
            if let Some(d) = &mut s.files.movement { d.apply_all = !d.apply_all; }
            cx.notify();
        });
        keyboard::checked(d.apply_all);
        let mut actions = row().items_stretch().w_full().gap(px(8.));
        for (choice, id, title, hint) in [
            (Choice::Replace, "move-overwrite", "덮어쓰기", "기존 파일을 교체합니다"),
            (Choice::Rename, "move-rename", "새 이름으로 저장", "이름에 번호를 붙여 둘 다 보관합니다"),
            (Choice::Skip, "move-skip", "건너뛰기", "이 파일은 이동하지 않습니다"),
        ] {
            let (ink, bg, edge) = match choice {
                Choice::Replace => (c.danger, mix(c.card, c.danger, 0.11), c.edge),
                Choice::Rename => (c.button, c.accent, c.accent),
                _ => (c.ink, c.soft, c.line),
            };
            let key = BarButton::Context(Menu::MoveFiles, id, 0);
            let enabled = current.allowed(choice) && (choice == Choice::Skip || d.faces.is_some());
            let hover = if enabled { self.bar_hover.amount(key) } else { 0. };
            let hint = interface::tr(hint);
            let small = Lettering::listing(11., 400., brighten(if choice == Choice::Rename { c.ink } else { c.muted }, hover));
            let lines = small.normal_lines(hint, px((inner - 16.) / 3. - 22.), None, w);
            let task = col().items_center().justify_center().min_w_0().min_h(px(66.)).flex_1()
                .p(px(10.)).gap(px(6.)).rounded(px(4.)).bg(rgb(brighten(bg, hover)))
                .border_1().border_color(rgb(brighten(edge, hover)))
                .child(caption(interface::tr(title), Lettering::listing(12., 700., brighten(ink, hover)), w))
                .child(col().items_center().flex_none().children(lines.into_iter()
                    .map(|line| shaped_caption(line, leading(small.size, 1.4)))));
            if enabled {
                let focus = (choice == Choice::Skip).then_some(&d.skip_focus);
                let action = keyboard::click_with_focus(task, id.into(), focus, cx, move |s, w, cx| s.choose_move(choice, w, cx));
                actions = actions.child(self.bar_button(action, key, cx));
            } else { actions = actions.child(task.opacity(0.45)); }
        }
        let footer = col().w_full().px(px(16.)).py(px(12.)).gap(px(16.)).flex_none().border_t_1().border_color(rgb(c.line))
            .child(check).child(actions);
        col().w(px(width)).max_h(px(self.height - 40.)).rounded(px(14.))
            .bg(rgb(c.card)).border_1().border_color(rgb(c.line)).shadow(c.floating_shadow()).occlude().overflow_hidden()
            .child(heading).child(body).child(footer)
    }
}
