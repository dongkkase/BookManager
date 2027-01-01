//! Read the static BookManager character catalog only when the picker opens.
use super::*;
use std::sync::LazyLock;
use std::time::Instant;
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

fn character_font(emoji: bool) -> gpui::Font {
    gpui::font(match (cfg!(target_os = "macos"), emoji) {
        (true, true) => "Apple Color Emoji",
        (true, false) => "Apple Symbols",
        (false, true) => "Segoe UI Emoji",
        (false, false) => "Segoe UI Symbol",
    })
}

impl Item {
    fn title(&self, writer: bool, emoji: bool) -> String {
        if writer && emoji { return self.name.to_owned(); }
        let code = self.value.chars().next().unwrap_or_default() as u32;
        if !writer { return format!("{} · U+{code:04X}", self.name); }
        let name = chapter::QUOTE_CHIPS.iter().find(|(values, _)| *values == [self.value])
            .map_or(self.name, |(_, title)| interface::tr(title));
        let mut title = format!("{name} · U+{code:04X}");
        if let Some(keys) = TABLE.ime.get(self.value) {
            for key in keys.chars() {
                title.push_str(&format!(" · {key}+{}", interface::tr("한자")));
            }
        }
        title
    }
}

#[derive(Default)]
struct Catalog {
    types:[Vec<Item>;2],
    keys:HashMap<&'static str,Vec<usize>>,
    ime: HashMap<&'static str, String>,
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
            for symbol in parts.clone() { table.ime.entry(symbol).or_default().push_str(value); }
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter { Category, Tone }

pub(super) struct Picker {
    pub(super) return_to: Option<FocusHandle>,
    field: Entity<TextInput>,
    category_button: FocusHandle,
    anchor: Rc<std::cell::Cell<Bounds<Pixels>>>,
    menu: Option<style::SelectPopup<Filter>>,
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

    fn active_menu(&self) -> Option<&style::SelectPopup<Filter>> {
        self.menu.as_ref().filter(|menu| !menu.motion.closing)
    }

    fn close_menu(&mut self) {
        if let Some(menu) = &mut self.menu { menu.motion.advance(false, Instant::now()); }
    }

    fn selector(&self, field: Filter) -> (&FocusHandle, Bounds<Pixels>, usize) {
        match field {
            Filter::Category => (&self.category_button, self.anchor.get(), self.group()),
            Filter::Tone => (&self.chapter.tone_button, self.chapter.tone_anchor.get(), self.chapter.tone),
        }
    }

    #[cfg(feature = "visual-checks")]
    pub(super) fn report(&self, desk: &Desk, w: &Window) -> serde_json::Value {
        let scroll = desk.cleaner_scroll(29);
        let hover = self.results.first().map(|i| desk.bar_hover.amount(shell::BarButton::ToolAction("symbol-cell", *i)));
        serde_json::json!({"items":self.results.len(), "at":self.selected, "inserted": !self.last.is_empty(),
            "group":self.category, "dropdown":self.active_menu().map(|m| m.cursor), "grid":self.grid.is_focused(w),
            "box":self.active_menu().map(|m| m.position(w)),
            "gridOutline":desk.keys.focus_visible(&self.grid, w), "hover":hover,
            "help":self.chapter.help,
            "outer":f32::from(-desk.keys.scroll.offset().y), "outerMax":f32::from(desk.keys.scroll.max_offset().y),
            "y":f32::from(-scroll.offset().y), "viewport":f32::from(scroll.bounds().size.height),
            "category":self.category_button.is_focused(w), "tone":self.chapter.tone, "skin":self.chapter.tone_button.is_focused(w),
            "value":self.results.get(self.selected).map(|&i| TABLE.types[usize::from(self.emoji)][i].value), "recent":self.chapter.recent.len()})
    }

    fn groups(&self) -> &'static [(&'static str, &'static str)] {
        if self.chapter.active { self.chapter.groups(self.emoji) } else if self.emoji { EMOJI } else { GROUPS }
    }

    fn group_label(name: &str) -> String {
        if let Some((key, category)) = name.split_once(" · ") {
            format!("{key} · {}", interface::tr(category))
        } else {
            interface::tr(name).to_owned()
        }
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
        p.close_menu();
    }

    #[cfg(feature = "visual-checks")]
    pub(in crate::work::tools) fn character_query(&self, text: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.txt().symbols.field.update(cx, |v, cx| v.set(text, w, cx));
    }

