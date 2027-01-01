use super::*;

// Title suggestions belong to the book being searched. Changing the highlighted
// result replaces its translation and cover, but keeps the book's suggestions.
#[derive(Default)]
pub(in crate::work::metadata::discovery) struct Titles {
    pub(super) items: Vec<ai::Title>,
    pub(super) selected: usize,
    pub(super) query: Option<SharedString>,
    focused: bool,
    references: usize,
    scroll: ScrollHandle,
    highlights: Vec<style::SelectionHighlight>,
}

impl Titles {
    pub(in crate::work::metadata::discovery) fn new(items: Vec<ai::Title>, references: usize) -> Self {
        Self { items, references, ..Self::default() }
    }

    pub(in crate::work::metadata::discovery) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub(in crate::work::metadata::discovery) fn highlight(&mut self, reduced: bool, w: &Window) {
        if self.query.is_none() {
            self.highlights.clear();
            return;
        }
        self.highlights.resize_with(self.items.len(), Default::default);
        for (index, item) in self.highlights.iter_mut().enumerate() {
            item.update(index == self.selected, reduced, w);
        }
    }

    pub(in crate::work::metadata::discovery) fn tip(&self, recipient: Key) -> String {
        let mut tip = format!("{}\n{}",
            interface::tr("이 표지를 축소해 전송하고 읽은 글자를 웹 검색으로 대조합니다."),
            interface::translated!("{}에 전송 · 요금이 발생할 수 있습니다", recipient));
        if self.references > 0 {
            tip.push('\n');
            tip.push_str(&interface::translated!("웹 검색 대조 · 자료 {}건", self.references));
        }
        tip
    }
}

impl Desk {
    pub(in crate::work::metadata::discovery) fn sync_title_choices(&mut self, w: &Window, cx: &App) {
        let state = &self.work.metadata;
        if state.explorer.titles.is_empty() { return; }
        let field = state.dialog_query.focus_handle(cx).is_focused(w);
        let inside = self.menu == Menu::MetaSearch && (field || self.result_button_focused("cover-candidate", w));
        let state = &mut self.work.metadata;
        let titles = &mut state.explorer.titles;
        let query = &state.dialog_query.read(cx).content;
        if !inside || titles.query.as_ref().is_some_and(|old|old != query) {
            titles.query = None;
        } else if field && !titles.focused {
            titles.query = Some(query.clone());
            titles.scroll.scroll_to_item(titles.selected);
        }
        titles.focused = field;
    }

    // The list is painted above the results in a deferred pass. Keep its Tab
    // order immediately after the query, before the settings button.
    pub(crate) fn step_title_option(&self, back: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let state = &self.work.metadata;
        let titles = &state.explorer.titles;
        if titles.query.is_none() || titles.is_empty() { return false; }
        let field = state.dialog_query.focus_handle(cx);
        let index = if let Some(i) = self.result_option_index("cover-candidate", w) {
            if back && i == 0 {
                field.focus(w,cx);
                self.select_tabbed_query(w,cx);
                return true;
            }
            if !back && i+1 >= titles.items.len() {
                self.focus_popup_option("meta-preferences", w, cx);
                return true;
            }
            if back { i-1 } else { i+1 }
        } else if field.is_focused(w) && !back { 0 }
        else { return false; };
        self.focus_popup_option(("cover-candidate", index), w, cx);
        crate::style::scroll::reveal_item(&titles.scroll, index, w, cx);
        true
    }

    fn set_candidate(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let button = self.result_button_focused("cover-candidate", w);
        let state = &mut self.work.metadata;
        let titles = &mut state.explorer.titles;
        let Some(candidate) = titles.items.get(i) else { return; };
        titles.query = None;
        state.dialog_query.update(cx, |input,cx|input.set(&candidate.title,w,cx));
        self.discover(1,false,w,cx);
        if button { self.keys.focus_dialog_root(w, cx); }
        cx.notify();
    }

    pub(in crate::work::metadata::discovery) fn assist_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let state = &mut self.work.metadata;
        let Some(v) = &state.explorer.session else { return false; };
        if v.assist.running.is_some() { return matches!(key,"up"|"down"|"enter"|"s"|"c"|"x"); }
        let titles = &mut state.explorer.titles;
        if titles.query.is_none() || titles.is_empty() { return false; }
        // Once Tab reaches a button, arrows navigate the search results.
        // Enter and Space activate that button independently of the input's cursor.
        let field = state.dialog_query.focus_handle(cx).is_focused(w);
        if !field && key != "escape" { return false; }
        match key {
            "escape" => {
                titles.query = None;
                titles.focused = field;
                if !field { self.keys.focus_dialog_root(w, cx); }
            }
            "up" | "down" => {
                let len = titles.items.len();
                titles.selected = (titles.selected + if key == "up" { len-1 } else { 1 }) % len;
                crate::style::scroll::reveal_item(&titles.scroll, titles.selected, w, cx);
            }
            "enter" => {
                let i = titles.selected;
                self.set_candidate(i,w,cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    pub(in crate::work::metadata::discovery) fn title_choices(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let titles = &self.work.metadata.explorer.titles;
        if self.menu != Menu::MetaSearch || titles.query.is_none() { return None; }
        let c = self.c;
        let mut menu = col().absolute().top(relative(1.)).mt(px(5.)).left(px(-1.)).right(px(-1.))
            .max_h(px((self.height * 0.36).min(320.))).p(px(5.)).border_1().border_color(rgb(c.edge))
            .rounded(c.card_radius_or(10.).min(px(16.))).bg(rgb(c.card)).shadow(dropdown_shadow())
            .id("cover-title-options").occlude().overflow_y_scroll().smooth_scroll(&titles.scroll);
        for (i, candidate) in titles.items.iter().enumerate() {
            let active = titles.highlights[i].amount;
            let title_size = interface::size(13.) - 0.5;
            let small = px(interface::size(11.) * 1.25);
            let option = row().w_full().flex_none().min_h(px(interface::size(28.).max(35.))).rounded(px(6.))
                .px(px(10.)).py(px(6.)).gap(px(10.)).bg(rgb(mix(c.card, c.tint, active)))
                .child(line(candidate.kind,11.,900.,c.accent).line_height(small).w(px(52.)).flex_none())
                .child(line(candidate.title.clone(),12.5,700.,mix(c.ink, c.accent, active))
                    .text_size(px(title_size)).line_height(px(title_size * 1.25)).min_w_0().flex_1())
                .when(!candidate.author.is_empty(), |n|n.child(line(format!("({})",candidate.author),11.,560.,c.muted)
                    .line_height(small).max_w(relative(0.36))));
            menu = menu.child(click(option,("cover-candidate",i),cx,move|s,w,cx|s.set_candidate(i,w,cx))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_hover(cx.listener(move|s,over: &bool,_,cx|{
                    let titles = &mut s.work.metadata.explorer.titles;
                    if *over && i < titles.items.len() && titles.selected != i {
                        titles.selected = i;
                        cx.notify();
                    }
                })));
        }
        Some(menu)
    }
}
