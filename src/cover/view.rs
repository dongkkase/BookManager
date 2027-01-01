use super::*;

const DIM: u32 = 0xeff5fd;
const FRAME: u32 = 0xffffff38;

fn image_at(image: Picture, x: f32, y: f32, width: f32, height: f32) -> Div {
    div().absolute().left(px(x - width / 2.)).top(px(y - height / 2.)).w(px(width)).h(px(height))
        .child(img(image).size_full().object_fit(ObjectFit::Fill))
}

fn status(g: &Gallery, width: f32, w: &Window) -> Div {
    let small = width <= 600.;
    let narrow = width <= 900.;
    let size = if small { 12. } else { 14. };
    let (symbol, title) = if g.source == Origin::Library(Source::Daily) {
        ("Sparkles", "오늘의 추천")
    } else {
        ("BookOpen", "표지 확대")
    };
    let mut face = Lettering::workspace(size, 610., 0xffffff);
    face.spacing = 0.;
    let heading = shaped_caption(face.shape(interface::tr(title), w), leading(face.size, 1.45));
    row().absolute().left(px(if small { 14. } else if narrow { 20. } else { 36. }))
        .top(px(if narrow { 25. } else { 34. })).gap(px(if small { 8. } else { 12. }))
        .child(row().gap(px(8.)).child(icon(symbol, 16., 0xffffff)).child(heading))
        .child(row().border_l_1().border_color(rgba(FRAME)).pl(px(if small { 9. } else { 15. })).gap(px(8.))
            .child(label(number(g.at + 1), size, 400., 0xffffff))
            .child(label("/", size, 400., 0xffffff).opacity(0.5))
            .child(label(number(g.count), size, 400., 0xffffff)))
}

fn keys(multiple: bool, width: f32, height: f32) -> Div {
    let narrow = width <= 900.;
    let key = || center().min_w(px(23.)).h(px(22.)).px(px(5.)).rounded(px(5.))
        .border_1().border_color(rgba(FRAME));
    let next = if interface::current() == 1 { "Navigate" } else { "이동" };
    row().absolute().right(px(if narrow { 20. } else { 34. }))
        .bottom(px(if narrow { 12. } else if height <= 730. { 18. } else { 28. }))
        .gap(px(12.)).opacity(0.804)
        .when(multiple, |n| n.child(row().gap(px(8.))
            .child(row().gap(px(5.)).child(key().child(icon("ArrowLeft", 13., DIM)))
                .child(key().child(icon("ArrowRight", 13., DIM))))
            .child(label(next, 12., 400., DIM))))
        .child(row().gap(px(8.)).child(key().child(label("Esc", 12., 400., DIM)))
            .child(label("닫기", 12., 400., DIM)))
}

fn caption(g: &Gallery, lib: &Library, cache: &Cache, width: f32, height: f32, c: Colors, w: &Window) -> Div {
    let (title, author, file) = match (&g.source, g.item) {
        (Origin::Metadata { title, author }, _) => (title.clone(), author.clone(), None),
        (_, Some(Entry::Folder(i))) => (lib.folders[i].name.clone(), String::new(), None),
        (_, Some(entry)) => {
            let Some(id) = entry.book(lib) else { return div(); };
            let book = &lib.books[id];
            let (title, author) = if let Some(info) = cache.shelf_caption(id) {
                (info.title.clone(), info.writer.clone())
            } else {
                let title = if book.title.is_empty() { book.name() } else { book.title.clone() };
                (title, book.author.clone())
            };
            let file = Some(book.name()).filter(|name| name != &title);
            (title, author, file)
        }
        _ => return div(),
    };
    let small = width <= 600.;
    let narrow = width <= 900.;
    let limit = if small { width - 32. } else if narrow { width - 40. } else { (width * 0.56).min(width - 480.) };
    let offset = if narrow { 45. } else { ((height - max_height(width, height)) * 0.25 - 20.).max(16.) };
    let with_author = !author.is_empty();
    let size = if small { 12. } else { 13. };
    let gap = if small { 8. } else { 12. };
    let mut face = Lettering::workspace(if small { 16. } else { 18. }, 660., 0xffffff);
    face.spacing = -0.035;
    let title_width = face.shape(&title, w).width;
    let heading = face.aligned(title.clone(), leading(face.size, 1.45), TextAlign::Center).w(title_width);
    let parts = row().max_w(px(limit)).justify_center().gap_x(px(gap)).gap_y(px(3.))
        .when(small, |n| n.w(px(limit)).flex_wrap())
        .child(title_hint(heading.when(small, |n| n.w_full()).occlude().id(("poster-title", g.at)), title, c))
        .when(with_author, |n| n.child(title_hint(line(author.clone(), size, 400., DIM).flex_none()
            .max_w(px(limit * if small { 0.49 } else { 0.32 })).opacity(0.804).occlude()
            .id(("poster-author", g.at)), author, c)))
        .when_some(file, |n, name| n.child(title_hint(row().min_w_0().gap(px(gap)).opacity(0.804).occlude()
            .when(with_author, |n| n.child(label("·", size, 400., DIM)))
            .child(line(name.clone(), size, 400., DIM)).id(("poster-file", g.at)), name, c)));
    center().absolute().left_0().bottom(px(offset)).w_full().child(parts)
}

