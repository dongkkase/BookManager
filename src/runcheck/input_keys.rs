//! Exercise the platform text callback and the focused GPUI key dispatch path in a sample library.
use super::*;
use gpui::EntityInputHandler;

pub(super) fn exercise(op:&str,s:&mut Desk,w:&mut Window,cx:&mut Context<Desk>) -> Option<Keystroke> {
    assert!(s.automated && s.lib.shared.is_none() && s.lib.snapshot.is_none());
    let mac=cfg!(target_os="macos");
    let key = match op {
        "words" | "lines" | "filename" => {
            s.start_search(w, cx);
            s.search.update(cx, |t, cx| {
                t.lines(if op == "lines" { 3 } else { 1 }, cx);
                t.set(match op {
                    "lines" => "첫 줄\nsecond line\n끝",
                    "filename" => "모험.제1권 07.5권",
                    _ => "한글  abc 📖 끝",
                }, w, cx);
            });
            return None;
        }
        "double" | "triple" | "drag-back" | "drag-forward" | "drag-before" | "drag-after" | "decimal" | "padding" | "padding-drag" => {
            let bounds = s.search.read(cx).rendered_bounds().unwrap();
            let target = match op { "drag-back" => Some(1), "drag-forward" => Some(8), _ => None };
            let mut position_for = |i| s.search.update(cx, |t, cx| {
                t.bounds_for_range(i..i + 1, bounds, w, cx).unwrap().center()
            });
            let mut position = position_for(if op == "decimal" { 9 } else { 4 });
            if matches!(op, "padding" | "padding-drag") { position.y = bounds.top() - px(2.); }
            let end = match op {
                "padding-drag" => Some(point(position_for(8).x, position.y)),
                "drag-before" => Some(point(bounds.left() - px(25.), position.y)),
                "drag-after" => Some(point(position.x, bounds.bottom() + px(25.))),
                _ => target.map(position_for),
            };
            let click_count = if op == "triple" { 3 } else { 2 };
            w.on_next_frame(move |w, cx| {
                let button = MouseButton::Left;
                let modifiers = Modifiers::default();
                w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx);
                w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                    position, button, click_count, modifiers, first_mouse: false,
                }), cx);
                if let Some(position) = end {
                    w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent {
                        position, pressed_button: Some(button), ..Default::default()
                    }), cx);
                }
                w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                    position: end.unwrap_or(position), button, modifiers, click_count,
                }), cx);
            });
            return None;
        }
        "word-backspace" => if mac { "alt-backspace" } else { "ctrl-backspace" },
        "word-delete" => if mac { "alt-delete" } else { "ctrl-delete" },
        "begin" => {
            s.start_search(w,cx);
            s.search.update(cx,|t,cx|{
                t.set("📖 ",w,cx);
                for text in ["ㅎ","하","한"] {
                    t.replace_and_mark_text_in_range(None,text,Some(1..1),w,cx);
                }
            });
            return None;
        }
        "commit"|"edit"|"reset"|"cancel"|"unmark" => {
            s.search.update(cx,|t,cx|match op {
                "commit"=>t.replace_text_in_range(None,"한",w,cx),
                "unmark"=>t.unmark_text(w,cx),
                "edit"=>t.replace_text_in_range(None,"밤",w,cx),
                "cancel"=>t.replace_and_mark_text_in_range(None,"",None,w,cx),
                _=>t.reset(w,cx),
            });
            return None;
        }
        "ctrl-left" | "ctrl-right" | "ctrl-shift-left" | "ctrl-shift-right" |
        "ctrl-home" | "ctrl-end" | "shift-home" | "shift-end" | "ctrl-shift-home" | "ctrl-shift-end" |
        "shift-left" | "shift-right" | "shift-up" | "shift-down" | "ctrl-up" | "ctrl-down" | "ctrl-shift-up" | "ctrl-shift-down" => op,
        "alt-left" | "alt-right" | "alt-shift-left" | "alt-shift-right" |
        "cmd-left" | "cmd-right" | "cmd-shift-left" | "cmd-shift-right" if mac => op,
        "undo" if mac=>"cmd-z",
        "redo" if mac=>"cmd-shift-z",
        "all" if mac=>"cmd-a",
        "global" if mac=>"cmd-k",
        "undo"=>"ctrl-z",
        "redo"=>"ctrl-shift-z",
        "all"=>"ctrl-a",
        "global"=>"ctrl-k",
        "enter"|"escape"|"tab"|"up"|"down"|"left"|"right"|"home"|"end"|"backspace"|"delete"|"f1"|"f2"|"f3"|"f5"|"ctrl-l"|"ctrl-z"|"ctrl-y"=>op,
        _=>panic!("unknown input test"),
    };
    Some(Keystroke::parse_with_os(key,if mac {OperatingSystem::Mac} else {OperatingSystem::Windows}).unwrap())
}

pub(super) fn report(s:&Desk,w:&Window,cx:&App) -> serde_json::Value {
    let input=s.search.read(cx);
    if matches!(input.content.as_ref(), "한글  abc 📖 끝" | "첫 줄\nsecond line\n끝"
        | "모험.제1권 07.5권" | "모험.제권 07.5권" | "모험.제107.5권" | "모험.제1권 권") {
        assert!(s.search.focus_handle(cx).is_focused(w) && s.menu == Menu::Search);
        return serde_json::json!(input.selection_offsets());
    }
    let text = match input.content.as_ref() {
        "📖 "=>"start",
        "📖 한"=>"composed",
        "밤"=>"edited",
        "📖 한밤"=>"appended",
        "📖 밤한"=>"inserted",
        ""=>"empty",
        _=>"unexpected",
    };
    serde_json::json!({
        "field":text, "focused":s.search.focus_handle(cx).is_focused(w),
        "marked":input.marked_range.is_some(), "menu":s.menu==Menu::Search,
        "applied":!s.browser.query.is_empty(),"selection":s.browser.selection.indices.len(),
    })
}
