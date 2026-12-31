//! The shared catalog has no registered folders yet. An unavailable drive
//! uses the separate recovery view so a missing folder can't look like setup.
use super::*;

pub(crate) struct WelcomeArt {
    accent: u32,
    compact: bool,
    scale: f32,
    light: Picture,
    books: Option<Picture>,
}

impl WelcomeArt {
    fn new(accent: u32, compact: bool, scale: f32) -> Self {
        // The book stays the same size. Its 36px symbol scales with the UI font,
        // and the two rules below it move with the centered stack.
        let side = 36. * scale;
        let svg = include_str!("../../assets/onboarding.svg").replace("#175ac5", &format!("#{accent:06x}"))
            .replace("translate(40 56) scale(.0703125)", &format!("translate({} {}) scale({})",
                58. - side * 0.5, 74.5 - side * 0.5, side / 512.))
            .replace("M39 116h38", &format!("M39 {}h38", 100.5 + side * 0.5));
        // The 210px column keeps the book sizes but narrows the orbit and shelf by 70px.
        let svg = if compact {
            svg.replace("rx=\"125\"", "rx=\"90\"").replace("rx=\"130\"", "rx=\"95\"")
                .replace("translate(24,44)", "translate(25,44)").replace("translate(146,42)", "translate(145,42)")
        } else { svg };
        let books = leaf::epub::svg_pixels(svg.as_bytes(), 560, 500, false)
            .and_then(|bitmap| image::RgbaImage::from_raw(560, 500, bitmap)).map(art::texture);
        // The hero uses an elliptical radial gradient at the top right.
        // Stretch a small alpha ramp with the card, including on live resize.
        let light = art::texture(image::RgbaImage::from_fn(160, 80, |x, y| {
            let d = (1. - x as f32 / 159.).hypot(y as f32 / 79.);
            let alpha = (1. - d / (0.65 * std::f32::consts::SQRT_2)).max(0.);
            image::Rgba([(accent >> 16) as u8, (accent >> 8) as u8, accent as u8, (25.5 * alpha).round() as u8])
        }));
        Self { accent, compact, scale, light, books }
    }

    pub(super) fn release(self, w: &mut Window, cx: &mut Context<Desk>) {
        cx.drop_image(self.light, Some(w));
        if let Some(books) = self.books { cx.drop_image(books, Some(w)); }
    }

    fn illustration(&self) -> Div {
        let (width, scale) = if self.compact { (210., 0.85) } else { (280., 1.) };
        center().relative().flex_none().w(px(width)).h(px(250.))
            .when_some(self.books.clone(), |n, picture| n.child(img(picture).absolute()
                .w(px(280. * scale)).h(px(250. * scale)).top(px(125. * (1. - scale)))
                .right(px((width - 280.) * scale * 0.5))))
    }
}

#[derive(Clone, Copy)]
struct Layout {
    container: f32,
    width: f32,
    compact: bool,
    stack: bool,
}

impl Layout {
    fn new(available: f32, gutter: f32) -> Self {
        let container = available.max(1.);
        let padding = (container * 0.03).clamp(16., 50.);
        let width = ((container - gutter).min(1236.) - 2. * padding).clamp(1., 1180.);
        Self { container, width, compact: container <= 850., stack: container <= 650. }
    }

    fn group(self, compact_gap: f32) -> Div {
        let group = if self.stack { col() } else { row().items_start() };
        group.w_full().gap(px(if self.compact { compact_gap } else { 24. }))
    }

    fn column(self, width: f32, compact_gap: f32) -> f32 {
        let gap = if self.compact { compact_gap } else { 24. };
        if self.stack { width } else { (width - 2. * gap) / 3. }
    }

    fn item(self) -> Div {
        row().items_start().min_w_0().when(!self.stack, |n| n.flex_1()).when(self.stack, |n| n.w_full())
    }
}

// The dashboard sets the letter spacing on the container. The small
// reassurance and step captions inherit that same length in pixels.
fn text(value: &'static str, size: f32, weight: f32, color: u32, width: f32, w: &Window) -> Div {
    let size = interface::size(size);
    let style = Lettering { size, weight: interface::list_weight(weight), spacing: -0.02 * interface::size(13.) / size, ink: color };
    let lines = style.normal_lines(interface::tr(value), px(width.max(1.)), None, w);
    lettering::paragraph(lines, width, leading(size, 1.6))
}

