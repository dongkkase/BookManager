//! One trusted SVG composition per card state. Use only the packaged artwork,
//! captions and counts. No filenames, paths or third-party SVG enter this tree.
use super::*;
use resvg::usvg;
use std::{fmt::Write, sync::OnceLock};

const ART: [&str; 3] = [
    include_str!("../../../../backup/legacy2/src/images/drop/organizer.svg"),
    include_str!("../../../../backup/legacy2/src/images/drop/renamer.svg"),
    include_str!("../../../../backup/legacy2/src/images/drop/meta.svg"),
];
const TONES: [u32; 3] = [0x2764d0, 0x7346d0, 0x058975];
const PAD: f32 = 50.;

fn fonts(japanese: bool) -> Arc<fontdb::Database> {
    static FONTS: [OnceLock<Arc<fontdb::Database>>; 2] = [const { OnceLock::new() }; 2];
    FONTS[usize::from(japanese)].get_or_init(|| {
        let mut db = fontdb::Database::new();
        for bytes in [
            include_bytes!("../../../../backup/legacy2/src/fonts/NotoSansKR-Regular.ttf").as_slice(),
            include_bytes!("../../../../assets/Reader500.ttf").as_slice(),
            include_bytes!("../../../../assets/Reader700.ttf").as_slice(),
            include_bytes!("../../../../assets/reader-fonts/Jua-Regular.ttf").as_slice(),
            include_bytes!("../../../../assets/reader-fonts/NanumGothic-Regular.ttf").as_slice(),
            include_bytes!("../../../../assets/reader-fonts/NanumGothicCoding-Regular.ttf").as_slice(),
        ] {
            db.load_font_source(fontdb::Source::Binary(Arc::new(bytes)));
        }
        // Noto Sans KR omits several Japanese forms, including 内, 変 and 対.
        // Resolve just the installed fallback instead of scanning all system fonts.
        if japanese {
            #[cfg(target_os = "macos")]
            let _ = db.load_font_file("/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc");
            #[cfg(windows)]
            if let Some(root) = std::env::var_os("SystemRoot") {
                let directory = PathBuf::from(root).join("Fonts");
                for file in ["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc", "msyh.ttc"] {
                    if db.load_font_file(directory.join(file)).is_ok() { break; }
                }
            }
        }
        Arc::new(db)
    }).clone()
}

