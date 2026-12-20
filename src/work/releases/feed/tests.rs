use super::*;
use serde_json::json;

fn sample()->Vec<u8>{
    serde_json::to_vec(&json!([
        {"id":10,"tag_name":"v3.10","published_at":"2026-12-08T17:00:00Z","body":"# 폴더"},
        {"id":11,"tag_name":"v3.11","published_at":"2026-12-09T17:00:00Z","draft":true},
        {"tag":"v4","date":"2026-12-07"},
        {"name":"in progress","publishedAt":"?"},
        {"id":13,"tag":"v3.12","publishedAt":"2026-12-15T17:00:00.001Z"},
        {"id":12,"name":"v3.11","published_at":"2026-12-15T17:00:00Z","prerelease":true},
        {"id":12,"name":"v3.11","published_at":"2026-12-15T17:00:00Z"}
    ])).unwrap()
}

#[test]
fn boundaries_and_seen_keys_require_an_active_visible_release_tab(){
    let now=date("2026-12-15T17:00:00Z").unwrap();
    let mut model=Feed::default();
    model.restore((Some(parse(&sample()).unwrap()),vec![]),now);
    assert_eq!(model.notes.len(),5);
    assert_eq!(model.notes[0].id,"13");
    assert!(model.notes[1].preview);
    assert_eq!(model.notes[2].key(),Some(format!("10:{}",now-WEEK)));
    assert_eq!(model.unread.len(),2);
    for (show,focus,visible) in [(false,true,true),(true,true,false),(true,false,true)] {
        model.viewed(show,focus,visible,now);
        assert_eq!(model.unread.len(),2);
        assert!(!model.dirty);
    }
    model.viewed(true,true,true,now);
    assert!(model.unread.is_empty());
    assert_eq!(model.highlight.len(),2);
    assert_eq!(model.seen.len(),3);
    assert!(model.dirty);
    model.viewed(false,true,true,now);
    assert!(model.highlight.is_empty());
    model.age(now+1);
    assert_eq!(model.unread.len(),1);
    assert!(model.unread.contains(&format!("13:{}",now+1)));
    model.seen.clear();
    model.age(now+1);
    assert_eq!(model.unread.len(),2);
}

#[test]
fn refresh_is_single_flight_and_only_successful_results_replace_cache(){
    let at=Instant::now();
    let mut feed=Feed::default();
    let ticket=feed.begin(Request::Start,at).unwrap();
    assert!(feed.begin(Request::Focus,at+FOCUS).is_none());
    assert!(feed.begin(Request::Manual,at).is_none());
    assert!(feed.complete(ticket,parse(&sample()),0));
    assert!(!feed.complete(ticket,Ok(vec![]),0));
    assert_eq!(feed.notes.len(),5);
    assert!(feed.begin(Request::Focus,at+FOCUS-Duration::from_millis(1)).is_none());
    let next=feed.begin(Request::Focus,at+FOCUS).unwrap();
    assert!(!feed.complete(ticket,Ok(vec![]),0));
    assert!(feed.complete(next,Err(Problem::Offline),0));
    assert!(feed.ready && feed.cached && feed.notes.len()==5);
    assert!(feed.begin(Request::Timer,at+INTERVAL).is_none());
    let timer=feed.begin(Request::Timer,at+FOCUS+INTERVAL).unwrap();
    assert!(feed.complete(timer,parse(b"[]"),0));
    assert!(feed.ready && !feed.cached && feed.error.is_none() && feed.notes.is_empty());
    assert!(feed.begin(Request::Manual,at+FOCUS+INTERVAL).is_some());
}

#[test]
fn capped_history_keeps_session_when_the_profile_is_unwritable()->anyhow::Result<()>{
    let root=tempfile::tempdir()?;
    let profile=root.path().join("private");
    let keys=strings(&json!((0..212).map(|i|format!("{i}:100")).collect::<Vec<_>>()));
    assert_eq!(keys.len(),200);
    assert_eq!(keys[0],"12:100");
    assert!(save_seen(&profile,&keys));
    profile::publish(&profile.join(PAGE),&sample())?;
    let mut feed=Feed::default();
    let now=date("2026-12-15T17:00:00Z").unwrap();
    feed.restore(restore(&profile,false),now);
    assert_eq!(feed.seen,keys);
    assert!(feed.cached);
    feed.viewed(true,true,true,now);
    assert_eq!(feed.seen.len(),200);
    assert!(!save_seen(&profile.join(PAGE),&feed.seen));
    feed.age(now);
    assert!(feed.unread.is_empty());
    assert_eq!(fs::read(profile.join(PAGE))?,sample());
    Ok(())
}

#[test]
fn invalid_results_never_look_like_a_valid_empty_response(){
    for bad in ["null","0","[{} ,null]","{}","[false]",r#"{"error":"failed","releases":[]}"#]{
        assert_eq!(parse(bad.as_bytes()).unwrap_err(),Problem::Invalid);
    }
    let ten=parse(&serde_json::to_vec(&json!((1..31).map(|id|json!({"id":id})).collect::<Vec<_>>())).unwrap()).unwrap();
    assert_eq!(ten.len(),10);
    assert!(parse(br#"{"releases":[]}"#).unwrap().is_empty());
}

#[test]
#[ignore="uses the public repository API without authentication or profile writes"]
fn public_release_metadata_is_readable(){
    let bytes=download().expect("public release list");
    let notes=parse(&bytes).expect("release response format");
    assert!(notes.len()<=10);
    assert!(notes.windows(2).all(|w|w[0].published>=w[1].published));
    let blocks=notes.iter().map(|n|n.article.blocks.len()).sum::<usize>();
    eprintln!("{} releases, {} blocks",notes.len(),blocks);
}
