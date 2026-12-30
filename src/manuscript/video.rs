//! The editable media node is laid out with the manuscript. An explicit click
//! is required before a provider is allowed to load a player.
use super::*;
use crate::interface;

mod controls;
pub(super) use controls::Controls;
mod player;
pub(super) use player::Player;

pub(super) struct Card {
    title: String,
    url: String,
    contents: Option<Contents>,
}

struct Contents {
    caption: Vec<WrappedLine>,
    address: Vec<WrappedLine>,
    buttons: Vec<(ShapedLine, Bounds<Pixels>)>,
    step: Pixels,
    pad: Pixels,
    scale: f32,
    frame: Option<Bounds<Pixels>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hit {
    pub at: usize,
    pub open: bool,
}

fn control(open: bool, playing: bool) -> &'static str {
    let labels = if open { ["브라우저에서 열기", "Open in browser", "ブラウザーで開く"] }
        else if playing { ["재생 닫기", "Close player", "プレーヤーを閉じる"] }
        else { ["미디어 재생", "Play media", "メディアを再生"] };
    labels[interface::current()]
}

fn place_button(cursor: &mut Point<Pixels>, width: Pixels, limit: Pixels, height: Pixels, gap: Pixels) -> Bounds<Pixels> {
    let width = width.min(limit);
    if cursor.x > px(0.) && cursor.x + width > limit {
        cursor.x = px(0.);
        cursor.y += height + gap;
    }
    let rect = Bounds::new(*cursor, size(width, height));
    cursor.x += width + gap;
    rect
}

impl Card {
    pub(super) fn new(node: &crate::writer::Node) -> Option<Self> {
        if node.kind != "media" { return None; }
        let url = crate::writer::video(node.attr("url"))?;
        let mut title = node.attr("title").split_whitespace().collect::<Vec<_>>().join(" ");
        if title.is_empty() {
            title = if url.starts_with("https://vimeo.com/") { "Vimeo" } else { "YouTube" }.into();
        }
        Some(Self { title, url, contents: None })
    }

    pub(super) fn measure(&mut self, width: Pixels, em: Pixels, step: Pixels,
        editor: &Manuscript, at: usize, w: &Window) -> Pixels {
        let scale = editor.chapter_zoom() / 100.;
        let controls = editor.navigation.is_some() && !editor.locked;
        let playing = editor.video_at(at);
        let pad = (em + px(scale)).min(width * 0.25);
        let inner = (width - pad * 2.).max(px(1.));
        let gap = px(8. * scale);
        let run = |text: &str, font| TextRun { len: text.len(), font, color: rgb(0x263449).into(),
            background_color: None, underline: None, strikethrough: None };
        let mut caption_run = run(&self.title, w.text_style().font());
        if let Some(page) = &editor.page { page.family(&mut caption_run, page.style["font"].as_str().unwrap_or("sans-serif")); }
        caption_run.font.weight = gpui::FontWeight::BOLD;
        let sans = if cfg!(target_os = "macos") { gpui::font("Helvetica") } else { gpui::font("Arial") };
        let shape = |text: &str, size, font| w.text_system().shape_text(text.to_owned().into(), size,
            &[run(text, font)], Some(inner), None).unwrap_or_default().into_vec();
        let caption = shape(&self.title, em, caption_run.font);
        let address = shape(&self.url, px(12. * scale), sans.clone());
        let mut y = pad + caption.iter().map(|line| line.size(step).height).sum::<Pixels>() + gap;
        y += address.iter().map(|line| line.size(px(19.2 * scale)).height).sum::<Pixels>();
        let frame = playing.then(|| {
            y += gap;
            let rect = Bounds::new(point(pad, y), size(inner, inner * (9. / 16.)));
            y = rect.bottom();
            rect
        });
        let mut buttons = Vec::new();
        if controls {
            let font_size = interface::size(12.);
            let button_font = if interface::current() == 2 && cfg!(target_os = "macos") {
                gpui::font("Hiragino Sans")
            } else { sans };
            let height = px(((font_size * 1.44).round() + 14.).max(32.) * scale);
            let mut cursor = point(px(0.), y + px(10. * scale));
            for open in [false, true] {
                if !open && !cfg!(any(windows, target_os = "macos")) { continue; }
                let text = control(open, playing);
                let line = w.text_system().shape_line(text.into(), px(font_size * scale),
                    &[run(text, button_font.clone())], None);
                let tracking = interface::size(13.) * 0.018 * text.chars().count() as f32;
                let mut rect = place_button(&mut cursor, line.width + px((24. - tracking) * scale), inner, height, gap);
                rect.origin.x += pad;
                y = rect.bottom();
                buttons.push((line, rect));
            }
        }
        self.contents = Some(Contents { caption, address, buttons, step, pad, scale, frame });
        y + pad
    }

