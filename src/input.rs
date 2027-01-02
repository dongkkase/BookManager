// Adapted from gpui 0.3.0 examples/input.rs, Copyright Zed Industries.
// Apache-2.0, see assets/GPUI-LICENSE.txt.
// Modified for Korean search, navigation and multi-line metadata fields.
mod history;
mod paragraph;
mod placeholder;
mod selection;
pub(crate) use selection::{SelectionDrag, word_edge, word_range};
mod stepper;
pub(crate) use stepper::{NumberRepeat, NumberStepper};
use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, FocusHandle, Focusable, GlobalElementId, KeyBinding, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point,
    ShapedLine, SharedString, Style, TextRun, UTF16Selection, UnderlineStyle, Window,
    actions, div, fill, point, prelude::*, px, relative,
    rgba, size,
};
use unicode_segmentation::*;

actions!(
    text_input,
    [
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        ShowCharacterPalette,
        Paste,
        Cut,
        Copy,
    ]
);

#[derive(Clone, Copy, PartialEq)]
enum NumberMode {
    Text,
    Integer,
    Decimal,
    DecimalOrZero,
}

// An inline editor may be mounted after the pointer is already up.
pub(crate) struct InputPress {
    down: MouseDownEvent,
    pub(crate) released: std::cell::Cell<Option<Point<Pixels>>>,
}

pub struct TextInput {
    focus_handle: FocusHandle,
    history: history::History,
    pub content: SharedString,
    masked:bool,
    read_only: bool,
    pub(crate) max_length: Option<usize>,
    pub(crate) placeholder: SharedString,
    slide: Option<Box<placeholder::Slide>>,
    menu_search: bool,
    clip_hint: bool,
    folder_input: bool,
    line_arrows: bool,
    selected_range: Range<usize>,
    selection_reversed: bool,
    pub marked_range: Option<Range<usize>>,
    last_layout: Option<ShapedLine>,
    paragraph:Option<paragraph::Layout>,
    last_bounds: Option<Bounds<Pixels>>,
    padded_bounds: Option<Bounds<Pixels>>,
    scroll_x: Pixels,
    centered: bool,
    number_mode: NumberMode,
    integer_limit: Option<usize>,
    pub(crate) inherit_line_height: bool,
    window_fonts: bool,
    drag: Option<(SelectionDrag, Point<Pixels>)>,
    pending_press: Option<std::rc::Rc<InputPress>>,
}

impl NumberMode {
    fn insertion<'a>(self, content: &str, range: &Range<usize>, value: &'a str) -> Option<std::borrow::Cow<'a, str>> {
        if self == Self::DecimalOrZero && value.is_empty() && *range == (0..content.len()) {
            return Some("0".into());
        }
        if self == Self::Text || value.bytes().all(|b| b.is_ascii_digit()) { return Some(value.into()); }
        if self == Self::Integer { return None; }

        // HTML number controls allow an unfinished decimal or exponent while
        // typing. Only keep one decimal point in the mantissa, even on paste.
        let (left, right) = (&content[..range.start], &content[range.end..]);
        let mut point = left.contains('.') || right.contains('.');
        let mut exponent = left.contains(['e', 'E']);
        let mut filtered = String::new();
        for ch in value.chars() {
            match ch {
                '0'..='9' | '-' | '+' => {}
                '.' if !point && !exponent => point = true,
                'e' | 'E' if !exponent && !right.contains(['e', 'E']) => exponent = true,
                _ => continue,
            }
            filtered.push(ch);
        }
        if filtered.is_empty() { return None; }
        Some(filtered.into())
    }
}

// Keep leading zeroes in the start number field while the preview uses
// the integer. Chromium filters a paste before replacing the selection.
fn bounded_integer(text: &str, limit: usize) -> Option<String> {
    if text.is_empty() { return Some("0".into()); }
    let digits = text.split_once(['.', 'e', 'E']).map_or(text, |(whole, _)| whole);
    let value = if digits.is_empty() || text.starts_with('-') || text.parse::<f64>().is_err() {
        0
    } else {
        digits.parse::<usize>().unwrap_or(limit).min(limit)
    };
    if text.bytes().all(|b| b.is_ascii_digit()) && text.parse::<usize>().ok() == Some(value) {
        None
    } else {
        Some(value.to_string())
    }
}

fn limited_insertion<'a>(content: &str, range: &Range<usize>, value: &'a str, limit: Option<usize>) -> &'a str {
    let Some(limit) = limit else { return value; };
    let used = content[..range.start].encode_utf16().count() + content[range.end..].encode_utf16().count();
    let mut left = limit.saturating_sub(used);
    for (offset, ch) in value.char_indices() {
        if ch.len_utf16() > left { return &value[..offset]; }
        left -= ch.len_utf16();
    }
    value
}

