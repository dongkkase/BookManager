//! The recent manuscript has a fixed-size book and a fluid backdrop.
//! Keep both textures out of the per-frame layout path.
use crate::{art::{self, Picture}, interface, style::Lettering};
use gpui::{App, Window, px};
use image::RgbaImage;
use resvg::usvg;
use std::{fmt::Write, sync::OnceLock};

const BACKGROUND: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="1180" height="250">
    <defs>
        <linearGradient id="base" x1="0" y1="0" x2="1" y2=".46" gradientTransform="matrix(.9 0 0 1.96 .05 .05)">
            <stop stop-color="#091833"/><stop offset=".8" stop-color="#1a3c6d"/><stop offset="1" stop-color="#405983"/>
        </linearGradient>
        <radialGradient id="light" cx=".8" cy="1.2" r="1.1314" gradientTransform="translate(0 -.6) scale(1 1.5)">
            <stop stop-color="#f4c298"/><stop offset=".33" stop-color="#40698a"/>
            <stop offset=".66" stop-color="#40698a" stop-opacity="0"/>
        </radialGradient>
    </defs>
    <rect width="1180" height="250" fill="url(#base)"/>
    <rect width="1180" height="250" fill="url(#light)"/>
    <g fill="none">
        <g transform="translate(1003 554)">
            <circle r="574" stroke="#bedff3" stroke-opacity=".051" stroke-width="80"/>
            <circle r="509" stroke="#bedff3" stroke-opacity=".122" stroke-width="50"/>
            <circle r="484" stroke="#c6e4ff" stroke-opacity=".251"/>
        </g>
        <g transform="translate(932 -2)">
            <circle r="331" stroke="#bedff3" stroke-opacity=".039" stroke-width="95"/>
            <circle r="283" stroke="#c6e4ff" stroke-opacity=".251"/>
        </g>
    </g>
</svg>"##;

pub(super) fn background() -> Option<Picture> {
    static IMAGE: OnceLock<Option<Picture>> = OnceLock::new();
    IMAGE.get_or_init(|| {
        let data = leaf::epub::svg_pixels(BACKGROUND.as_bytes(), 1180, 250, false)?;
        Some(art::texture(RgbaImage::from_raw(1180, 250, data)?))
    }).clone()
}

#[derive(Default)]
pub(in crate::work::tools::writer) struct Cover {
    title: String,
    author: String,
    language: usize,
    scale: f32,
    pub(super) image: Option<Picture>,
}

impl Cover {
    pub(in crate::work::tools::writer) fn clear(&mut self, w: &mut Window, cx: &mut App) {
        if let Some(pic) = self.image.take() { cx.drop_image(pic, Some(w)); }
    }

    pub(in crate::work::tools::writer) fn update(&mut self, title: &str, author: &str, w: &mut Window, cx: &mut App) {
        let scale = interface::scale();
        let language = interface::current();
        if self.image.is_some() && self.title == title && self.author == author &&
            self.scale == scale && self.language == language { return; }
        self.clear(w, cx);
        let heading = Lettering::listing(18., 700., 0xfcfbf5);
        let byline = Lettering::listing(10., 400., 0xfcfbf5);
        let mut lines = String::new();
        for (index, line) in heading.wrap_lines(&title.chars().take(256).collect::<String>(), px(97.), Some(3), w).iter().enumerate() {
            let y = 24. + heading.size * (1.14 + index as f32 * 1.5);
            let _ = write!(lines, r#"<text x="24" y="{y}">{}</text>"#, escaped(&line.text));
        }
        let text = byline.truncate(&author.chars().take(256).collect::<String>(), px(97.), w);
        self.image = render(&lines, heading.size, &escaped(&text.text), byline.size, language == 2);
        self.title = title.to_owned();
        self.author = author.to_owned();
        self.scale = scale;
        self.language = language;
    }
}

fn escaped(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect::<String>()
        .replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn render(lines: &str, heading: f32, author: &str, byline: f32, japanese: bool) -> Option<Picture> {
    let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="201" height="250" viewBox="-32 -32 201 250">
        <defs>
            <linearGradient id="jacket" x1="0" y1="0" x2=".58" y2="1">
                <stop stop-color="#0c1b35"/><stop offset=".75" stop-color="#235481"/><stop offset="1" stop-color="#6092b5"/>
            </linearGradient>
            <filter id="blur" x="-30%" y="-20%" width="160%" height="150%"><feGaussianBlur stdDeviation="9"/></filter>
            <clipPath id="area"><rect x="24" y="24" width="97" height="58"/></clipPath>
        </defs>
        <g transform="translate(68.5 93) scale(.978 1) rotate(5) translate(-68.5 -93)">
            <rect x="10" y="12" width="137" height="186" rx="5" fill="#111c39" opacity=".44" filter="url(#blur)"/>
            <rect x="9" y="4" width="137" height="186" rx="5" fill="#243658"/>
            <rect x="6" y="3" width="137" height="186" rx="5" fill="#d4ceb9"/>
            <rect x="3" y="2" width="137" height="186" rx="5" fill="#ebeae2"/>
            <rect width="137" height="186" rx="4" fill="url(#jacket)"/>
            <rect width="6" height="186" fill="#0a213b" opacity=".44"/>
            <path stroke="#cde4ec" opacity=".15" d="M10 0V186"/><path stroke="black" opacity=".2" d="M11 0V186"/>
            <circle cx="75.4" cy="128.3" r="16.8" fill="#eff2e2"/>
            <g fill="#fcfbf5" font-family="Noto Sans KR">
                <g clip-path="url(#area)" font-size="{heading}" font-weight="700">{lines}</g>
                <text x="24" y="164" font-size="{byline}">{author}</text>
            </g>
        </g>
    </svg>"##);
    let mut options = usvg::Options { fontdb: art::caption_fonts(japanese), ..Default::default() };
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    options.image_href_resolver.resolve_data = Box::new(|_, _, _| None);
    let tree = usvg::Tree::from_str(&svg, &options).ok()?;
    let mut pixels = tiny_skia::Pixmap::new(402, 500)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(2., 2.), &mut pixels.as_mut());
    Some(art::texture(RgbaImage::from_raw(402, 500, pixels.take_demultiplied())?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_cover_accepts_text_and_reuses_the_backdrop() {
        let bg = background().unwrap();
        assert!(std::sync::Arc::ptr_eq(&bg, &background().unwrap()));
        let title = escaped("별\u{0} & <책></text>");
        assert_eq!(title, "별 &amp; &lt;책&gt;&lt;/text&gt;");
        let lines = format!(r#"<text x="24" y="44">{title}</text>"#);
        assert!(render(&lines, 18., &escaped("작가 & <A>"), 10., false).is_some());
    }
}
