//! Both picture searches share keyboard and mouse actions. Keep only the
//! result generation and slot so an old menu can never select a new result.
use super::*;

pub(crate) struct WebPicture {
    pub guard: Arc<AtomicBool>,
    pub address: Option<String>,
    pub picture: Option<Picture>,
    pub back: bool,
}

pub(in crate::work) struct MenuState {
    guard: Arc<AtomicBool>,
    author: bool,
    index: usize,
    position: Point<Pixels>,
    cursor: usize,
}

impl WebPicture {
    fn enabled(&self, item: usize) -> bool {
        match item {
            0 | 4 => true,
            1 => self.picture.is_some(),
            2 => self.address.is_some(),
            3 => self.back,
            _ => false,
        }
    }

    fn step(&self, item: usize, previous: bool) -> usize {
        let step = if previous { 4 } else { 1 };
        (1..=5).map(|n| (item + n * step) % 5).find(|&i| self.enabled(i)).unwrap_or(0)
    }
}

fn clipboard_image(picture: &Picture) -> Option<gpui::Image> {
    let size = picture.size(0);
    let mut pixels = picture.as_bytes(0)?.to_vec();
    for channel in pixels.as_chunks_mut::<4>().0 { channel.swap(0, 2); }
    let mut bytes = Vec::new();
    use image::ImageEncoder;
    image::codecs::png::PngEncoder::new_with_quality(&mut bytes, image::codecs::png::CompressionType::Fast,
        image::codecs::png::FilterType::NoFilter).write_image(&pixels, size.width.into(), size.height.into(),
            image::ExtendedColorType::Rgba8).ok()?;
    Some(gpui::Image::from_bytes(gpui::ImageFormat::Png, bytes))
}

impl Desk {
    #[cfg(feature = "visual-checks")]
    pub(crate) fn picture_cursor(&self) -> Option<usize> {
        self.work.image_menu.as_ref().map(|state| state.cursor)
    }

    fn web_picture(&self, author: bool, index: usize, cx: &App) -> Option<WebPicture> {
        if self.saving_catalog || self.work_busy() || self.exit.active() { return None; }
        if author { self.author_web_picture(index, cx) } else { self.cover_web_picture(index, cx) }
    }

    fn open_picture(&self, cx: &App) -> Option<WebPicture> {
        let menu = self.work.image_menu.as_ref()?;
        if menu.guard.load(Ordering::Acquire) { return None; }
        self.web_picture(menu.author, menu.index, cx).filter(|item| Arc::ptr_eq(&item.guard, &menu.guard))
    }

    pub(crate) fn web_picture_context(&mut self, author: bool, index: usize, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(item) = self.web_picture(author, index, cx) else { return false; };
        self.work.image_menu = Some(MenuState { author, index, guard: item.guard, position, cursor: 0 });
        cx.notify();
        true
    }

    fn run_image_item(&mut self, row: usize, w: &mut Window, cx: &mut Context<Self>) {
        let picture = self.open_picture(cx);
        let Some(menu) = self.work.image_menu.take() else { return; };
        cx.notify();
        let Some(picture) = picture.filter(|item| item.enabled(row)) else { return; };
        match row {
            1 => {
                if let Some(image) = picture.picture.as_ref().and_then(clipboard_image) && !self.automated {
                    cx.write_to_clipboard(ClipboardItem::new_image(&image));
                }
            }
            2 => {
                if let Some(url) = picture.address && !self.automated {
                    cx.write_to_clipboard(ClipboardItem::new_string(url));
                }
            }
            _ if menu.author => self.author_picture_action(menu.index, row, w, cx),
            _ => self.cover_picture_action(menu.index, row, w, cx),
        }
    }