fn caret_scroll_x(previous: Pixels, caret: Pixels, width: Pixels, text: Pixels, dragging: bool) -> Pixels {
    let max = (text - width).max(px(0.));
    let left = previous.clamp(px(0.), max);
    // A keyboard move past the visible text reveals context on both sides.
    // A pointer drag keeps the selected edge under the pointer.
    let nearest = left.clamp(caret - width, caret).clamp(px(0.), max);
    if dragging || (nearest - left).abs() <= px(1.) {
        nearest
    } else {
        (caret - width * 0.5).clamp(px(0.), max)
    }
}

pub(crate) fn ime_command(event:&gpui::KeyDownEvent) -> bool {
    let mods = event.keystroke.modifiers;
    let key = event.keystroke.key.as_str();
    !event.prefer_character_input && (mods.platform || mods.control || mods.alt ||
        matches!(key, "tab"|"enter"|"escape"|"backspace"|"delete"|"up"|"down"|
            "left"|"right"|"home"|"end"|"pageup"|"pagedown"|"space") ||
        key.strip_prefix('f').is_some_and(|n| n.parse::<u8>().is_ok()))
}

impl TextInput {
    fn value(&self) -> history::Value {
        history::Value {
            content: self.content.clone(),
            selection: self.selected_range.clone(),
            reversed: self.selection_reversed,
        }
    }