fn navigation(desk: &Desk, width: f32, y: f32, poster: f32, cx: &Context<Desk>) -> Div {
    let Some(g) = &desk.preview.gallery else { return div() };
    let narrow = width <= 900.;
    let small = width <= 600.;
    let arrow = arrow_size(width);
    let gap = arrow_gap(width);
    let space = (width * 0.4).min(poster / 2. + (width * 0.1).clamp(65., 155.))
        .max(poster / 2. + gap).min(width / 2. - arrow - gap);
    let mut group = div().absolute().size_full();
    for (i, (name, size, hint)) in [
        ("X", 22., "닫기 (Esc)"),
        ("ChevronLeft", 27., "이전 표지. 키보드 ← 또는 ↑로도 이동할 수 있습니다."),
        ("ChevronRight", 27., "다음 표지. 키보드 → 또는 ↓로도 이동할 수 있습니다."),
    ].into_iter().enumerate() {
        if i > 0 && g.count < 2 { break; }
        let step = if i == 1 { -1 } else { 1 };
        let enabled = g.closing.is_none() && (i == 0 || g.destination(step).is_some());
        let key = crate::shell::BarButton::Context(desk.menu, "preview-control", i);
        let over = if enabled { desk.bar_hover.amount(key) } else { 0. };
        let alpha = (87. - 31. * over).round() as u32;
        let color = mix(0x070b1a, 0xffffff, 56. * over / alpha as f32);
        let base = center().absolute().rounded_full().border_1().border_color(rgba(FRAME))
            .bg(rgba((color << 8) | alpha)).shadow(css_shadow(0x0811261a, 6., 21.))
            .child(icon(name, size, 0xffffff)).occlude();
        let node = if i == 0 {
            base.right(px(if small { 12. } else if narrow { 20. } else { 32. }))
                .top(px(if narrow { 14. } else { 24. })).size(px(if small { 38. } else { 42. }))
        } else {
            base.left(px(width * 0.5 + if i == 1 { -space - arrow } else { space }))
                .top(px(y - arrow * 0.5)).size(px(arrow))
        };
        if !enabled {
            group = group.child(node.opacity(0.35));
            continue;
        }
        let control = &g.controls[i];
        let button = keyboard::focusable_with_handle(node, ("preview-control", i), control, cx)
            .cursor_pointer().active(|n| n.bg(rgba(0xffffff4d)))
            .on_click(cx.listener(move |s, _, w, cx| {
                cx.stop_propagation();
                if i == 0 { s.close_cover(w, cx); } else { s.step_cover(step, w, cx); }
            }));
        group = group.child(explain(desk.bar_button(button, key, cx), hint, desk.c));
    }
    group
}

