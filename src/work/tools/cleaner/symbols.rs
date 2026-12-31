//! Read the static BookManager character catalog only when the picker opens.
use super::*;
use std::sync::LazyLock;
mod chapter;

const GROUPS: &[(&str, &str)] = &[
    ("", "전체"),
    ("punctuation", "문장 부호"),
    ("symbols", "기호"),
    ("brackets", "괄호"),
    ("math", "수학·그리스 문자"),
    ("greek", "그리스 문자"),
    ("fractions", "분수·위아래 첨자"),
    ("arrows", "화살표"),
    ("currency", "통화·저작권"),
    ("units", "단위·통화"),
    ("letters", "라틴 문자"),
    ("fullwidthLatin", "전각 영문"),
    ("boxDrawing", "선·테두리"),
    ("enclosedHangul", "원·괄호 한글"),
    ("enclosedAlphanumeric", "원·괄호 영문·숫자"),
    ("numbers", "전각·로마 숫자"),
    ("hangul", "한글 자모"),
    ("oldHangul", "옛한글"),
    ("hiragana", "히라가나"),
    ("katakana", "가타카나"),
    ("cyrillic", "키릴 문자"),
];

const EMOJI: &[(&str, &str)] = &[
    ("", "전체"),
    ("faces", "표정"),
    ("people", "사람·손짓"),
    ("nature", "동물·자연"),
    ("food", "음식"),
    ("travel", "여행·날씨"),
    ("objects", "사물"),
    ("activities", "활동·스포츠"),
    ("hearts", "하트"),
    ("symbols", "기호"),
    ("flags", "국기·깃발"),
];

struct Item {
    value:&'static str,
    display:&'static str,
    name:&'static str,
    categories:&'static str,
    keyword:String,
}

#[derive(Default)]
struct Catalog {
    types:[Vec<Item>;2],
    keys:HashMap<&'static str,Vec<usize>>,
    families: Vec<Option<[usize; 5]>>,
}
static TABLE:LazyLock<Catalog>=LazyLock::new(||{
    let mut table=Catalog::default();
    let mut values=HashMap::new();
    for row in include_str!("../../../manuscript/characters.tsv").lines() {
        let mut parts=row.split('\t');
        let Some(kind)=parts.next() else {continue;};
        let Some(value)=parts.next() else {continue;};
        if kind == "T" {
            let base = value.parse::<usize>().expect("emoji family");
            let mut numbers = parts.map(|s| s.parse::<usize>().expect("emoji offset"));
            let count = numbers.next().unwrap();
            table.families[base] = Some(std::array::from_fn(|_| numbers.next().unwrap()));
            table.families[base + 1..=base + count].fill(None);
        } else if kind=="I" {
            table.keys.insert(value,parts.filter_map(|v|values.get(v).copied()).collect());
        } else {
            let list=&mut table.types[usize::from(kind=="E")];
            if kind=="S" {values.insert(value,list.len());}
            if kind == "E" { table.families.push(Some([0; 5])); }
            let (Some(display),Some(name),Some(categories),Some(extra))=(parts.next(),parts.next(),parts.next(),parts.next()) else {continue;};
            list.push(Item{value,display,name,categories,keyword:format!("{value} {name} {extra}").to_lowercase()});
        }
    }
    table
});

impl Catalog {
    fn search(&self,emoji:bool,query:&str,category:&str)->Vec<usize> {
        let mut needle=query.trim().to_lowercase();
        let compact=needle.split_whitespace().collect::<String>();
        let key=compact.strip_suffix("hanja").or_else(||compact.strip_suffix("한자")).unwrap_or(&compact).trim_end_matches('+');
        let group=if emoji {None} else if category.is_empty() {self.keys.get(key)}
            else {category.strip_prefix("ime:").and_then(|v|self.keys.get(v))};
        let data=&self.types[usize::from(emoji)];
        if let Some(g)=group {
            if self.keys.get(key)==Some(g) {needle.clear();}
            return g.iter().copied().filter(|&i|data[i].keyword.contains(&needle)).collect();
        }
        data.iter().enumerate().filter(|(_,item)| (category.is_empty() || item.categories.split(',').any(|s|s==category))
            && item.keyword.contains(&needle)).map(|(i,_)|i).collect()
    }
}

