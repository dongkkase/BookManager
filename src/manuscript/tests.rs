use super::*;

fn document(text:&str)->Document {Document::new(Rope::from_str(text),false)}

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
