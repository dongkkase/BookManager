use super::*;
use crate::metadata::Field;
use gpui::{prelude::*, *};
use url::Url;

pub(crate) fn external_link(text:&str) -> Option<String> {
    if text.len()>2048 || text.chars().any(|c|c.is_control() || c.is_whitespace()) {return None;}
    let url=Url::parse(text).ok()?;
    if matches!(url.scheme(),"http"|"https") && url.has_host() && url.username().is_empty() && url.password().is_none() {
        Some(url.into())
    } else {None}
}

fn detail(name:&str,value:&str,c:Colors)->Div {
    row().items_start().w_full().flex_none().gap(px(8.)).py(px(7.)).border_b_1().border_color(rgb(c.line))
        .child(label(crate::interface::tr(name).to_owned(),11.,550.,c.muted).w(px(86.)).flex_none())
        .child(div().min_w_0().flex_1().text_size(px(12.)).line_height(px(18.)).text_color(rgb(c.ink))
            .child(value.to_owned()))
}

fn lines(value:String,c:Colors)->Div {
    div().w_full().flex_none().text_size(px(12.)).line_height(px(20.)).text_color(rgb(c.muted)).child(value)
}

impl Desk {
    pub fn item_value(&self,id:usize,key:&str,field:Field)->String {
        let text=self.lib.field(id,field);
        if text.is_empty() {self.inspector.get(Entry::Book(id),key).to_owned()} else {text.to_owned()}
    }