pub(super) fn prose(value: &'static str, style: Lettering, width: f32, leading: f32, w: &Window) -> Div {
    let lines = style.keep_all_lines(interface::tr(value), px(width.max(1.)), w);
    lettering::paragraph(lines, width, style.size * leading)
}

fn steps(layout: Layout, pad: f32, c: Colors, w: &Window) -> Div {
    let gap = if layout.compact { 8. } else { 12. };
    let width = layout.column(layout.width - 2. * pad, 16.) - 32. - gap;
    let mut steps = layout.group(16.).py(px(24.)).border_t_1().border_color(rgb(c.line));
    for (i, (name, hint)) in [
        ("폴더 선택", "책을 보관한 폴더를 추가하세요."),
        ("설정 적용", "저장하면 폴더의 책을 찾아옵니다."),
        ("독서 시작", "대시보드에서 읽을 책을 만나세요."),
    ].into_iter().enumerate() {
        let number = center().size(px(32.)).rounded_full().border_1().flex_none()
            .border_color(rgb(if i == 0 { mix(c.card, c.accent, 0.4) } else { c.line }))
            .when(i == 0, |n| n.bg(rgb(mix(c.card, c.accent, 0.12))))
            .child(label(format!("0{}", i+1), 11., 450., if i == 0 { c.accent } else { c.muted }));
        steps = steps.child(layout.item().gap(px(gap)).child(number)
            .child(col().min_w_0().flex_1().gap(px(3.)).child(text(name, 13., 600., c.ink, width, w))
                .child(text(hint, 11., 450., c.muted, width, w))));
    }
    steps
}

fn features(layout: Layout, c: Colors, w: &Window) -> Div {
    let width = layout.column(layout.width, 18.) - 56.;
    let size = interface::size(12.);
    let style = Lettering { size, weight: 450., spacing: -0.02 * interface::size(13.) / size, ink: c.muted };
    let mut features = layout.group(18.);
    for (glyph, name, hint) in [
        ("ToolShuffle", "오늘의 추천", "읽지 않은 첫 권이나 단독권을 매일 최대 8권씩 만나보세요."),
        ("ToolBookOpen", "이어서 읽기", "읽던 책을 다시 찾고, 마지막 읽은 곳부터 이어가세요."),
        ("DetailCalendarDays", "나의 독서 기록", "독서 달력과 읽은 시간으로 쌓여가는 일상을 살펴보세요."),
    ] {
        features = features.child(layout.item().gap(px(14.)).py(px(4.))
            .child(center().flex_none().size(px(42.)).rounded(px(12.)).border_1().border_color(rgb(c.line))
                .bg(rgb(c.soft)).child(icon(glyph, 18. * interface::scale(), c.good)))
            .child(col().min_w_0().flex_1().gap(px(5.)).child(text(name, 13., 600., c.ink, width, w))
                .child(prose(hint, style, width, 1.7, w))));
    }
    features
}

impl Desk {
    fn setup_action(&self, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let radius = c.round(11.);
        let target = shell::BarButton::Setup;
        let base = mix(c.card, c.soft, self.bar_hover.amount(target));
        let paint = move |node: Div, strength: f32| {
            let mut shadows = shadow((c.accent << 8) | (46. * strength) as u32, 0., 9.);
            shadows.push(BoxShadow::new(px(0.), px(0.), rgba((c.accent << 8) | (89. * strength) as u32).into())
                .spread_radius(px(1.)));
            node.bg(rgb(mix(base, c.accent, 0.12 * strength))).shadow(shadows)
        };
        let glow = div().absolute().top(px(-1.)).bottom(px(-1.)).left(px(-1.)).right(px(-1.)).rounded(radius)
            .border_1().border_color(rgb(mix(c.line, c.accent, 0.45)));
        let pulse = !self.automated && self.menu == Menu::None && w.is_window_active() &&
            !cx.global::<settings::Motion>().reduced(cx);
        let highlight = if pulse {
            glow.with_animation("setup-pulse", Animation::new(Duration::from_millis(3800)).repeat().with_max_fps(24.),
                move |n,t| paint(n, 0.12 + 0.73 * bezier(1. - (t * 2. - 1.).abs(), [0.42, 0., 0.58, 1.]))).into_any_element()
        } else { paint(glow, 0.45).into_any_element() };
        let action = row().relative().flex_none().gap(px(7.)).px(px(20.)).py(px(13.)).min_h(px(46.))
            .rounded(radius).border_1().border_color(rgb(mix(c.line, c.accent, 0.45))).shadow(c.card_shadow())
            .child(highlight)
            .child(icon("ToolFolderOpen", 14. * interface::scale(), c.accent))
            .child(shaped_caption(Lettering::listing(12., 600., c.accent).shape(interface::tr("라이브러리 설정"), w),
                leading(interface::size(12.), 1.5))).child(icon("ToolAngleRight", 12. * interface::scale(), c.accent));
        self.bar_button(click(action, "welcome-action", cx, Self::library_setup), target, cx)
    }