    // IME commits arrive through EntityInputHandler. Keep keys that the
    // platform passes back during composition out of parent file commands.
    fn editing_key(&mut self,event:&gpui::KeyDownEvent,window:&mut Window,cx:&mut Context<Self>) {
        let stroke=&event.keystroke;
        let key=stroke.key.as_str();
        let mods=stroke.modifiers;
        if event.prefer_character_input {return;}
        if self.marked_range.is_some() {
            if ime_command(event) {
                cx.stop_propagation();
            }
            return;
        }
        let by_word = if cfg!(target_os = "macos") { mods.alt && !mods.control } else { mods.control && !mods.alt };
        if by_word && !mods.platform && !mods.shift && matches!(key, "backspace" | "delete") {
            window.prevent_default();
            cx.stop_propagation();
            let mut range = self.selected_range.clone();
            if range.is_empty() {
                let direction = if key == "delete" { "right" } else { "left" };
                if let Some(edge) = self.navigation_target(direction, mods) {
                    range = edge.min(range.start)..edge.max(range.end);
                }
            }
            if !range.is_empty() {
                self.replace_text_in_range(Some(self.range_to_utf16(&range)), "", window, cx);
            }
            return;
        }
        if let Some(dest) = self.navigation_target(key, mods) {
            if !mods.shift {
                self.move_to(dest, window, cx);
            } else if cfg!(target_os = "macos") && !mods.control && !mods.platform
                && self.paragraph.is_none() && !self.selected_range.is_empty() && matches!(key, "home" | "end")
            {
                // macOS single-line fields extend the range without changing its direction.
                if key == "home" { self.selected_range.start = dest; } else { self.selected_range.end = dest; }
                self.selection_changed(window, cx);
            } else {
                self.select_to(dest, window, cx);
            }
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        if mods.alt || mods.control==mods.platform {return;}
        let redo=match key {
            "z"=>mods.shift,
            "y" if !mods.shift=>true,
            _=>return,
        };
        cx.stop_propagation();
        if let Some(value)=self.history.step(self.value(),redo) {
            self.content=value.content;
            self.selected_range=value.selection;
            self.selection_reversed=value.reversed;
            self.last_layout=None;
            self.drag = None;
            window.notify_text_input_changed(&self.focus_handle);
            cx.notify();
        }
    }

    fn navigation_target(&self, key: &str, mods: gpui::Modifiers) -> Option<usize> {
        let option = cfg!(target_os = "macos") && mods.alt;
        if mods.alt && (!option || mods.control || mods.platform) { return None; }
        let forward = matches!(key, "right" | "end" | "down");
        let edge = if forward { self.content.len() } else { 0 };
        match key {
            "home" | "end" if mods.control || mods.platform => Some(edge),
            "home" | "end" if !mods.alt => Some(self.line_edge(forward)),
            "left" | "right" if mods.platform => Some(self.line_edge(forward)),
            "left" | "right" if mods.control || option => {
                let dest = if self.masked { edge } else { word_edge(&self.content, self.cursor_offset(), forward, option) };
                // Option+Shift first collapses a selection when the next word boundary crosses its anchor.
                Some(if option && mods.shift && !self.selected_range.is_empty() && forward == self.selection_reversed {
                    if forward { dest.min(self.selected_range.end) } else { dest.max(self.selected_range.start) }
                } else { dest })
            }
            "up" | "down" if mods.platform => Some(edge),
            "up" | "down" if self.line_arrows && !self.read_only && !mods.control && !mods.alt
                && self.paragraph.is_none() && self.number_mode == NumberMode::Text => Some(edge),
            "up" | "down" if mods.control || option => {
                let at = self.cursor_offset();
                let text = self.content.as_ref();
                Some(if forward {
                    text[at..].find('\n').map_or(text.len(), |n| at + n + 1)
                } else {
                    let prefix = &text[..at];
                    prefix.strip_suffix('\n').unwrap_or(prefix).rfind('\n').map_or(0, |n| n + 1)
                })
            }
            _ => None,
        }
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), window, cx);
        } else {
            self.move_to(self.selected_range.start, window, cx)
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end), window, cx);
        } else {
            self.move_to(self.selected_range.end, window, cx)
        }
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
        self.select_to(self.content.len(), window, cx)
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.line_edge(false), window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.line_edge(true), window, cx);
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.marked_range.is_some() {return;}
        if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            if self.cursor_offset() == prev {
                window.play_system_bell();
                return;
            }
            let range=self.range_to_utf16(&(prev..self.cursor_offset()));
            return self.replace_text_in_range(Some(range),"",window,cx);
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.marked_range.is_some() {return;}
        if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            if self.cursor_offset() == next {
                window.play_system_bell();
                return;
            }
            let range=self.range_to_utf16(&(self.cursor_offset()..next));
            return self.replace_text_in_range(Some(range),"",window,cx);
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entering_number = self.number_mode == NumberMode::Integer && !self.focus_handle.is_focused(window);
        self.focus_handle.focus(window, cx);
        if entering_number {
            // A click still selects the whole number. Dragging starts at
            // the pressed digit, just as in an already focused field.
            let at = self.pointer_index(event.position, false);
            self.highlight_all(window, cx);
            self.drag = Some((SelectionDrag::new(1, at, at), event.position));
            return;
        }
        window.request_virtual_keyboard();
        if event.click_count >= 2 && !event.modifiers.shift && self.marked_range.is_none() {
            let at = self.pointer_index(event.position, true);
            let whole_line = event.click_count >= 3 || self.masked;
            let selected = if whole_line { selection::paragraph(&self.content, at) }
                else { word_range(&self.content, at) };
            self.drag = Some((SelectionDrag::new(if whole_line { 3 } else { 2 }, selected.start, selected.end), event.position));
            self.selected_range = selected;
            self.selection_reversed = false;
            self.selection_changed(window, cx);
        } else {
            let at = self.pointer_index(event.position, false);
            if event.modifiers.shift {
                self.select_to(at, window, cx);
            } else {
                self.move_to(at, window, cx);
            }
            let anchor = if self.selection_reversed { self.selected_range.end } else { self.selected_range.start };
            self.drag = Some((SelectionDrag::new(1, anchor, at), event.position));
        }
    }

    fn on_mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Fast movements can be coalesced into the release event. Keep a
        // stationary click's existing word, number or picker selection.
        if let Some((_, origin)) = self.drag && origin != event.position {
            self.extend_drag(event.position, window, cx);
        }
        self.drag = None;
    }

    // A drag can cross the border into a sibling button or outside a dialog.
    // GPUI's div.on_mouse_move only sees moves within the original hitbox.
    fn track_selection(input: &Entity<Self>, window: &mut Window) {
        let field = input.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, w, cx| {
            if phase == gpui::DispatchPhase::Capture && event.dragging() && field.read(cx).drag.is_some() {
                field.update(cx, |t, cx| t.on_mouse_move(event, w, cx));
            }
        });
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.extend_drag(event.position, window, cx);
    }

    fn extend_drag(&mut self, position: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        let Some((drag, _)) = self.drag else { return; };
        let at = self.pointer_index(position, drag.clicks >= 2);
        let target = match drag.clicks {
            1 => at..at,
            2 => word_range(&self.content, at),
            _ => selection::paragraph(&self.content, at),
        };
        let (anchor, head) = drag.extend(target);
        let reversed = head < anchor;
        let range = anchor.min(head)..anchor.max(head);
        if range != self.selected_range || reversed != self.selection_reversed {
            self.selected_range = range;
            self.selection_reversed = reversed;
            self.selection_changed(window, cx);
        }
    }

    fn show_character_palette(
        &mut self,
        _: &ShowCharacterPalette,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        window.show_character_palette();
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if self.read_only { return; }
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let value=if self.paragraph.is_some() {text.replace("\r\n","\n").replace('\r',"\n")}
                else {text.replace(['\r', '\n', '\t'], " ")};
            self.replace_text_in_range(None, &value, window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.masked && !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }
    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if self.read_only { return; }
        if !self.masked && !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
            self.replace_text_in_range(None, "", window, cx)
        }
    }

    pub(crate) fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        self.selection_changed(window, cx);
    }

    fn selection_changed(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.history.break_typing();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    pub(crate) fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    pub(crate) fn mask(&mut self,masked:bool,cx:&mut Context<Self>) {
        self.history.protect();
        if self.masked!=masked {
            self.masked=masked;
            self.last_layout=None;
            cx.notify();
        }
    }

    fn displayed(&self)->SharedString {
        if self.masked {"•".repeat(self.content.chars().count()).into()}else{self.content.clone()}
    }

    fn display_offset(&self,index:usize)->usize {
        if self.masked {self.content[..index].chars().count()*"•".len()}else{index}
    }

    fn content_offset(&self,index:usize)->usize {
        if self.masked {
            self.content.char_indices().nth(index/"•".len()).map_or(self.content.len(),|(i,_)|i)
        } else {index}
    }

    pub(crate) fn defer_selection(&mut self, down: MouseDownEvent) -> std::rc::Rc<InputPress> {
        let press = std::rc::Rc::new(InputPress { down, released: Default::default() });
        self.pending_press = Some(press.clone());
        press
    }

    // The padding canvas paints after the text. Wait until both the line
    // and its full hit area are known before mapping either endpoint.
    fn resolve_press(&self, w: &Window, cx: &mut Context<Self>) {
        if self.pending_press.is_none() { return; }
        let field = cx.weak_entity();
        w.defer(cx, move |w, cx| {
            let _ = field.update(cx, |input, cx| input.begin_selection(w, cx));
        });
    }

    fn begin_selection(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(press) = self.pending_press.take() else { return; };
        let down = &press.down;
        let released = press.released.get();
        if !self.focus_handle.is_focused(w) || self.marked_range.is_some() || self.drag.is_some() { return; }
        if self.selected_all() && down.click_count == 1 {
            let at = self.pointer_index(down.position, false);
            self.drag = Some((SelectionDrag::new(1, at, at), down.position));
        } else if self.selected_range == (0..0) || self.selected_all() {
            self.on_mouse_down(down,w,cx);
        } else { return; }
        let end = released.unwrap_or_else(|| w.mouse_position());
        if end != down.position { self.extend_drag(end,w,cx); }
        if released.is_some() { self.drag = None; }
    }

    fn pointer_index(&self, position: Point<Pixels>, glyph: bool) -> usize {
        if self.content.is_empty() {
            return 0;
        }

        if let Some(layout) = &self.paragraph { return layout.pointer_index(position, &self.content, glyph); }
        let (Some(bounds), Some(line)) = (self.last_bounds.as_ref(), self.last_layout.as_ref())
        else {
            return 0;
        };
        let hit = self.padded_bounds.as_ref().unwrap_or(bounds);
        if position.y < hit.top() {
            return 0;
        }
        if position.y > hit.bottom() {
            return self.content.len();
        }
        if !self.masked && line.text != self.content { return self.content.len(); }
        let x = position.x - bounds.left() + self.scroll_x;
        let index = if glyph { line.index_for_x(x).unwrap_or(line.text.len()) } else { line.closest_index_for_x(x) };
        self.content_offset(index)
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        if self.selection_reversed {
            self.selected_range.start = offset
        } else {
            self.selected_range.end = offset
        };
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        self.selection_changed(window, cx);
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;

        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }

        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;

        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }

        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }

    pub fn reset(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.history.reset();
        self.content = "".into();
        self.selected_range = 0..0;
        self.selection_reversed = false;
        self.marked_range = None;
        self.last_layout = None;
        self.last_bounds = None;
        self.padded_bounds = None;
        self.scroll_x = px(0.);
        self.drag = None;
        self.pending_press = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        if self.masked {Some("•".repeat(self.content[range].encode_utf16().count()))}
        else {Some(self.content[range].to_string())}
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.history.break_typing();
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.history.finish_mark(&self.content);
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only { return; }
        // GPUI may forward Return as a text insertion after a key event.
        // Ignore it before replacing the selection in a single-line field.
        if self.paragraph.is_none() && matches!(new_text, "\n" | "\r" | "\r\n") { return; }
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());

        let mode = if self.integer_limit.is_some() { NumberMode::Decimal } else { self.number_mode };
        let insert = match mode.insertion(&self.content, &range, new_text) {
            Some(insert) => insert,
            None if self.integer_limit.is_some() && !range.is_empty() => "".into(),
            None => return,
        };
        let new_text = limited_insertion(&self.content, &range, &insert, self.max_length);
        let before = self.value();
        let mut text = self.content[..range.start].to_owned() + new_text + &self.content[range.end..];
        let mut caret = range.start + new_text.len();
        if let Some(limit) = self.integer_limit && let Some(bounded) = bounded_integer(&text, limit) {
            caret = bounded.len();
            text = bounded;
        }
        self.drag = None;
        self.content = text.into();
        if self.marked_range.is_some() {
            self.history.finish_mark(&self.content);
        } else {
            let typed = range.is_empty() && self.selected_range==range && !new_text.trim().is_empty()
                && new_text.chars().count()==1;
            self.history.record(before,&self.content,typed.then_some(caret));
        }
        self.selected_range = caret..caret;
        self.selection_reversed = false;
        self.marked_range.take();
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only { return; }
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());

        let Some(insert) = self.number_mode.insertion(&self.content, &range, new_text) else { return; };
        let new_text = limited_insertion(&self.content, &range, &insert, self.max_length);
        self.drag = None;
        if self.marked_range.is_none() {self.history.begin_mark(self.value());}
        self.content =
            (self.content[0..range.start].to_owned() + new_text + &self.content[range.end..])
                .into();
        if !new_text.is_empty() {
            self.marked_range = Some(range.start..range.start + new_text.len());
        } else {
            self.history.finish_mark(&self.content);
            self.marked_range = None;
        }
        let insertion_start_utf16 = self.offset_to_utf16(range.start);
        let inserted_length_utf16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|selected| {
                self.range_from_utf16(
                    &(insertion_start_utf16 + selected.start.min(inserted_length_utf16)
                        ..insertion_start_utf16 + selected.end.min(inserted_length_utf16)),
                )
            })
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.selection_reversed = false;

        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        if let Some(layout)=&self.paragraph {
            return layout.bounds(&self.range_from_utf16(&range_utf16),&self.content);
        }
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text != self.displayed() {
            return None;
        }
        let range = self.range_from_utf16(&range_utf16);
        Some(Bounds::from_corners(
            point(
                bounds.left() + last_layout.x_for_index(self.display_offset(range.start)) - self.scroll_x,
                bounds.top(),
            ),
            point(
                bounds.left() + last_layout.x_for_index(self.display_offset(range.end)) - self.scroll_x,
                bounds.bottom(),
            ),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        if let Some(layout)=&self.paragraph {return Some(self.offset_to_utf16(layout.hit(point,&self.content)));}
        let line_point = self.last_bounds?.localize(&point)?;
        let last_layout = self.last_layout.as_ref()?;

        if last_layout.text != self.displayed() {
            return None;
        }
        let utf8_index = last_layout.closest_index_for_x(line_point.x + self.scroll_x);
        Some(self.offset_to_utf16(self.content_offset(utf8_index)))
    }
}

