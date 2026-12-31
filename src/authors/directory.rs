//! Author groups share the virtual shelf, but have a fixed portrait size and their own navigation.
use super::*;
use crate::{Entry, number, shell::BarButton};

pub(super) fn initials(name: &str) -> String {
    let mut words = name.split_whitespace();
    let Some(first) = words.next() else { return "?".into(); };
    if let Some(last) = words.next_back() {
        first.chars().take(1).chain(last.chars().take(1)).flat_map(char::to_uppercase).collect()
    } else {
        first.chars().take(2).flat_map(char::to_uppercase).collect()
    }
}

fn tint(name: &str, c: Colors) -> u32 {
    let hue = key(name).chars().fold(0u32, |n, ch| (n * 31 + ch as u32) % 360);
    let shade = Rgba::from(hsla(hue as f32 / 360., 0.55, 0.70, 1.));
    let shade = ((shade.r * 255.) as u32) << 16 | ((shade.g * 255.) as u32) << 8 | (shade.b * 255.) as u32;
    mix(mix(c.card, c.tint, 0.754), shade, 0.072)
}

impl Desk {
    pub(crate) fn author_avatar(&self, id: usize, d: f32) -> Div {
        self.author_portrait(id, d, d, None)
    }

    pub(super) fn author_portrait(&self, id: usize, width: f32, height: f32, cx: Option<&Context<Self>>) -> Div {
        let c = self.c;
        let name = &self.lib.authors[id].0;
        let photo = self.lib.profiles.current(name).map(|p| p.photo.as_str()).unwrap_or_default();
        let image = self.portraits.cache.get(photo).and_then(Option::as_ref);
        let profile = height > width;
        let radius = if profile { px(9.) } else { px(width / 2.) };
        let mut node = center().relative().w(px(width)).h(px(height)).rounded(radius)
            .overflow_hidden().flex_none();
        if let Some(image) = image {
            return node.child(img(image.clone()).size_full().rounded(radius).object_fit(ObjectFit::Cover));
        }
        let k = key(name);
        let status = if self.portraits.loading.contains(photo) { Some(("사진 불러오는 중…", true)) }
            else if self.portraits.queue.loading(&k) { Some(("사진 찾는 중…", true)) }
            else if self.author_queued(&k) { Some(("조회 대기", false)) }
            else { None };
        let size = if !profile { width * 32. / 108. } else if width <= 80. { 30. } else if width <= 96. { 34. } else { 40. };
        node = node.bg(rgb(tint(name, c))).border_1().border_color(rgb(c.line))
            .child(label(initials(name), size, 500., c.accent).font_family("Georgia")
                .when(profile && crate::interface::size(size) * 1.85 > width, |n|
                    n.whitespace_normal().w_full().text_center().line_height(px(height * 0.49)))
                .when(cx.is_some() && status.is_some() && !profile, |n| n.mb(px(38.))));
        if let Some(cx) = cx && let Some((title, busy)) = status {
            let mut badge = center().absolute().gap(px(4.)).h(px(22.)).px(px(6.))
                .bg(rgba(if busy { 0x000000bb } else { 0x00000099 }))
                .when(profile, |n| n.bottom_0().w_full())
                .when(!profile, |n| n.bottom(px(25.)).rounded(px(5.)));
            if busy {
                let spinner = icon("SupportSpinner", 10., 0xffffff);
                badge = if self.automated || cx.global::<crate::settings::Motion>().reduced(cx) {
                    badge.child(spinner)
                } else {
                    badge.child(spinner.with_animation(("author-loading", id),
                        Animation::new(std::time::Duration::from_secs(1)).repeat().with_max_fps(24.),
                        |n, t| n.with_transformation(Transformation::rotate(radians(t * std::f32::consts::TAU)))))
                };
            }
            node = node.child(badge.child(line(title, 11., 500., 0xffffff)));
        }
        node
    }

    pub(crate) fn author_card(&self, id: usize, ix: usize, width: f32, height: f32,
        w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let (name, count) = &self.lib.authors[id];
        let key = BarButton::Browse("author-card", id);
        let hover = self.bar_hover.amount(key);
        let focused = self.browser.selection.active == Some(ix) && self.keys.focus_visible(&self.focus, w)
            || self.author_focus.index == ix && self.keys.focus_visible(&self.author_focus.shelf, w);
        let face = Lettering::listing(12., 620., c.ink);
        let lines = face.normal_lines(name, px(width - 12.), Some(2), w);
        let caption = col().items_center().flex_none()
            .children(lines.into_iter().map(|line| shaped_caption(line, leading(face.size, 1.5))));
        let d = (width - 12.).clamp(32., 108.);
        let portrait = div().relative().flex_none().size(px(d)).child(self.author_portrait(id, d, d, Some(cx)))
            .child(center().absolute().right(px(1.)).bottom(px(1.)).h(px(23.)).min_w(px(23.)).px(px(5.))
                .rounded(px(12.)).bg(rgb(c.panel))
                .child(center().absolute().inset(px(3.)).rounded(px(10.)).bg(rgb(c.accent)))
                .child(label(number(*count), 10., 600., c.button).mx(px(3.))));
        let node = card(c).relative().w(px(width)).h(px(height)).items_center().rounded(px(13.))
            .pt(px(16.)).px(px(5.)).gap(px(12.)).child(portrait).child(caption)
            .bg(rgb(mix(c.card, c.tint, hover))).border_color(rgb(mix(c.line, c.accent, hover)))
            .when(focused, |n| n.child(visible_ring(c.accent, 18., 5.)))
            .id(("author", id)).cursor_pointer()
            .on_click(cx.listener(move |s, _, w, cx| {
                cx.stop_propagation();
                if s.browser.entries.get(ix) == Some(&Entry::Author(id)) {
                    s.choose(ix, false, false, w, cx);
                    s.show_entry(Entry::Author(id), w, cx);
                }
            }));
        self.bar_button(node, key, cx)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn initials_use_first_and_last_names() {
        assert_eq!(super::initials("홍길동"), "홍길");
        assert_eq!(super::initials("Mary Ann evans"), "ME");
        assert_eq!(super::initials("éva"), "ÉV");
        assert_eq!(super::initials("  "), "?");
    }
}