fn caption(svg: &mut String, family: &str, lines: &[ShapedLine], mut y: f32, font: Lettering, height: f32) {
    let (size, ink, spacing) = (font.size, font.ink, font.spacing * font.size);
    for line in lines {
        let baseline = y + height * 0.5 + size * 0.41;
        let stroke = if font.weight >= 600. { 0.16 } else { 0.08 };
        let text = line.text.replace('&', "&amp;").replace('<', "&lt;");
        let _ = write!(svg, r##"<text y="{baseline}" text-anchor="middle" font-family="{family}" font-size="{size}" letter-spacing="{spacing}" fill="#{ink:06x}" stroke="#{ink:06x}" stroke-width="{stroke}">{text}</text>"##);
        y += height;
    }
}

pub(super) fn raster(i: usize, active: bool, status: &str, skin: &Skin, w: &Window, cx: &App) -> Option<Pixmap> {
    let (width, height) = (skin.width, skin.height);
    let [line, ink, muted, accent, card] = skin.palette;
    let tone = TONES[i];
    let disabled = skin.counts[i] == 0;
    let border = mix(line, tone, 0.35);
    let edge = mix(tone, 0xffffff, 0.16);
    let family = match skin.font.as_str() {
        "NanumGothic" => "NanumGothic",
        "NanumGothicCoding" => "NanumGothicCoding",
        "Jua" => "Jua",
        _ => "Noto Sans KR",
    };
    let content = width - 20.;
    let inner = height - 26.;
    let (sw, sh) = (width + PAD * 2., height + PAD * 2.);
    let cx_card = width * 0.5;
    let key_size = interface::size(11.);
    let mut title = Lettering::workspace(13., 700., ink);
    let mut detail = Lettering::listing(11., if active { 720. } else { 540. }, if active { accent } else { muted });
    title.size = title.size.clamp(12., 16.);
    detail.size = detail.size.clamp(11., 14.);
    title.spacing = -0.018 * interface::size(13.) / title.size;
    detail.spacing = -0.018 * interface::size(13.) / detail.size;
    let titles = title.normal_lines(interface::tr(TARGETS[i].caption()), px(content), None, w);
    let states = detail.normal_lines(status, px(content), None, w);
    let line_height = leading(title.size, 1.35);
    let state_height = (detail.size * 1.45).round();
    let captions = line_height * titles.len() as f32 + state_height * states.len() as f32 + 10.;
    let art_height = (inner - captions).clamp(0., inner * 0.61).min(content * 0.55 * 96. / 108.);
    let y = 2. + (height - art_height - captions) * 0.5;
    let icon = cx.asset_source().load(if disabled { "X" } else { "Download" }).ok()??;
    let icon = std::str::from_utf8(&icon).ok()?.replace(r#"width="36" height="36""#, r#"width="14" height="14""#)
        .replace("black", &format!("#{muted:06x}"));
    let key = i + 1;
    let (blur, drop, shade, alpha, spread) = if active {
        (22., 15., 0x0b1c41, 0.42, 8.)
    } else {
        (14.5, 14., 0x132041, 0.28, 6.)
    };
    let mut svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{sw}" height="{sh}">
        <defs>
            <radialGradient id="wash" cx="50%" cy="0%" r="85%" gradientTransform="scale(1 1.059)">
                <stop stop-color="#{tone:06x}" stop-opacity=".24"/><stop offset="1" stop-color="#{tone:06x}" stop-opacity="0"/>
            </radialGradient>
            <filter id="shadow" x="-50%" y="-60%" width="200%" height="220%"><feGaussianBlur stdDeviation="{blur}"/></filter>
            <filter id="small" x="-40%" y="-40%" width="180%" height="200%"><feGaussianBlur stdDeviation="2.5"/></filter>
            <filter id="art" x="-50%" y="-50%" width="200%" height="200%"><feDropShadow dx="0" dy="6" stdDeviation="6" flood-color="#0d2549" flood-opacity=".14"/></filter>
            <rect id="base" x=".5" y=".5" rx="17.5" width="{}" height="{}"/>
        </defs>
        <g transform="translate({PAD} {PAD})">
        <rect x="{spread}" y="{}" rx="13" width="{}" height="{}" fill="#{shade:06x}" fill-opacity="{alpha}" filter="url(#shadow)"/>"##,
        width - 1., height - 1., spread + drop, width - spread * 2., height - spread * 2.);
    if active {
        write!(svg, r##"<use href="#base" fill="none" stroke="#{edge:06x}" stroke-width="7"/>"##).ok()?;
    } else {
        svg.push_str(r##"<use href="#base" y="2" fill="#132041" fill-opacity=".08" filter="url(#small)"/>"##);
    }
    write!(svg, r##"<use href="#base" fill="#{card:06x}"/><use href="#base" fill="url(#wash)" stroke="#{border:06x}"/>
        <text x="13" y="{}" font-family="BM Reader 700" font-size="{key_size}" fill="#{muted:06x}" stroke="#{muted:06x}" stroke-width=".44">F{key}</text>
        <g transform="translate({} 13)">{icon}</g>
        <g transform="translate({cx_card} 0)">"##, 12.5 + key_size * 0.9, width - 27.).ok()?;
    if art_height > 0. {
        let scale = art_height / 96.;
        let drawing = ART[i].split_once('>')?.1.trim_end().strip_suffix("</svg>")?;
        write!(svg, r##"<g filter="url(#art)"><g transform="translate({} {y}) scale({scale})">{drawing}</g></g>"##, -54. * scale).ok()?;
    }
    let top = y + art_height + 5.5;
    caption(&mut svg, family, &titles, top, title, line_height);
    let strong = if active && family == "Noto Sans KR" { "BM Reader 500" } else { family };
    caption(&mut svg, strong, &states, top + titles.len() as f32 * line_height + 5., detail, state_height);
    svg.push_str("</g></g></svg>");
    let options = usvg::Options { font_family: "Noto Sans KR".to_owned(), fontdb: fonts(skin.language == 2), ..Default::default() };
    let tree = usvg::Tree::from_str(&svg, &options).ok()?;
    let density = skin.scale;
    let mut frame = Pixmap::new((sw * density).round() as u32, (sh * density).round() as u32)?;
    resvg::render(&tree, Transform::from_scale(density, density), &mut frame.as_mut());
    if disabled {
        for p in frame.data_mut().as_chunks_mut::<4>().0 {
            let gray = (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32).round() as u8;
            p[..3].fill(gray);
        }
    }
    Some(frame)
}
