use super::*;
use crate::library::Book;
use unicode_normalization::UnicodeNormalization;

// The dashboard hashes Unicode code points before display normalization. A filename
// on macOS can have a different spelling from its visually identical NFC title.
pub(super) fn tone(book: &Book) -> usize {
    let title = book.file.as_deref().and_then(|file| file.file_stem()?.to_str())
        .filter(|stem| *stem != book.title && stem.nfc().eq(book.title.chars()))
        .unwrap_or(&book.title);
    title.chars().fold(0, |value, ch| (value * 31 + ch as usize) % 6)
}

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

impl Desk {
    pub(crate) fn dashboard_cover(&self, id: usize, width: f32) -> Div {
        self.dashboard_jacket(id, width, width * 1.5)
    }

    pub(super) fn dashboard_jacket(&self, id: usize, width: f32, height: f32) -> Div {
        let mut shadows = shadow(0x0a1a371a, 4., 10.);
        shadows.extend(shadow(0x0b172d20, 1., 3.));
        let mut cover = self.book_cover(id, width, height, 7.).relative().rounded_l(px(4.)).shadow(shadows);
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
    use super::{Book, description, tone};
    use unicode_normalization::UnicodeNormalization;

    #[test]
    fn jacket_uses_original_filename_spelling_only_for_an_unedited_title() {
        let mut book = Book { title: "데미안 (오디오북) 01".into(), ..Book::default() };
        assert_eq!(tone(&book), 1);
        book.file = Some(format!("{}.mp3", book.title.nfd().collect::<String>()).into());
        assert_eq!(tone(&book), 2);
        book.title = "A".into();
        assert_eq!(tone(&book), 5);
        assert_eq!(description(&book, None), "A");
        assert_eq!(description(&book, Some(0)), "A\n날짜 정보 없음");
    }
}
