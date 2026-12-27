use super::*;

pub type Key=&'static str;
pub type Section=(&'static str,&'static [Key]);

#[derive(Clone,Copy,Debug,PartialEq,Eq,Default)]
pub enum Media {
    #[default]
    Comic,
    Book,
    Text,
    Pdf,
    Audio,
}

const GENRE:Section=("태그 정보", &["genre","tags"]);
const PRESS:Section=("출판 정보",&["publisher","year","month","day","isbn"]);
const WRITER:Section=("작가 및 제작진",&["writer"]);
const OTHER:Section=("기타 정보",&["language","rating"]);

const COMIC:&[Section]=&[
    ("기본 정보",&["title","series","series_group","volume_count","volume","number","alternate_series","alternate_number",
        "alternate_count","page_count","summary"]),
    ("작가 및 제작진",&["writer","penciller","inker","colorist","letterer","cover_artist","editor","translator"]),
    ("출판 정보",&["publisher","imprint","isbn","web","format","year","month","day"]),
    ("장르·태그",&["genre","tags","characters","teams","locations","main_character","story_arc","story_arc_number"]),
    ("기타 정보",&["age_rating","rating","language","manga","black_white","scan_info","review","notes"]),
];
const BOOK:&[Section]=&[
    ("기본 정보",&["title","series","volume","summary"]),WRITER,GENRE,PRESS,OTHER,
];
const TXT:&[Section]=&[
    ("기본 정보",&["title","series","volume","number","summary"]),WRITER,GENRE,PRESS,OTHER,
];
const PDF:&[Section]=&[
    ("기본 정보",&["title","writer","summary"]),GENRE,
    ("출판 정보",&["publisher","year","month","day","isbn","language","rating"]),
    ("PDF 문서",&["creator","producer","trapped","pdf_creation","pdf_modified"]),
    ("권리 정보",&["rights","web"]),
];
const AUDIO:&[Section]=&[
    ("기본 정보",&["title","series","album","summary"]),
    ("아티스트 정보",&["writer","album_artist","composer","publisher"]),GENRE,
    ("트랙 정보",&["year","track_number","track_total","disc_number","disc_total"]),
];
pub const TECH:&[Key]=&["duration_seconds","bitrate","sample_rate","codec","container","channels","mime_type","format"];

impl Media {
    pub fn of(path:&Path)->Self {
        match extension(path).as_str() {
            "txt"=>Self::Text,
            "epub"=>Self::Book,
            "pdf"=>Self::Pdf,
            "zip"|"7z"|"cb7"|"rar"|"cbr"|"cbz"=>Self::Comic,
            _=>Self::Audio,
        }
    }

    pub fn kind(self)->Key {
        match self {Self::Book|Self::Text=>"book",Self::Audio=>"audio",Self::Pdf=>"pdf",Self::Comic=>"comic"}
    }

    pub fn sections(self)->&'static [Section] {
        match self {Self::Comic=>COMIC,Self::Book=>BOOK,Self::Text=>TXT,Self::Pdf=>PDF,Self::Audio=>AUDIO}
    }

    pub fn keys(self)->impl Iterator<Item=Key> {
        self.sections().iter().flat_map(|(_,keys)|keys.iter().copied())
    }

    pub fn label(self,key:Key)->Key {
        match (self,key) {
            (Self::Comic,"isbn")=>"상품 식별번호\n(GTIN / ISBN)",
            (Self::Comic,"series_group")=>"시리즈 그룹\n(세계관 묶기 등)",
            (Self::Comic,"alternate_number")=>"대체 순번",
            (Self::Comic,"alternate_count")=>"대체 시리즈 전체 권수",
            (Self::Comic,"main_character")=>"주요 인물 또는 팀",
            (Self::Comic,"story_arc_number")=>"스토리 아크 순번",
            (Self::Comic,"rating")=>"커뮤니티 평점 (0–10)",
            (Self::Audio,"disc_total")=>"전체 디스크 수",
            (Self::Audio,"track_total")=>"전체 트랙 수",
            (Self::Pdf,"rights")=>"권리/저작권",
            (Self::Pdf,"creator")=>"생성 도구",
            (Self::Pdf,"pdf_creation")=>"PDF 생성일",
            (Self::Pdf,"pdf_modified")=>"PDF 수정일",
            (_,"rating")=>"평점",
            (Self::Comic,"summary")=>"줄거리",
            (Self::Text,"number")=>"권/화",
            (Self::Book|Self::Text,"volume")=>"시리즈번호",
            (Self::Audio,"writer")=>"아티스트",
            (Self::Pdf,"summary")=>"주제/설명",
            (Self::Book|Self::Text,"summary")=>"책설명",
            _=>column(key).1,
        }
    }

    pub fn legacy(self,key:Key)->Key {
        if self==Self::Comic && key=="isbn" {"GTIN"} else {column(key).0}
    }
}

