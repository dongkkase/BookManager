use super::*;

/// Match the reader's first-sentence label, with a limit measured in UTF-16.
fn sentence(text: &str, limit: usize) -> String {
    let mut label = String::new();
    let mut units = 0;
    for word in text.split_whitespace() {
        if !label.is_empty() {
            if label.ends_with(['.', '!', '?', '。', '！', '？']) || units == limit { break; }
            label.push(' ');
            units += 1;
        }
        for ch in word.chars() {
            units += ch.len_utf16();
            if units > limit { return label; }
            label.push(ch);
        }
    }
    label
}

impl Flow {
    pub(super) fn bookmark_mode(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(Self::Auto),
            "single" => Some(Self::Single),
            "spread" => Some(Self::Spread),
            "scroll" => Some(Self::Scroll),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self { Self::Auto => "auto", Self::Single => "single", Self::Spread => "spread", Self::Scroll => "scroll" }
    }
}

impl Reader {
    fn bookmark_label(&self) -> String {
        match self.session.kind {
            "comic" => {
                let name = self.facing.names.get(self.page).and_then(|name| name.rsplit(['/', '\\']).next())
                    .filter(|name| !name.is_empty()).map(|name| name.nfc().collect::<String>())
                    .unwrap_or_else(|| format!("Page {}", self.page + 1));
                format!("{}p - {name}", self.page + 1)
            }
            "pdf" => format!("{}p - {}", self.page + 1, sentence(&self.session.name(), usize::MAX)),
            _ => self.text_at(self.page).map(|t| sentence(&t.value, 80)).filter(|s| !s.is_empty())
                .unwrap_or_else(|| sentence(&self.session.name(), 80)),
        }
    }

    pub(super) fn add_bookmark(&mut self) {
        if self.count() == 0 || self.reflowing { return; }
        let text = self.bookmark_label();
        let mut extra = serde_json::Map::new();
        extra.insert("flowMode".into(), self.prefs.mode.name().into());
        if self.scrolling() {
            extra.insert("scrollPercent".into(), json!(self.scroll_percent() * 100.));
            let (origin, fraction) = self.scroll_checkpoint();
            if self.session.kind == "comic" {
                extra.insert("comicScrollPosition".into(), json!({"pageIndex": origin, "offsetRatio": fraction}));
            } else if origin == self.page {
                extra.insert("nativeScrollFraction".into(), json!(fraction));
            }
        }
        self.session.marks.insert(0, Mark {
            page_index: self.page, loc: self.loc(self.page), start: 0, end: 0, text, color: 0,
            created_at: chrono::Local::now().to_rfc3339(), imported: None, source_id: None, marker_color: None, extra,
        });
        self.save();
    }

    pub(super) fn follow_mark(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(mark) = self.session.marks.iter().chain(&self.session.highlights).nth(index) else { return false; };
        let is_bookmark = index < self.session.marks.len();
        let page = mark.page_index;
        let comic_page = mark.extra.get("comicScrollPosition").and_then(|v| v["pageIndex"].as_u64())
            .and_then(|p| usize::try_from(p).ok());
        let fraction = mark.extra.get("comicScrollPosition").and_then(|v| v["offsetRatio"].as_f64())
            .or_else(|| mark.extra.get("nativeScrollFraction").and_then(Value::as_f64));
        let percent = mark.extra.get("scrollPercent").and_then(Value::as_f64);
        let mode = mark.extra.get("flowMode").and_then(Value::as_str).and_then(Flow::bookmark_mode);
        if is_bookmark && self.session.kind != "pdf" && let Some(mode) = mode && self.prefs.mode != mode {
            self.prefs.set_mode(mode);
            self.relayout(w, cx);
        }
        if self.reflowing {
            self.session.requested_mark = Some(index);
            return true;
        }
        let (page, offset) = if self.scrolling() && is_bookmark && fraction.is_none() && let Some(p) = percent {
            self.scroll_target(p / 100.)
        } else {
            let page = if is_bookmark && self.scrolling() && self.session.kind == "comic" {
                comic_page.unwrap_or(page)
            } else { page };
            (page, fraction.unwrap_or_default().clamp(0., 1.) as f32)
        };
        if self.prefs.mode == Flow::Auto && self.facing.decided.is_none() && self.session.kind == "comic" {
            self.facing.resume = Some((page, offset));
        }
        self.jump_at(page, offset, w, cx);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmark_excerpt_joins_wrapped_lines_and_stops_after_the_first_sentence() {
        assert_eq!(sentence("  해안 산책록 /\n01 파도   소리\n아직 문을 열지 않았다.\n다음.", 80),
            "해안 산책록 / 01 파도 소리 아직 문을 열지 않았다.");
        assert_eq!(sentence("제1.2권!\t다음 문장", 80), "제1.2권!");
        assert_eq!(sentence("바다𠀀 다음 문장", 3), "바다");
        assert_eq!(sentence("  \t\n", 80), "");
    }
}
