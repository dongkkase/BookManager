use super::*;
use crate::shell::BarButton;

pub(super) mod artwork;

pub(super) fn when(value: &str) -> String {
    interface::system_timestamp(value).unwrap_or_default()
}

fn project_tile(i: usize, compact: bool, horizontal: bool, amount: f32, c: Colors) -> Div {
    let (title, hint, paper, ink, edge, spine, back) = [
        ("빈 책", "첫 문장부터 자유롭게", 0xf7f4e9, 0x354338, 0xc4c8b7, 0xdddace, 0xd9dfd7),
        ("에세이", "프롤로그부터 에필로그까지", 0x76634f, 0xf2e6d5, 0x99836b, 0xad9680, 0xe1d9ce),
        ("가이드북", "개념과 실전을 차근차근", 0x395268, 0xf3efe6, 0x597489, 0x9bafbd, 0xd5dee4),
    ][i];
    let cover_title = interface::tr(title);
    let lettering = |s: &'static str| label(s, 10., 500., ink).font_family("Georgia")
        .line_height(px(interface::size(10.) * 1.4));
    let heading = if cover_title.is_ascii() {
        row().flex_wrap().gap_x(px(interface::size(2.5))).items_start()
            .children(cover_title.split_whitespace().map(|word| lettering(word).flex_none().whitespace_nowrap()))
    } else {
        lettering(cover_title).whitespace_normal()
    };
    let book = col().w(px(if horizontal { 52. } else { 58. })).h(px(80.))
        .bg(rgb(paper)).border_l(px(3.)).border_color(rgb(edge))
        .shadow(vec![
            BoxShadow { offset: point(px(-4.), px(0.)), blur_radius: px(0.), spread_radius: px(0.), inset: false, color: rgb(spine).into() },
            BoxShadow { offset: point(px(8.), px(12.)), blur_radius: px(18.), spread_radius: px(0.), inset: false, color: rgba(0x00000022).into() },
        ])
        .px(px(9.)).py(px(12.)).justify_between()
        .child(heading)
        .child(div().w(relative(0.8)).h(px(12.)).flex_none().border_t_1().border_b_1().border_color(rgb(mix(paper, ink, 0.5))));
    let art = center().bg(rgb(back)).overflow_hidden().min_h(px(100.)).py(px(10.)).child(book)
        .when_else(horizontal, |n| n.w(px(72.)).flex_none().rounded_l(px(9.)), |n| n.w_full().flex_1().rounded_t(px(9.)));
    let info = col().gap(px(3.)).py(px(if compact { 9. } else { 10. })).px(px(if compact { 9. } else { 12. }))
        .when_else(horizontal, |n| n.flex_1(), |n| n.w_full().flex_none())
        .child(label(title, 13., interface::list_weight(700.), c.ink).whitespace_normal())
        .child(label(hint, 11., 400., c.muted).whitespace_normal().line_height(px(interface::size(11.) * 1.6)));
    let tile = if horizontal { row() } else { col() };
    tile.flex_1().relative().top(px(-3. * amount)).rounded(px(10.)).border_1()
        .border_color(rgb(mix(c.line, c.accent, amount))).child(art).child(info)
}

impl Desk {
    pub(super) fn focus_writer_record(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.studio().records.is_empty() {
            self.studio().recent_heading.focus(w, cx);
        } else {
            self.studio_mut().active_record = i;
            self.focus_tool_without_scrolling(("writer-recovery", i).into(), w, cx);
        }
        cx.notify();
    }