fn selection_runs(run: TextRun, selection: &Range<usize>, selected: bool) -> Vec<TextRun> {
    if !selected || selection.is_empty() || selection.end > run.len { return vec![run]; }
    let mut segments = Vec::with_capacity(3);
    if selection.start > 0 { segments.push(TextRun { len: selection.start, ..run.clone() }); }
    segments.push(TextRun {
        len: selection.len(), color: gpui::rgb(crate::style::chrome().button).into(), ..run.clone()
    });
    if selection.end < run.len { segments.push(TextRun { len: run.len - selection.end, ..run }); }
    segments
}

struct TextElement {
    input: Entity<TextInput>,
}

struct PrepaintState {
    scroll_x: Pixels,
    line: Option<ShapedLine>,
    cursor: Option<PaintQuad>,
    selection: Option<PaintQuad>,
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.input.read(cx);
        let content = input.displayed();
        let display=|range:&Range<usize>|input.display_offset(range.start)..input.display_offset(range.end);
        let selected_range=display(&input.selected_range);
        let cursor=input.display_offset(input.cursor_offset());
        let style = window.text_style();

        let placeholder=content.is_empty();
        let (display_text, text_color) = if placeholder {
            let native_hint = input.menu_search || input.folder_input && input.slide.is_none();
            let color = if input.slide.is_some() { gpui::rgb(crate::style::chrome().muted).into() }
                else if native_hint { gpui::rgb(0x757575).into() }
                else { style.color.opacity(0.72) };
            (crate::interface::tr(&input.placeholder).to_owned().into(), color)
        } else {
            (content, style.color)
        };

