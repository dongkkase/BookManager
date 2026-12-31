//! Match the two moving tracks per column in the recommendation dialog.
//! Only the lifted cover changes its projection during a frame.
use super::*;
use crate::style::bezier;
use std::collections::HashMap;

mod artwork;
mod plane;
use artwork::{Cover, Projection, Shade};
use plane::{Plane, Slot, Tile};

const SEARCH: f32 = 2.20;
const LIFT: f32 = 1.05;
const HOLD: f32 = 0.70;
const LAND: f32 = 1.;
const EXIT: f32 = 0.16;
const COLUMNS: usize = 9;
const ROWS: usize = 6;
const NONE: &str = "추천할 다른 책이 없습니다.";
const FAILED: &str = "새로운 추천을 불러오지 못했습니다.";

pub(super) struct Motion {
    start: Instant,
    prepared: Option<Instant>,
    reduced: bool,
    samples: Vec<usize>,
    chosen: Option<usize>,
    origin: Option<Tile>,
    result: Option<(Saved, picker::Selection)>,
    message: Option<&'static str>,
    exit: Option<Instant>,
    shadow: Picture,
    tile_shade: Option<Projection>,
    book_shade: Option<Shade>,
    projected_shade: Option<Projection>,
    fallback: Option<Projection>,
    tiles: HashMap<usize, Projection>,
    requested: HashSet<usize>,
    cover: Option<(Picture, Cover)>,
    front: Option<(f32, Projection)>,
    #[cfg(feature = "visual-checks")]
    frozen: Option<f32>,
    #[cfg(feature = "visual-checks")]
    unfiltered: bool,
}

