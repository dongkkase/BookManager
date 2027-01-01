//! EPUB authoring uses the same catalog as the text cleaner, but exposes uniform
//! skin tones, IME categories and a separate list of recently inserted values.
use super::*;

const IME: &[(&str, &str)] = &[
    ("ime:ㄱ", "ㄱ · 문장 부호"),
    ("ime:ㄴ", "ㄴ · 괄호"),
    ("ime:ㄷ", "ㄷ · 수학 기호"),
    ("ime:ㄹ", "ㄹ · 단위·통화"),
    ("ime:ㅁ", "ㅁ · 기호"),
    ("ime:ㅂ", "ㅂ · 선·테두리"),
    ("ime:ㅅ", "ㅅ · 원·괄호 한글"),
    ("ime:ㅇ", "ㅇ · 원·괄호 영문·숫자"),
    ("ime:ㅈ", "ㅈ · 전각·로마 숫자"),
    ("ime:ㅊ", "ㅊ · 분수·위아래 첨자"),
    ("ime:ㅋ", "ㅋ · 한글 자모"),
    ("ime:ㅌ", "ㅌ · 옛한글"),
    ("ime:ㅍ", "ㅍ · 전각 영문"),
    ("ime:ㅎ", "ㅎ · 그리스 문자"),
    ("ime:ㄲ", "ㄲ · 라틴 문자"),
    ("ime:ㄸ", "ㄸ · 히라가나"),
    ("ime:ㅃ", "ㅃ · 가타카나"),
    ("ime:ㅆ", "ㅆ · 키릴 문자"),
];
pub(super) const RECENT: &[(&str, &str)] = &[("", "전체"), ("recent", "최근 사용")];
pub(super) const TONES: &[(&str, &str)] = &[
    ("0", "기본"),
    ("1", "밝은 피부색"),
    ("2", "약간 밝은 피부색"),
    ("3", "중간 피부색"),
    ("4", "약간 어두운 피부색"),
    ("5", "어두운 피부색"),
    ("6", "모든 피부색 (혼합 포함)"),
];
type Groups = Vec<(&'static str, &'static str)>;
static CHARACTERS: LazyLock<Groups> = LazyLock::new(|| [RECENT, IME, &GROUPS[1..]].concat());
static PICTURES: LazyLock<Groups> = LazyLock::new(|| [RECENT, &EMOJI[1..]].concat());

pub(super) const QUOTE_CHIPS: [(&[&str], &str); 6] = [
    (&["“"], "여는 큰따옴표"), (&["”"], "닫는 큰따옴표"),
    (&["‘"], "여는 작은따옴표"), (&["’"], "닫는 작은따옴표"),
    (&["“", "”"], "큰따옴표로 감싸기"), (&["‘", "’"], "작은따옴표로 감싸기"),
];

pub(super) struct Chapter {
    pub active: bool,
    pub tone: usize,
    pub tone_button: FocusHandle,
    pub tone_anchor: Rc<std::cell::Cell<Bounds<Pixels>>>,
    pub(super) help: bool,
    pub(super) recent: Vec<usize>,
    changed: bool,
}

fn path(emoji: bool) -> PathBuf {
    profile::root().join(if emoji { "epub-emoji-recent.json" } else { "epub-symbols-recent.json" })
}

fn recent_indices(entries: &[Item], values: &[String]) -> Vec<usize> {
    let mut indices = vec![];
    for value in values {
        if let Some(i) = entries.iter().position(|entry| entry.value == value) && !indices.contains(&i) {
            indices.push(i);
            if indices.len() == 20 { break; }
        }
    }
    indices
}

impl Chapter {
    pub(super) fn new(cx: &Context<Desk>) -> Self {
        Self { active: false, tone: 0, tone_button: cx.focus_handle().tab_stop(true),
            tone_anchor: Rc::default(), help: false, recent: vec![], changed: false }
    }

    pub(super) fn open(&mut self, active: bool, emoji: bool) {
        self.active = active;
        self.tone = 0;
        self.help = false;
        self.changed = false;
        if !active { return; }
        self.recent.clear();
        let file = path(emoji);
        if file.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() <= 8192)
            && let Ok(bytes) = std::fs::read(file)
            && let Ok(values) = serde_json::from_slice::<Vec<String>>(&bytes) {
            self.recent = recent_indices(&TABLE.types[usize::from(emoji)], &values);
        }
    }

    pub(super) fn groups(&self, emoji: bool) -> &'static [(&'static str, &'static str)] {
        if emoji { &PICTURES } else { &CHARACTERS }
    }

    pub(super) fn search(&self, emoji: bool, query: &str, category: &str) -> Vec<usize> {
        if category == "recent" {
            let matches = TABLE.search(emoji, query, "");
            return self.recent.iter().copied().filter(|i| matches.contains(i)).collect();
        }
        let mut results = TABLE.search(emoji, query, category);
        if emoji && self.tone < TONES.len() - 1 {
            results.retain_mut(|i| {
                let Some(skins) = TABLE.families[*i] else { return false; };
                if self.tone > 0 { *i += skins[self.tone - 1]; }
                true
            });
        }
        results
    }
}

