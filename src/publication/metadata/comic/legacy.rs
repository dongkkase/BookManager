use super::*;
use std::sync::LazyLock;
use regex::Regex;

static IDENTIFIER:LazyLock<Regex>=LazyLock::new(||Regex::new(
    r"(?i)^(?:urn:isbn:|(?:isbn(?:-10|-13)?|gtin(?:-8|-12|-13|-14)?|upc(?:-a)?)\s*:?\s*)").unwrap());

pub(super) fn identifier(text:&str)->Option<String> {
    let digits=IDENTIFIER.replace(text.trim(),"").replace(|c:char|c.is_whitespace() || c=='-',"").to_ascii_uppercase();
    let valid=match digits.len() {
        10 if digits.bytes().enumerate().all(|(i,c)|c.is_ascii_digit() || i==9 && c==b'X')=>{
            let sum=digits.bytes().enumerate().map(|(i,c)|if c==b'X' {10} else {usize::from(c-b'0')*(10-i)}).sum::<usize>();
            sum.is_multiple_of(11)
        }
        8|12..=14 if digits.bytes().all(|c|c.is_ascii_digit())=>{
            let sum=digits.bytes().rev().enumerate().map(|(i,c)|usize::from(c-b'0')*if i%2==0 {1} else {3}).sum::<usize>();
            sum.is_multiple_of(10)
        }
        _=>false,
    };
    valid.then_some(digits)
}

pub(super) fn date(fields:&mut Fields,value:&str)->Result<()> {
    if value.is_empty() {return Ok(());}
    let mut parts=value.split('-');
    for (k,length,range) in [("year",4,0..=9999),("month",2,1..=12),("day",2,1..=31)] {
        let Some(text)=parts.next() else {break;};
        let number=text.parse::<u16>().context("CoMet 발행일을 확인하세요.")?;
        ensure!(text.len()==length && text.bytes().all(|v|v.is_ascii_digit()) && range.contains(&number),"CoMet 발행일을 확인하세요.");
        fields.insert(k,number.to_string());
    }
    ensure!(parts.next().is_none(),"CoMet 발행일을 확인하세요.");
    Ok(())
}

// Only seed a new ComicInfo when it does not exist. The source XML is kept
// byte-for-byte, including application-specific data that has no equivalent.
pub(crate) fn convert(name:&str,xml:&str)->Result<String> {
    let doc=Document::parse(xml)?;
    let root=doc.root_element();
    let comicbook=name.to_ascii_lowercase().ends_with("comicbook.xml");
    let expected=if comicbook {"ComicBook"} else {"comet"};
    ensure!(root.tag_name().name().eq_ignore_ascii_case(expected) && root.tag_name().namespace().is_none(),
        "만화 XML의 파일명과 형식이 일치하지 않습니다.");
    let fields=parse(xml)?;
    let mut seed=String::from("<ComicInfo");
    for ns in root.namespaces() {
        if let Some(prefix)=ns.name() {
            seed.push_str(&format!(" xmlns:{prefix}=\"{}\"",xml_text(ns.uri())?));
        }
    }
    seed.push('>');
    if comicbook {
        let mut pages=root.children().filter(|n|n.is_element() && n.tag_name().namespace().is_none()
            && n.tag_name().name().eq_ignore_ascii_case("Pages"));
        if let Some(node)=pages.next() {seed.push_str(&xml[node.range()]);}
        ensure!(pages.next().is_none(),"ComicBook.xml에 Pages가 여러 개입니다.");
    }
    seed.push_str("</ComicInfo>");
    change(&seed,&fields)
}

pub(crate) fn legacy_zip(zip:&mut ZipArchive<File>)->Result<String> {
    let Some(name)=member(zip.file_names())? else {return Ok(markup::EMPTY_COMIC.to_string());};
    convert(&name,&packed::read_text(zip,&name)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_checksummed_product_codes_are_copied_from_comet()->Result<()> {
        assert_eq!(identifier("ISBN-10: 0-8044-2957-X").as_deref(),Some("080442957X"));
        assert_eq!(identifier("urn:isbn:978-0-306-40615-7").as_deref(),Some("9780306406157"));
        assert_eq!(identifier("9780306406155"),None);
        assert!(parse("<comet><date>2010-14</date></comet>").is_err());
        let source="<ComicBook xmlns:x=\"urn:old\"><Title>Title</Title><ISBN>007</ISBN><GTIN>008</GTIN><Pages><Page x:b=\"A\"/></Pages><Rating>4</Rating></ComicBook>";
        let converted=convert("ComicBook.xml",source)?;
        assert!(converted.contains("<GTIN>008</GTIN>") && converted.contains("x:b=\"A\"") && !converted.contains("Rating"));
        assert!(convert("CoMet.xml",source).is_err());
        Ok(())
    }
}