    pub(crate) fn web_picture_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.work.image_menu.is_none() {
            let m = e.keystroke.modifiers;
            if !e.prefer_character_input && !e.is_held && !m.alt && !m.platform && !m.control
                && ((e.keystroke.key == "f10" && m.shift) || e.keystroke.key == "contextmenu")
                && let Some((author, slot, position)) = self.keys.image_item(w)
                && self.web_picture_context(author, slot, position, cx) {
                cx.stop_propagation();
                w.prevent_default();
            }
            return;
        }
        let Some(picture) = self.open_picture(cx) else { self.work.image_menu = None; return; };
        cx.stop_propagation();
        w.prevent_default();
        let menu = self.work.image_menu.as_mut().unwrap();
        let index = menu.cursor;
        match e.keystroke.key.as_str() {
            "down" | "up" => menu.cursor = picture.step(index, e.keystroke.key == "up"),
            "home" => menu.cursor = 0,
            "end" => menu.cursor = 4,
            "enter" | "space" if !e.is_held => self.run_image_item(index, w, cx),
            "escape" | "tab" if !e.is_held => self.work.image_menu = None,
            _ => return,
        }
        cx.notify();
    }

    pub(crate) fn web_picture_menu(&mut self, cx: &Context<Self>) -> Option<Div> {
        let menu = self.work.image_menu.as_ref()?;
        let Some(picture) = self.open_picture(cx) else { self.work.image_menu = None; return None; };
        let c = self.c;
        let title = if menu.author { "프로필 사진으로 선택" } else { "표지로 선택" };
        let mut list = col().p(px(5.)).w(px(interface::size(204.).max(190.))).rounded(px(9.))
            .border_1().border_color(rgb(c.line)).bg(rgb(c.card)).shadow(c.floating_shadow()).occlude();
        for (i, name) in [title, "이미지 복사", "이미지 주소 복사", "뒤로", "새로 고침"].into_iter().enumerate() {
            if i == 3 { list = list.child(hairline(c.line).my(px(4.))); }
            let active = menu.cursor == i && picture.enabled(i);
            let cell = row().w_full().px(px(10.)).h(px(interface::row_height(28.))).rounded(px(5.))
                .when(active, |n| n.bg(rgb(c.tint)))
                .child(line(name, 12., 500., if active { c.accent } else { c.ink }));
            if !picture.enabled(i) { list = list.child(cell.opacity(0.45)); continue; }
            list = list.child(cell.id(("picture-option", i)).cursor_pointer()
                .on_mouse_move(cx.listener(move |s, _, _, cx| {
                    if let Some(v) = &mut s.work.image_menu && v.cursor != i {
                        v.cursor = i;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |s, _, w, cx| {
                    cx.stop_propagation();
                    s.run_image_item(i, w, cx);
                })));
        }
        let mut dismiss = div().absolute().inset_0().occlude();
        for button in [MouseButton::Left, MouseButton::Right] {
            dismiss = dismiss.on_mouse_down(button, cx.listener(|s, _, _, cx| {
                cx.stop_propagation();
                s.work.image_menu = None;
                cx.notify();
            }));
        }
        Some(div().absolute().inset_0().child(dismiss).child(anchored().position(menu.position)
            .snap_to_window_with_margin(self.popup_margin(8.)).child(list)))
    }
}

#[cfg(test)]
mod tests {
    use super::{WebPicture, clipboard_image};

    #[test]
    fn skips_missing_clipboard_items_and_keeps_thumbnail_channels() {
        let mut item = WebPicture { guard: Default::default(), address: None, picture: None, back: false };
        assert_eq!(item.step(0, false), 4);
        assert_eq!(item.step(4, false), 0);
        item.address = Some("https://example.com/photo.png".to_owned());
        assert_eq!(item.step(4, true), 2);
        let pixels = image::RgbaImage::from_pixel(9, 7, image::Rgba([217, 22, 78, 155]));
        let preview = crate::art::texture(pixels.clone());
        let clip = clipboard_image(&preview).unwrap();
        assert_eq!(image::load_from_memory(&clip.bytes).unwrap().to_rgba8(), pixels);
    }
}