pub(super) struct Picker {
    pub(super) return_to: Option<FocusHandle>,
    field: Entity<TextInput>,
    category_button: FocusHandle,
    anchor: Rc<std::cell::Cell<Bounds<Pixels>>>,
    menu: Option<usize>,
    grid: FocusHandle,
    emoji: bool,
    chapter: chapter::Chapter,
    category: &'static str,
    query: String,
    results: Vec<usize>,
    selected: usize,
    last: String,
}

impl Picker {
    pub fn new(cx: &mut Context<Desk>) -> Self {
        let field = cx.new(|cx| TextInput::clipped_search("문자·이름 검색", cx));
        cx.observe(&field, |s, f, cx| {
            if !matches!(s.menu, Menu::TxtSymbols(_)) { return; }
            let query = f.read(cx).content.to_string();
            if s.txt().symbols.query != query {
                s.txt_mut().symbols.query = query;
                s.reset_symbols();
                cx.notify();
            }
        }).detach();
        Self {
            return_to: None, field, category_button: cx.focus_handle().tab_stop(true), anchor: Rc::default(),
            grid: cx.focus_handle().tab_stop(true), menu: None, emoji: false, category: "", chapter: chapter::Chapter::new(cx),
            query: String::new(), results: Vec::new(), selected: 0, last: String::new(),
        }
    }

    #[cfg(feature = "visual-checks")]
    pub(super) fn report(&self, w: &Window) -> serde_json::Value {
        serde_json::json!({"items":self.results.len(), "at":self.selected, "inserted": !self.last.is_empty(),
            "group":self.category, "dropdown":self.menu, "grid":self.grid.is_focused(w),
            "category":self.category_button.is_focused(w), "tone":self.chapter.tone, "skin":self.chapter.tone_button.is_focused(w),
            "value":self.results.get(self.selected).map(|&i| TABLE.types[usize::from(self.emoji)][i].value), "recent":self.chapter.recent.len()})
    }

    fn groups(&self) -> &'static [(&'static str, &'static str)] {
        if self.chapter.active { self.chapter.groups(self.emoji) } else if self.emoji { EMOJI } else { GROUPS }
    }

    fn group(&self) -> usize {
        self.groups().iter().position(|(key, _)| *key == self.category).unwrap_or(0)
    }
}

impl Desk {
    fn reset_symbols(&mut self) {
        self.cleaner_scroll(29).set_offset(point(px(0.), px(0.)));
        let p = &mut self.txt_mut().symbols;
        p.results = if p.chapter.active { p.chapter.search(p.emoji, &p.query, p.category) }
            else { TABLE.search(p.emoji, &p.query, p.category) };
        p.selected = 0;
        p.menu = None;
    }

    #[cfg(feature = "visual-checks")]
    pub(in crate::work::tools) fn character_query(&self, text: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.txt().symbols.field.update(cx, |v, cx| v.set(text, w, cx));
    }

    pub(in crate::work::tools) fn show_symbols(&mut self, emoji: bool, w: &mut Window, cx: &mut Context<Self>) {
        let writer = self.work.tools.current == Tool::Writer;
        self.txt_mut().symbols.return_to = if writer || self.focus.is_focused(w) { None } else { w.focused(cx) };
        self.pop(Menu::TxtSymbols(emoji), w, cx);
        let p = &mut self.txt_mut().symbols;
        p.chapter.open(writer, emoji);
        p.field.update(cx, |f, cx| {
            f.placeholder = if emoji { "문자·이름 검색" } else { "문자·이름·자음 검색 (예: ㅁ, ㎡)" }.into();
            f.set("", w, cx);
        });
        p.emoji = emoji;
        p.category = "";
        p.query.clear();
        p.last.clear();
        p.field.focus_handle(cx).focus(w, cx);
        self.reset_symbols();
    }

    fn insert_symbol(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.txt_mut().symbols;
        let Some(&n) = p.results.get(i) else { return; };
        let item = &TABLE.types[usize::from(p.emoji)][n];
        p.last = item.display.to_owned();
        p.selected = i;
        p.grid.focus(w, cx);
        if self.work.tools.current == Tool::Writer {
            self.insert_chapter_character(&[item.value], w, cx);
        } else { self.txt_insert(item.value, None, w, cx); }
    }

    fn select_symbol_group(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.txt_mut().symbols;
        if p.chapter.picking_tone {
            p.chapter.tone = index;
            p.chapter.tone_button.focus(w, cx);
            p.chapter.picking_tone = false;
            self.reset_symbols();
            cx.notify();
        } else if let Some(&(key, _)) = p.groups().get(index) {
            p.category = key;
            p.category_button.focus(w, cx);
            self.reset_symbols();
            cx.notify();
        }
    }

