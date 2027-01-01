//! A selection shows at most three other jackets and the active jacket.
//! Only the active one participates in preview and keyboard navigation.
use super::*;
use crate::shell::BarButton;
use image::{Frame, Rgba, RgbaImage};

const FRONT_ANGLE: i8 = 9;

pub(super) fn magnifier(button: Div, width: f32, ink: u32) -> Div {
    let angle = (FRONT_ANGLE as f32).to_radians();
    let (sin, cos) = angle.sin_cos();
    let dx = width * 0.5 - 13.5;
    let dy = width * 0.75 - 13.5;
    button.size(px(19.)).right(px(4. + dx * (1. - cos) + dy * sin))
        .bottom(px(4. + dy * (1. - cos) - dx * sin))
        .child(icon("ZoomIn", 13., ink).with_transformation(Transformation::rotate(radians(angle))))
}

pub(super) fn paint_selection_focus(w: &mut Window, rect: Bounds<Pixels>, ink: u32) {
    let (sin, cos) = (FRONT_ANGLE as f32).to_radians().sin_cos();
    let at = |x: f32, y: f32| rect.center() + point(px(x * cos - y * sin), px(x * sin + y * cos));
    let x = f32::from(rect.size.width) * 0.5 + 4.;
    let y = f32::from(rect.size.height) * 0.5 + 4.;
    let r = 8.;
    let mut line = PathBuilder::stroke(px(2.));
    line.move_to(at(-x + r, -y));
    line.line_to(at(x - r, -y));
    line.curve_to(at(x, -y + r), at(x, -y));
    line.line_to(at(x, y - r));
    line.curve_to(at(x - r, y), at(x, y));
    line.line_to(at(-x + r, y));
    line.curve_to(at(-x, y - r), at(-x, y));
    line.line_to(at(-x, -y + r));
    line.curve_to(at(-x + r, -y), at(-x, -y));
    line.close();
    if let Ok(path) = line.build() { w.paint_path(path, rgb(ink)); }
}

#[derive(Default)]
pub(crate) struct Samples([Option<Sample>; 4]);

struct Sample {
    key: (ImageId, i8, bool, bool, u32, u32),
    texture: Picture,
}

// The detail panel is redrawn on every hover frame. Cache only four small
// rotated textures so it never needs to transform the original covers again
// until a sample, theme, or placement changes.
fn jacket(source: &Picture, degrees: i8, large: bool, placeholder: bool, c: Colors) -> Option<Picture> {
    let pixels = source.as_bytes(0)?;
    let raw = source.size(0);
    let (sw, sh) = (u32::from(raw.width), u32::from(raw.height));
    if sw == 0 || sh == 0 { return None; }
    let width = if large { 184 } else { 88 };
    let unit = width as f32;
    let (sin, cos) = (degrees as f32).to_radians().sin_cos();
    let crop = (sw as f32).min(sh as f32 / 1.5);
    let (sx, sy) = if placeholder { (sw as f32, sh as f32) } else { (crop, crop) };
    let size = width * 2;
    let dark = mix(c.card, c.accent, 0.14);
    let light = mix(c.card, c.accent, 0.04);
    let tex = RgbaImage::from_fn(size, size, |x, y| {
        let (u, v) = ((x as f32 + 0.5) / unit - 1., (y as f32 + 0.5) / unit - 1.);
        let (a, b) = (u * cos + v * sin, v * cos - u * sin);
        let radius = if large { 0.045 } else { 0.087 };
        let dx = (a.abs() - 0.5 + radius).max(0.);
        let dy = (b.abs() - 0.75 + radius).max(0.);
        let edge = (dx * dx + dy * dy).sqrt() - radius;
        let fill = (0.5 - edge * unit).clamp(0., 1.);
        let falloff = (1. - (edge - v * 0.06).max(0.) * 4.7).max(0.);
        let shadow = (66. / 255.) * falloff * falloff;
        if fill == 0. { return Rgba([57, 21, 13, (255. * shadow) as u8]); }
        // Composite edge coverage over the shadow in straight alpha.
        let opacity = fill + shadow * (1. - fill);
        let x = ((sw as f32 * 0.5 + a * sx) as u32).min(sw - 1);
        let y = ((sh as f32 * 0.5 + b * sy) as u32).min(sh - 1);
        let off = ((y * sw + x) * 4) as usize;
        let mut alpha = f32::from(pixels[off + 3]) / 255.;
        if placeholder && b.abs() > 0.5 { alpha = 0.; }
        let bg = if placeholder { mix(light, dark, (0.5 + a * 0.34 + b * 0.44).clamp(0., 1.)) } else { c.card };
        let blend = |channel: usize| {
            let base = ((bg >> (channel * 8)) & 255) as f32;
            let color = base + (f32::from(pixels[off + channel]) - base) * alpha;
            let shade = [57., 21., 13.][channel];
            (shade + (color - shade) * (fill / opacity)).round() as u8
        };
        Rgba([blend(0), blend(1), blend(2), (255. * opacity).round() as u8])
    });
    Some(std::sync::Arc::new(RenderImage::new([Frame::new(tex)])))
}

