//! Folder and file artwork for items with no cover. All rows and the details
//! pane share two placeholder textures. Only visible stacks keep rear layers.
use super::*;
use std::cell::OnceCell;

#[derive(Default)]
pub(crate) struct Cache {
    pub(super) layers: stack::Layers,
    theme: (u32, bool),
    icons: [OnceCell<Option<Picture>>; 2],
}

impl Cache {
    pub(crate) fn begin(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        self.layers.begin(w, cx);
    }

    pub(crate) fn update(&mut self, c: Colors, w: &mut Window, cx: &mut App) {
        let theme = (c.accent, c.dark);
        if theme != self.theme {
            self.clear(w, cx);
            self.theme = theme;
        }
    }

    pub(crate) fn clear(&mut self, w: &mut Window, cx: &mut App) {
        for slot in &mut self.icons {
            if let Some(Some(image)) = slot.take() {
                cx.drop_image(image, Some(w));
            }
        }
    }

    pub(crate) fn picture(&self, directory: bool) -> Option<Picture> {
        self.icons[usize::from(directory)].get_or_init(|| {
            let data = raster(self.theme.0, self.theme.1, directory)?;
            Some(art::texture(image::RgbaImage::from_raw(SIDE, SIDE, data)?))
        }).clone()
    }
}

const SIDE: u32 = 320;