    fn move_symbol_group(&mut self, index: usize) {
        self.txt_mut().symbols.menu = Some(index);
        let scroll = self.cleaner_scroll(30);
        let row = px(interface::row_height(29.));
        let height = scroll.bounds().size.height.max(row * 7.);
        let top = row * index as f32;
        let y = (-scroll.offset().y).clamp((top + row - height + px(6.)).max(px(0.)).min(top), top);
        scroll.set_offset(point(px(0.), -y));
    }

    fn symbol_columns(&self) -> usize {
        let padding = if self.symbol_compact() { 14. } else { 22. };
        let room = self.symbol_dialog_width() - 2. - 2. * padding - 10.;
        ((room + 6.) / 48.).floor().max(1.) as usize
    }

    pub(super) fn symbol_compact(&self) -> bool {
        if self.work.tools.current == Tool::Writer { self.width <= 700. || self.height <= 650. }
        else { self.width <= 560. || self.height <= 580. }
    }

    pub(super) fn symbol_dialog_width(&self) -> f32 {
        (self.width - 32.).clamp(1., 700.)
    }

    fn move_symbol(&mut self, target: usize) {
        let i = target.min(self.txt().symbols.results.len().saturating_sub(1));
        self.txt_mut().symbols.selected = i;
        let scroll = self.cleaner_scroll(29);
        let height = scroll.bounds().size.height.max(px(40.));
        let top = px((i / self.symbol_columns()) as f32 * 46.);
        let y = (-scroll.offset().y).clamp((top + px(40.) - height).max(px(0.)), top);
        scroll.set_offset(point(px(0.), -y));
        keyboard::reveal(&self.keys.scroll, scroll.bounds());
    }

    pub(crate) fn symbol_tab(&mut self, reverse: bool, entering: bool, w: &Window) -> bool {
        let p = &self.txt().symbols;
        if p.menu.is_some() {
            self.txt_mut().symbols.menu = None;
            return true;
        }
        if !p.grid.is_focused(w) { return false; }
        let last = p.results.len().saturating_sub(1);
        let i = if entering {
            if reverse { last } else { 0 }
        } else if reverse && p.selected > 0 {
            p.selected - 1
        } else if !reverse && p.selected < last {
            p.selected + 1
        } else { return false; };
        self.move_symbol(i);
        true
    }