impl Desk {
    pub(in crate::work::tools::cleaner) fn store_chapter_characters(&self) {
        let p = &self.txt().symbols;
        if !p.chapter.active || !p.chapter.changed { return; }
        let entries = &TABLE.types[usize::from(p.emoji)];
        let values: Vec<_> = p.chapter.recent.iter().map(|&i| entries[i].value).collect();
        if let Ok(data) = serde_json::to_vec(&values) {
            let _ = profile::publish(&path(p.emoji), &data);
        }
    }

    pub(super) fn insert_chapter_character(&mut self, values: &[&str], w: &mut Window, cx: &mut Context<Self>) {
        let (selected, before) = self.writer_symbol_selection(cx);
        let pair = match values[0] {
            "“" => Some(('“', '”')), "‘" => Some(('‘', '’')), _ => None,
        };
        let mut inserted = values.to_vec();
        if let Some(pair) = pair && (selected || values.len() > 1) {
            self.writer_insert_pair(pair, w, cx);
            if values.len() == 1 { inserted.push(if pair.0 == '“' { "”" } else { "’" }); }
        } else { self.writer_insert_symbol(values[0], w, cx); }
        if self.writer_symbol_selection(cx).1 == before { return; }
        let p = &mut self.txt_mut().symbols;
        let list = &TABLE.types[usize::from(p.emoji)];
        let mut start: Vec<_> = inserted.iter().filter_map(|value| list.iter().position(|item| item.value == *value)).collect();
        if let Some(&last) = start.last() { p.last = list[last].display.to_owned(); }
        p.chapter.recent.retain(|i| !start.contains(i));
        start.append(&mut p.chapter.recent);
        start.truncate(20);
        p.chapter.recent = start;
        p.chapter.changed = true;
        if p.category == "recent" { p.results = p.chapter.search(p.emoji, &p.query, "recent"); }
        cx.notify();
    }
}

impl Desk {
    fn chapter_quotes(&self, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let open = self.txt().symbols.chapter.help;
        let inner = (width - 26.).max(1.);
        let narrow = self.width <= 630.;
        let single = if narrow { (inner - 18.) / 4. } else { 42. };
        let double = if narrow { (inner - 6.) / 2. } else { (inner - 4. * single - 30.) / 2. };
        let mut actions = row().w_full().gap(px(6.)).flex_none().when(narrow, |n| n.flex_wrap());
        let font = style::Lettering::workspace(12., 400., c.ink);
        let symbol_size = interface::size(23.);
        for (i, &(values, title)) in QUOTE_CHIPS.iter().enumerate() {
            let pair = values.len() > 1;
            let face = values.join("…");
            let run = gpui::TextRun {
                len: face.len(), font: character_font(false), color: rgb(c.ink).into(),
                background_color: None, underline: None, strikethrough: None,
            };
            let glyph = w.text_system().shape_line(face.into(), px(symbol_size), &[run], None);
            let glyph = style::Lettering::space(glyph, None, px(-0.018 * interface::size(13.)));
            let available = (double - 14. - f32::from(glyph.width)).max(1.);
            let key = shell::BarButton::ToolAction("character-quote", i);
            let over = self.bar_hover.amount(key);
            let mut chip = center().w(px(if pair { double } else { single })).flex_none()
                .py(px(6.)).px(px(3.)).border_1().rounded(px(7.)).gap(px(6.))
                .border_color(rgb(mix(c.line, c.accent, over))).bg(rgb(mix(c.card, c.tint, over)))
                .child(style::shaped_caption(glyph, symbol_size));
            if pair {
                let lines = font.normal_lines(interface::tr(title), px(available), None, w);
                let mut title = col().items_center().flex_none();
                for text in lines {
                    let height = style::shaped_height(&text, w);
                    title = title.child(style::shaped_caption(text, height));
                }
                chip = chip.child(title);
            }
            let control = click(chip, ("character-quote", i), cx, move |s, w, cx| s.insert_chapter_character(values, w, cx));
            let control = self.bar_button(control, key, cx);
            let tip = if pair { interface::tr(title).to_owned() } else {
                TABLE.types[0].iter().find(|item| item.value == values[0])
                    .map_or_else(|| interface::tr(title).to_owned(), |item| item.title(true, false))
            };
            actions = actions.child(explain(control, tip, c));
        }
        let summary = style::Lettering::workspace(12., 400., c.muted).shape(interface::tr("따옴표 사용법과 단축키"), w);
        let height = style::shaped_height(&summary, w);
        let toggle = row().gap(px(font.size * 0.28)).h(px(height))
            .child(icon(if open { "ChevronDown" } else { "ChevronRight" }, font.size * 0.8, c.muted))
            .child(style::shaped_caption(summary, height));
        let toggle = click(toggle, "chapter-quote-help", cx, |s, _, cx| {
            s.txt_mut().symbols.chapter.help = !s.txt().symbols.chapter.help;
            cx.notify();
        });
        let title = style::Lettering::workspace(12., 700., c.ink).shape(interface::tr("따옴표 빠른 입력"), w);
        let base = style::Lettering::workspace(13., 400., c.ink).shape("Ag", w);
        let title_height = style::shaped_height(&base, w).max(style::shaped_height(&title, w));
        let mut quick = col().w_full().flex_none().rounded(px(10.)).border_1().border_color(rgb(c.line))
            .bg(rgb(c.panel)).p(px(12.)).gap(px(8.)).child(style::shaped_caption(title, title_height))
            .child(actions.items_stretch()).child(row().w_full().mt(px(2.)).child(toggle));
        if open {
            let font = style::Lettering::workspace(11., 400., c.muted);
            let hint = interface::tr("선택한 글은 여는 따옴표나 감싸기 버튼으로 감쌀 수 있습니다. 본문에서 일반 따옴표 키를 눌러도 선택한 글을 같은 모양의 따옴표로 감쌉니다. 감싸기 버튼은 선택한 글이 없으면 쌍을 넣고 사이에 커서를 둡니다.");
            for text in [hint, &self.quote_shortcuts()] {
                quick = quick.child(style::shaped_paragraph(font.normal_lines(text, px(inner), None, w), inner, font.size * 1.7));
            }
        }
        quick
    }