    fn continue_writer(&self, record: &Record, w: &Window, cx: &Context<Self>) -> Div {
        let mut details = row().gap(px(12.)).flex_wrap();
        if !record.author.is_empty() {
            details = details.child(line(record.author.clone(), 12., 400., 0xd4e2f5));
        }
        details = details.child(label("EPUB 3", 12., 400., 0xd4e2f5));
        if record.count > 0 {
            details = details.child(label(format!("{} · {}", interface::tr("책 구성"), number(record.count)), 12., 400., 0xd4e2f5));
        }
        let key = BarButton::ToolAction("writer-continue", 0);
        let background = mix(0xffffff, 0xe6f1ff, self.bar_hover.amount(key));
        let face = Lettering::listing(12., 650., 0x18315a);
        let caption = shaped_caption(face.shape(interface::tr("편집 계속하기"), w), (face.size * 1.44).round());
        let resume = center().mt(px(21.)).rounded(px(7.)).px(px(16.)).py(px(10.)).gap(px(7.)).bg(rgb(background))
            .child(icon("ToolBookOpen", interface::size(14.), 0x18315a)).child(caption);
        let resume = click(resume, "writer-continue", cx, |s, w, cx| s.writer_resume(0, w, cx));
        let title = Lettering::listing(24., 700., 0xfcfbf5);
        let text = col().flex_1().min_w_0().items_start()
            .child(row().gap(px(12.)).flex_wrap().child(label("작업 중인 책", 12., 400., 0xd4e2f5))
                .child(label(when(&record.updated_at), 11., 400., 0xc5dbf6)))
            .child(title.ellipsis(record.title.clone(), (title.size * 1.45).round()).w_full())
            .child(details)
            .child(self.bar_button(resume, key, cx));
        let book = div().relative().w(px(137.)).h(px(186.)).flex_none()
            .when_some(self.studio().cover.image.clone(), |n, picture| {
                n.child(img(picture).absolute().left(px(-32.)).top(px(-32.)).w(px(201.)).h(px(250.)))
            });
        row().w_full().relative().flex_none().gap(px(30.)).pl(relative(0.05)).pr(relative(0.08)).py(px(32.))
            .rounded(px(15.)).overflow_hidden().mb(px(19.))
            .bg(linear_gradient(115., linear_color_stop(rgb(0x091833), 0.), linear_color_stop(rgb(0x40698a), 1.)))
            .when_some(artwork::background(), |n, image| {
                n.child(img(image).absolute().inset_0().size_full().rounded(px(15.)).object_fit(ObjectFit::Fill))
            })
            .child(text).when(self.width > 900., |n| n.child(book))
    }

    fn writer_actions(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let compact = self.width <= 1190.;
        let horizontal = self.width <= 900.;
        let single = self.width <= 590.;
        let panel = |title: &'static str| col().p(px(19.)).bg(rgb(c.card)).rounded(px(13.)).border_1().border_color(rgb(c.line))
            .child(label(title, 16., interface::list_weight(700.), c.ink).line_height(px(interface::size(16.) * 1.44)).mb(px(16.)));
        let mut templates = if single { col() } else { row().items_stretch() }.w_full().gap(px(10.)).flex_1();
        for (i, template) in ["blank", "essay", "guide"].into_iter().enumerate() {
            let key = BarButton::Template(i);
            let tile = project_tile(i, compact, horizontal, self.bar_hover.amount(key), c);
            let tile = tile.when(single, |n| n.w_full().flex_none());
            templates = templates.child(self.bar_button(click(tile, ("writer-new", i), cx,
                move |s, w, cx| s.writer_new(template, w, cx)), key, cx));
        }
        let create = panel("새 프로젝트").child(templates).when_else(horizontal, |n| n.w_full().flex_none(), |n| n.flex_1().flex_basis(relative(if compact { 1.25 / 2.25 } else { 1.4 / 2.4 })));
        let mut files = panel("가져오기 및 열기").when_else(horizontal, |n| n.w_full().flex_none(),
            |n| n.flex_1().flex_basis(relative(if compact { 1. / 2.25 } else { 1. / 2.4 })));
        for (epub, title, hint) in [
            (true, "EPUB 불러와 편집", "기존 EPUB을 편집 프로젝트로 가져옵니다. 본문과 자료를 수정한 뒤 새 EPUB으로 내보낼 수 있습니다."),
            (false, "프로젝트 열기", "저장한 .bmepub 프로젝트를 이어서 편집합니다."),
        ] {
            let key = BarButton::ToolAction("writer-open", epub as usize);
            let amount = self.bar_hover.amount(key);
            let entry = row().w_full().gap(px(14.)).px(px(15.)).py(px(12.)).rounded(px(9.)).border_1()
                .border_color(rgb(mix(c.line, c.accent, amount))).bg(rgb(mix(c.card, c.tint, amount)))
                .when_else(horizontal, |n| n.flex_none(), |n| n.flex_1().min_h_0())
                .when(!epub, |n| n.mt(px(10.)))
                .child(icon(if epub { "ReaderBookOpen" } else { "ContextFolderOpen" }, 14., c.accent))
                .child(col().flex_1().gap(px(5.)).child(label(title, 13., interface::list_weight(700.), c.ink))
                    .child(label(hint, 11., 400., c.muted).whitespace_normal().line_height(px(interface::size(11.) * 1.6))))
                .child(icon("ContextChevronRight", 13., c.ink));
            files = files.child(self.bar_button(click(entry, if epub { "writer-epub-home" } else { "writer-open" }, cx,
                move |s, w, cx| s.choose_writer_file(epub, w, cx)), key, cx));
        }
        let panels = if horizontal { col() } else { row().items_stretch() };
        panels.w_full().gap(px(18.)).flex_none().child(create).child(files)
    }

