//! Persisted order shared by both the annotation browser and the reader.
mod feed;
mod filters;
pub(crate) use filters::Kind;
mod index;
mod actions;
mod export;
pub use index::Notebook;
use crate::library::Note;
use chrono::{DateTime,Local,TimeZone};
use regex::Regex;
use std::sync::LazyLock;

pub const COLORS: [u32;10] = [
    0xffe255,0x5bd67d,0x52a9ff,0xff6fb5,0xb57bff,0xffab52,0xff6b6b,0xa8b95f,0x4dd0e1,0xaeb4be,
];
pub const NAMES: [&str;12] = [
    "노랑","초록","파랑","분홍","보라","주황","빨강","올리브","청록","회색","밑줄","취소선",
];
const IDS: [&str;12] = [
    "yellow","green","blue","pink","purple","orange","red","olive","cyan","gray","underline","strikethrough",
];
pub const UNDERLINE: usize = 10;
pub const STRIKE: usize = 11;

pub fn decode_color<'de,D:serde::Deserializer<'de>>(deserializer: D) -> Result<usize,D::Error> {
    use serde::Deserialize;
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value.as_str() {
        Some(name) => NAMES.iter().position(|&s|s==name).unwrap_or_else(|| marker(name)),
        None => value.as_u64().filter(|&v|v<12).unwrap_or_default() as usize,
    })
}

pub fn marker(value: &str) -> usize {
    match value.trim() {
        "mint" => 1, "sky" => 2, "violet" => 4,
        id => IDS.iter().position(|&s| s==id).unwrap_or_default(),
    }
}

impl Note {
    pub fn marker(&self) -> usize {
        self.marker_color.unwrap_or(self.color).min(11)
    }

    pub fn style(&self) -> usize {
        if self.bookmark { 3 } else { match self.color { UNDERLINE => 1, STRIKE => 2, _ => 0 } }
    }

    pub fn time(&self) -> Option<i64> {
        self.timestamp.or_else(|| timestamp(&self.date,""))
    }
}

pub fn timestamp(created: &str, id: &str) -> Option<i64> {
    let numeric = |s: &str| if s.len()==13 {
        s.parse::<i64>().ok().filter(|v| *v>0)
    } else { None };
    if let Some(time) = numeric(created) { return Some(time); }
    if let Ok(d) = DateTime::parse_from_rfc3339(created) {
        return Some(d.timestamp_millis()).filter(|&v|v>0);
    }
    if let Some(time) = numeric(id.split('-').next()?) { return Some(time); }
    static DATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
        r"(?i)^(\d{1,4})[./-]\s*(\d{1,2})[./-]\s*(\d{1,4})\.?\s*,?\s*(?:(AM|PM|오전|오후|午前|午後)\s*)?(?:(\d{1,2}):(\d{2})(?::(\d{2}))?\s*(AM|PM|오전|오후|午前|午後)?)?$"
    ).unwrap());
    let text = created.replace(['\u{200e}','\u{200f}','\u{202f}','\u{a0}']," ");
    let parts = DATE.captures(text.trim())?;
    let n = |i:usize| parts.get(i).and_then(|m| m.as_str().parse::<u32>().ok());
    let (y,m,d) = if parts[1].len()==4 { (n(1)?,n(2)?,n(3)?) }
        else if parts[3].len()==4 && n(1)?>12 { (n(3)?,n(2)?,n(1)?) }
        else if parts[3].len()==4 { (n(3)?,n(1)?,n(2)?) }
        else { return None };
    let mut hours = n(5).unwrap_or(0);
    if let Some(period) = parts.get(4).or_else(|| parts.get(8)) {
        if !(1..=12).contains(&hours) { return None; }
        hours %= 12;
        if matches!(period.as_str().to_ascii_lowercase().as_str(),"pm"|"오후"|"午後") { hours += 12; }
    }
    let stamp = Local.with_ymd_and_hms(y as i32,m,d,hours,n(6).unwrap_or(0),n(7).unwrap_or(0)).earliest()?;
    Some(stamp.timestamp_millis()).filter(|&v| v>0)
}

pub fn day(stamp: Option<i64>) -> String {
    stamp.and_then(DateTime::from_timestamp_millis).map(|d| d.with_timezone(&Local).format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "날짜 정보 없음".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamp_ids_and_localized_dates_are_unambiguous() {
        let stamp = timestamp("2024. 2. 29. 오후 6:30:11","");
        assert!(stamp.is_some());
        assert_eq!(stamp,timestamp("02/29/2024, 6:30:11 PM",""));
        assert_eq!(stamp,timestamp("29/02/2024 18:30:11",""));
        assert_eq!(stamp,timestamp("2024/2/29 午後6:30:11",""));
        assert_eq!(timestamp("",&format!("{}-123",stamp.unwrap())),stamp);
        assert_eq!(day(stamp),"2024-02-29");
        assert_eq!(timestamp("2025-02-29",""),None);
        assert_eq!(timestamp("2025-12-01 17:31 PM",""),None);
        assert_eq!(timestamp("2021-01-01T00:00:00.555Z",""),Some(1_609_459_200_555));
        for (index,key) in IDS.iter().enumerate() { assert_eq!(marker(key),index); }
        assert_eq!(marker("unknown"),0);
    }
}