fn mix_value(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
fn fade(t: f32) -> f32 { bezier(t, [0.42, 0., 0.58, 1.]) }

fn paper(c: Colors) -> (u32, u32) {
    (mix(c.card, c.accent, 0.04), mix(c.card, c.accent, 0.14))
}

impl Motion {
    pub(super) fn new(s: &Desk, reduced: bool) -> Self {
        let n = s.lib.registered().len();
        let mut samples = Vec::with_capacity(COLUMNS * ROWS);
        if n > 0 {
            let offset = seed() as usize % n;
            let mut seen = HashSet::new();
            let candidates = (0..n.min(1024)).map(|i| (offset + i * 37) % n).chain(s.lib.suggestions.iter().copied());
            for id in candidates {
                if !seen.insert(id) || !s.cover_candidate(id) { continue; }
                samples.push(id);
                if samples.len() == COLUMNS * ROWS { break; }
            }
            if samples.is_empty() { samples.extend(s.lib.suggestions.get(s.suggestion).copied()); }
        }
        let plane = Plane::new(s.width, s.height);
        let fallback = s.placeholders.picture(false)
            .and_then(|p| Cover::new(&p, 216, Some(paper(s.c)))).and_then(|c| c.project(1.));
        Self {
            start: Instant::now(), prepared: None, reduced, samples, chosen: None, origin: None,
            result: None, message: None, exit: None, shadow: artwork::vignette(), fallback,
            tile_shade: Shade::new(plane.tile, 8., 24., 0x88).and_then(|s| s.project(1.)),
            book_shade: Shade::new(plane.center_width(), 34., 90., 0xbb), projected_shade: None,
            tiles: HashMap::new(), requested: HashSet::new(), cover: None, front: None,
            #[cfg(feature = "visual-checks")]
            frozen: None,
            #[cfg(feature = "visual-checks")]
            unfiltered: false,
        }
    }

    fn reveal(&mut self, saved: Saved, result: picker::Selection, plane: &Plane, previous: Option<usize>) {
        self.chosen = result.ids.get(result.at).copied();
        self.origin = plane.origin(self.start.elapsed().as_secs_f32() + SEARCH + 0.05, previous, seed());
        self.result = Some((saved, result));
        self.prepared = Some(Instant::now());
    }

    fn fail(&mut self, message: &'static str) {
        self.message = Some(message);
        self.exit = None;
        self.result = None;
        self.chosen = None;
    }

    fn clear(self, w: &mut Window, cx: &mut Context<Desk>) {
        for image in self.tiles.into_values().chain(self.fallback).chain(self.front.map(|p| p.1))
            .chain(self.tile_shade).chain(self.projected_shade) {
            cx.drop_image(image.image, Some(w));
        }
        cx.drop_image(self.shadow, Some(w));
    }

    fn position(&self) -> (f32, f32) {
        let delay = if self.reduced { 0.17 } else { SEARCH + 0.05 };
        let elapsed = self.start.elapsed().as_secs_f32();
        let Some(ready) = self.prepared else { return (elapsed, -delay); };
        #[cfg(feature = "visual-checks")]
        if let Some(time) = self.frozen {
            return (ready.duration_since(self.start).as_secs_f32() + time, time - delay);
        }
        (elapsed, ready.elapsed().as_secs_f32() - delay)
    }

    fn picture(&mut self, image: Picture, background: Option<(u32, u32)>, tilt: f32, w: &mut Window, cx: &mut Context<Desk>) -> Option<Projection> {
        let changed = self.cover.as_ref().is_none_or(|(old, _)| old.id != image.id);
        if changed {
            let data = Cover::new(&image, 384, background)?;
            self.cover = Some((image, data));
        }
        let angle = if tilt < 0.004 { 0. } else { tilt };
        if changed || self.front.as_ref().is_none_or(|(value, _)| *value != angle) {
            let next = self.cover.as_ref()?.1.project(angle)?;
            if let Some(layer) = self.book_shade.as_ref().and_then(|s| s.project(angle))
                && let Some(old) = self.projected_shade.replace(layer) {
                cx.drop_image(old.image, Some(w));
            }
            if let Some((_, old)) = self.front.replace((angle, next)) {
                cx.drop_image(old.image, Some(w));
            }
        }
        self.front.as_ref().map(|p| p.1.clone())
    }
}

impl Desk {
    pub(crate) fn clear_shuffle(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(motion) = self.daily.motion.take() { motion.clear(w, cx); }
    }

    pub(super) fn prepare_shuffle_result(&mut self, saved: Saved, result: picker::Selection) {
        let Some(motion) = &mut self.daily.motion else { return; };
        if result.ids.is_empty() || result.ids == self.lib.suggestions {
            self.daily.job = None;
            motion.fail(NONE);
        } else {
            motion.reveal(saved, result, &Plane::new(self.width, self.height), self.daily.last_column);
        }
    }

    pub(super) fn shuffle_failed(&mut self) {
        self.daily.ticket += 1;
        self.daily.job = None;
        if let Some(motion) = &mut self.daily.motion { motion.fail(FAILED); }
    }

    pub(super) fn finish_shuffle(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.daily.previous_book = self.lib.suggestions.get(self.suggestion).copied();
        self.daily.reveal = Visibility::new(true);
        if let Some(motion) = &mut self.daily.motion
            && !motion.reduced && self.daily.anchor.get().is_some() {
            motion.exit = Some(Instant::now());
        } else {
            self.close_daily(w, cx);
        }
    }

    pub fn shuffle_view(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.daily.job == Some(Request::Shuffle) && self.daily.motion.as_ref().is_some_and(Motion::overdue) {
            self.shuffle_failed();
        }
        let Some(mut motion) = self.daily.motion.take() else { return div(); };
        let layer = motion.draw(self, w, cx);
        self.daily.motion = Some(motion);
        self.keys.wrap_dialog(layer)
    }
}

impl Motion {
    fn overdue(&self) -> bool {
        #[cfg(feature = "visual-checks")]
        if self.frozen.is_some() { return false; }
        self.start.elapsed().as_secs() >= 15
    }

    pub(super) fn exiting(&self) -> bool { self.exit.is_some() }

    fn load_wall(&mut self, s: &mut Desk, w: &mut Window, cx: &mut Context<Desk>) {
        let ticket = s.daily.ticket;
        let generation = s.generation;
        let mut pending = Vec::with_capacity(3);
        for id in self.chosen.into_iter().chain(self.samples.iter().copied()) {
            if self.requested.contains(&id) { continue; }
            s.request_cover(id, w, cx);
            if let Some(source) = s.picture_for(id) {
                self.requested.insert(id);
                pending.push((id, source));
                if pending.len() == 3 { break; }
            }
        }
        if pending.is_empty() { return; }
        let task = cx.background_spawn(async move {
            pending.into_iter().filter_map(|(id, source)| {
                let image = Cover::new(&source, 216, None)?.project(1.)?;
                Some((id, image))
            }).collect::<Vec<_>>()
        });
        cx.spawn(async move |desk, cx| {
            let tiles = task.await;
            let _ = desk.update(cx, |s, cx| {
                if s.daily.ticket == ticket && s.generation == generation && let Some(motion) = &mut s.daily.motion {
                    motion.tiles.extend(tiles);
                    cx.notify();
                }
            });
        }).detach();
    }
}


fn button_close(s: &Desk, cx: &Context<Desk>) -> Stateful<Div> {
    let key = shell::BarButton::Dashboard("shuffle-close", 0);
    let t = s.bar_hover.amount(key);
    let mut bg = rgb(mix(0x0b111b, 0x26303e, t));
    bg.a = 0.8 + 0.2 * t;
    let dismiss = click(center().absolute().top(px(22.)).right(px(24.)).size(px(42.)).rounded_full()
        .border_1().border_color(rgba(0xffffff35)).bg(bg)
        .child(icon("ToolXmark", 17. * interface::scale(), 0xeee4d3)), "shuffle-close", cx, Desk::close_daily);
    s.bar_button(dismiss, key, cx)
}

fn heading_line(line: ShapedLine, size: f32) -> Div {
    let height = leading(size, 1.55);
    let width = line.width;
    let shade = css_shadow(0x00000025, 2., 30.);
    // At this blur radius approximate the ink with each word's shaped span.
    // Keep whitespace clear and draw the text itself at native resolution.
    div().flex_none().w(width).h(px(height)).child(canvas(|_, _, _| (), move |bounds, _, w, cx| {
        let mut start = 0;
        for word in line.text.split_inclusive(char::is_whitespace) {
            let left = line.x_for_index(start);
            let right = line.x_for_index(start + word.trim_end().len());
            if right > left {
                let origin = bounds.origin + point(left, px((height - size * 0.74) * 0.5));
                let ink = Bounds::new(origin, gpui::size(right - left, px(size * 0.74)));
                w.paint_drop_shadows(ink, Corners::default(), &shade);
            }
            start += word.len();
        }
        let _ = line.paint(bounds.origin, px(height), TextAlign::Left, None, w, cx);
    }).size_full())
}

fn message(text: Option<&'static str>, width: f32, w: &Window, cx: &Context<Desk>) -> Div {
    let size = (width * 0.032).clamp(25., 44.);
    let title = interface::tr(text.unwrap_or("오늘의 추천 목록을 새로 고르고 있습니다"));
    let label_face = Lettering { size: interface::size(13.), weight: 400., spacing: 0.06, ink: 0xe2c597 };
    let heading = Lettering { size, weight: 400., spacing: 0., ink: 0xfff5e5 };
    let mut face = font("Georgia");
    face.fallbacks = Some(FontFallbacks::from_fonts(vec!["AppleMyungjo".into(), "Batang".into(), "Yu Mincho".into()]));
    // The Japanese heading is one unbroken word in the legacy keep-all layout.
    let available = (width - 56.).max(1.);
    let limit = if title.contains(char::is_whitespace) { available.min(680.) } else { available };
    let lines = heading.wrap_with_font(title, px(limit), None, face, w);
    col().absolute().size_full().justify_center().items_center().gap(px(24.)).px(px(28.))
        .child(row().gap(px(10.)).child(icon("ToolShuffle", 14. * interface::scale(), 0xe2c597))
            .child(shaped_caption(label_face.shape(interface::tr("오늘의 추천"), w), (label_face.size * 1.44).round())))
        .child(col().items_center().flex_none().children(lines.into_iter().map(|line| heading_line(line, size))))
        .child(div().w(px(72.)).h(px(1.)).bg(rgb(0xd9bc89)))
        .when(text.is_some(), |n| n.child(click(center().mt(px(8.)).px(px(28.)).py(px(10.))
            .rounded(px(5.)).border_1().border_color(rgb(0xc7b08b)).bg(rgb(0xd9c29d))
            .child(label("닫기", 13., 400., 0x19212b)), "shuffle-dismiss", cx, Desk::close_daily)))
}

fn caption(s: &Desk, id: usize, plane: &Plane, w: &Window) -> Div {
    let small = plane.height <= 580.;
    let book = &s.lib.books[id];
    let top = plane.height * 0.5 + plane.center_width() * 0.75 + if small { 18. } else { 28. };
    let width = (plane.width * 0.8).min(650.);
    let title = Lettering { size: (plane.width * 0.02).clamp(17., 25.), weight: 500., spacing: 0., ink: 0xfff0d9 };
    let author = Lettering { size: interface::size(13.), weight: 400., spacing: 0., ink: 0xd6bd94 };
    let lines = title.wrap_lines(&book.title, px(width), Some(2), w);
    col().absolute().items_center().gap(px(if small { 4. } else { 9. }))
        .left(px((plane.width - width) / 2.)).top(px(top)).w(px(width))
        .child(label("오늘의 새로운 추천", 13., 400., 0xd6bd94))
        .child(col().flex_none().items_center().children(lines.into_iter()
            .map(|line| shaped_caption(line, leading(title.size, 1.5)))))
        .when(!book.author.is_empty(), |n| {
            let names = author.normal_lines(&book.author, px(width), None, w);
            n.child(col().flex_none().items_center().children(names.into_iter()
                .map(|line| shaped_caption(line, (author.size * 1.44).round()))))
        })
}

impl Projection {
    fn layer(&self, x: f32, y: f32, sx: f32, sy: f32) -> impl IntoElement + use<> {
        let (width, height) = (self.width * sx, self.height * sy);
        img(self.image.clone()).absolute().w(px(width)).h(px(height)).object_fit(ObjectFit::Fill)
            .left(px(x - width * 0.5)).top(px(y - height * 0.5))
    }
}

impl Motion {
    fn wall(&self, plane: &Plane, time: f32, phase: f32) -> Div {
        let opacity = if self.message.is_some() { 0.35 }
            else if self.prepared.is_none() { 0. }
            else if self.reduced { if phase >= 0. { 0.22 } else { 1. } }
            else { bezier((phase + SEARCH) / 0.45, [0., 0., 0.58, 1.]) * (1. - 0.78 * fade(phase / 0.8)) };
        let mut wall = div().absolute().size_full().opacity(opacity);
        if opacity > 0. {
            for tile in plane.tiles(if self.reduced { 0. } else { time }) {
                let Slot { column, row } = tile.slot;
                let candidate = self.origin.is_some_and(|v| v.slot == tile.slot) && self.chosen.is_some();
                if candidate && phase >= 0. { continue; }
                let index = (column * ROWS + row) % self.samples.len().max(1);
                let id = if candidate { self.chosen.as_ref() } else { self.samples.get(index) };
                if let Some(p) = id.and_then(|id| self.tiles.get(id)).or(self.fallback.as_ref()) {
                    if let Some(shade) = &self.tile_shade {
                        wall = wall.child(shade.layer(tile.x, tile.y, plane.tile, plane.tile));
                    }
                    wall = wall.child(p.layer(tile.x, tile.y, plane.tile, plane.tile));
                }
            }
        }
        let scene = div().absolute().size_full().bg(rgb(0x080e15)).child(wall)
            .child(img(self.shadow.clone()).absolute().size_full().object_fit(ObjectFit::Fill));
        #[cfg(feature = "visual-checks")]
        if self.unfiltered { return scene; }
        scene.when(opacity > 0., |n| n.child(canvas(|_, _, _| (), move |bounds, _, w, _| {
            #[cfg(target_os = "macos")]
            gpui_platform_apple::backdrop::edges(bounds, 10., w);
            #[cfg(target_os = "windows")]
            gpui_renderer_d3d11::backdrop::edges(bounds, 10., w);
        }).absolute().size_full()))
    }

    fn draw(&mut self, s: &mut Desk, w: &mut Window, cx: &mut Context<Desk>) -> Div {
        let plane = Plane::new(s.width, s.height);
        let root = div().absolute().size_full().occlude().overflow_hidden();
        self.reduced |= cx.global::<settings::Motion>().reduced(cx);
        let (time, phase) = self.position();
        let landing = phase - LIFT - HOLD;
        let target = s.daily.anchor.get();
        let leaving = self.exit.map(|exit| exit.elapsed().as_secs_f32());
        if let Some(elapsed) = leaving {
            if self.reduced || elapsed >= 0.04 + EXIT {
                let ticket = s.daily.ticket;
                cx.on_next_frame(w, move |s, w, cx| {
                    if s.menu == Menu::Redraw && s.daily.ticket == ticket { s.close_daily(w, cx); }
                });
                return root;
            }
        } else {
            self.load_wall(s, w, cx);
        }
        if !self.reduced || self.message.is_none() { w.request_animation_frame(); }
        let scene = self.wall(&plane, time, phase);
        if self.message.is_some() || phase < 0. || self.chosen.is_none() {
            return root.child(scene).child(button_close(s, cx)).child(message(self.message, s.width, w, cx));
        }
        let id = self.chosen.unwrap();
        let land = if self.reduced || target.is_none() { 0. } else { bezier(landing / LAND, [0.65, 0., 0.3, 1.]) };
        let lift = if self.reduced { 1. } else { bezier(phase / LIFT, [0.18, 0.8, 0.2, 1.]) };
        let exiting = leaving.is_some();
        let moving = !self.reduced && target.is_some() && landing >= 0.;
        let done = if self.reduced { phase >= 0.18 } else { landing >= if target.is_some() { LAND } else { 0. } };
        if done && let Some((saved, result)) = self.result.take() {
            let ticket = s.daily.ticket;
            let generation = s.generation;
            cx.on_next_frame(w, move |s, w, cx| {
                if s.accepts_daily(generation, ticket, Request::Shuffle) {
                    s.apply_daily(Request::Shuffle, saved, result, w, cx);
                }
            });
        }
        let mut overlay = root;
        if !exiting {
            overlay = overlay.child(scene.opacity(if moving { 1. - fade(landing / 0.65) } else { 1. }));
        }
        let mid = (s.width * 0.5, s.height * 0.5);
        let origin = self.origin.map_or(mid, |p| {
            s.daily.last_column = Some(p.slot.column);
            (p.x, p.y)
        });
        let (x, y, width, height) = target.map(|r| {
            (f32::from(r.center().x), f32::from(r.center().y), f32::from(r.size.width), f32::from(r.size.height))
        }).unwrap_or((mid.0, mid.1, plane.center_width(), plane.center_width() * 1.5));
        let cx_pos = mix_value(mix_value(origin.0, mid.0, lift), x, land);
        let cy_pos = mix_value(mix_value(origin.1, mid.1, lift), y, land);
        let span = mix_value(plane.tile, plane.center_width(), lift);
        let source = s.picture_for(id).map(|asset| (asset, None))
            .or_else(|| s.placeholders.picture(false).map(|asset| (asset, Some(paper(s.c)))));
        if let Some((image, paper)) = source && let Some(projection) = self.picture(image, paper, 1. - lift, w, cx) {
            let sw = mix_value(span * projection.width, width, land);
            let sh = mix_value(span * projection.height, height, land);
            if let Some(shade) = &self.projected_shade {
                overlay = overlay.child(shade.layer(cx_pos, cy_pos, sw / projection.width, sh / projection.height));
            }
            overlay = overlay.child(div().absolute().w(px(sw)).h(px(sh)).left(px(cx_pos - sw * 0.5)).top(px(cy_pos - sh * 0.5))
                .rounded(px(mix_value(6., 2., land)))
                .when(lift >= 0.996, |n| n.shadow(vec![BoxShadow::new(px(0.), px(0.), rgba(0xffffff22).into())
                    .spread_radius(px(1.))]))
                .child(img(projection.image).size_full().object_fit(ObjectFit::Fill)));
        }
        if !moving && !exiting {
            overlay = overlay.child(button_close(s, cx));
        } else if !s.exit.active() {
            // The close button disappears during landing. Escape still belongs to this dialog.
            s.keys.focus_dialog_root(w, cx);
        }
        if phase < 0.25 && !self.reduced {
            overlay = overlay.child(message(None, s.width, w, cx).opacity(1. - fade(phase / 0.25)));
        }
        let alpha = if self.reduced { 1. } else { fade((phase - LIFT) / 0.25) * (1. - fade(landing / 0.2)) };
        if alpha > 0. { overlay = overlay.child(caption(s, id, &plane, w).opacity(alpha)); }
        if let Some(elapsed) = leaving {
            overlay = overlay.opacity(1. - bezier((elapsed - 0.04) / EXIT, [0., 0., 0.58, 1.]));
        }
        overlay
    }
}

#[cfg(feature = "visual-checks")]
impl Daily {
    pub(crate) fn shuffle_captured(&self) -> bool {
        self.motion.as_ref().is_some_and(|m| m.frozen.is_some() && m.prepared.is_some())
    }

    pub(super) fn capture_shuffle(&mut self, phase: &str) {
        let motion = self.motion.as_mut().unwrap();
        motion.unfiltered = phase == "unfiltered";
        let at = match phase {
            "wall" | "unfiltered" => 1.,
            "lift" => SEARCH + 0.19,
            "book" => SEARCH + LIFT + 0.40,
            "land" => SEARCH + LIFT + HOLD + 0.48,
            "reduced" => 0.22,
            _ => unreachable!(),
        };
        motion.frozen = Some(at);
    }

    pub(crate) fn shuffle_probe(&self) -> serde_json::Value {
        let Some(motion) = &self.motion else { return serde_json::Value::Null; };
        serde_json::json!({
            "origin": motion.origin.map(|v| [v.slot.column, v.slot.row]),
            "current": motion.chosen, "static": motion.reduced, "message": motion.message,
            "book": self.saved.record.as_ref().map(|r| r.path.clone()),
        })
    }
}
