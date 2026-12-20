use super::*;
use crate::writer::presets::{Entry,Style,Library};

#[test]
fn detects_escaped_resources_and_unfinished_rules_before_publication() {
    for source in [r#"@import "https://example.com/a";"#,r#"p{background:u\72l("x")}"#,
        r#"p{background:url(x)}"#,r#"p{background:image-set("x")}"#,r#"p{--a:var(--b,i\6d age("x"))}"#,
        r#"@font-face{font-family:x;src:url(file:///no)}"#,r#"p{--x:e\78pression(alert(1))}"#,
        r#"@m\65 dia (max-width:600px){div{--src:-webkit-image-set("data:")}}"#] {
        assert!(Code::inspect(source).error.unwrap().resource,"{source}");
    }
    for source in ["p { color: red","p { color:; }","p { color red; }","p { color: red background: black }","p{color:rgb(1,2,3]}",
        "/*", "p[title]{content:\"unclosed}","p{", "p;;","p]{}","p,{height:0}","p { height:calc(1px + 1px)"] {
        assert!(Code::inspect(source).error.is_some(),"{source}");
    }
    let s="p{content:'하늘'}\n.폰트{color: url(x)}";
    assert_eq!(Code::inspect(s).error.unwrap().position(s),(2,12));
    assert!(Code::inspect(&format!("p{{a:{}}}","(".repeat(50000))).error.is_some());
}

#[test]
fn selectors_move_with_chapter_ids_and_leave_color_literals_and_comments_alone()->Result<()> {
    let source=r##":root { --accent: #abc; } p {color:var(--accent)}
@media(max-width:600px){ #a\62 c, [id='abc'],p:not(#abc) { color:#abc;content:"#abc"; } }
@page {margin:0} /* #abc */"##;
    let value=remap(source,&HashMap::from([("abc".to_string(),"other".to_string())]))?;
    assert!(value.contains(r##"#other, [id="other"],p:not(#other)"##));
    assert!(value.contains(r##"color:#abc;content:"#abc";"##));
    assert_eq!(value.matches("#abc").count(),4);
    let code=Code::inspect(&value);
    assert!(code.pairs.len()>=7 && code.error.is_none());
    Ok(())
}

#[test]
fn preset_library_conflicts_and_css_replacement()->Result<()> {
    let tmp=tempfile::tempdir()?;
    let store=Store::sandbox(tmp.path(),None);
    assert_eq!(Style::defaults().len(),6);
    let mut current=String::new();
    for sheet in Style::defaults() {
        sheet.validate()?;
        current=sheet.apply(&current,false)?;
    }
    let mut lib=Library::<Style>::load(&store)?;
    let mut stale=lib.clone();
    let mut item=Style::defaults()[0].clone();
    item.id=uid("css");
    assert_eq!(item.apply("p {",true)?,item.css);
    assert!(item.apply("p {",false).is_err());
    assert_eq!(lib.save(item.clone(),&HashMap::new())?,0);
    assert!(stale.save(item.clone(),&HashMap::new()).is_err());
    item.id=uid("css");
    assert!(lib.save(item.clone(),&HashMap::new()).is_err());
    item.name="이미지".into();
    item.css="p{color:url(bad)}".into();
    assert!(lib.save(item,&HashMap::new()).is_err());
    lib.remove(0)?;
    assert!(Library::<Style>::load(&store)?.records.is_empty());
    Ok(())
}