    pub(super) fn writer_home(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = self.studio();
        let header = col().flex_none().w_full().child(self.welcome_header(Self::pick_project, w, cx))
            .children(self.writer_notice(cx));
        let heading = Lettering { spacing: -0.04, ..Lettering::listing(23., 700., c.ink) };
        let title = shaped_caption(heading.shape(interface::tr("EPUB 에디터"), w), (heading.size * 1.44).round());
        let mut body = col().child(title.mb(px(6.)))
            .child(label("목차를 구성하고, 글과 이미지를 배치하고, 나만의 전자책을 완성하세요.", 13., 400., c.muted)
                .line_height(px(interface::size(13.) * 1.8)).whitespace_normal().mb(px(20.)));
        if let Some(first) = t.records.first() { body = body.child(self.continue_writer(first, w, cx)); }
        let mut recent = col().w_full().mt(px(26.)).child(label("작업 이어하기", 13., interface::list_weight(700.), c.ink)
            .id("writer-recent-heading").track_focus(&t.recent_heading).mb(px(10.))
            .when(self.keys.focus_visible(&t.recent_heading, w), |n| n.shadow(vec![
                style::outline_ring(c.accent, 4.),
                style::outline_ring(c.bg, 2.),
            ])));
        if t.missing > 0 {
            recent = recent.child(muted(interface::translated!("읽을 수 없는 복구 기록 {}개를 제외했습니다.", t.missing), c));
        }
        if t.records.is_empty() {
            recent = recent.child(welcome::recent_empty("이어할 작업이 없습니다. 새 책을 만들거나 프로젝트를 열어 보세요.", c));
        }
        let mut grid = row().w_full().gap(px(9.)).flex_wrap();
        let width = (self.width - 2. * (self.width * 0.04).clamp(22., 76.)
            - if self.welcome_scroll().max_offset().y > px(0.) { 10. } else { 0. }).min(1390.);
        let columns = ((width + 9.) / (360. + 9.)).floor().max(1.);
        for (i, record) in t.records.iter().enumerate() {
            let open = BarButton::ToolAction("writer-recovery", i);
            let copy = BarButton::ToolAction("writer-duplicate", i);
            let delete = BarButton::ToolAction("writer-remove", i);
            let highlight = |key| rgba((c.tint << 8) | (255. * self.bar_hover.amount(key)).round() as u32);
            let info = col().gap(px(4.)).flex_1().min_w_0().child(line(record.title.clone(), 12., interface::list_weight(700.), c.ink).w_full())
                .child(line(when(&record.updated_at), 10., 400., c.muted)
                    .line_height(px((interface::size(10.) * 1.5).round())).w_full());
            let entry = row().flex_1().min_w(px(200.)).gap(px(15.)).rounded(px(5.)).p(px(12.)).bg(highlight(open))
                .child(icon("DetailBook", interface::size(14.), c.ink)).child(info)
                .child(icon("ContextChevronRight", interface::size(12.), c.ink));
            let action = |title: &'static str, symbol, ink| center().min_h(px(32.)).py(px(6.)).px(px(11.)).gap(px(7.))
                .border_1().border_color(rgb(c.line)).rounded(px(7.)).child(icon(symbol, interface::size(12.), ink))
                .child(label(editor_label(title), 11., 400., ink).line_height(px((interface::size(11.) * 1.47).round())));
            let remove = if record.origin == Origin::Legacy { "숨기기" } else { "삭제" };
            grid = grid.child(row().w(px(((width + 9.) / columns - 9.).floor())).flex_wrap().flex_none().gap(px(12.))
                .px(px(14.)).py(px(7.)).rounded(px(10.)).border_1().border_color(rgb(c.line))
                .child(self.bar_button(click(entry, ("writer-recovery", i), cx, move |s, w, cx| s.writer_resume(i, w, cx)), open, cx))
                .child(row().gap(px(6.)).pr(px(8.)).flex_none().ml_auto()
                    .child(self.bar_button(click(action("복제", "ReaderCopy", c.ink).bg(highlight(copy)),
                        ("writer-duplicate", i), cx, move |s, w, cx| s.manage_writer(i, true, w, cx)), copy, cx))
                    .child(self.bar_button(click(action(remove, "ContextTrash", c.danger).bg(highlight(delete)),
                        ("writer-remove", i), cx, move |s, w, cx| {
                            s.studio_mut().active_record = i;
                            s.writer_prompt(Dialog::Remove(i), w, cx);
                        }), delete, cx))));
        }
        let local = center().w_full().pt(px(30.)).pb(px(10.)).gap(px(7.))
            .child(icon("ToolDesktop", interface::size(14.), c.muted)).child(label("내 컴퓨터에 저장되는 제작 공간", 11., 400., c.muted));
        self.welcome_page(header, body.child(self.writer_actions(cx)).child(recent.child(grid)).child(local), cx)
    }
}
