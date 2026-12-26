use super::*;

// Fixed destinations from the existing app's provider directory. Search
// response data and credentials are never used to build registration links.
pub const NAVER_PHOTO:(Key,Option<Key>)=(
    "https://guide.ncloud-docs.com/docs/apihub-application",Some("https://console.ncloud.com/"),
);

impl Provider {
    pub fn guide(self)->(Key,Option<Key>) {
        use Provider::*;
        let url=match self {
            Ridi=>"https://ridibooks.com/",
            Munpia=>"https://www.munpia.com/",
            Kmas=>"https://www.kmas.or.kr/",
            Yes24=>"https://developers.yes24.com/docs/apikey",
            Google=>"https://developers.google.com/books/docs/v1/using#APIKey",
            Anilist=>"https://anilist.co/",
            MangaBaka=>"https://mangabaka.org/developers",
            Vine=>"https://comicvine.gamespot.com/api/",
            Goodreads=>"https://www.goodreads.com/",
            Hardcover=>"https://hardcover.app/account/api",
            OpenLibrary=>"https://openlibrary.org/dev/docs/api/search",
            Itunes=>"https://developer.apple.com/library/archive/documentation/AudioVideo/Conceptual/iTuneSearchAPI/Searching.html",
            Kobo=>"https://www.kobo.com/",
            Lubimy=>"https://lubimyczytac.pl/",
            Ranobe=>"https://ranobedb.org/",
            Amazon=>"https://www.amazon.com/",
            Audible=>"https://www.audible.com/",
            AudNexus=>"https://audnex.us/",
            Libro=>"https://libro.fm/",
            Unified|Library=>return ("",None),
        };
        (url,match self {
            Yes24=>Some("https://developers.yes24.com/apply"),
            Google=>Some("https://console.cloud.google.com/apis/credentials"),
            Vine|Hardcover=>Some(url),
            _=>None,
        })
    }
}
