//! Exercise the platform text callback and the focused GPUI key dispatch path in a sample library.
use super::*;
use gpui::EntityInputHandler;

pub(super) fn exercise(op:&str,s:&mut Desk,w:&mut Window,cx:&mut Context<Desk>) -> Option<Keystroke> {
    assert!(s.automated && s.lib.shared.is_none() && s.lib.snapshot.is_none());
    let mac=cfg!(target_os="macos");
    let key = match op {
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
