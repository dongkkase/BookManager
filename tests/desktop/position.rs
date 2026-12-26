use super::*;

#[test]
#[ignore = "requires a desktop session"]
fn position_strip_preserves_independent_drafts_record_and_visible_excerpts()->anyhow::Result<()> {
    let home=tempfile::tempdir()?;
    let launch=sample_books(home.path());
    let manifest=home.path().join("test.json");
    let text=home.path().canonicalize()?.join("books/test.txt");
    let lines=(1..=1200).map(|i|format!("{i}번째 문장을 읽고 다음 장을 펼쳤다.\n")).collect::<String>();
    fs::write(&text,lines)?;
    let mut selection:Value=serde_json::from_slice(&fs::read(&manifest)?)?;
    selection["samples"]=json!({"sample-txt":text});
    fs::write(manifest,selection.to_string())?;
    let mut app=launch();
    app.operation("");
    for kind in ["sample-txt","epub","pdf"] {
        let book=app.operation(kind);
        if book["comic"]["tray"].as_array().unwrap().is_empty() {app.operation("toggle-tray");}
        if book["toolbar"]==false {app.operation("position-tab");}
        app.operation("single");
        app.operation("first");
        let view=app.operation("position-vertical");
        let pos=&view["comic"]["position"];
        let count=view["pages"].as_u64().unwrap();
        assert!(count>=3,"{kind}");
        assert_eq!(pos["rtl"],false);
        assert_eq!(view["saved"],0);
        if kind=="sample-txt" {
            assert_eq!(pos["offset"],23.5);
            assert_eq!(app.operation("position-horizontal")["comic"]["position"]["offset"],0.);
            let away=app.operation("position-scroll-end");
            assert_eq!(away["saved"],0);
            assert!(away["comic"]["tray"][0].as_u64().unwrap()>0);
            assert_eq!(away["comic"]["position"]["captions"],away["comic"]["position"]["requested"]);
            assert!(away["comic"]["position"]["requested"].as_u64().unwrap()<count);
        }
        if kind!="pdf" {
            assert!(pos["captions"].as_u64().unwrap()>0);
            assert_eq!(pos["requested"],view["comic"]["tray"].as_array().unwrap().len());
            assert_eq!(app.operation("toggle-tray")["comic"]["position"]["requested"],0);
            app.operation("toggle-tray");
        }
        let preview=app.operation("position-preview");
        assert_eq!(preview["saved"],0);
        assert_eq!(preview["comic"]["position"]["draft"],count-1);
        assert_eq!(app.operation("position-cancel")["comic"]["position"]["draft"],0);
        for cancel in ["position-blur","position-cancel"] {
            assert_eq!(app.operation("position-g")["comic"]["position"]["focused"],true);
            let draft=app.operation("position-input");
            assert_eq!(draft["saved"],0);
            assert_eq!(draft["comic"]["position"]["typed"],2);
            let canceled=app.operation(cancel);
            assert_eq!(canceled["comic"]["position"]["draft"],0,"{kind} {cancel}");
            assert_eq!(canceled["comic"]["position"]["typed"],0,"{kind} {cancel}");
            assert_eq!(canceled["comic"]["position"]["focused"],false);
        }
        app.operation("position-g");
        app.operation("position-zero");
        assert_eq!(app.operation("position-enter")["saved"],0);
        app.operation("position-g");
        app.operation("position-input");
        assert_eq!(app.operation("position-enter")["saved"],2);
        let left=app.operation("position-left");
        assert_eq!(left["saved"],2,"{kind}");
        assert_eq!(left["comic"]["position"]["draft"],0,"{kind} left preview");
        let canceled=app.operation("position-cancel");
        assert_eq!(canceled["saved"],2,"{kind}");
        assert_eq!(canceled["comic"]["position"]["draft"],2,"{kind} cancel preview");
        assert_eq!(canceled["comic"]["position"]["typed"],2,"{kind} cancel preview");
        app.operation("close");
        assert_eq!(app.operation(kind)["saved"],2,"{kind}");
        app.operation("position-preview");
        assert_eq!(app.operation("position-finish")["saved"],count-1);
        app.operation("close");
    }
    writeln!(app.0.stdin.as_mut().unwrap(),"quit")?;
    app.finished();
    Ok(())
}
