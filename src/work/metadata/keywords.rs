// Keep the order and values of the desktop metadata checkboxes.
const GENRES: &[&str] = &[
    "액션", "모험", "코미디", "드라마", "판타지", "SF",
    "미스터리", "공포", "스릴러", "심리", "로맨스", "일상",
    "학원", "스포츠", "역사", "군사", "범죄", "추리",
    "초자연", "마법", "이세계", "포스트 아포칼립스", "사이버펑크", "메카",
    "무협", "사무라이", "닌자", "요리", "의료", "음악",
    "게임", "도박", "생존", "비극", "패러디", "풍자",
];

const TAGS: &[&str] = &[
    "복수", "토너먼트", "퀘스트", "여행", "수사", "범죄 작전",
    "생존", "시간 여행", "타임 루프", "평행세계", "환생", "회귀",
    "빙의", "안티히어로", "악역 주인공", "천재 주인공", "먼치킨", "약자 성장형",
    "선택받은 자", "스승", "라이벌", "팀워크", "의형제", "가족",
    "마법 체계", "길드", "던전", "아카데미", "왕국", "제국",
    "수련", "무림", "멸망 세계", "사이보그", "우주 여행", "우정",
    "배신", "삼각관계", "짝사랑",
];

use super::*;
use super::layout::{Layout, Tone, action_at, check};
use crate::style::mix;

// The input and search exclusions share the same deletion behavior. Keep a
// non-tabbable spot where the button was, so another Enter cannot remove
// its replacement and Tab can move in either direction from that spot.
#[derive(Default)]
pub(super) struct RemovedChip(Option<(usize, FocusHandle)>);

impl RemovedChip {
    pub(super) fn remember(&mut self, slot: usize, w: &mut Window, cx: &mut Context<Desk>) {
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        self.0 = Some((slot, focus));
    }

    pub(super) fn insert(&self, node: Stateful<Div>, slot: usize) -> Stateful<Div> {
        if let Some((index, focus)) = &self.0 && slot == *index {
            node.child(div().absolute().size(px(0.)).track_focus(focus))
        } else { node }
    }

    pub(super) fn clear_unfocused(&mut self, w: &Window) {
        if self.0.as_ref().is_some_and(|(_, focus)| !focus.is_focused(w)) { self.0 = None; }
    }
}

pub(super) fn is_tag(key: Key) -> bool { matches!(key, "genre" | "tags" | "characters") }

pub(super) fn choices(key: Key, combined: bool) -> Vec<&'static str> {
    if key == "characters" { return Vec::new(); }
    let mut seen = HashSet::new();
    [GENRES, TAGS].into_iter().enumerate()
        .filter(|(index, _)| combined || (*index == 0) == (key == "genre"))
        .flat_map(|(_, options)| options.iter().map(|&tag| interface::tr(tag)))
        .filter(|tag| seen.insert(*tag)).collect()
}

fn values(fields: &Fields, key: Key, combined: bool) -> Vec<String> {
    let mut seen = HashSet::new();
    let keys: &[Key] = if combined { &["genre", "tags"] } else { std::slice::from_ref(&key) };
    keys.iter().flat_map(|&k| get(fields, k).split(',')).map(str::trim)
        .filter(|value| !value.is_empty() && seen.insert(*value)).map(str::to_owned).collect()
}

fn store(fields: &mut Fields, key: Key, combined: bool, values: &[String]) {
    if combined {
        fields.insert("genre", values.first().cloned().unwrap_or_default());
        fields.insert("tags", values.get(1..).unwrap_or_default().join(", "));
    } else { fields.insert(key, values.join(", ")); }
}

// In the paired editor the first chip represents the genre. Removing that
// chip promotes the next one instead of leaving a hole in the saved values.
pub(super) fn copy(from: &Fields, to: &mut Fields, key: Key, combined: bool, allow_empty: bool) {
    let list = values(from, key, combined);
    if allow_empty || !list.is_empty() { store(to, key, combined, &list); }
}

pub(super) fn append(fields: &mut Fields, key: Key, combined: bool, draft: &str) -> bool {
    let mut list = values(fields, key, combined);
    let old = list.len();
    let mut seen: HashSet<_> = list.iter().cloned().collect();
    for tag in draft.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if seen.insert(tag.to_owned()) { list.push(tag.to_owned()); }
    }
    if old == list.len() { return false; }
    store(fields, key, combined, &list);
    true
}

impl Desk {
    fn toggle_keyword(&mut self, key: Key, bulk: bool, tag: &str, w: &mut Window, cx: &mut Context<Self>) {
        let state = &self.work.metadata;
        let same_input = state.editing.as_ref().is_some_and(|edit| edit.key == key && edit.bulk == bulk)
            && state.field.focus_handle(cx).is_focused(w);
        if !same_input { self.finish_metadata_input(w, cx); }
        let queue = &mut self.work.queues[2];
        let Some(file) = queue.active.and_then(|i| queue.files.get_mut(i)) else { return; };
        let combined = lookup::pairs(file, key);
        let fields = file.values_mut(bulk);
        let mut list = values(fields, key, combined);
        if let Some(i) = list.iter().position(|v| v == tag) { list.remove(i); }
        else { list.push(tag.to_owned()); }
        store(fields, key, combined, &list);
        cx.notify();
    }

