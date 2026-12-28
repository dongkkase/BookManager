use super::*;
use crate::library::Book;

pub(super) fn description(book: &Book, added: Option<i64>) -> String {
    let Some(added) = added else { return book.title.clone() };
    let date = chrono::DateTime::from_timestamp_millis(added).filter(|_| added > 0).map_or_else(
        || interface::tr("날짜 정보 없음").to_owned(),
        |time| {
            let pattern = match interface::current() {
                i if i == interface::language("ko") => "%Y년 %-m월 %-d일",
                i if i == interface::language("ja") => "%Y年%-m月%-d日",
                _ => "%b %-d, %Y",
            };
            time.with_timezone(&Local).format(pattern).to_string()
        },
    );
    [book.title.clone(), book.credit(), date].into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join("\n")
}

pub(super) fn decoration(radius: f32, shade: u32) -> impl IntoElement {
    canvas(|_, _, _| (), move |frame, _, w, _| {
        let width = frame.size.width;
        let diameter = width * 1.12;
        let disc = Bounds::new(frame.origin + point(width * 0.23, frame.size.height * 1.32 - diameter),
            size(diameter, diameter));
        for extra in [19., 11.] {
            w.paint_quad(gpui::outline(disc.dilate(px(extra)), rgb(shade), BorderStyle::default())
                .corner_radii(diameter * 0.5 + px(extra)).border_widths(px(1.)));
        }
        // overflow_hidden clips descendants to a rectangle in GPUI. The disc
        // covers the entire bottom-right corner of a 2:3 cover. Let the jacket
        // draw that last square with its own radius instead.
        let r = px(radius).min(width * 0.25);
        let corner = frame.bottom_right() - point(r, r);
        for bounds in [
            Bounds::from_corners(frame.origin, point(frame.right(), corner.y)),
            Bounds::from_corners(point(frame.left(), corner.y), point(corner.x, frame.bottom())),
        ] {
            w.with_content_mask(Some(ContentMask { bounds }), |w| {
                w.paint_quad(fill(disc, rgb(shade)).corner_radii(diameter * 0.5));
            });
        }
        let bounds = Bounds::from_corners(corner, frame.bottom_right());
        w.with_content_mask(Some(ContentMask { bounds }), |w| {
            w.paint_quad(fill(frame, rgb(shade)).corner_radii(r));
        });
    }).absolute().inset_0()
}

pub(super) fn cover_shadows() -> Vec<BoxShadow> {
    // GPUI takes the Gaussian sigma, half the radius used by CSS box-shadow.
    let mut shadows = shadow(0x0a1a371a, 4., 5.);
    shadows.extend(shadow(0x0b172d20, 1., 1.5));
    shadows
}

impl Desk {
    pub(crate) fn dashboard_cover(&self, id: usize, width: f32) -> Div {
        self.dashboard_jacket(id, width, width * 1.5)
    }

    pub(super) fn dashboard_jacket(&self, id: usize, width: f32, height: f32) -> Div {
        let mut cover = self.book_cover(id, width, height, 7.).relative().rounded_l(px(4.)).shadow(cover_shadows());
        let stops = [(0., 0x00000022), (0.02, 0x00000000), (0.035, 0xffffff22), (0.05, 0x00000011), (0.07, 0x00000000)];
        for pair in stops.windows(2) {
            let [(x, color), (end, next)] = pair else { continue };
            cover = cover.child(div().absolute().top_0().h_full().left(px(x * width)).w(px((end - x) * width))
                .bg(linear_gradient(90., linear_color_stop(rgba(*color), 0.), linear_color_stop(rgba(*next), 1.))));
        }
        cover.child(div().absolute().top_0().left_0().size_full().rounded(px(7.)).rounded_l(px(4.))
            .border_1().border_color(rgba(0x14203b0c)))
    }
}

#[cfg(test)]
mod tests {
    use super::{Book, description};
    use unicode_normalization::UnicodeNormalization;

    #[test]
    fn jacket_hash_uses_the_catalog_title_before_normalizing_for_display() {
        let name = "데미안 (오디오북) 01";
        let raw = name.nfd().collect::<String>();
        let mut book = Book { file: Some(format!("{raw}.mp3").into()), ..Book::default() };
        (book.title, book.original_tone) = Book::display_title(&raw);
        assert_eq!(book.title, name);
        assert_eq!(book.dashboard_tone(), 2);
        (book.title, book.original_tone) = Book::display_title(name);
        assert_eq!(book.dashboard_tone(), 1);
        (book.title, book.original_tone) = Book::display_title("A");
        assert_eq!(book.dashboard_tone(), 5);
        assert_eq!(description(&book, None), "A");
        assert_eq!(description(&book, Some(0)), "A\n날짜 정보 없음");
    }
}
