use super::*;

fn document(text:&str)->Document {Document::new(Rope::from_str(text),false)}

#[test]
fn stylesheet_tab_preserves_reversed_unicode_selection_and_undo() {
    let mut d = document("제목\n달\n바다");
    d.select(11, 3);
    d.indent_code(false).unwrap().unwrap();
    assert_eq!(d.text(), "    제목\n    달\n바다");
    assert_eq!(d.selection(), document::Selection { anchor: 19, head: 7 });
    d.indent_code(true).unwrap().unwrap();
    assert_eq!(d.text(), "제목\n달\n바다");
    assert_eq!(d.selection(), document::Selection { anchor: 11, head: 3 });
    d.history(false).unwrap();
    assert_eq!(d.text(), "    제목\n    달\n바다");
    d.history(false).unwrap();
    assert_eq!(d.text(), "제목\n달\n바다");
    d.select(11, 11);
    assert!(d.indent_code(true).unwrap().is_none());
    d.indent_code(false).unwrap().unwrap();
    assert_eq!(d.selection(), document::Selection::caret(15));
}

#[test]
fn css_limit_counts_utf16_and_keeps_the_previous_edit_undoable() {
    let mut d = document("새");
    d.max_utf16 = Some(4);
    d.replace(3..3, "𠮷장").unwrap();
    assert!(d.replace(3..3, "a").is_none());
    assert!(d.wrap('(', ')', false).is_none());
    assert_eq!(d.text(), "새𠮷장");
    d.replace(3..7, "문장").unwrap();
    assert_eq!(d.text(), "새문장장");
    d.history(false).unwrap();
    assert_eq!(d.text(), "새𠮷장");
}

#[test]
fn tracked_quotes_follow_edits_and_allow_one_skip() {
    let mut d=document("앞");
    d.select(3,3);
    d.wrap('‘','’',true).unwrap();
    d.replace(6..6,"가").unwrap();
    d.wrap('“','”',true).unwrap();
    d.replace(0..0,"😀").unwrap();
    d.select(16,16);
    let old=d.revision;
    assert!(d.wrap('“','”',true).is_none());
    assert_eq!(d.selection().head,19);
    assert!(d.wrap('‘','’',true).is_none());
    assert_eq!(d.revision,old);
    assert_eq!(d.text().to_string(),"😀앞‘가“”’");
    d.select(16,16);
    d.wrap('“','”',true).unwrap();
    assert_eq!(d.text().to_string(),"😀앞‘가““””’");
    d.history(false).unwrap();
    d.history(true).unwrap();
    d.wrap('“','”',true).unwrap();
    assert_eq!(d.text().to_string(),"😀앞‘가“““”””’");
}

#[test]
fn explicit_replacement_breaks_tracking_and_literal_quotes_never_skip() {
    let mut d=document("‘’");
    d.select(3,3);
    d.wrap('‘','’',true).unwrap();
    d.replace(3..6,"‘").unwrap();
    d.wrap('‘','’',true).unwrap();
    assert_eq!(d.text().to_string(),"‘‘‘’’’");
}

#[test]
fn reversed_multiline_selection_utf16_and_one_undo_for_composition() {
    let mut d=document("A한\n😀");
    assert_eq!(d.bytes(1..5),1..9);
    assert_eq!(d.utf16(9),5);
    d.select(9,1);
    d.wrap('[',']',false).unwrap();
    assert_eq!(d.text().to_string(),"A[한\n😀]");
    assert!(d.selection().reversed());
    assert_eq!(d.selection().range(),2..10);
    d.mark_saved();
    d.replace(2..10,"ㅎ").unwrap();
    d.marked=Some(2..5);
    d.replace(2..5,"하").unwrap();
    d.marked=Some(2..5);
    d.replace(2..5,"한").unwrap();
    assert!(d.dirty());
    d.history(false).unwrap();
    assert!(!d.dirty());
    assert_eq!(d.text().to_string(),"A[한\n😀]");
    d.history(true).unwrap();
    assert_eq!(d.text().to_string(),"A[한]");
}

#[test]
fn word_navigation_shares_field_boundaries_across_rope_chunks() {
    let long = "한".repeat(5000);
    let text = format!("a\u{301}   {long}   👨‍👩‍👧‍👦  다음");
    let d = document(&text);
    let first = text.find('한').unwrap();
    let emoji = text.find('👨').unwrap();
    let last = text.find('다').unwrap();
    assert_eq!(d.word_step(0, true, false), first);
    assert_eq!(d.word_step(0, true, true), "a\u{301}".len());
    assert_eq!(d.word_step(first, true, false), emoji);
    assert_eq!(d.word_step(first, true, true), first + long.len());
    assert_eq!(d.word_step(emoji, false, false), first);
    assert_eq!(d.word_step(emoji, true, false), last);
    assert_eq!(d.word_step(last, false, true), emoji);
    assert_eq!(d.word_step(0, false, false), 0);
    assert_eq!(d.word_step(text.len(), true, false), text.len());

    let decimal = document("책 07.5권");
    assert_eq!(decimal.word_step("책 07".len(), true, true), "책 07.5".len());
    assert_eq!(decimal.word_step("책 07.".len(), false, true), "책 ".len());
    assert_eq!(decimal.span("책 07.".len(), false), "책 ".len().."책 07.5".len());
}

#[test]
fn dragging_words_and_paragraphs_preserves_the_first_end_when_reversing() {
    use crate::input::SelectionDrag;
    let text = "한글 시작\n다시 07.5권 끝\n다음 문장";
    let doc = document(text);
    for clicks in [2, 3] {
        let span = |word: &str| doc.span(text.find(word).unwrap(), clicks == 3);
        let origin = span("07.5");
        let drag = SelectionDrag::new(clicks, origin.start, origin.end);
        assert_eq!(drag.extend(span("다음")), (origin.start, span("다음").end));
        assert_eq!(drag.extend(span("시작")), (origin.end, span("시작").start));
        assert_eq!(drag.extend(span("07.5")), (origin.start, origin.end));
    }
}

#[test]
fn navigation_does_not_split_user_visible_graphemes() {
    let mut d=document("하👨‍👩‍👧‍👦한");
    let end=d.text().len_bytes()-3;
    assert_eq!(d.step(3,true,false),end);
    assert_eq!(d.step(end,false,false),3);
    d.select(4,5);
    assert_eq!(d.selection().range(),3..3);
    d.replace(3..end,"글").unwrap();
    d.history(false).unwrap();
    d.replace(3..end,"나").unwrap();
    assert!(d.history(true).is_none());
    assert_eq!(d.text().to_string(),"하나한");
}