impl Desk {
    pub fn cover_view(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        let anchor = self.preview.anchor.get().map(|r| self.content_bounds(r));
        let Some(g) = self.preview.gallery.as_mut() else { self.menu = Menu::None; return div(); };
        let progress = g.amount(reduced);
        if progress < 1. || g.closing.is_some() { w.request_animation_frame(); }
        let (width, height) = (self.width, self.height);
        let ratio = g.image.as_ref().map(|image| {
            let (a, b) = raster::dimensions(image);
            a as f32 / b.max(1) as f32
        }).unwrap_or(1.);
        let h = display_height(width, height, ratio);
        let offset = if width <= 600. { 24. } else if width <= 900. { 15. } else { 12. };
        let (cx0, cy0) = (width / 2., height / 2. - offset);
        let (ox, oy, oh) = anchor
            .filter(|r| r.right() > px(0.) && r.bottom() > px(0.) && r.left() < px(width) && r.top() < px(height))
            .map(|r| (f32::from(r.center().x), f32::from(r.center().y),
                f32::from(r.size.height).min(f32::from(r.size.width) / ratio)))
            .unwrap_or((cx0, cy0 + 12., h * 0.94));
        let interpolate = |a: f32, b: f32| a + (b - a) * progress;
        let x = interpolate(ox, cx0);
        let y = interpolate(oy, cy0);
        let origin = point(px(x), self.titlebar + px(y));
        let local = move |position: Point<Pixels>, height: f32| {
            let offset = position - origin;
            [f32::from(offset.x) * 2. / (height * ratio), f32::from(offset.y) * 2. / height]
        };
        let tilt = !reduced && progress >= 1. && w.is_window_active() && w.is_window_hovered()
            && g.image.is_some() && g.closing.is_none();
        let input = local(w.mouse_position(), h);
        let hit = local(w.mouse_position(), h * (1. + g.zoom.position[0] * 0.02));
        let over = tilt && g.tilted.as_ref().map_or_else(
            || hit.iter().all(|p| p.abs() <= 1.), |(_, projection)| projection.contains(hit));
        let target = if over { input.map(|v| v.clamp(-1., 1.)) } else { [0., 0.] };
        g.pointer(target, over, h, self.preview.version, w, cx);
        let zoom = if tilt { g.zoom.position[0] * 0.02 } else { 0. };
        let bh = interpolate(oh, h) * (1. + zoom);
        let bw = bh * ratio;
        let mut area = div().id("cover-preview").track_focus(&g.dialog).absolute().size_full().occlude().overflow_hidden()
            .on_mouse_move(cx.listener(|_, _, _, cx| cx.notify())).on_hover(cx.listener(|_, _, _, cx| cx.notify()))
            .child(div().absolute().size_full().id("cover-backdrop")
                .child(style::backdrop(rgba(0x00000080), 10.))
                .on_click(cx.listener(|s, _, w, cx| s.close_cover(w, cx))));
        if let Some(halo) = &g.halo {
            area = area.child(image_at(halo.image.clone(), x, y, bw * 1.22 * halo.width, bh * 1.22 * halo.height).opacity(0.78));
        }
        if let Some(image) = &g.image {
            if tilt && let Some((tilted, projection)) = &g.tilted {
                let projection = *projection;
                area = area.child(image_at(tilted.clone(), x, y, bw * raster::PAD, bh * raster::PAD)
                    .occlude().id("tilted-poster")
                    .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                        if !projection.contains(local(e.position(), bh)) { s.close_cover(w, cx); }
                    })));
            } else {
                let mut layers = css_shadow(0x03071375, 36., 52.);
                layers[0].spread_radius = px(-12.);
                layers.extend(css_shadow(0x03061550, 7., 20.));
                layers[1].spread_radius = px(-3.);
                let poster = div().absolute().left(px(x - bw / 2.)).top(px(y - bh / 2.))
                    .w(px(bw)).h(px(bh)).rounded_l(px(6.)).rounded_r(px(11.)).occlude()
                    .child(gpui::canvas(|_, _, _| (), move |frame, _, w, _| {
                        let corners = gpui::Corners { top_left: px(6.), top_right: px(11.), bottom_left: px(6.), bottom_right: px(11.) };
                        paint_outer_shadows(w, frame, frame, corners, &layers);
                    }).absolute().size_full())
                    .child(div().absolute().inset(px(-1.)).rounded_l(px(7.)).rounded_r(px(12.))
                        .border_1().border_color(rgba(0xffffff2e)))
                    .child(img(self.thumbnails.fit(image.clone(), h * ratio, h, true)).size_full().object_fit(ObjectFit::Contain)
                        .rounded_l(px(6.)).rounded_r(px(11.)));
                area = area.child(poster);
            }
        } else if !g.loading {
            area = area.child(center().absolute().top(px(cy0 - 60.)).w_full().h(px(120.))
                .child(label("미리볼 수 없는 이미지입니다.", 13., 400., 0xeeeeee).occlude()));
        }
        let controls = div().absolute().size_full().opacity(g.opacity(reduced))
            .child(status(g, width, w)).child(keys(g.count > 1, width, height))
            .child(caption(g, &self.lib, &self.cover_cache, width, height, self.c, w));
        let buttons = self.controls(keyboard::Area::Options, |s| navigation(s, width, cy0, h * ratio, cx));
        let controls = controls.child(buttons);
        div().absolute().size_full().child(area.child(controls))
    }
}