    #[cfg(feature = "visual-checks")]
    pub(super) fn click_symbol_cancel(&self, w: &mut Window, cx: &App) {
        let at = crate::controls::cancel_point(self.txt().symbols.field.read(cx), 13.);
        w.on_next_frame(move |w, cx| crate::runcheck::click_at(at.x.into(), at.y.into(), 1, Default::default(), w, cx));
    }

    pub(in crate::work::tools) fn show_symbols(&mut self, emoji: bool, w: &mut Window, cx: &mut Context<Self>) {
        let writer = self.work.tools.current == Tool::Writer;
        self.txt_mut().symbols.return_to = if writer || self.focus.is_focused(w) { None } else { w.focused(cx) };
        self.pop(Menu::TxtSymbols(emoji), w, cx);
        let p = &mut self.txt_mut().symbols;
        p.menu = None;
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

    fn toggle_symbol_menu(&mut self, field: Filter, w: &mut Window, cx: &mut Context<Self>) {
        self.keys.select_search = Default::default();
        let p = &mut self.txt_mut().symbols;
        let (button, anchor, selected) = p.selector(field);
        button.focus(w, cx);
        if p.active_menu().is_some_and(|m| m.field == field) {
            p.close_menu();
        } else {
            let groups = match field { Filter::Category => p.groups(), Filter::Tone => chapter::TONES };
            let labels = groups.iter().map(|(_, name)| Picker::group_label(name)).collect();
            let mut headings = vec![];
            if p.chapter.active && field == Filter::Category {
                if !p.emoji { headings.push((chapter::RECENT.len(), interface::tr("자음 + 한자"))); }
                let common = if p.emoji { EMOJI } else { GROUPS };
                headings.push((groups.len() + 1 - common.len(), interface::tr("문자 분류")));
            }
            p.menu = Some(style::SelectPopup::workspace(field, anchor, labels, selected, headings, w, cx));
        }
        cx.notify();
    }

    fn select_symbol_group(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.txt().symbols.active_menu().map(|m| m.field) else { return; };
        self.apply_symbol_group(field, index, w, cx);
    }

    fn apply_symbol_group(&mut self, field: Filter, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.txt_mut().symbols;
        let (button, _, selected) = p.selector(field);
        button.focus(w, cx);
        p.close_menu();
        if selected != index {
            match field {
                Filter::Category => p.category = p.groups()[index].0,
                Filter::Tone => p.chapter.tone = index,
            }
            self.reset_symbols();
        }
        cx.notify();
    }

    fn symbol_columns(&self) -> usize {
        let padding = if self.symbol_compact() { 14. } else { 22. };
        let gutter = if self.txt().symbols.chapter.active { 14. } else { 10. };
        let room = self.symbol_dialog_width() - 2. - 2. * padding - gutter - self.symbol_body_gutter();
        ((room + 6.) / 48.).floor().max(1.) as usize
    }

    pub(super) fn symbol_compact(&self) -> bool {
        if self.work.tools.current == Tool::Writer { self.width <= 700. || self.height <= 650. }
        else { self.width <= 560. || self.height <= 580. }
    }

    pub(super) fn symbol_dialog_width(&self) -> f32 {
        (self.width - 32.).clamp(1., 700.)
    }

    fn symbol_body_gutter(&self) -> f32 {
        if self.txt().symbols.chapter.active && self.keys.scroll.max_offset().y > px(0.) { 10. } else { 0. }
    }

    fn symbol_padding(&self) -> Pixels {
        px(if self.txt().symbols.chapter.active { 7. } else { 0. })
    }

    fn move_symbol(&mut self, target: usize) {
        let i = target.min(self.txt().symbols.results.len().saturating_sub(1));
        self.txt_mut().symbols.selected = i;
        let scroll = self.cleaner_scroll(29);
        let mut cell = scroll.bounds();
        cell.origin.y += scroll.offset().y + px((i / self.symbol_columns()) as f32 * 46.);
        cell.size.height = px(40.);
        keyboard::reveal_in_padded_view(scroll, cell, self.symbol_padding());
        let offset = scroll.offset();
        scroll.set_offset(point(offset.x, offset.y.round()));
        keyboard::reveal(&self.keys.scroll, scroll.bounds());
    }

    pub(crate) fn symbol_tab(&mut self, reverse: bool, entering: bool, w: &Window, cx: &App) -> bool {
        if !entering { self.txt_mut().symbols.close_menu(); }
        let p = &self.txt().symbols;
        if !p.grid.is_focused(w) {
            if entering {
                // The search and category fields share a row below the collapsible quote tips.
                let bounds = if p.field.focus_handle(cx).is_focused(w) || p.category_button.is_focused(w) {
                    p.anchor.get()
                } else if p.chapter.tone_button.is_focused(w) {
                    p.chapter.tone_anchor.get()
                } else { return false; };
                keyboard::reveal_in_padded_view(&self.keys.scroll, bounds.inset(px(-1.)), self.symbol_padding());
            }
            return false;
        }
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
        let mods = e.keystroke.modifiers;
        if let Some(menu) = p.active_menu() {
            if mods.control || mods.platform { return true; }
            let index = menu.cursor;
            match key {
                "escape" | "f4" => self.txt_mut().symbols.close_menu(),
                "up" if mods.alt => self.txt_mut().symbols.close_menu(),
                "enter" | "space" => self.select_symbol_group(index, w, cx),
                _ => if let Some(menu) = &mut self.txt_mut().symbols.menu { menu.navigate(key, w, cx); },
            }
        } else if key == "escape" {
            if p.field.focus_handle(cx).is_focused(w) && !p.field.read(cx).content.is_empty() {
                p.field.update(cx, |input, cx| input.set("", w, cx));
                w.prevent_default();
            } else {
                self.close_txt_dialog(w, cx);
            }
        } else if p.category_button.is_focused(w) || p.chapter.tone_button.is_focused(w) {
            if mods.control || mods.platform { return true; }
            let field = if p.category_button.is_focused(w) { Filter::Category } else { Filter::Tone };
            if matches!(key, "enter" | "space" | "up" | "down" | "f4") {
                self.toggle_symbol_menu(field, w, cx);
            } else {
                let groups = match field { Filter::Category => p.groups(), Filter::Tone => chapter::TONES };
                let selected = p.selector(field).2;
                if let Some(prefix) = self.keys.select_search.typed(e, w, cx)
                    && let Some(i) = prefix.find(groups.len(), Some(selected), |i| Picker::group_label(groups[i].1)) {
                    self.apply_symbol_group(field, i, w, cx);
                }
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
                "pageup" | "pagedown" => {
                    // Paging scrolls the grid without moving the focused character.
                    let scroll = self.cleaner_scroll(29);
                    let page = keyboard::page_step(scroll.bounds().size.height - self.symbol_padding() * 2.);
                    crate::style::scroll::step(scroll, if key == "pageup" { page } else { -page }, w, cx);
                }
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
        let writer = p.chapter.active;
        let emoji = p.emoji;
        let font = if writer { character_font(emoji) } else { interface::ui_font(400.) };
        let mut content = col().w_full().gap(px(6.)).pr(px(if p.chapter.active { 14. } else { 10. }))
            .absolute().top(px(start as f32 * 46.));
        for row_index in start..end {
            let mut line = row().w_full().h(px(40.)).flex_none().gap(px(6.));
            for column in 0..columns {
                let i = row_index * columns + column;
                let Some(&entry) = p.results.get(i) else { line = line.child(grow()); continue; };
                let item = &table[entry];
                let on = i == p.selected && focused;
                let invisible = matches!(item.value, "\u{3000}" | "\u{ad}");
                let key = shell::BarButton::ToolAction("symbol-cell", entry);
                let over = self.bar_hover.amount(key);
                let size = if invisible { interface::size(14.) }
                    else if p.chapter.active { interface::size(23.).min(26.) } else { interface::size(20.) };
                let ink = if p.chapter.active { c.ink } else { mix(c.ink, c.accent, over) };
                let glyph = center().size_full().overflow_hidden().text_size(px(size)).line_height(px(size))
                    .text_color(rgb(ink)).font(if invisible { interface::ui_font(400.) } else { font.clone() }).child(item.display);
                let cell = center().relative().flex_1().min_w_0().h_full().rounded(px(7.)).border_1()
                    .bg(rgb(mix(c.card, c.tint, over))).border_color(rgb(if on { c.accent } else { mix(c.line, c.accent, over) }))
                    .child(glyph)
                    .when(on, |n| n.child(style::visible_ring(c.accent, 7., 1.)))
                    .id(("symbol", i)).cursor_pointer();
                let cell = self.bar_button(cell, key, cx)
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.insert_symbol(i, w, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .tooltip(move |_, cx| cx.new(|_| Tip(item.title(writer, emoji), c)).into());
                line = line.child(cell);
            }
            content = content.child(line);
        }
        let track = col().w_full().flex_none().h(px((rows as f32 * 46. - 6.).max(0.))).child(content);
        let list = div().id("symbol-list").size_full().overflow_y_scroll()
            .when(rows > 0, |n| n.track_focus(&p.grid).child(track))
            .when(rows == 0, |n| n.child(center().size_full().gap(px(8.))
                .child(icon("Search", 18., c.muted)).child(label("검색 결과가 없습니다.", 13., 400., c.muted))));
        col().w_full().h(px(height))
            .when_else(p.chapter.active, |n| n.flex_auto().min_h(px(86.)), |n| n.flex_none())
            .child(self.scroll_region(list, scroll, 29, cx))
    }

    fn symbol_filters(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.txt().symbols;
        let height = if p.chapter.active {
            if self.symbol_compact() { 34. } else { 38. }
        } else { interface::size(28.).max(38.) };
        let field = |focused: bool| row().relative().h(px(height)).rounded(px(7.)).bg(rgb(c.card))
            .border_1().border_color(rgb(c.edge)).px(px(11.)).gap(px(9.))
            .when(focused, |node| node.child(div().absolute().inset(px(-5.)).border_2()
                .border_color(rgb(c.accent)).rounded(px(11.))));
        let search = field(p.field.focus_handle(cx).is_focused(w)).flex_1()
            .child(icon("Search", 15., c.muted))
            .child(self.inline_search("clear-symbol-search", &p.field, 13., w, cx));
        let anchor = p.anchor.clone();
        let selector = if p.chapter.active { ((self.symbol_dialog_width() - self.symbol_body_gutter() - if height == 34. { 30. } else { 46. }) * 0.26).max(140.) }
            else { ((self.symbol_dialog_width() - 46.) * 0.24).max(140.) };
        let category = field(p.category_button.is_focused(w)).w(px(selector)).flex_none()
            .child(line(Picker::group_label(p.groups()[p.group()].1), 13., 400., c.ink).flex_1()).child(icon("ChevronDown", 14., c.muted))
            .child(canvas(move |r, _, _| anchor.set(r), |_, _, _, _| ()).absolute().size_full().top_0().left_0())
            .id("symbol-category").track_focus(&p.category_button).cursor_pointer()
            .hover(move |n| n.border_color(rgb(c.accent)))
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                w.prevent_default();
                s.toggle_symbol_menu(Filter::Category, w, cx);
                cx.stop_propagation();
            }));
        row().w_full().flex_none().gap(px(12.)).child(search).child(category)
    }

    pub(super) fn symbol_menu(&mut self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let p = &mut self.txt_mut().symbols;
        let mut menu = p.menu.take()?;
        let (button, anchor, selected) = p.selector(menu.field);
        let closing = menu.motion.closing;
        if !menu.anchored(Some(anchor), w) || !closing && !button.is_focused(w) { return None; }
        let list = menu.workspace_view(selected, self, w, cx, Self::select_symbol_group)?;
        self.txt_mut().symbols.menu = Some(menu);
        if closing { return Some(list); }
        Some(list.on_mouse_down_out(cx.listener(move |s, e: &MouseDownEvent, _, cx| {
            if !anchor.inset(px(-1.)).contains(&e.position) {
                s.txt_mut().symbols.close_menu();
                cx.notify();
            }
        })))
    }

    pub(super) fn symbol_height(&self) -> f32 { (self.height * 0.45).clamp(46., 362.) }

    pub(super) fn symbol_body(&self, padding: f32, compact: bool, w: &Window, cx: &Context<Self>) -> (Div, f32) {
        let p = &self.txt().symbols;
        let c = self.c;
        if p.chapter.active {
            return (self.chapter_character_body(padding, compact, w, cx), self.height - 32.);
        }
        let mut body = col().id("txt-symbols").w_full().min_h_0().flex_1().overflow_y_scroll()
            .smooth_scroll(&self.keys.scroll).p(px(padding)).gap(px(if compact { 12. } else { 16. }));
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