    pub(super) fn draw(&self, area: Bounds<Pixels>, feedback: controls::Feedback, selected: bool, w: &mut Window, cx: &mut App) {
        let Some(v) = &self.contents else { return; };
        let c = crate::style::chrome();
        let r = px(6. * v.scale);
        if selected {
            w.paint_quad(gpui::quad(area.dilate(px(5. * v.scale)), r + px(5. * v.scale), rgba(0),
                px(2. * v.scale), rgb(c.accent), Default::default()));
        }
        w.paint_quad(gpui::quad(area, r, rgb(0xf3f5f6), px(v.scale), rgb(0xaeb5b0), Default::default()));
        let mut origin = area.origin + point(v.pad, v.pad);
        w.with_content_mask(Some(gpui::ContentMask { bounds: area }), |w| {
            for (lines, step) in [(&v.caption, v.step), (&v.address, px(19.2 * v.scale))] {
                for line in lines {
                    let _ = line.paint(origin, step, TextAlign::Left, None, w, cx);
                    origin.y += line.size(step).height;
                }
                origin.y += px(8. * v.scale);
            }
            if let Some(frame) = v.frame {
                w.paint_quad(fill(Bounds::new(area.origin + frame.origin, frame.size), rgb(0x101214)));
            }
            for (i, (line, button)) in v.buttons.iter().enumerate() {
                let rect = Bounds::new(area.origin + button.origin, button.size);
                let open = i + 1 == v.buttons.len();
                let bg = crate::style::mix(0xf3f5f6, c.tint, feedback.hover[usize::from(open)]);
                if feedback.focus == Some(open) {
                    w.paint_quad(gpui::quad(rect.dilate(px(3. * v.scale)), px(10. * v.scale), rgba(0),
                        px(2. * v.scale), rgb(c.accent), Default::default()));
                }
                w.paint_quad(gpui::quad(rect, px(7. * v.scale), rgb(bg),
                    px(v.scale), rgb(c.line), Default::default()));
                let x = (rect.size.width - line.width).max(px(0.)) * 0.5;
                w.with_content_mask(Some(gpui::ContentMask { bounds: rect }), |w| {
                    let _ = line.paint(rect.origin + point(x, px(0.)), rect.size.height, TextAlign::Left, None, w, cx);
                });
            }
        });
    }
}

impl Layout {
    pub(super) fn selected_movie(&self, range: &Range<usize>) -> Option<&layout::Part> {
        self.parts.iter().find(|part| part.start == range.start && part.end == range.end
            && part.object.as_ref().is_some_and(|o| o.movie.is_some()))
    }

    fn movies(&self) -> impl Iterator<Item = (Range<usize>, Bounds<Pixels>, &Contents)> {
        self.parts.iter().filter_map(|part| {
            let o = part.object.as_ref()?;
            let v = o.movie.as_ref()?.contents.as_ref()?;
            let area = Bounds::new(point(self.left + part.dx, part.top), size(o.width, o.height));
            Some((part.start..part.end, area, v))
        })
    }
}

impl Manuscript {
    pub(super) fn clip_control(&self, p: Point<Pixels>) -> Option<Hit> {
        if self.navigation.is_none() || self.locked || !self.layout.bounds.contains(&p) { return None; }
        self.layout.movies().find_map(|(range, area, v)| {
            let rel = p - area.origin;
            let i = v.buttons.iter().position(|(_, rect)| rect.contains(&rel))?;
            Some(Hit { at: range.start, open: i + 1 == v.buttons.len() })
        })
    }

    pub(super) fn select_movie(&mut self, p: Point<Pixels>, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.navigation.is_none() || self.locked { return false; }
        let hit = self.layout.movies().find(|(_, area, _)| area.contains(&p)).map(|(range, _, _)| range);
        let Some(range) = hit else { return false; };
        if self.start_move(p, range.start, false, w, cx) { return true; }
        self.doc.select(range.start, range.end);
        self.moved(false, w, cx);
        self.jump = Jump::None;
        true
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn check_video_click(&mut self, play: bool, w: &mut Window, cx: &mut Context<Self>) {
        let position = self.layout.movies().find_map(|(_, area, v)| {
            let spot = if play { area.origin + v.buttons.first()?.1.center() }
                else { area.origin + point(v.pad, v.pad) };
            self.layout.bounds.contains(&spot).then_some(spot)
        }).expect("media card visible");
        self.press(&MouseDownEvent { position, button: MouseButton::Left, click_count: 1, ..Default::default() }, w, cx);
        self.release(&MouseUpEvent { position, button: MouseButton::Left, click_count: 1, ..Default::default() }, w, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_controls_wrap_inside_the_manuscript_column() {
        for width in [63., 130., 200., 240., 360., 500.] {
            let mut cursor = point(px(0.), px(71.));
            let mut next = |w| place_button(&mut cursor, px(w), px(width), px(32.), px(8.));
            let first = next(78.);
            let second = next(108.);
            assert!(first.right() <= px(width) && second.right() <= px(width));
            assert!(first.right() < second.left() || first.bottom() < second.top());
            assert_eq!(second.top() == first.top(), width >= 194.);
        }
    }

    #[test]
    fn media_title_and_address_have_separate_lines() {
        let node = crate::writer::Node::leaf("media", serde_json::json!({"url":"https://youtu.be/abcdefghijk?t=1h5s","title":"가을\n숲"}));
        let card = Card::new(&node).unwrap();
        assert_eq!(card.title, "가을 숲");
        assert_eq!(card.url, "https://www.youtube.com/watch?v=abcdefghijk&t=3605");
        let other = crate::writer::Node::leaf("media", serde_json::json!({"url":"https://vimeo.com/123456"}));
        assert_eq!(Card::new(&other).unwrap().title, "Vimeo");
    }
}