        let spaced = input.menu_search || input.folder_input;
        let mut font = if spaced { crate::style::Lettering::spaced_font(style.font()) } else { style.font() };
        if placeholder && input.slide.is_some() { font.weight = gpui::FontWeight(400.); }
        let run = TextRun {
            len: display_text.len(),
            font: font.clone(),
            color: text_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = if let Some(marked_range) = input.marked_range.as_ref().map(display) {
            vec![
                TextRun {
                    len: marked_range.start,
                    ..run.clone()
                },
                TextRun {
                    len: marked_range.end - marked_range.start,
                    underline: Some(UnderlineStyle {
                        color: Some(run.color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: display_text.len() - marked_range.end,
                    ..run
                },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect()
        } else {
            selection_runs(run, &selected_range, input.focus_handle.is_focused(window))
        };

        let font_size = style.font_size.to_pixels(window.rem_size());
        let width = (bounds.size.width - px(2.)).max(px(1.));
        let shape = |text, runs: &[TextRun]| {
            let line = window.text_system().shape_line(text, font_size, runs, None);
            if spaced { crate::style::Lettering::space_input(line) } else { line }
        };
        let mut line = shape(display_text, &runs);
        // The search viewport clips its full hint. Reduced motion freezes
        // it at the start instead of changing the text to an ellipsis.
        if placeholder && line.width > width && !runs.is_empty() && input.slide.is_none() && !input.clip_hint {
            let mut wrapper = cx.text_system().line_wrapper(font,font_size);
            let (text,runs) = wrapper.truncate_line(line.text.clone(),width,"…",&runs,gpui::TruncateFrom::End);
            line = shape(text, &runs);
        }

        let cursor_pos = line.x_for_index(cursor);
        let scroll_x = if input.centered && line.width < width {
            (line.width - width) * 0.5
        } else if input.focus_handle.is_focused(window) {
            caret_scroll_x(input.scroll_x, cursor_pos, bounds.size.width.max(px(1.)), line.width, input.drag.is_some())
        } else {
            px(0.)
        };
        let left = bounds.left() - scroll_x;
        // The browser paints the selection on the text line, inside the larger hit target.
        let ink_height = if input.folder_input {
            (font_size * 1.32).round().min(bounds.size.height)
        } else { bounds.size.height };
        let ink_top = bounds.top() + (bounds.size.height - ink_height) * 0.5;
        let (selection, cursor) = if selected_range.is_empty() {
            (
                None,
                Some(fill(
                    Bounds::new(
                        point((left + cursor_pos).min(bounds.right() - px(1.)), ink_top),
                        size(px(1.), ink_height),
                    ),
                    style.color,
                )),
            )
        } else {
            (
                Some(fill(
                    Bounds::from_corners(
                        point(
                            left + line.x_for_index(selected_range.start),
                            ink_top,
                        ),
                        point(
                            left + line.x_for_index(selected_range.end),
                            ink_top + ink_height,
                        ),
                    ),
                    rgba((crate::style::chrome().accent << 8) | if input.marked_range.is_some() { 0x3c } else { 0xff }),
                )),
                None,
            )
        };
        PrepaintState {
            scroll_x,
            line: Some(line),
            cursor,
            selection,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        TextInput::track_selection(&self.input, window);
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        if focus_handle.is_focused(window) && let Some(selection) = prepaint.selection.take() {
            window.paint_quad(selection)
        }
        let line = prepaint.line.take().unwrap();
        let hint = placeholder::Slide::offset(&self.input, line.width - bounds.size.width, window, cx);
        line.paint(
            point(bounds.left() - prepaint.scroll_x - hint, bounds.top()),
            window.line_height(),
            gpui::TextAlign::Left,
            None,
            window,
            cx,
        )
        .unwrap();

        if focus_handle.is_focused(window) && !self.input.read(cx).read_only
            && let Some(cursor) = prepaint.cursor.take()
        {
            window.paint_quad(cursor);
        }

        self.input.update(cx, |input, cx| {
            input.last_layout = Some(line);
            input.last_bounds = Some(bounds);
            input.padded_bounds = None;
            input.scroll_x = prepaint.scroll_x;
            input.resolve_press(window, cx);
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _fonts = self.window_fonts.then(crate::interface::window_fonts);
        div()
            .flex()
            .key_context(if self.marked_range.is_some() {"Composing"} else {"TextInput"})
            .track_focus(&self.focus_handle(cx))
            .on_key_down(cx.listener(Self::editing_key))
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::show_character_palette))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .w_full()
            .when(self.inherit_line_height, |n| n.h_full())
            .when(!self.inherit_line_height, |n| n
                .h(self.paragraph.as_ref().map_or(px(crate::interface::size(20.)),|s|s.height))
                .line_height(px(if self.paragraph.is_some(){20.}else{crate::interface::size(20.)})))
            .overflow_hidden()
            .when(self.paragraph.is_some(),|d|d.on_scroll(cx.listener(Self::scroll_paragraph))
                .child(paragraph::Area{input:cx.entity()}))
            .when(self.paragraph.is_none(),|d|d.child(TextElement { input: cx.entity() }))
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TextInput {
    pub(crate) fn decimal(cx: &mut Context<Self>) -> Self {
        Self { number_mode: NumberMode::Decimal, ..Self::new("", cx) }
    }

    pub(crate) fn folder_number(cx: &mut Context<Self>) -> Self {
        Self { number_mode: NumberMode::DecimalOrZero, ..Self::folder_field("", cx) }
    }

    pub(crate) fn item_number(cx: &mut Context<Self>) -> Self {
        Self { number_mode: NumberMode::Integer, ..Self::folder_field("1", cx).centered() }
    }

    pub(crate) fn set_integer_limit(&mut self, limit: Option<usize>) {
        self.integer_limit = limit;
        self.number_mode = if limit.is_some() { NumberMode::Integer } else { NumberMode::Text };
        self.centered = limit.is_some();
    }

    pub(crate) fn set_centered(&mut self, centered: bool) {
        self.centered = centered;
    }

    pub fn centered(mut self) -> Self {
        self.set_centered(true);
        self
    }

    // Plain single-line fields use Up/Down like the ends of a line. Lists,
    // numeric steppers and history pickers handle those keys separately.
    pub(crate) fn single_line(placeholder: &str, cx: &mut Context<Self>) -> Self {
        Self { line_arrows: true, ..Self::new(placeholder, cx) }
    }

    pub(crate) fn with_list_arrows(mut self) -> Self {
        self.line_arrows = false;
        self
    }

    pub(crate) fn menu_search(placeholder: &str, cx: &mut Context<Self>) -> Self {
        Self { menu_search: true, ..Self::single_line(placeholder, cx) }
    }

    pub(crate) fn clipped_search(placeholder: &str, cx: &mut Context<Self>) -> Self {
        Self { clip_hint: true, ..Self::menu_search(placeholder, cx) }
    }

    pub(crate) fn folder_field(placeholder: &str, cx: &mut Context<Self>) -> Self {
        Self { folder_input: true, ..Self::single_line(placeholder, cx) }
    }

    pub(crate) fn search(placeholder: &str, cx: &mut Context<Self>) -> Self {
        Self { slide: Some(Box::default()), ..Self::folder_field(placeholder, cx).with_list_arrows() }
    }

    pub fn new(placeholder: &str, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle().tab_stop(true), content: "".into(), number_mode:NumberMode::Text, integer_limit:None, masked:false, read_only:false, max_length:None,
            history: history::History::default(),
            window_fonts: crate::interface::using_window_fonts(),
            slide: None, menu_search: false, clip_hint: false, folder_input: false, line_arrows: false, placeholder: placeholder.to_string().into(), selected_range: 0..0,
            selection_reversed: false, marked_range: None, last_layout: None,
            last_bounds: None, padded_bounds: None, paragraph:None, scroll_x: px(0.), centered: false, inherit_line_height: false, drag: None, pending_press: None,
        }
    }

    pub(crate) fn set_read_only(&mut self, read_only: bool) {
        self.read_only = read_only;
    }

    pub(crate) fn read_only_path(cx: &mut Context<Self>) -> Self {
        Self { read_only: true, inherit_line_height: true, ..Self::folder_field("", cx) }
    }

    pub(crate) fn read_only(cx: &mut Context<Self>) -> Self {
        Self { read_only: true, ..Self::new("", cx) }
    }

    pub(crate) fn rendered_bounds(&self) -> Option<Bounds<Pixels>> { self.last_bounds }

    // An HTML label can focus a field without registering another Tab stop
    // or moving its caret to the pointer's position.
    pub(crate) fn label<T: Focusable + 'static>(field: &Entity<T>, frame: gpui::Div, cx: &App) -> gpui::Stateful<gpui::Div> {
        let focus = field.focus_handle(cx);
        frame.id(("input-label", field.entity_id())).on_click(move |_, w, cx| focus.focus(w, cx))
    }

    // The visible border of a single-line field encloses its padding. Only
    // forward presses outside the editor so a text click is handled once.
    pub(crate) fn padded(field: &Entity<Self>, frame: gpui::Div) -> gpui::Div {
        let field = field.clone();
        // Measure the whole hit area after painting the line. A horizontal
        // drag through the padding must keep tracking the pointer's x position.
        let area = field.clone();
        let padding = gpui::canvas(|_, _, _| (), move |bounds, _, _, cx| {
            area.update(cx, |input, _| input.padded_bounds = Some(bounds));
        }).absolute().inset_0();
        frame.relative().cursor_text().child(field.clone()).child(padding).on_mouse_down(MouseButton::Left, move |e, w, cx| {
            w.prevent_default();
            let Some(bounds) = field.read(cx).last_bounds else { return };
            if bounds.contains(&e.position) { return; }
            field.update(cx, |input, cx| input.on_mouse_down(e, w, cx));
        })
    }

    pub fn set(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.reset(window, cx);
        self.content = value.to_string().into();
        self.move_to(value.len(), window, cx);
    }

    pub(crate) fn set_step(&mut self, value: &str, w: &mut Window, cx: &mut Context<Self>) {
        // The fixed-size input stays in place during a button hold. Keep its
        // last painted box available to pointer events between repeat ticks.
        let bounds = self.last_bounds;
        self.set(value, w, cx);
        self.last_bounds = bounds;
    }

    pub fn select_name(&mut self,value:&str,folder:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.set(value,w,cx);
        let end=if folder {value.len()} else {value.rfind('.').filter(|&i|i>0).unwrap_or(value.len())};
        self.move_to(0,w,cx);
        self.select_to(end,w,cx);
    }

    pub(crate) fn selection_offsets(&self) -> [usize; 2] {
        let anchor = if self.selection_reversed { self.selected_range.end } else { self.selected_range.start };
        [self.offset_to_utf16(anchor), self.offset_to_utf16(self.cursor_offset())]
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn credential_display_matches(&self, visible: bool) -> bool {
        if self.masked == visible || self.content.is_empty() { return false; }
        let shown = self.displayed();
        if visible { shown == self.content }
        else { shown.chars().all(|c| c == '•') && shown.chars().count() == self.content.chars().count() }
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn text_scroll_x(&self) -> f32 { self.scroll_x.into() }

    pub(crate) fn selected_all(&self) -> bool {
        !self.content.is_empty() && self.selected_range == (0..self.content.len())
    }

    pub(crate) fn select_from_end(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.move_to(self.content.len(), window, cx);
        self.select_to(0, window, cx);
    }

    pub fn highlight_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.select_all(&SelectAll, window, cx);
    }

    pub fn replace_selection(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.set(value, window, cx);
        self.select_all(&SelectAll, window, cx);
    }

    pub fn bind(cx: &mut App) {
        #[cfg(not(target_os = "macos"))]
        cx.bind_keys([
            KeyBinding::new("ctrl-a", SelectAll, Some("TextInput")),
            KeyBinding::new("ctrl-v", Paste, Some("TextInput")),
            KeyBinding::new("ctrl-c", Copy, Some("TextInput")),
            KeyBinding::new("ctrl-x", Cut, Some("TextInput")),
        ]);
        cx.bind_keys([
            KeyBinding::new("backspace", Backspace, Some("TextInput")),
            KeyBinding::new("delete", Delete, Some("TextInput")),
            KeyBinding::new("left", Left, Some("TextInput")),
            KeyBinding::new("right", Right, Some("TextInput")),
            KeyBinding::new("shift-left", SelectLeft, Some("TextInput")),
            KeyBinding::new("shift-right", SelectRight, Some("TextInput")),
            KeyBinding::new("cmd-a", SelectAll, Some("TextInput")),
            KeyBinding::new("cmd-v", Paste, Some("TextInput")),
            KeyBinding::new("cmd-c", Copy, Some("TextInput")),
            KeyBinding::new("cmd-x", Cut, Some("TextInput")),
            KeyBinding::new("home", Home, Some("TextInput")),
            KeyBinding::new("end", End, Some("TextInput")),
            KeyBinding::new("ctrl-cmd-space", ShowCharacterPalette, Some("TextInput")),
        ]);
    }
}

#[test]
fn horizontal_text_scroll_centers_only_when_the_caret_leaves_the_field() {
    let position = |left, caret, drag| caret_scroll_x(px(left), px(caret), px(260.), px(470.), drag);
    assert_eq!(position(0., 250., false), px(0.));
    assert_eq!(position(0., 290., false), px(160.));
    assert_eq!(position(160., 159.5, false), px(159.5));
    assert_eq!(position(160., 380., false), px(160.));
    assert_eq!(position(160., 470., false), px(210.));
    assert_eq!(position(210., 183., false), px(53.));
    assert_eq!(position(53., 0., false), px(0.));
    assert_eq!(position(0., 290., true), px(30.));
    assert_eq!(position(160., 135., true), px(135.));
    assert_eq!(caret_scroll_x(px(160.), px(20.), px(260.), px(24.), false), px(0.));
}

#[test]
fn bounded_start_numbers_keep_zero_padding_and_clamp_pasted_values() {
    for (text, expected) in [
        ("0005", None), ("00", None), ("", Some("0")), ("-5", Some("0")),
        ("6.2", Some("6")), ("3e4", Some("3")), ("9876543", Some("999999")),
        ("999999999999999999999999999", Some("999999")),
    ] {
        assert_eq!(bounded_integer(text, 999999).as_deref(), expected, "{text}");
    }
}

#[test]
fn number_fields_filter_insertions_without_changing_plain_text_or_integer_fields() {
    let insert = |text: &str, range, value: &str| {
        NumberMode::Decimal.insertion(text, &range, value).map(|v| v.into_owned())
    };
    assert_eq!(insert("", 0..0, "1,a2.0.5").as_deref(), Some("12.05"));
    assert_eq!(insert("7.1", 2..3, "2.3").as_deref(), Some("23"));
    assert_eq!(insert("7.1", 1..3, ".8").as_deref(), Some(".8"));
    assert_eq!(insert("3e", 2..2, "-4").as_deref(), Some("-4"));
    assert_eq!(insert("3e2", 3..3, "."), None);
    assert_eq!(insert("1", 1..1, "권"), None);
    assert_eq!(insert("11", 1..2, "").as_deref(), Some(""));
    assert_eq!(insert("11", 0..2, "a"), None);
    assert_eq!(insert("11", 0..2, "").as_deref(), Some(""));
    assert_eq!(NumberMode::DecimalOrZero.insertion("11", &(0..2), "").as_deref(), Some("0"));
    assert_eq!(NumberMode::DecimalOrZero.insertion("11", &(1..2), "").as_deref(), Some(""));
    assert_eq!(NumberMode::Integer.insertion("", &(0..0), "0.5"), None);
    assert_eq!(NumberMode::Text.insertion("", &(0..0), "0.5시간").as_deref(), Some("0.5시간"));
}

#[test]
fn limited_fields_count_utf16_and_allow_replacing_the_selection_without_splitting_a_character() {
    assert_eq!(limited_insertion("첫째", &(0..3), "새이름", Some(2)), "새");
    assert_eq!(limited_insertion("책", &(3..3), "𐐀ab", Some(2)), "");
    assert_eq!(limited_insertion("책", &(3..3), "𐐀ab", Some(3)), "𐐀");
    assert_eq!(limited_insertion("책", &(3..3), "𐐀ab", None), "𐐀ab");
}