    pub(in crate::work::tools) fn symbol_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let p = &self.txt().symbols;
        if p.field.read(cx).marked_range.is_some() || e.prefer_character_input { return true; }
        let key = e.keystroke.key.as_str();
        if key == "escape" {
            if p.menu.is_some() {
                self.txt_mut().symbols.menu = None;
            } else if p.field.focus_handle(cx).is_focused(w) && !p.field.read(cx).content.is_empty() {
                p.field.update(cx, |input, cx| input.set("", w, cx));
                w.prevent_default();
            } else {
                self.close_txt_dialog(w, cx);
            }
        } else if p.category_button.is_focused(w) || p.chapter.tone_button.is_focused(w) {
            let skin = p.chapter.tone_button.is_focused(w);
            let last = if skin { chapter::TONES.len() } else { p.groups().len() } - 1;
            let opened = p.menu.is_some();
            let current = p.menu.unwrap_or_else(|| if skin { p.chapter.tone } else { p.group() });
            self.txt_mut().symbols.chapter.picking_tone = skin;
            match key {
                "enter" | "space" if opened => self.select_symbol_group(current, w, cx),
                "enter" | "space" => self.move_symbol_group(current),
                "up" => self.move_symbol_group(current.saturating_sub(1)),
                "down" => self.move_symbol_group((current + 1).min(last)),
                "home" => self.move_symbol_group(0),
                "end" => self.move_symbol_group(last),
                _ => return true,
            }
        } else if p.grid.is_focused(w) {
            let step = self.symbol_columns();
            let current = p.selected;
            match key {
                "enter" | "space" => self.insert_symbol(current, w, cx),
                "home" => self.move_symbol(0),
                "end" => self.move_symbol(usize::MAX),
                "up" => self.move_symbol(current.saturating_sub(step)),
                "down" => self.move_symbol(current + step),
                "left" => self.move_symbol(current.saturating_sub(1)),
                "right" => self.move_symbol(current + 1),
                "pageup" => self.move_symbol(current.saturating_sub(step * 7)),
                "pagedown" => self.move_symbol(current + step * 7),
                _ => return true,
            }
        } else { return true; }
        cx.stop_propagation();
        cx.notify();
        true
    }

    pub(crate) fn focused_character(&self, w: &Window) -> Option<shell::BarButton> {
        let p = &self.txt().symbols;
        if p.chapter.active { return None; }
        if let Some(i) = self.keys.focused_quote_pair(w) {
            return Some(shell::BarButton::ToolAction("symbol-pair", i));
        }
        if !self.keys.focus_visible(&p.grid, w) { return None; }
        p.results.get(p.selected).map(|id| shell::BarButton::ToolAction("symbol-cell", *id))
    }

    // A single tab stop owns the focused cell, including when its row is offscreen.
    // The spacer preserves the scroll range of all 3,944 emoji without building them.
    fn symbol_grid(&self, height: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.txt().symbols;
        let scroll = self.cleaner_scroll(29);
        let columns = self.symbol_columns();
        let rows = p.results.len().div_ceil(columns);
        let start = ((f32::from(-scroll.offset().y) / 46.).floor() as usize).saturating_sub(1).min(rows);
        let end = (start + (height / 46.).ceil() as usize + 3).min(rows);
        let table = &TABLE.types[usize::from(p.emoji)];
        let focused = self.keys.focus_visible(&p.grid, w);
        let mut content = col().w_full().gap(px(6.)).pr(px(10.)).absolute().top(px(start as f32 * 46.));
        for row_index in start..end {
            let mut line = row().w_full().h(px(40.)).flex_none().gap(px(6.));
            for column in 0..columns {
                let i = row_index * columns + column;
                let Some(&entry) = p.results.get(i) else { line = line.child(grow()); continue; };
                let item = &table[entry];
                let on = i == p.selected && focused;
                let invisible = matches!(item.value, "\u{3000}" | "\u{ad}");
                let code = item.value.chars().next().unwrap_or_default() as u32;
                let name = if p.chapter.active && p.emoji { item.name.to_owned() } else { format!("{} · U+{code:04X}", item.name) };
                let key = shell::BarButton::ToolAction("symbol-cell", entry);
                let over = if p.chapter.active { u8::from(on) as f32 } else { self.bar_hover.amount(key) };
                let size = interface::size(if invisible { 14. } else { 20. });
                let cell = center().flex_1().min_w_0().h_full().rounded(px(7.)).overflow_hidden().border_1()
                    .bg(rgb(mix(c.card, c.tint, over))).border_color(rgb(mix(c.line, c.accent, over)))
                    .when(on, |n| n.child(style::keyboard_ring(c, 7., 0.)))
                    .text_size(px(if p.chapter.active { size.min(28.) } else { size }))
                    .line_height(px(30.)).text_color(rgb(mix(c.ink, c.accent, over)))
                    .child(item.display).id(("symbol", i)).cursor_pointer()
                    .when_else(p.chapter.active, |n| n.hover(move |n| n.text_color(rgb(c.accent)).bg(rgb(c.tint)).border_color(rgb(c.accent))),
                        |n| self.bar_button(n, key, cx))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.insert_symbol(i, w, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .tooltip(move |_, cx| cx.new(|_| Tip(name.clone(), c)).into());
                line = line.child(cell);
            }
            content = content.child(line);
        }
        let track = col().w_full().flex_none().h(px((rows as f32 * 46. - 6.).max(0.))).child(content);
        let list = div().id("symbol-list").size_full().overflow_y_scroll()
            .when(rows > 0, |n| n.track_focus(&p.grid).child(track))
            .when(rows == 0, |n| n.child(center().size_full().gap(px(8.))
                .child(icon("Search", 18., c.muted)).child(label("검색 결과가 없습니다.", 13., 400., c.muted))));
        col().w_full().h(px(height)).flex_none().child(self.scroll_region(list, scroll, 29, cx))
    }

    fn symbol_filters(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.txt().symbols;
        let height = if p.chapter.active {
            interface::row_height(if self.symbol_compact() { 34. } else { 38. })
        } else { interface::size(28.).max(38.) };
        let field = |focused: bool| row().relative().h(px(height)).rounded(px(7.)).bg(rgb(c.card))
            .border_1().border_color(rgb(c.edge)).px(px(11.)).gap(px(9.))
            .when(focused, |node| node.child(div().absolute().inset(px(-5.)).border_2()
                .border_color(rgb(c.accent)).rounded(px(11.))));
        let search = field(p.field.focus_handle(cx).is_focused(w)).flex_1()
            .child(icon("Search", 15., c.muted)).child(div().flex_1().min_w_0().overflow_hidden().child(p.field.clone()));
        let anchor = p.anchor.clone();
        let selector = if p.chapter.active { ((self.symbol_dialog_width() - if height == 34. { 30. } else { 46. }) * 0.26).max(130.) }
            else { ((self.symbol_dialog_width() - 46.) * 0.24).max(140.) };
        let category = field(p.category_button.is_focused(w)).w(px(selector)).flex_none()
            .child(line(p.groups()[p.group()].1, 13., 400., c.ink).flex_1()).child(icon("ChevronDown", 14., c.muted))
            .child(canvas(move |r, _, _| anchor.set(r), |_, _, _, _| ()).absolute().size_full().top_0().left_0())
            .id("symbol-category").track_focus(&p.category_button).cursor_pointer()
            .hover(move |n| n.border_color(rgb(c.accent)))
            .on_click(cx.listener(|s, _, w, cx| {
                s.txt_mut().symbols.chapter.picking_tone = false;
                s.txt().symbols.category_button.focus(w, cx);
                s.move_symbol_group(s.txt().symbols.group());
                cx.stop_propagation();
                cx.notify();
            }));
        row().w_full().flex_none().gap(px(12.)).child(search).child(category)
    }

    pub(super) fn symbol_menu(&self, cx: &Context<Self>) -> Option<Div> {
        let p = &self.txt().symbols;
        let current = p.menu?;
        let skin = p.chapter.picking_tone;
        let anchor = self.content_bounds(if skin { p.chapter.tone_anchor.get() } else { p.anchor.get() });
        let groups = if skin { chapter::TONES } else { p.groups() };
        let c = self.c;
        let height = interface::row_height(29.);
        let width = f32::from(anchor.size.width).max(interface::size(180.)).min(self.width - 24.);
        let left = (f32::from(anchor.right()) - width).clamp(12., (self.width - 12. - width).max(12.));
        let below = self.height - f32::from(anchor.bottom()) - 16.;
        let above = f32::from(anchor.top()) - 16.;
        let h = (height * groups.len() as f32 + 12.).min(358.).min(below.max(above).max(height));
        let top = if below >= h { f32::from(anchor.bottom()) + 4. } else { f32::from(anchor.top()) - 4. - h };
        let mut list = col().id("symbol-categories").size_full().overflow_y_scroll().p(px(5.));
        for (i, &(key, text)) in groups.iter().enumerate() {
            let selected = if skin { i == p.chapter.tone } else { key == p.category };
            let color = if selected { c.accent } else { c.ink };
            list = list.child(row().w_full().h(px(height)).flex_none().rounded(px(6.)).px(px(8.)).gap(px(6.))
                .when(i == current, |n| n.bg(rgb(c.tint))).child(line(text, 12., 500., color).flex_1())
                .when(selected, |n| n.child(icon("Check", 13., c.accent))).id(("symbol-group", i))
                .cursor_pointer().hover(move |n| n.bg(rgb(c.hover)))
                .on_click(cx.listener(move |s, _, w, cx| {
                    cx.stop_propagation();
                    s.select_symbol_group(i, w, cx);
                })));
        }
        let menu = col().absolute().left(px(left)).top(px(top)).w(px(width)).h(px(h)).bg(rgb(c.card))
            .border_1().border_color(rgb(c.line)).rounded(px(9.)).shadow(style::shadow(0x08152c29, 5., 16.))
            .occlude().child(self.scroll_region(list, self.cleaner_scroll(30), 30, cx));
        let backdrop = div().absolute().inset_0().size_full()
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, _, cx| {
                s.txt_mut().symbols.menu = None;
                cx.stop_propagation();
                cx.notify();
            }));
        Some(div().absolute().size_full().inset_0().occlude().child(backdrop).child(menu))
    }

    pub(super) fn symbol_height(&self) -> f32 { (self.height * 0.45).clamp(46., 362.) }

    pub(super) fn symbol_body(&self, padding: f32, compact: bool, w: &Window, cx: &Context<Self>) -> (Div, f32) {
        let p = &self.txt().symbols;
        let c = self.c;
        if p.chapter.active {
            let height = self.chapter_character_height(p.emoji, compact) + (interface::size(13.) - 13.).max(0.) * 7.;
            return (self.chapter_character_body(padding, compact, w, cx), height);
        }
        let mut body = col().id("txt-symbols").w_full().min_h_0().flex_1().overflow_y_scroll()
            .track_scroll(&self.keys.scroll).p(px(padding)).gap(px(if compact { 12. } else { 16. }));
        if !p.emoji {
            let mut quotes = row().w_full().flex_wrap().gap(px(6.)).flex_none();
            for i in crate::manuscript::CLEANER_QUOTES {
                let pair = QUOTES[i];
                let title = interface::translated!("{} 따옴표로 감싸기", format!("{}{}", pair.0, pair.1));
                let key = shell::BarButton::ToolAction("symbol-pair", i);
                let over = self.bar_hover.amount(key);
                let font = style::Lettering::workspace(13., 400., mix(c.ink, c.accent, over));
                let text = font.shape(&format!("{}…{}", pair.0, pair.1), w);
                let chip = center().min_w(px(48.)).min_h(px(32.)).px(px(10.)).rounded(px(7.)).border_1()
                    .border_color(rgb(mix(c.line, c.accent, over))).bg(rgb(mix(c.panel, c.tint, over)))
                    .child(style::shaped_caption(text, (font.size * 1.44).round()));
                let node = click(chip, ("symbol-pair", i), cx, move |s, w, cx| {
                    s.txt_mut().symbols.last = pair.0.to_string();
                    s.txt_insert("", Some(pair), w, cx);
                });
                quotes = quotes.child(style::title_hint(self.bar_button(node, key, cx), title, c));
            }
            body = body.child(quotes);
        }
        body = body.child(self.symbol_filters(w, cx)).child(self.symbol_grid(self.symbol_height(), w, cx));
        let mut hint = if p.last.is_empty() {
                interface::tr("결과의 커서 위치에 삽입합니다. 여는 따옴표를 선택하면 선택한 텍스트를 짝 따옴표로 감쌉니다.").to_owned()
            } else { String::new() };
        if !p.last.is_empty() {
            hint.push_str(&interface::translated!("{} 삽입됨", p.last));
        }
        let close_text = style::Lettering::workspace(13., 580., c.ink).shape(interface::tr("닫기"), w);
        let close_width = f32::from(close_text.width) + 26.;
        let close_height = (interface::size(13.) * 1.25 + 14.).max(36.);
        let close = center().flex_none().w(px(close_width)).h(px(close_height)).rounded(px(9.))
            .border_1().border_color(rgb(c.line)).child(style::shaped_caption(close_text, interface::size(13.) * 1.25));
        let available = (self.symbol_dialog_width() - 2. - padding * 2. - 8. - close_width).max(1.);
        let font = style::Lettering::workspace(12., 400., c.muted);
        let lines = font.normal_lines(&hint, px(available), None, w);
        let leading = style::leading(font.size, 1.55);
        let footer = close_height.max(lines.len() as f32 * leading) + if compact { 19. } else { 29. };
        let foot = row().flex_none().w_full().h(px(footer)).px(px(padding))
            .gap(px(8.)).border_t_1().border_color(rgb(c.line))
            .child(style::shaped_paragraph(lines, available, leading))
            .child(button(close, "symbol-done", c, cx, Self::close_txt_dialog));
        let header = (interface::size(18.) * 1.44).round().max(32.) + if compact { 19. } else { 33. };
        let gap = if compact { 12. } else { 16. };
        let filters = interface::size(28.).max(38.) + gap + if p.emoji { 0. } else { 32. + gap };
        let height = 2. + header + padding * 2. + filters + self.symbol_height() + footer;
        (col().w_full().flex_1().child(body).child(foot), height)
    }
}

#[cfg(test)]
#[::core::prelude::v1::test]
fn catalog_has_hangul_ime_order_and_emoji_variants() {
    assert_eq!(TABLE.types[0].len(),1018);
    assert_eq!(TABLE.types[1].len(),3944);
    assert_eq!(TABLE.search(false,"ㅁ+한자",""),TABLE.keys["ㅁ"]);
    assert_eq!(TABLE.search(false,"ㄱ hanja",""),TABLE.keys["ㄱ"]);
    assert_eq!(TABLE.types[0][TABLE.search(false,"말줄임표","")[0]].value,"…");
    assert!(!TABLE.search(true,"U+1f600","").is_empty());
}