pub fn column(key:Key)->(Key,Key) {
    match key {
        "title"=>("Title","제목"), "series"=>("Series","시리즈"), "volume"=>("Volume","권"), "number"=>("Number","화"),
        "series_group"=>("SeriesGroup","시리즈 그룹"), "volume_count"=>("Count","전체 권수 / 화수"),
        "alternate_series"=>("AlternateSeries","대체 시리즈"), "alternate_number"=>("AlternateNumber","대체 화"),
        "alternate_count"=>("AlternateCount","대체 총수"), "page_count"=>("PageCount","페이지수"),
        "summary"=>("Summary","책설명"), "writer"=>("Writer","작가"), "penciller"=>("Penciller","그림 작가"),
        "inker"=>("Inker","잉크 작업"), "colorist"=>("Colorist","채색 작가"), "letterer"=>("Letterer","글자 작업"),
        "cover_artist"=>("CoverArtist","표지 작가"), "editor"=>("Editor","편집자"), "translator"=>("Translator","번역가"),
        "publisher"=>("Publisher","출판사"), "imprint"=>("Imprint","출판 레이블"), "isbn"=>("ISBN","ISBN"),
        "year"=>("Year","년"), "month"=>("Month","월"), "day"=>("Day","일"),
        "web"=>("Web","웹사이트"), "format"=>("Format","포맷"), "genre"=>("Genre","장르"), "tags"=>("Tags","태그"),
        "characters"=>("Characters","등장인물"), "teams"=>("Teams","팀"), "locations"=>("Locations","장소"),
        "story_arc"=>("StoryArc","스토리 아크"), "story_arc_number"=>("StoryArcNumber","아크 번호"),
        "main_character"=>("MainCharacterOrTeam","주인공 / 주요 팀"), "language"=>("LanguageISO","언어 코드 (ISO)"),
        "age_rating"=>("AgeRating","연령 등급"), "rating"=>("CommunityRating","커뮤니티 평점"),
        "manga"=>("Manga","읽기 방향"), "black_white"=>("BlackAndWhite","흑백"),
        "scan_info"=>("ScanInformation","스캔 정보"), "review"=>("Review","리뷰"), "notes"=>("Notes","메모"),
        "creator"=>("Creator","제작 도구"), "producer"=>("Producer","PDF 생성기"), "trapped"=>("Trapped","트래핑"),
        "pdf_creation"=>("PdfCreateDate","문서 생성일"), "pdf_modified"=>("PdfModifyDate","문서 수정일"),
        "pdf_metadata"=>("PdfMetadataDate","메타데이터 수정일"), "rights"=>("Rights","저작권"),
        "album"=>("Album","앨범"), "album_artist"=>("AlbumArtist","앨범 아티스트"), "composer"=>("Composer","작곡가"),
        "track_number"=>("TrackNumber","트랙 번호"), "track_total"=>("TrackTotal","전체 트랙"),
        "disc_number"=>("DiscNumber","디스크 번호"), "disc_total"=>("DiscTotal","전체 디스크"),
        "duration_seconds"=>("DurationSeconds","재생 시간"), "bitrate"=>("Bitrate","비트 전송률"),
        "sample_rate"=>("SampleRate","샘플레이트"), "codec"=>("Codec","코덱"), "container"=>("Container","컨테이너"),
        "channels"=>("Channels","채널"), "mime_type"=>("MimeType","MIME 형식"),
        "modified"=>("ComicZipModifiedDate","메타데이터 편집일"), "added"=>("ComicZipAddedDate","추가일"),
        _=>(key,key),
    }
}