    fn skin_tones(&self, compact: bool, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.txt().symbols.chapter;
        let anchor = p.tone_anchor.clone();
        let field = row().relative().h(px(if compact { 34. } else { 38. })).w_full().px(px(11.))
            .rounded(px(7.)).border_1().border_color(rgb(c.edge)).bg(rgb(c.card))
            .child(line(TONES[p.tone].1, 13., 460., c.ink).flex_1()).child(icon("ChevronDown", 12., c.muted))
            .when(p.tone_button.is_focused(w), |n| n.child(style::visible_ring(c.accent, 11., 5.)))
            .child(canvas(move |r, _, _| anchor.set(r), |_, _, _, _| ()).absolute().inset_0())
            .id("emoji-tone").track_focus(&p.tone_button).cursor_pointer()
            .hover(move |n| n.border_color(rgb(c.accent)))
            .on_mouse_down(MouseButton::Left, cx.listener(|d, _, w, cx| {
                w.prevent_default();
                d.toggle_symbol_menu(Filter::Tone, w, cx);
                cx.stop_propagation();
            }));
        let heading = style::Lettering::workspace(12., 550., c.muted).shape(interface::tr("피부색"), w);
        let height = style::shaped_height(&heading, w);
        col().w_full().flex_none().gap(px(7.)).child(style::shaped_caption(heading, height)).child(field)
    }