// Same paths and theme colors as CoverArtwork.jsx and global.css. The card
// surface is drawn separately so the icon stays square at every aspect ratio.
fn raster(accent: u32, dark: bool, directory: bool) -> Option<Vec<u8>> {
    let (shadow, opacity) = if dark { (0, 0.22) } else { (0x10213d, 0.09) };
    let (light, shade, edge, leaf, paper) = match (directory, dark) {
        (true, false) => (0xffdf97, 0xedb24d, 0xc88a30, 0xf7ebcf, 0xfffef9),
        (true, true) => (0xe2b364, 0xb77b2e, 0x936124, 0xcdb995, 0xf3e9d5),
        (false, false) => (mix(0xffffff, accent, 0.69), mix(0x1a2746, accent, 0.82),
            mix(0x101d35, accent, 0.63), 0xd8e2ef, 0xfffef9),
        (false, true) => (mix(0x1a2746, accent, 0.83), mix(0x1a2746, accent, 0.47),
            mix(0x101d35, accent, 0.63), 0xacbcd1, 0xe0e9f3),
    };
    let shapes = if directory {
        format!(r##"
    <path fill="#{shadow:06x}" opacity="{opacity}" d="M35 132h130v13q0 10-10 10H45q-10 0-10-10z" />
    <path fill="#{edge:06x}" d="M33 64q0-10 10-10h33q5 0 9 4l9 10h63q10 0 10 10v62q0 10-10 10H43q-10 0-10-10z" />
    <rect x="46" y="69" width="107" height="66" rx="5" fill="#{leaf:06x}" transform="rotate(-6 46 69)" />
    <rect x="43" y="72" width="114" height="60" rx="5" fill="#{paper:06x}" />
    <path fill="#{edge:06x}" opacity=".22" d="M51 78h97v3H51z" />
    <path fill="url(#face)" stroke="#{edge:06x}" stroke-width="1.5" d="M29 94q-1-9 8-9h126q9 0 8 9l-6 48q-1 9-10 9H45q-9 0-10-9z" />
    <path fill="#{accent:06x}" d="M133 82h14v29l-7-5-7 5z" />
    <path fill="#{paper:06x}" opacity=".9" d="M49 125h33a2 2 0 0 1 0 4H49a2 2 0 0 1 0-4m0 8h19a2 2 0 0 1 0 4H49a2 2 0 0 1 0-4" />"##)
    } else {
        format!(r##"
    <rect x="54" y="49" width="95" height="120" rx="9" fill="#{shadow:06x}" opacity="{opacity}" />
    <path fill="#{edge:06x}" d="M51 65h99v94q0 5-5 5H65q-14 0-14-13z" />
    <path fill="#{paper:06x}" d="M65 141h80v18H65a9 9 0 0 1 0-18" />
    <path stroke="#{leaf:06x}" stroke-width="2" d="M63 153h81" />
    <path fill="url(#face)" stroke="#{edge:06x}" stroke-width="1.5" d="M51 151V54q0-14 14-14h79q6 0 6 6v94q0 4-5 4H65q-10 0-14 7Z" />
    <path stroke="#{edge:06x}" stroke-opacity=".42" stroke-width="2" d="M67 41v102" />
    <path fill="#efb752" d="M121 39h15v40l-7.5-6-7.5 6z" />
    <path fill="#{paper:06x}" d="M91 87q9-1 16 5v21q-8-6-16-5zm35 0q-9-1-16 5v21q8-6 16-5z" />"##)
    };
    let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200">
    <defs>
        <linearGradient id="face" x1="0" y1="0" x2="0.3" y2="1">
            <stop stop-color="#{light:06x}"/>
            <stop offset="1" stop-color="#{shade:06x}"/>
        </linearGradient>
    </defs>{shapes}
</svg>"##);
    leaf::epub::svg_pixels(svg.as_bytes(), SIDE, SIDE, false)
}

pub(crate) fn surface(c: Colors) -> gpui::Background {
    lit_surface(c, 0.)
}

fn lit_surface(c: Colors, light: f32) -> gpui::Background {
    linear_gradient(
        145.,
        linear_color_stop(rgb(effects::bright(mix(c.card, c.accent, 0.04), light)), 0.),
        linear_color_stop(rgb(effects::bright(mix(c.card, c.accent, 0.14), light)), 1.),
    )
}

impl Desk {
    pub(crate) fn file_art(&self, width: f32, height: f32, directory: bool) -> Div {
        self.lit_art(width, height, directory, 0.)
    }

    pub(super) fn lit_art(&self, width: f32, height: f32, directory: bool, light: f32) -> Div {
        let c = self.c;
        let frame = center().w(px(width)).h(px(height)).rounded(px(4.)).bg(lit_surface(c, light))
            .border_1().border_color(rgba(0xb4b9c140));
        match self.placeholders.picture(directory) {
            Some(asset) => {
                let side = (width.min(height) - 2.).max(1.);
                if light > 0. {
                    frame.child(self.shelf_image(asset, light, [side, side], 0., || ObjectFit::Contain))
                } else {
                    frame.child(img(asset).size(px(side)).flex_none())
                }
            }
            None => frame.child(icon(if directory { "Folder" } else { "BookOpen" }, width * 0.56, c.accent)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Cache, SIDE, raster};

    #[test]
    fn artwork_distinguishes_books_folders_and_themes_on_transparent_edges() {
        let book = raster(0x175ac5, false, false).unwrap();
        let folder = raster(0x175ac5, false, true).unwrap();
        let dark = raster(0x8fbaff, true, false).unwrap();
        let dark_folder = raster(0x8fbaff, true, true).unwrap();
        let center = (SIDE as usize * SIDE as usize + SIDE as usize) * 2;
        for image in [&book, &folder, &dark, &dark_folder] {
            assert_eq!(image[3], 0);
            assert_eq!(image[center + 3], 255);
        }
        assert!(folder[center] > folder[center + 2]);
        assert_ne!(book, dark);
        assert_ne!(folder, dark_folder);
        assert_ne!(book, raster(0xba3366, false, false).unwrap());
    }

    #[test]
    fn coverless_rows_share_the_same_native_image() {
        let cache = Cache { theme: (0x175ac5, false), ..Cache::default() };
        let book = cache.picture(false).unwrap();
        assert!(std::sync::Arc::ptr_eq(&book, &cache.picture(false).unwrap()));
        assert!(!std::sync::Arc::ptr_eq(&book, &cache.picture(true).unwrap()));
    }
}