    pub(super) fn welcome(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = self.c;
        let gutter = if self.home_scroll.max_offset().y > px(0.) { 10. } else { 0. };
        let layout = Layout::new(self.width - self.left(), gutter);
        let (pad, top, gap) = if layout.stack { (24., 28., 28.) }
            else if layout.compact { (28., 30., 32.) } else { (40., 42., 32.) };
        let title = if layout.stack { interface::size(28.) } else { (layout.container * 0.03).clamp(24., 34.) };
        let art_column = if layout.stack { 0. } else if layout.compact { 234. } else { 304. };
        let copy_width = layout.width - 2. * pad - art_column;
        let headline = Lettering { size: title, weight: interface::list_weight(600.), spacing: -0.035, ink: c.ink };
        let description = Lettering { size: interface::size(13.), weight: 450., spacing: -0.02, ink: c.muted };
        let intro = col().min_w_0().flex_1().items_start()
            .child(prose("BookManager 시작하기", Lettering { size: interface::size(11.), spacing: 0.06,
                weight: interface::list_weight(600.), ink: c.accent }, copy_width, 1.5, w).mb(px(13.)))
            .child(prose("책이 있는 폴더부터 연결해 보세요", headline, copy_width.min(520.), 1.4, w))
            .child(prose("책이 있는 폴더를 라이브러리에 추가하면 도서와 읽기 기록을 이곳에서 살펴볼 수 있습니다.",
                description, copy_width.min(460.), 1.8, w).mt(px(14.)).mb(px(26.)))
            .child(self.setup_action(w, cx))
            .child(text("원본 파일은 옮기지 않고, 폴더 위치만 등록합니다.", 11., 450., c.muted, copy_width, w).mt(px(12.)));
        let scale = interface::scale();
        if self.welcome_art.as_ref().is_some_and(|a| a.accent != c.accent || a.compact != layout.compact || a.scale != scale)
            && let Some(old) = self.welcome_art.take() { old.release(w, cx); }
        let art = self.welcome_art.get_or_insert_with(|| WelcomeArt::new(c.accent, layout.compact, scale));
        let hero = col().relative().w_full().px(px(pad)).pt(px(top)).gap(px(gap)).rounded(c.card_radius()).bg(rgb(c.card))
            .child(img(art.light.clone()).absolute().inset_0().size_full().object_fit(ObjectFit::Fill).rounded(c.card_radius()))
            .child(row().w_full().items_start().gap(px(24.)).child(intro)
                .when(!layout.stack, |n| n.child(art.illustration().self_center())))
            .child(steps(layout, pad, c, w));
        let heading = Lettering { size: interface::size(13.), weight: 500., spacing: -0.035, ink: c.muted };
        let body = col().w(px(layout.width)).flex_none().pt(px((layout.container * 0.02).clamp(16.,30.))).pb(px(32.))
            .child(lettering::title(if layout.container <= 420. { 23. } else { 28. }, c, w)
                .mb(px((layout.container * 0.0165).clamp(14.,24.))))
            .child(hero)
            .child(prose("책장이 준비되면 이곳에서", heading, layout.width, 1.4, w).mt(px(30.)).mb(px(18.)))
            .child(features(layout, c, w));
        let page = col().id("onboarding").size_full().items_center().pr(px(gutter)).overflow_y_scroll().child(body);
        self.scroll_region(page, &self.home_scroll, 0, cx).h_full()
    }
}

#[cfg(test)]
mod tests {
    use super::Layout;

    #[test]
    fn setup_breakpoints_use_the_scroll_container_before_inner_padding() {
        let full = Layout::new(1696., 0.);
        assert_eq!(full.width, 1136.);
        assert!(!full.compact);
        assert!(!Layout::new(851., 10.).compact);
        assert!(Layout::new(850., 10.).compact);
        assert!(!Layout::new(651., 10.).stack);
        assert!(Layout::new(650., 10.).stack);
        let mobile = Layout::new(614., 10.);
        assert!(mobile.stack);
        assert!((mobile.width - 567.16).abs() < 0.01);
    }
}
