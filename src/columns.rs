//! Column IDs are the public names used by the existing folder layouts.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

pub(crate) mod sort;
pub(crate) mod table;
pub(crate) mod export;
pub(crate) mod disk;
mod editor;
pub(crate) use editor::LayoutField;
pub use table::{Table, Layouts};

pub const FIELDS: [(&str, &str, u16); 24] = [
    ("viewer_reading_status", "읽기", 56),
    ("viewer_bookmark_status", "주석", 56),
    ("cover", "표지", 60),
    ("dup_count", "중복", 80),
    ("resolution", "해상도", 100),
    ("size", "크기", 100),
    ("created", "만든 날짜", 150),
    ("series", "시리즈", 200),
    ("name", "파일명", 240),
    ("title", "제목", 160),
    ("volume", "권", 70),
    ("chapter", "화", 60),
    ("author", "저자", 120),
    ("modified", "수정한 날짜", 150),
    ("series_group", "시리즈 그룹", 120),
    ("producer", "제작자", 120),
    ("publisher", "출판사", 120),
    ("folder_path", "폴더 경로", 240),
    ("ext", "확장자", 80),
    ("imprint", "임프린트", 120),
    ("genre", "장르", 140),
    ("total_volume", "총 권수", 90),
    ("page_count", "페이지 수", 90),
    ("format", "형식", 80),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Column {
    pub key: String,
    pub visible: bool,
    pub width: u16,
}

impl Column {
    pub fn index(&self) -> usize {
        FIELDS.iter().position(|f| f.0 == self.key).unwrap_or(8)
    }
    pub fn label(&self) -> &'static str { crate::interface::tr(table::heading(self.index())) }
    pub fn sort(&self) -> Option<crate::Sort> {
        (self.index() >= 3).then(|| crate::Sort::from_key(&self.key))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub columns: Vec<Column>,
    pub sort_key: String,
    pub sort_order: String,
    pub group_key: String,
}

pub fn normalize(value: &Value) -> Vec<Column> {
    let mut seen = HashSet::new();
    let column = |index: usize, src: &Value| Column {
        key: FIELDS[index].0.into(),
        visible: src["visible"].as_bool().unwrap_or(index < 17),
        width: src["width"].as_f64().filter(|n| *n != 0.).map(|n| n.round().clamp(40., 600.) as u16)
            .unwrap_or(FIELDS[index].2),
    };
    let mut layout = Vec::with_capacity(FIELDS.len());
    for raw in value.as_array().into_iter().flatten() {
        let Some(key) = raw["key"].as_str() else { continue };
        let Some(i) = FIELDS.iter().position(|f| f.0 == key) else { continue };
        if seen.insert(i) { layout.push(column(i, raw)); }
    }
    for i in (0..2).rev() {
        if !seen.contains(&i) { layout.insert(0, column(i, &Value::Null)); }
    }
    for i in 2..FIELDS.len() {
        if !seen.contains(&i) { layout.push(column(i, &Value::Null)); }
    }
    if !layout.iter().any(|c| c.visible)
        && let Some(name) = layout.iter_mut().find(|c| c.key == "name") {
        name.visible = true;
    }
    layout
}

pub fn import(raw: &Value, out: &mut Value) {
    out["folder_column_layout"] = json!(normalize(&raw["folder_column_layout"]));
    let mut saved = BTreeMap::new();
    for (key, val) in raw["folder_saved_layouts"].as_object().into_iter().flatten().take(128) {
        if key.trim().is_empty() || key.len() > 512 || !val["columns"].is_array() { continue; }
        let option = |name: &str, default: &str| val[name].as_str().filter(|s| s.len() <= 64)
            .unwrap_or(default).to_owned();
        saved.insert(key, Preset {
            columns: normalize(&val["columns"]),
            sort_key: option("sortKey", "name"),
            sort_order: option("sortOrder", "asc"),
            group_key: option("groupKey", "none"),
        });
    }
    out["folder_saved_layouts"] = json!(saved);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_columns_restore_status_fields_and_keep_the_saved_order() {
        let mut output = json!({});
        let layout = json!([
            {"key":"size","visible":false,"width":2,"unrelated":"private"},
            {"key":"name","width":1200}, {"key":"name"}, {"key":"unknown"}
        ]);
        import(&json!({"folder_column_layout":layout,
            "folder_saved_layouts":{"선택":{"columns":layout,"groupKey":"series","token":"private"}}}), &mut output);
        let list = output["folder_column_layout"].as_array().unwrap();
        assert_eq!(list.len(), 24);
        assert_eq!(list[0]["key"], "viewer_reading_status");
        assert_eq!(list[2], json!({"key":"size", "visible":false, "width":40}));
        assert_eq!(list[3]["width"], 600);
        assert_eq!(output["folder_saved_layouts"]["선택"]["groupKey"], "series");
        assert!(!output.to_string().contains("private"));
    }
}