    pub(super) fn chapter_character_body(&self, pad: f32, compact: bool, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.txt().symbols;
        let grid_h = self.symbol_height();
        let gutter = self.symbol_body_gutter();
        let width = (self.symbol_dialog_width() - 2. - pad * 2. - gutter).max(1.);
        let hint = |text: String| {
            let font = style::Lettering::workspace(11., 400., c.muted);
            style::shaped_paragraph(font.normal_lines(&text, px(width), None, w), width, font.size * 1.7)
        };
        let mut body = col().id("chapter-characters").w_full().min_h_0().flex_auto().overflow_y_scroll()
            .smooth_scroll(&self.keys.scroll).p(px(pad)).pr(px(pad + gutter)).gap(px(14.))
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
            .child(hint(interface::tr("문자를 누르면 커서 위치에 삽입됩니다. 창을 닫지 않고 여러 문자를 연속해서 넣을 수 있습니다.").to_owned()));
        if p.emoji {
            let count = TABLE.families.iter().flatten().count();
            body = body.child(hint(crate::interface::translated!("기본 {}개 · 피부색 조합 포함 {}개. 한국어·영어로 검색하거나 분류를 골라보세요.",
                number(count), number(TABLE.types[1].len()))));
        } else {
            body = body.child(self.chapter_quotes(width, w, cx)).child(hint(interface::tr("윈도우의 자음+한자 특수문자도 사용할 수 있습니다. 분류에서 자음을 고르거나 ㅁ, ㅇ처럼 검색하세요.").to_owned()));
        }
        body = body.child(self.symbol_filters(w, cx)).when(p.emoji, |n| n.child(self.skin_tones(compact, w, cx)))
            .child(self.symbol_grid(grid_h, w, cx));
        let mut count = crate::interface::translated!("{} 개", number(p.results.len()));
        if !p.last.is_empty() {
            count.push(' ');
            count.push_str(&crate::interface::translated!("· {} 삽입됨", p.last));
        }
        let text = style::Lettering::workspace(13., 650., c.button);
        let close = center().h(px((text.size * 1.4 + 14.).max(36.))).px(px(14.)).rounded(px(9.)).bg(rgb(c.accent))
            .child(style::shaped_caption(text.shape(interface::tr("닫기"), w), text.size * 1.4));
        let close = click(close, "symbol-done", cx, Self::close_txt_dialog)
            .hover(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.12)))).active(|n| n.opacity(0.83));
        let footer = row().w_full().flex_none().px(px(pad)).py(px(if compact { 10. } else { 14. })).gap(px(7.))
            .border_t_1().border_color(rgb(c.line)).child(line(count, 12., 460., c.ink).flex_1()).child(close);
        let scroll = self.keys.scroll.clone();
        let geometry = |s: &ScrollHandle| (s.bounds().size.height, s.max_offset().y, s.offset().y);
        let measured = geometry(&scroll);
        let entity = cx.entity_id();
        let pane = col().relative().w_full().flex_auto().min_h_0().child(body)
            .child(self.scroll_thumb(&scroll, f32::from(measured.0), 77, cx))
            .on_children_prepainted(move |_, w, _| {
                if geometry(&scroll) != measured { w.on_next_frame(move |_, cx| cx.notify(entity)); }
            });
        col().w_full().flex_auto().min_h_0().child(pane).child(footer)
    }
}

#[cfg(test)]
mod tests {
    use super::{TABLE, TONES, recent_indices};

    #[test]
    fn chapter_titles_include_consonants_in_catalog_order() {
        let full_f = TABLE.types[0].iter().find(|item| item.value == "Ｆ").unwrap();
        assert_eq!(TABLE.ime.get(full_f.value).unwrap(), "ㄹㅍ");
        let title = full_f.title(true, false);
        assert!(title.contains("U+FF26 · ㄹ+") && title.contains(" · ㅍ+"));
        assert!(!full_f.title(false, false).contains(" · ㄹ+"));
        let quote = TABLE.types[0].iter().find(|item| item.value == "“").unwrap();
        assert!(quote.title(true, false).contains("U+201C · ㄴ+"));
        assert!(!quote.title(true, false).contains("left double quote"));
    }

    #[test]
    fn uniform_tones_use_catalog_values_including_zwj_sequences() {
        let entries = &TABLE.types[1];
        assert_eq!(TABLE.families.iter().flatten().count(), 1914);
        assert_eq!(TABLE.families.len(), entries.len());
        let mut mixed = false;
        for (base, offsets) in TABLE.families.iter().enumerate() {
            let Some(offsets) = offsets else { continue; };
            if offsets.last().unwrap() > &5 { mixed = true; }
            for (j, &offset) in offsets.iter().enumerate() {
                if offset == 0 { continue; }
                let glyph = entries[base + offset].value;
                assert!(TABLE.families[base + offset].is_none());
                let tones: Vec<_> = glyph.chars().filter(|c| ('\u{1f3fb}'..='\u{1f3ff}').contains(c)).collect();
                assert!(!tones.is_empty());
                assert!(tones.iter().all(|&ch| ch as usize == 0x1f3fb + j));
            }
        }
        assert_eq!(TONES.len(), 7);
        assert!(mixed);
    }

    #[test]
    fn recent_symbols_keep_order_ignore_unknown_values_and_cap_at_twenty() {
        let entries = &TABLE.types[0];
        let mut data = vec![entries[2].value.to_owned(), "unknown".into(), entries[2].value.to_owned()];
        data.extend(entries.iter().take(35).map(|entry| entry.value.to_owned()));
        let result = recent_indices(entries, &data);
        assert_eq!(result.len(), 20);
        assert_eq!(&result[..5], &[2, 0, 1, 3, 4]);
    }
}
