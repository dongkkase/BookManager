//! A selection shows at most three other jackets and the active jacket.
//! Only the active one participates in preview and keyboard navigation.
use super::*;
use crate::shell::BarButton;
use image::{Frame, Rgba, RgbaImage};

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
            let angle = if last { 9 } else { [-9, -2, 4][slot] };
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
                let hover = BarButton::Browse("batch-preview", id);
                let t = self.bar_hover.amount(hover);
                let frame = frame.child(self.preview.anchor()).when(t > 0., |n| n.child(center().absolute().bottom(px(4.)).right(px(4.))
                    .size(px(19.)).rounded_full().bg(rgba(0x121c2cd4)).opacity(t).child(icon("ZoomIn", 13., 0xffffff))));
                let source = if matches!(entry, Entry::Folder(_)) { cover::Source::Book } else { cover::Source::Shelf };
                let frame = click(frame, "batch-preview", cx, move |s,w,cx| s.preview_cover(id, source, w, cx));
                stack = stack.child(self.bar_button(frame, hover, cx));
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
            Self::Organize => ("FileArchive", "압축 파일 구조 정리(평탄화)", "F1"),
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
                s.set_reading_progress(entries, Some(update), w, cx);
            }
        }
    }
}

impl Desk {
    fn batch_button(&self, action: Action, entry: Entry, side: bool, dense: bool, cx: &Context<Self>) -> AnyElement {
        let c = self.c;
        let (icon_name, name, shortcut) = action.caption();
        let primary = action == Action::Move;
        let available = self.lib.local && !self.pending && match action {
            Action::Read | Action::Reset => self.lib.shared.is_some() && !self.saving_catalog,
            Action::Collection => !self.saving_catalog,
            _ => true,
        };
        let key = BarButton::Browse("batch", action as usize);
        let t = self.bar_hover.amount(key);
        let color = if primary { c.button } else { mix(c.ink, c.accent, t) };
        let edge = if primary { c.accent } else { mix(c.line, c.accent, t) };
        let fill = if primary { mix(c.accent, 0, t * 0.1) } else { c.card };
        let title = div().flex_1().min_w_0().text_color(rgb(color))
            .font(interface::ui_font(if primary { 650. } else { 550. }))
            .text_size(px(interface::size(12.))).line_height(px(interface::size(17.))).child(interface::tr(name));
        let node = row().flex_1().min_w_0().min_h(px(interface::row_height(36.)))
            .py(px(5.)).px(px(if dense { 8. } else { 11. })).gap(px(if dense { 6. } else { 9. }))
            .rounded(px(7.)).border_1().border_color(rgb(edge)).bg(rgb(fill)).child(icon(icon_name, 16., color))
            .child(title)
            .when(side && !shortcut.is_empty(), |n| n.child(label(shortcut, 10., 540., c.muted).px(px(4.)).py(px(1.))
                .bg(rgb(c.panel)).rounded(px(4.)).border_1().border_color(rgb(c.line))));
        if !available { return node.opacity(0.5).into_any_element(); }
        let node = click(node, ("batch", action as usize), cx, move |s,w,cx| action.apply(entry, s, w, cx))
            .active(move |n| n.bg(rgb(if primary { mix(c.accent, 0, 0.23) } else { c.tint })));
        explain(self.bar_button(node, key, cx), name, c).into_any_element()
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
        if directories > 0 { totals.push(interface::translated!("폴더 {}개", number(directories))); }
        if files > 0 { totals.push(interface::translated!("파일 {}개 · {}", number(files), bytes(selection.file_bytes))); }
        let actions = commands(self.browser.route.reading_list(), directories > 0, selection.unsupported_covers == 0);
        let width = if side { self.detail_size } else { self.grid.width };
        let narrow = !side && width <= 850.;
        let small = !side && width < 510.;
        let low = side && self.height <= 800.;
        let horizontal = !side || self.height <= 740.;
        let inset = if narrow { 12. } else { (self.width * 0.0135).clamp(16., 25.) };
        let gap = if low || narrow { 6. } else { 8. };
        let count = if side { 1 } else if width >= 960. && matches!(actions.len(), 3 | 5..) { 3 } else { 2 };
        let cover_width = if side {
            (width - inset * 2.).min(if horizontal { 92. } else if low { 196. } else { 297. })
        } else if small { 68. } else if narrow { 90. } else { 129. };
        let covers = self.selection_covers(cover_width, side, index, w, cx);
        let summary = col().min_w_0().gap(px(5.))
            .child(label(interface::translated!("{}개 선택", number(total)), if small { 15. } else { 18. }, 710., c.ink))
            .child(div().font(interface::ui_font(500.)).text_color(rgb(c.muted)).text_size(px(interface::size(12.)))
                .line_height(px(interface::size(17.))).child(totals.join(" · ")));
        let header = if horizontal {
            row().gap(px(if low || narrow { 12. } else { 18. })).child(covers).child(summary.flex_1())
        } else {
            col().pt(px(if low { 12. } else { 30. })).gap(px(if low { 18. } else { 30. }))
                .child(center().w_full().child(covers)).child(summary)
        };
        let mut buttons = col().gap(px(gap));
        for group in actions.chunks(count) {
            let mut line = div().flex().flex_row().gap(px(gap)).min_w_0().w_full().flex_none();
            for &action in group { line = line.child(self.batch_button(action, entry, side, narrow, cx)); }
            for _ in group.len()..count { line = line.child(grow()); }
            buttons = buttons.child(line);
        }
        let content = if side || small {
            col().w_full().gap(px(if small { 9. } else if low { 13. } else { 20. }))
                .pt(px(if side && horizontal { 4. } else if side { 0. } else { 8. })).pb(px(16.))
                .child(header.flex_none()).child(buttons.flex_none())
        } else {
            let summary = if narrow { 204. } else { ((width - 2. * inset) * 0.32).max(245.) };
            row().w_full().gap(px(if narrow { 12. } else { 20. })).py(px(if narrow { 8. } else { 12. }))
                .child(header.w(px(summary)).flex_none()).child(buttons.flex_1())
        };
        let scroll = &self.detail_scroll;
        let body = col().id("selection-info").px(px(inset)).size_full().overflow_y_scroll().track_scroll(scroll)
            .on_scroll(cx.listener(|_,_,_,cx| cx.notify()))
            .when(!side, |n| n.child(div().flex_1()))
            .child(content.flex_none())
            .when(!side, |n| n.child(div().flex_1()));
        col().size_full().relative().child(body)
            .child(self.scroll_thumb(scroll, f32::from(scroll.bounds().size.height), 8, cx))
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

