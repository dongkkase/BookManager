use super::*;
use super::draft::Edit;
use super::super::{format::Style, rack::menus::{self, BLOCKS, INLINE, MARKERS, PARAGRAPHS}};

const FORMATS: [(&str, &[(&str, &str)]); 6] = [
    ("base", &[("paragraph", "본문"), ("heading1", "제목 1"), ("heading2", "제목 2"), ("heading3", "제목 3"),
        ("heading4", "제목 4"), ("heading5", "제목 5"), ("heading6", "제목 6")]),
    ("font", &[("inherit", "기본 설정 따르기"), ("serif", "명조 계열"), ("sans-serif", "고딕 계열"), ("monospace", "고정폭")]),
    ("bold", &[("", "기본 설정 따르기"), ("true", "사용"), ("false", "해제")]),
    ("italic", &[("", "기본 설정 따르기"), ("true", "사용"), ("false", "해제")]),
    ("alignment", &[("", "기본 설정 따르기"), ("left", "왼쪽"), ("center", "가운데"), ("right", "오른쪽"), ("justify", "양쪽")]),
    ("indentLevel", &[]),
];

fn value(raw: &str) -> Value {
    match raw { "" => Value::Null, "true" => json!(true), "false" => json!(false), _ => json!(raw) }
}

impl Manager {
    pub(in crate::work::tools::writer) fn option_count(&self, k: usize) -> usize {
        if !self.body_mode() { return if k == 5 { 9 } else { FORMATS[k].1.len() }; }
        match k {
            0 => 3,
            1 => PARAGRAPHS.len() + self.formats.as_ref().map_or(0, |f| f.records.len()),
            2 => BLOCKS.len() + INLINE.len(),
            _ => MARKERS.len(),
        }
    }

    pub(in crate::work::tools::writer) fn option_text(&self, k: usize, i: usize) -> String {
        let name = if !self.body_mode() {
            if k == 5 { return format!("{}em", i * 2); }
            FORMATS[k].1[i].1
        } else {
            match k {
                0 => ["전체", "기본 제공", "내 템플릿"][i],
                1 if i < PARAGRAPHS.len() => PARAGRAPHS[i].1,
                1 => return self.formats.as_ref().and_then(|l| l.records.get(i - PARAGRAPHS.len()))
                    .map_or_else(String::new, |item| item.name().to_owned()),
                2 if i < BLOCKS.len() => BLOCKS[i].1,
                2 => INLINE[i - BLOCKS.len()].1,
                _ => MARKERS[i].1,
            }
        };
        interface::tr(name).to_owned()
    }

    pub(in crate::work::tools::writer) fn option_index(&self, k: usize, cx: &App) -> usize {
        if !self.body_mode() {
            if k == 5 { return self.format.0["indentLevel"].as_u64().unwrap_or(0).min(8) as usize; }
            let (key, choices) = FORMATS[k];
            return choices.iter().position(|&(raw, _)| self.format.0[key] == value(raw)).unwrap_or_default();
        }
        if k == 0 { return self.filter; }
        let Some(s) = &self.session else { return 0; };
        let at = self.body.read(cx).range().start;
        let node = &s.flow.row(at).node;
        if k == 1 {
            if let Some(id) = node.attrs["paragraphFormat"]["id"].as_str()
                && let Some(i) = self.formats.as_ref().and_then(|f| f.records.iter().position(|item| item.id() == id)) {
                return PARAGRAPHS.len() + i;
            }
            return menus::paragraph(s, at);
        }
        let marks = s.marks(at);
        let marked = |kind: &str, preset: &str| marks.iter().any(|m| m.kind == kind && m.attrs["preset"] == preset);
        if k == 2 {
            if let Some(i) = INLINE.iter().position(|&(key, _)| marked("inlineStyle", key)) { return i + BLOCKS.len(); }
            return BLOCKS.iter().position(|&(key, _)| node.attr("blockStyle") == key).unwrap_or_default();
        }
        MARKERS.iter().position(|&(key, ..)| marked("highlight", key)).unwrap_or(MARKERS.len() - 1)
    }
}

impl Desk {
    pub(in crate::work::tools::writer) fn preset_option(&mut self, k: usize, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let m = &mut self.studio_mut().presets;
        if m.confirm.is_some() || i >= m.option_count(k) || m.composing(cx) { return; }
        if !m.body_mode() {
            let (key, choices) = FORMATS[k];
            m.format.0[key] = if k == 5 {
                m.inputs[4].update(cx, |f, cx| f.set(&i.to_string(), w, cx));
                json!(i)
            } else { value(choices[i].0) };
            m.info.clear();
            return;
        }
        if k == 0 {
            m.filter = i;
            self.keys.inner.set_offset(Point::default());
            return;
        }
        let edit = match k {
            1 if i <= 6 => Edit::Text(Style::Heading(i as u8)),
            1 if i == 7 => Edit::Text(Style::Paragraph(Block::Quote)),
            1 if i == 8 => Edit::Text(Style::Paragraph(Block::Code)),
            1 => Edit::Custom(i - PARAGRAPHS.len()),
            2 if i < BLOCKS.len() => {
                let key = BLOCKS[i].0;
                let on = m.session.as_ref().is_some_and(|s| {
                    s.flow.row(m.body.read(cx).range().start).node.attr("blockStyle") == key
                });
                Edit::Text(Style::Paragraph(Block::Style(if on { "" } else { key })))
            }
            2 => Edit::Preset("inlineStyle", INLINE[i - BLOCKS.len()].0),
            _ => Edit::Preset("highlight", MARKERS[i].0),
        };
        self.draft_edit(edit, w, cx);
    }

    pub(in crate::work::tools::writer) fn reveal_preset_input(&self, w: &Window, cx: &App) {
        let m = &self.studio().presets;
        let focused = [&m.name, &m.description].into_iter().chain(m.inputs.iter())
            .find(|field| field.focus_handle(cx).is_focused(w));
        let rect = if let Some(field) = focused { field.read(cx).rendered_bounds() }
        else if m.body.focus_handle(cx).is_focused(w) { Some(m.body.read(cx).viewport()) }
        else {
            self.option_target(w).and_then(|(name, bounds)| {
                (matches!(name, "preset-ink" | "preset-clear" | "tmpl-tool")
                    || name == "preset-options" && !m.body_mode()).then_some(bounds)
            })
        };
        if let Some(b) = rect { keyboard::reveal(&m.details, b.dilate(px(8.))); }
    }
}
