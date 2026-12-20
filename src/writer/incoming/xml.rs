use super::*;
use encoding_rs::Encoding;
use percent_encoding::percent_decode_str;
use regex::Regex;
use unicode_normalization::UnicodeNormalization;
use std::fmt::Write;

pub(super) type El<'a,'i>=roxmltree::Node<'a,'i>;

pub(super) trait Element<'a> {
    fn is(self,tag:&str)->bool;
    fn name(self)->String;
    fn get(self,k:&str)->&'a str;
    fn words(self)->String;
}
impl<'a,'i:'a> Element<'a> for El<'a,'i> {
    fn is(self,tag:&str)->bool {self.is_element() && self.tag_name().name().eq_ignore_ascii_case(tag)}
    fn name(self)->String {self.tag_name().name().to_ascii_lowercase()}
    fn get(self,k:&str)->&'a str {self.attributes().find(|v|v.name()==k).map_or("",|v|v.value())}
    fn words(self)->String {
        self.descendants().filter(|v|v.is_text()).filter_map(|v|v.text()).collect::<String>().trim().to_owned()
    }
}

pub(super) fn reference(base:&str,raw:&str)->Option<(String,String)> {
    if raw.is_empty() || raw.len()>4096 || raw.split('%').skip(1)
        .any(|s|!s.as_bytes().get(..2).is_some_and(|v|v.iter().all(u8::is_ascii_hexdigit))) {return None;}
    let (name,id)=raw.split_once('#').unwrap_or((raw,""));
    let name=percent_decode_str(name).decode_utf8().ok()?;
    let id=percent_decode_str(id).decode_utf8().ok()?;
    if name.starts_with('/') || name.contains([':', '\\','?','#']) || name.chars().chain(id.chars()).any(char::is_control) {return None;}
    let mut parts=vec![];
    if !base.is_empty() {
        parts.extend(base.split('/'));
        if !name.is_empty() {parts.pop();}
    }
    for part in name.split('/') {
        match part {""|"."=>{},".."=>{parts.pop()?;},_=>parts.push(part)}
    }
    if parts.is_empty() {return None;}
    Some((parts.join("/").nfc().collect(),id.into_owned()))
}

pub(super) fn decode(bytes:&[u8])->Result<String> {
    static DTD:LazyLock<Regex>=LazyLock::new(||Regex::new("(?i)<!ENTITY|<!DOCTYPE[^>]*\\[").unwrap());
    static ENTITY:LazyLock<Regex>=LazyLock::new(||Regex::new(r"&([A-Za-z][a-zA-Z0-9]+;)").unwrap());
    let (enc,bom)=Encoding::for_bom(bytes).unwrap_or((encoding_rs::UTF_8,0));
    let data=enc.decode_without_bom_handling_and_without_replacement(&bytes[bom..]).context("문서의 인코딩을 확인하세요.")?;
    ensure!(!DTD.is_match(&data),"사용자 정의 XML 엔티티는 가져올 수 없습니다.");
    let text=ENTITY.replace_all(&data,|caps:&regex::Captures<'_>|{
        let name=&caps[1];
        if !matches!(name,"amp;"|"lt;"|"gt;"|"quot;"|"apos;") &&
            let Some(&(a,b))=web_atoms::NAMED_ENTITIES.get(name) && a!=0 {
            let mut raw=format!("&#{a};");
            if b!=0 {let _=write!(raw,"&#{b};");}
            raw
        } else {caps[0].to_string()}
    });
    Ok(text.into_owned())
}

pub(super) fn parse(text:&str)->Result<roxmltree::Document<'_>> {
    let doc=roxmltree::Document::parse_with_options(text,roxmltree::ParsingOptions{
        allow_dtd:true,nodes_limit:500_000,..Default::default()
    }).context("EPUB XML 구조가 올바르지 않습니다.")?;
    ensure!(!doc.descendants().any(|n|n.ancestors().nth(65).is_some()),"문서 중첩이 64단계를 넘습니다.");
    Ok(doc)
}

pub(super) fn limited(text:&str,max:usize)->String {
    text.chars().scan(0,|n,ch|{*n+=ch.len_utf16();(*n<=max).then_some(ch)}).collect()
}