impl Desk {
    fn selection_covers(&mut self, width: f32, side: bool, active: usize, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut samples = self.browser.selection.indices.iter().take(4)
            .filter(|&&i| i != active).take(3).copied().collect::<Vec<_>>();
        samples.push(active);
        let cover = width * if side { 0.31 } else { 0.34 };
        let step = cover - width * 0.12;
        let first = (width - cover - (samples.len() - 1) as f32 * step) * 0.5;
        let mut stack = div().relative().flex_none().w(px(width)).h(px(cover * 1.5));
        for (slot, index) in samples.into_iter().enumerate() {
            let entry = self.browser.entries[index];
            self.request_entry_covers(entry, w, cx);
            let book = self.loaded_covers(entry).first().copied();
            let art = book.and_then(|id| self.picture_for(id));
            let is_empty = art.is_none();
            let Some(pic) = art.or_else(|| self.placeholders.picture(matches!(entry, Entry::Folder(_)))) else { continue; };
            let last = index == active;
            let angle = if last { FRONT_ANGLE } else { [-9, -2, 4][slot] };
            let large = cover > 55.;
            let key = (pic.id, angle, large, is_empty, self.c.card, self.c.accent);
            let cache = &mut self.selection_art.0[slot];
            if cache.as_ref().is_none_or(|old| old.key != key) {
                if let Some(old) = cache.take() { cx.drop_image(old.texture, Some(w)); }
                *cache = jacket(&pic, angle, large, is_empty, self.c).map(|texture| Sample { key, texture });
            }
            let Some(image) = cache.as_ref() else { continue; };
            let offset = if last { 0. } else { [0., -0.07, -0.05][slot] };
            let frame = div().absolute().left(px(first + step * slot as f32)).top(px(offset * cover * 1.5))
                .w(px(cover)).h(px(cover * 1.5)).rounded(px(4.))
                .child(img(image.texture.clone()).absolute().size(px(cover * 2.))
                    .left(px(-cover * 0.5)).top(px(-cover * 0.25)));
            if last && let Some(id) = book {
                stack = stack.child(self.cover_trigger(frame, id, Some(cover), w, cx));
            } else {
                stack = stack.child(frame);
            }
        }
        stack
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action { Move, Organize, RenameInside, Metadata, Cover, Rename, Collection, Read, Reset }

fn commands(list: bool, folders: bool, supported: bool) -> Vec<Action> {
    use self::Action::*;
    let mut actions = Vec::with_capacity(6);
    if !list {
        if !folders { actions.push(Move); }
        actions.extend([Organize, RenameInside, Metadata]);
    }
    if folders || supported { actions.push(Cover); }
    if list { actions.extend([Collection, Read, Reset]); }
    else if !folders { actions.push(Rename); }
    actions
}

impl Action {
    fn caption(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Move => ("FolderOpen", "라이브러리 폴더로 파일 이동", ""),
            Self::Organize => ("FileArchive", work::Tab::Organizer.caption(), "F1"),
            Self::RenameInside => ("FilePenLine", "내부 파일명 변경", "F2"),
            Self::Metadata => ("Tags", "메타데이터 관리", "F3"),
            Self::Cover => ("BookMarked", "표지 추가 및 교체", ""),
            Self::Rename => ("Files", "이름 바꾸기", ""),
            Self::Collection => ("FolderPlus", "컬렉션에 추가", ""),
            Self::Read => ("BookCheck", "읽음으로 표시", ""),
            Self::Reset => ("RefreshCw", "읽기 진행률 초기화", ""),
        }
    }

    fn apply(self, target: Entry, s: &mut Desk, w: &mut Window, cx: &mut Context<Desk>) {
        match self {
            Self::Move => s.move_target(target, false, w, cx),
            Self::Organize => s.send_work_key(0, w, cx),
            Self::RenameInside => s.send_work_key(1, w, cx),
            Self::Metadata => s.send_work_key(2, w, cx),
            Self::Cover => s.edit_selected_covers(target, w, cx),
            Self::Rename => s.rename_target(target, true, w, cx),
            Self::Collection => s.pick_collection(target, w, cx),
            Self::Read | Self::Reset => {
                let update = if self == Self::Read { shared::Update::Read } else { shared::Update::Reset };
                let entries = catalog::Picker::selected(target, &s.browser, &s.lib);
                s.set_reading_progress(entries, update, w, cx);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct CommandLayout {
    width: f32,
    side: bool,
    padding: f32,
    gap: f32,
    minimum: f32,
    short: bool,
}

impl Desk {
    fn batch_button(&self, action: Action, entry: Entry, layout: CommandLayout, w: &Window, cx: &Context<Self>) -> AnyElement {
        let c = self.c;
        let (icon_name, name, shortcut) = action.caption();
        let primary = action == Action::Move;
        let available = self.lib.local && !self.pending && match action {
            Action::Read | Action::Reset | Action::Collection => !self.saving_catalog,
            _ => true,
        };
        let key = BarButton::Browse("batch", action as usize);
        let t = self.bar_hover.amount(key);
        let color = if primary { c.button } else { mix(c.ink, c.accent, t) };
        let edge = if primary { c.accent } else { mix(c.line, c.accent, t) };
        let fill = if primary { mix(c.accent, 0, t * 0.1) } else { c.card };
        let hotkey = (layout.side && !shortcut.is_empty()).then(|| Lettering::workspace(10., 800., c.muted)
            .shape(shortcut, w));
        let reserve = hotkey.as_ref().map_or(0., |key| f32::from(key.width) + 10. + layout.gap);
        let room = (layout.width - 2. * layout.padding - 18. - layout.gap - reserve).max(1.);
        let text = Lettering::listing(12., 700., color);
        let lines = text.wrap_lines(interface::tr(name), px(room), None, w);
        let title = div().flex_1().min_w_0().child(shaped_paragraph(lines, room, leading(text.size, 1.4)));
        let node = row().flex_1().min_w_0().min_h(px(layout.minimum))
            .py(px(if layout.short { 3. } else { 5. })).px(px(layout.padding)).gap(px(layout.gap))
            .rounded(px(7.)).border_1().border_color(rgb(edge)).bg(rgb(fill)).child(icon(icon_name, 16., color))
            .child(title)
            .when_some(hotkey, |n, key| n.child(center().flex_none().px(px(4.)).py(px(1.))
                .bg(rgb(c.panel)).rounded(px(4.)).border_1().border_color(rgb(c.line))
                .child(shaped_caption(key, leading(interface::size(10.), 1.25)))));
        if !available { return node.opacity(0.5).into_any_element(); }
        let node = click(node, ("batch", action as usize), cx, move |s, w, cx| action.apply(entry, s, w, cx));
        let tip = if action == Action::Organize { work::Tab::Organizer.full_caption() } else { name };
        title_hint(self.bar_button(node, key, cx), tip, c).into_any_element()
    }

    pub(super) fn selection_information(&mut self, side: bool, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = self.c;
        let selection = &self.browser.selection;
        let Some(index) = selection.active.filter(|i| selection.indices.contains(i))
            .or_else(|| selection.indices.last().copied()) else { return div(); };
        let entry = self.browser.entries[index];
        let total = selection.indices.len();
        let directories = selection.directories;
        let files = total - directories;
        let mut totals = Vec::new();
        if directories > 0 { totals.push(interface::directory_totals(directories)); }
        if files > 0 { totals.push(interface::translated!("파일 {}개 · {}", number(files), bytes(selection.file_bytes))); }
        let actions = commands(self.browser.route.reading_list(), directories > 0, selection.unsupported_covers == 0);
        let width = if side { self.expanded_detail_length() } else { self.grid.width };
        let narrow = !side && width <= 850.;
        let small = !side && width < 510.;
        let short = !side && (510.0..960.0).contains(&width) && self.expanded_detail_length() < 150.;
        let low = side && self.height <= 800.;
        let horizontal = if side { self.height <= 740. } else { !short };
        let inset = if short { 10. } else if narrow { 12. } else { (self.width * 0.0135).clamp(16., 25.) };
        let gap = if low || narrow || short { 6. } else { 8. };
        let columns = if side { 1 } else if width >= 960. && matches!(actions.len(), 3 | 5..) { 3 } else { 2 };
        let gutter = if self.detail_scroll.max_offset().y > px(0.) { 10. } else { 0. };
        let inner = width - 2. * inset - gutter;
        let cover_width = if side {
            inner.min(if horizontal { 92. } else if low { 196. } else { 297. })
        } else if small { 68. } else if short { 72. } else if narrow { 90. } else { 129. };
        let covers = self.selection_covers(cover_width, side, index, w, cx);

        // Use the same column widths for measuring text and laying out controls.
        let summary = if side || small { inner } else if short { inner * 0.25 }
            else if narrow { 204. } else { (inner * 0.32).max(245.) };
        let split = if short { 10. } else if narrow { 12. } else { 20. };
        let actions_width = if side || small { inner } else { inner - summary - split };
        let control = interface::size(28.);
        let layout = CommandLayout {
            width: (actions_width + gap) / columns as f32 - gap, side, short,
            padding: if short { 6. } else if narrow { 8. } else { 11. },
            gap: if short { 5. } else if narrow { 6. } else { 9. },
            minimum: if short { control } else if small { 32. } else { control.max(36.) },
        };
        let between = if narrow || low { 12. } else { 18. };
        let room = if horizontal { summary - cover_width - between } else { summary };
        let heading = Lettering { size: interface::size(if small || short { 16. } else { 18. }),
            weight: interface::list_weight(700.), ink: c.ink, spacing: -0.025 };
        let status = Lettering::workspace(12., 500., c.muted);
        let block = |face: Lettering, text: &str, step| {
            let lines = face.wrap_lines(text, px(room.max(1.)), None, w);
            col().w_full().flex_none().when(short, |n| n.items_center())
                .children(lines.into_iter().map(|line| shaped_caption(line, step)))
        };
        let title = interface::translated!("{}개 선택", number(total));
        let counts = col().min_w_0().gap(px(if short { 2. } else if small { 3. } else { 5. }))
            .child(block(heading, &title, leading(heading.size, 1.3)))
            .child(block(status, &totals.join(" · "), (status.size * 1.44).round()));
        let header = if horizontal {
            row().gap(px(between)).child(covers).child(counts.flex_1())
        } else {
            let pad = if short { 0. } else if low { 12. } else { 30. };
            let gap = if short { 7. } else if low { 18. } else { 30. };
            col().pt(px(pad)).gap(px(gap)).child(center().w_full().child(covers)).child(counts.w_full())
        };
        let mut buttons = col().gap(px(if short { 4. } else { gap }));
        for group in actions.chunks(columns) {
            let mut line = div().flex().flex_row().gap(px(gap)).min_w_0().w_full().flex_none();
            for &action in group { line = line.child(self.batch_button(action, entry, layout, w, cx)); }
            for _ in group.len()..columns { line = line.child(grow()); }
            buttons = buttons.child(line);
        }
        let content = if side || small {
            col().w_full().gap(px(if small { 9. } else if low { 13. } else { 20. }))
                .pt(px(if side && horizontal { 4. } else if side { 0. } else { 8. })).pb(px(if side { 16. } else { 8. }))
                .child(header.flex_none()).child(buttons.flex_none())
        } else {
            row().w_full().gap(px(split)).when_else(short, |n| n.pt(px(16.)).pb(px(4.)),
                |n| n.py(px(if narrow { 8. } else { 12. })))
                .child(header.w(px(summary)).flex_none()).child(buttons.flex_1())
        };
        let scroll = &self.detail_scroll;
        let body = col().id("selection-info").pl(px(inset)).pr(px(inset + gutter)).size_full().overflow_y_scroll()
            .when(!side, |n| n.child(div().flex_1()))
            .child(content.flex_none())
            .when(!side, |n| n.child(div().flex_1()));
        self.scroll_region(body, scroll, 8, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::{commands, Action::*};

    #[test]
    fn actions_depend_on_the_list_and_selected_item_kinds() {
        assert_eq!(commands(false, false, true), [Move, Organize, RenameInside, Metadata, Cover, Rename]);
        assert_eq!(commands(false, true, false), [Organize, RenameInside, Metadata, Cover]);
        assert_eq!(commands(false, false, false), [Move, Organize, RenameInside, Metadata, Rename]);
        assert_eq!(commands(true, true, true), [Cover, Collection, Read, Reset]);
        assert_eq!(commands(true, false, false), [Collection, Read, Reset]);
    }
}