    fn reveal_tag_entry(&self, w: &mut Window, cx: &mut Context<Self>) {
        cx.on_next_frame(w,|s,w,cx| {
            let state = &s.work.metadata;
            if state.field.focus_handle(cx).is_focused(w)
                && state.editing.as_ref().is_some_and(|edit| is_tag(edit.key))
                && let Some(bounds) = state.field.read(cx).rendered_bounds()
                && keyboard::reveal(&state.scroll,bounds) != px(0.) {
                cx.notify();
            }
        });
    }

    pub(super) fn update_draft(&mut self, remove: bool, w: &mut Window, cx: &mut Context<Self>) {
        let state = &self.work.metadata;
        let Some(edit) = state.editing.as_ref().filter(|e| is_tag(e.key)) else { return; };
        let input = state.field.read(cx);
        if input.marked_range.is_some() { return; }
        let queue = &mut self.work.queues[2];
        let Some(file) = queue.active.and_then(|i| queue.files.get_mut(i)).filter(|v| v.path == edit.path) else { return; };
        let key = edit.key;
        let combined = lookup::pairs(file, key);
        let fields = file.values_mut(edit.bulk);
        if remove {
            if !input.content.is_empty() { return; }
            let mut list = values(fields, key, combined);
            if list.pop().is_none() { return; }
            store(fields, key, combined, &list);
        } else {
            if input.content.is_empty() { return; }
            append(fields, key, combined, &input.content);
            state.field.update(cx, |field,cx| field.set("", w, cx));
        }
        if state.field.focus_handle(cx).is_focused(w) { self.reveal_tag_entry(w,cx); }
        cx.notify();
    }

    fn keyword_box(&self, file: &Source, key: Key, id: usize, bulk: bool, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let state = &self.work.metadata;
        let editing = state.editing.as_ref().is_some_and(|e| e.key == key && e.bulk == bulk);
        let items = values(file.values(bulk), key, lookup::pairs(file, key));
        let mut node = row().id(("meta-tags",id)).min_h(px(82.)).flex_1().min_w_0().flex_wrap().items_start()
            .content_start().gap(px(6.)).px(px(10.)).py(px(6.)).border_1().rounded(c.round(7.)).cursor_text()
            .border_color(rgb(c.line)).bg(rgb(if bulk { mix(c.card, c.accent, 0.035) } else { c.card }));
        for (index, tag) in items.iter().enumerate() {
            node = state.removed_chip.insert(node, (index << 16) | id);
            let text = tag.clone();
            // Reserve the low bits for the column. Long lists must not alias
            // the next column's delete buttons during keyboard navigation.
            let key_id = ("meta-chip", (index << 16) | id);
            let close = click(center().size(px(interface::size(11.).max(16.))).flex_none().rounded_full().child(icon("X", 12., c.ink)),
                key_id, cx, move |s,w,cx| {
                    let focused = s.keys.page_focus(w) == Some(key_id.into());
                    s.toggle_keyword(key, bulk, &text, w, cx);
                    if focused {
                        s.work.metadata.removed_chip.remember(key_id.1, w, cx);
                    }
                })
                .on_mouse_down(MouseButton::Left, |_,w,cx| { w.prevent_default(); cx.stop_propagation(); });
            node = node.child(row().rounded(px(5.)).min_h(px(24.)).min_w_0().max_w_full()
                .bg(rgb(c.tint)).px(px(8.)).py(px(4.)).gap(px(6.))
                .child(line(tag.clone(), 11., 900., c.ink).line_height(px(interface::size(11.) * 1.1))).child(close));
        }
        node = state.removed_chip.insert(node, (items.len() << 16) | id);
        let mut input = row().flex_1().flex_shrink_0().min_w(px(90.)).flex_basis(px(120.))
            .h(px(interface::size(28.).max(24.))).cursor_text()
            .font(interface::ui_font(800.)).text_size(px(interface::size(12.)));
        if editing {
            let ring = div().absolute().inset(px(-4.)).border_2().rounded(px(8.)).border_color(rgb(c.accent));
            return node.child(input.relative().child(ring).child(state.field.clone()))
                .capture_action(cx.listener(|s, _: &crate::input::Backspace, w, cx| {
                    let input = s.work.metadata.field.read(cx);
                    if input.content.is_empty() && input.marked_range.is_none() {
                        s.update_draft(true, w, cx);
                        cx.stop_propagation();
                    }
                }))
                .on_click(cx.listener(|s,_,w,cx|s.work.metadata.field.focus_handle(cx).focus(w,cx)));
        }
        if items.is_empty() { input = input.child(line("입력 후 Enter...", 12., 800., c.muted)); }
        let field = click(input, ("meta-edit", id), cx, move |s,w,cx| s.edit_metadata(key, bulk, 1, w, cx)).cursor_text();
        node.child(field).on_click(cx.listener(move |s,_,w,cx|s.edit_metadata(key, bulk, 1, w, cx)))
    }