    pub fn about_book(&self,id:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let book=&self.lib.books[id];
        let entry=Entry::Book(id);
        let value=|key:&str| self.inspector.get(entry,key);
        let mut body=col().flex_none().w_full().gap(px(3.));
        let path=self.lib.path(id);
        let format=book.format.to_ascii_lowercase();
        let audio=audio_format(&format);
        let comic=matches!(format.as_str(),"cbz"|"zip"|"cbr"|"rar"|"7z"|"cb7");
        let title=if audio {"오디오북 정보"} else if comic {"만화 정보"} else if format=="pdf" {"PDF 정보"} else {"도서 상세"};
        body=body.child(label(title,13.,710.,c.ink).mt(px(4.)));
        if let Some(text)=self.inspector.data.notice {body=body.child(lines(text.into(),c));}
        if let Some(path)=path {body=body.child(detail("파일 경로",&path.to_string_lossy(),c));}
        let summary=self.lib.summary(id).unwrap_or_else(||value("summary").to_owned());
        if !summary.is_empty() {body=body.child(self.description(summary,"document-description",cx));}
        let mut fields = Vec::new();
        if audio {
            fields.extend([("writer","아티스트"),("album","앨범"),("album_artist","앨범 아티스트"),
                ("composer","작곡가"),("track_number","트랙"),("disc_number","디스크"),("codec","코덱"),
                ("container","컨테이너"),("channels","채널"),("bitrate","비트 전송률"),("sample_rate","샘플링 주파수"),
                ("mime_type","미디어 형식")]);
        } else {
            fields.extend([("series","시리즈"),("series_group","시리즈 그룹"),("volume","권"),("number","번호"),
                ("page_count","페이지 수"),("writer","저자"),("isbn","ISBN"),("language","언어"),("resolution","해상도")]);
        }
        if comic {
            fields.extend([("creators","제작진"),("penciller","그림"),("inker","펜선"),("colorist","채색"),
                ("letterer","레터링"),("cover_artist","표지 작가"),("editor","편집자"),("translator","번역가"),
                ("volume_count","전체 권수"),("format","포맷"),("manga","읽기 방향"),("age_rating","연령 등급"),
                ("characters","등장인물"),("teams","팀"),("locations","장소"),("story_arc","이야기")]);
        }
        if format=="pdf" {
            fields.extend([("pdf_version","PDF 버전"),("creator","생성 도구"),("producer","PDF 생성기"),
                ("trapped","트래핑"),("subject","주제"),("pdf_creation","문서 생성일"),("pdf_modified","문서 수정일")]);
        }
        fields.extend([("publisher","출판사"),("imprint","출판 브랜드"),("publish_date","발행일"),("genre","장르"),
            ("tags","태그"),("rights","권리"),("notes","메모"),("created","파일 생성일"),("modified","파일 수정일")]);
        for (key,label) in fields {
            let text=value(key);
            let text=match key {
                "writer" if !book.author.is_empty()=>book.author.clone(),
                "publisher" if !book.publisher.is_empty()=>book.publisher.to_string(),
                "genre" if !book.genre.is_empty()=>book.genre.to_string(),
                "page_count" if book.pages>0=>number(book.pages as usize),
                _ if text.is_empty()=>continue,
                "manga"=>match text.to_ascii_lowercase().as_str() {
                    "yesandrighttoleft"|"righttoleft"=>crate::interface::tr("만화 · 오른쪽에서 왼쪽").to_owned(),
                    "yes"=>crate::interface::tr("만화 · 왼쪽에서 오른쪽").to_owned(), "no"=>crate::interface::tr("왼쪽에서 오른쪽").to_owned(),
                    _=>text.to_owned(),
                },
                "track_number" if !value("track_total").is_empty()=>format!("{text} / {}",value("track_total")),
                "disc_number" if !value("disc_total").is_empty()=>format!("{text} / {}",value("disc_total")),
                "bitrate"=>crate::publication::info::bitrate_label(text),"sample_rate"=>format!("{text} Hz"),
                _=>text.to_owned(),
            };
            let field=detail(label,&text,c);
            if key=="writer" && !book.author.is_empty() {
                body=body.child(button(field.cursor_pointer(),"info-writer",
                    c,cx,move |s,w,cx|s.open_contributors(id,w,cx)));
            } else {body=body.child(field);}
        }
        if let Some(link)=external_link(value("web")) {
            let button_text=crate::interface::translated!("관련 링크 열기 · {}",Url::parse(&link).ok().and_then(|v|v.host_str().map(str::to_owned)).unwrap_or_default());
            body=body.child(button(row().w_full().h(px(30.)).rounded(px(6.)).child(line(button_text,12.,640.,c.accent)),
                "open-book-link",c,cx,move |_,_,cx|cx.open_url(&link)));
        }
        let duplicates=self.lib.duplicate_counts.get(&id).map(|v|crate::interface::translated!("중복 후보 {}건",number(*v))).unwrap_or_else(||crate::interface::tr("중복 검사").to_owned());
        body.child(button(row().w_full().gap(px(6.)).h(px(32.)).rounded(px(6.)).child(icon("FolderSearch",14.,c.accent))
            .child(label(duplicates,12.,610.,c.accent)),"inspect-duplicates",c,cx,
            move |s,w,cx|s.duplicate_dialog(Some(id),w,cx)))
    }

    pub fn description(&self,text:String,key:&'static str,cx:&Context<Self>)->Div {
        let c=self.c;
        let long=text.chars().nth(82).is_some() || text.lines().count()>3;
        let expanded=self.inspector.description;
        let text=if long && !expanded {format!("{}…",text.lines().take(3).collect::<Vec<_>>().join(" ").chars().take(80).collect::<String>())} else {text};
        col().flex_none().w_full().gap(px(3.)).child(lines(text,c))
            .when(long,|n|n.child(button(row().w_full().rounded(px(4.)).h(px(25.))
                .child(label(if expanded {"접기"} else {"더보기"},12.,640.,c.accent)),key,c,cx,
                |s,_,_|s.inspector.description = !s.inspector.description)))
    }

}

#[cfg(test)]
mod tests {
    use super::external_link;

    #[test]
    fn only_http_links_without_credentials_or_control_characters() {
        assert!(external_link("https://example.org/책").is_some());
        for url in ["file:///test","ftp://example.org","javascript:print()","https://id:pw@example.org/",
            "https://example.org/\nnext","//example.org"] {assert!(external_link(url).is_none());}
    }
}
