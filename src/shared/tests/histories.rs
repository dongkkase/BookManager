use super::*;
use super::super::recents::Edit;

#[test]
fn history_merges_external_changes_and_only_clears_the_visible_entries()->Result<()> {
    let Fixture{_folder,link,..}=sandbox(None)?;
    let file=link.0.source.join("config.json");
    let read=||->Result<Value>{Ok(serde_json::from_slice(&fs::read(&file)?)?)};
    let folder=link.0.source.join("서재");
    let outside=link.0.source.join("other");
    link.patch(|value|{
        value["folder_search_history"]=json!(["  Rust  ","rust","Rust","별",""]);
        value["folder_goto_history"]=json!([format!("{}/",folder.to_string_lossy().nfd().collect::<String>())]);
        Ok(())
    })?;
    link.save_history(&Edit::search("  별  "))?;
    link.save_history(&Edit::visit(&folder))?;
    let first=read()?;
    assert_eq!(first["folder_search_history"],json!(["별","Rust","rust"]));
    assert_eq!(first["folder_goto_history"],json!([folder]));
    link.patch(|value|{
        value["folder_search_history"]=json!(["외부","별","Rust","rust"]);
        value["folder_goto_history"]=json!([outside,folder]);
        value["unrelated"]=json!({"preserve":true});
        Ok(())
    })?;
    link.save_history(&Edit::forget(vec!["Rust".into()]))?;
    assert_eq!(read()?["folder_search_history"],json!(["외부","별","rust"]));
    link.save_history(&Edit::forget(vec!["별".into(),"rust".into()]))?;
    link.save_history(&Edit::clear(vec![folder]))?;
    let config=read()?;
    assert_eq!(config["folder_search_history"],json!(["외부"]));
    assert_eq!(config["folder_goto_history"],json!([outside]));
    assert_eq!(config["unrelated"]["preserve"],true);
    assert_eq!(config["api_keys"]["service"],"kept");
    let mut live=link.load()?;
    let workspace:crate::settings::Workspace=serde_json::from_value(json!({
        "searches":["오래된 값"],"searches_saved":true
    }))?;
    workspace.apply(&mut live);
    assert_eq!(live.searches,["외부"]);
    Ok(())
}

#[test]
fn history_caps_do_not_mask_unreadable_settings_or_replace_other_keys()->Result<()> {
    let Fixture{_folder,link,..}=sandbox(None)?;
    let file=link.0.source.join("config.json");
    link.patch(|value|{
        value["folder_search_history"]=json!((0..20).map(|i|i.to_string()).collect::<Vec<_>>());
        value["folder_goto_history"]=json!((0..15).map(|i|link.0.source.join(i.to_string())).collect::<Vec<_>>());
        Ok(())
    })?;
    link.save_history(&Edit::visit(&link.0.source))?;
    link.save_history(&Edit::search("최신"))?;
    let after:Value=serde_json::from_slice(&fs::read(&file)?)?;
    let paths=after["folder_goto_history"].as_array().unwrap();
    let terms=after["folder_search_history"].as_array().unwrap();
    assert_eq!(paths.len(),15);
    assert_eq!(paths[0],json!(link.0.source));
    assert_eq!(paths[14],json!(link.0.source.join("13")));
    assert_eq!(terms.len(),20);
    assert_eq!(terms[0],"최신");
    assert_eq!(terms[19],"18");
    for bad in [json!("invalid"),json!(["OK",{}])] {
        link.patch(|v|{v["folder_search_history"]=bad; Ok(())})?;
        let old=fs::read(&file)?;
        assert!(link.save_history(&Edit::search("새 항목")).is_err());
        assert_eq!(old,fs::read(&file)?);
    }
    Ok(())
}