    pub(super) fn keyword_fields(&self, file: &Source, key: Key, index: usize, w: &Window, cx: &Context<Self>) -> Div {
        let layout = Layout::new(self);
        let c = self.c;
        let combined = lookup::pairs(file, key);
        let title = match (file.media(), key) {
            (Media::Comic, "characters") => "등장인물",
            (Media::Comic, "genre") => "장르",
            (Media::Comic, _) => "태그",
            (Media::Pdf, _) if interface::current() == 1 => "PDF Keywords",
            (Media::Pdf, _) => "PDF 키워드",
            _ => "장르/키워드/카테고리",
        };
        let selected = values(&file.fields, key, combined);
        let width = (layout.form - layout.label - 6.).max(1.);
        let columns = ((width + 4.) / (interface::size(120.).max(138.) + 4.)).floor().max(1.) as usize;
        let choices = choices(key, combined);
        // Keep fractional row heights across a long grid. GPUI snaps the
        // text line to device pixels, but the checkbox also sets a minimum.
        let line = px(interface::size(12.) * 1.25);
        let mark = px(interface::size(15.));
        let rounding = line.max(mark) - w.pixel_snap(line).max(mark);
        let mut grid = col().flex_1().min_w_0().gap(px(4.));
        for (i, chunk) in choices.chunks(columns).enumerate() {
            let correction = w.pixel_snap(rounding * (i + 1) as f32) - w.pixel_snap(rounding * i as f32);
            let mut row = row().w_full().gap(px(4.));
            for (j, &tag) in chunk.iter().enumerate() {
                let on = selected.iter().any(|item| item == tag);
                let node = crate::style::row().flex_1().min_w_0().p(px(4.)).pb(px(4.) + correction).rounded(px(5.)).gap(px(6.))
                    .when(on, |n| n.bg(rgb(c.tint))).child(check(on, c))
                    .child(label(tag.to_owned(), 12., 500., if on { c.accent } else { c.ink })
                        .line_height(line).whitespace_normal().min_w_0().flex_1());
                let node = click(node, ("meta-choice", index * 100 + i * columns + j), cx,
                    move |s,w,cx| s.toggle_keyword(key, false, tag, w, cx));
                row = row.child(node.when(!on, |n| n.hover(move |v| v.bg(rgb(c.hover)))));
            }
            for _ in chunk.len()..columns { row = row.child(grow()); }
            grid = grid.child(row);
        }
        let title_box = label(title, 12., 550., c.muted).whitespace_normal().line_height(px(interface::size(12.) * 1.42))
            .w(px(layout.label)).flex_none().text_right();
        let columns = row().gap(px(6.)).w_full().flex_none().items_stretch()
            .child(self.keyword_box(file, key, index * 2, false, cx))
            .child(self.metadata_copy_buttons(key, index, title, cx).self_center())
            .child(self.keyword_box(file, key, index * 2 + 1, true, cx));
        let target = shell::BarButton::Metadata("all",index);
        let apply = action_at(layout, c, Tone::Neutral, ("Layers", "시리즈 전체 일괄 덮어쓰기", ""), self.bar_hover.amount(target), w)
            .w(px(layout.input_width())).overflow_hidden();
        let apply = self.bar_button(click(apply, ("meta-all", index), cx,
            move |s,w,cx| s.metadata_action(Action::Field(key),w,cx)), target, cx);
        let editor = col().flex_1().min_w_0().gap(px(6.)).child(columns).child(apply);
        let start = row().w_full().items_start().gap(px(6.)).child(title_box);
        let container = col().w_full().gap(px(10.)).flex_none().pb(px(12.));
        if choices.is_empty() { container.child(start.child(editor)) }
        else { container.child(start.child(grid)).child(row().w_full().pl(px(layout.label + 6.)).child(editor)) }
    }
}

#[cfg(test)]
mod tests {
    use super::{append, choices, copy, values, Fields, get, interface};

    #[test]
    fn choices_and_drafts_keep_the_first_genre_and_deduplicate_in_order() {
        for lang in 0..3 {
            interface::with_language(lang, || {
                let genres = choices("genre", false);
                let tags = choices("tags", false);
                let combined = choices("genre", true);
                assert_eq!((genres.len(), tags.len()), (36, 39));
                assert_eq!(&combined[..genres.len()], &genres);
                assert_eq!(combined.iter().filter(|v| **v == genres[32]).count(), 1);
            });
        }
        let mut data = Fields::new();
        assert!(append(&mut data, "genre", true, "액션, 여행, 액션, SF, sf"));
        assert_eq!(get(&data, "genre"), "액션");
        assert_eq!(get(&data, "tags"), "여행, SF, sf");
        assert!(!append(&mut data, "genre", true, "여행"));
        let mut target = Fields::from([("genre", "소설".to_owned())]);
        copy(&data, &mut target, "genre", true, false);
        assert_eq!(values(&target, "genre", true), ["액션", "여행", "SF", "sf"]);
        copy(&Fields::new(), &mut target, "genre", true, false);
        assert_eq!(target, data);
        copy(&Fields::new(), &mut target, "genre", true, true);
        assert!(values(&target, "genre", true).is_empty());
    }
}
