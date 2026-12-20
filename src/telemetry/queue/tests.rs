use super::*;
use crate::telemetry::{Activity,Area,Fault,Feature,Format,Outcome,event::{Key,Voice},report,wire::Observation};
use serde_json::Value;
use std::{fs,path::Path,thread};

fn flags(error:bool,usage:bool)->Values{
    Values{telemetry_error_reports:error,telemetry_usage_stats:usage,language:"ja".into(),..Default::default()}
}

fn drain(service:&Service,observed:&mut tokio::sync::mpsc::UnboundedReceiver<Observation>)->Observation{
    let start=Instant::now();
    loop {
        if let Ok(request)=observed.try_recv(){return request;}
        assert!(start.elapsed()<Duration::from_secs(4),"stuck queue, pending {}",service.state().pending.len());
        thread::sleep(Duration::from_millis(4));
    }
}

fn respond(request:Observation)->(Channel,Value){
    let data=String::from_utf8(request.body).unwrap();
    for secret in ["private.epub","credential","Secret/note","needle","raw error","female-voice","/Users","/Volumes"]{
        assert!(!data.contains(secret));
    }
    let value=if request.channel==Channel::Error{
        let lines=data.lines().collect::<Vec<_>>();
        assert_eq!(lines.len(),3);
        let meta:Value=serde_json::from_str(lines[0]).unwrap();
        let header:Value=serde_json::from_str(lines[1]).unwrap();
        let payload:Value=serde_json::from_str(lines[2]).unwrap();
        assert_eq!(meta["event_id"],payload["event_id"]);
        assert_eq!(header["length"],lines[2].len());
        assert_eq!(header["type"],"event");
        assert!(!data.contains("distinct_id"));
        payload
    }else{
        let val:Value=serde_json::from_str(&data).unwrap();
        let props=&val["properties"];
        assert_eq!(props["app_language"],"ja");
        assert_eq!(props["$process_person_profile"],false);
        assert_eq!(props["$geoip_disable"],true);
        assert!(props["$ip"].is_null());
        assert_eq!(props["distinct_id"].as_str().unwrap().len(),36);
        val
    };
    let _=request.ack.send(());
    (request.channel,value)
}

fn id(path:&Path)->String{
    let bytes=fs::read(path.join("telemetry-state.json")).unwrap();
    let config:Value=serde_json::from_slice(&bytes).unwrap();
    config["installationId"].as_str().unwrap().into()
}

#[test]
fn each_consent_combination_only_delivers_anonymous_allowed_records_and_survives_restart(){
    assert!(Key::menu("private.epub").is_none() && Key::tool("credential").is_none());
    for errors in [false,true]{
        for usage in [false,true]{
            let root=tempfile::tempdir().unwrap();
            let mut previous=None;
            for _ in 0..2{
                let (routes,mut observed)=Routes::test();
                let service=Service::start(routes,root.path().to_owned()).unwrap();
                let path=Path::new("/Users/Secret/note/needle/private.epub");
                let actual=anyhow::anyhow!("credential, raw error, female-voice: {}",path.display());
                service.update(|state|{
                    state.apply(&flags(errors,usage),Apply::Read);
                    let task=Activity::begin(state,Feature::Viewer,Some(Format::book(path)));
                    task.complete(state,Outcome::Failed,Fault::classify(&actual,Fault::Open));
                });
                let mut seen=[0;2];
                for _ in 0..usize::from(errors)+3*usize::from(usage){
                    let (channel,payload)=respond(drain(&service,&mut observed));
                    seen[channel as usize]+=1;
                    if channel==Channel::Error {
                        assert_eq!(payload["tags"]["window_type"],"viewer");
                        assert_eq!(payload["tags"]["format"],"epub");
                    }
                }
                service.finish();
                assert_eq!(seen,[usize::from(errors),3*usize::from(usage)]);
                assert!(observed.try_recv().is_err());
                assert_eq!(root.path().join("telemetry-state.json").exists(),usage);
                if usage{
                    let held=id(root.path());
                    if let Some(old)=previous{assert_eq!(old,held);}
                    previous=Some(held);
                }
            }
        }
    }
}

#[test]
fn revoked_requests_are_aborted_even_on_failed_save_and_an_old_completion_cannot_cross_reenable(){
    let root=tempfile::tempdir().unwrap();
    let (routes,mut observed)=Routes::test();
    let service=Service::start(routes,root.path().to_owned()).unwrap();
    let on=flags(true,true);
    let off=flags(true,false);
    let old=service.update(|s|{
        s.apply(&on,Apply::Read);
        Activity::begin(s,Feature::Save,None)
    });
    let one=drain(&service,&mut observed);
    let two=drain(&service,&mut observed);
    let first=id(root.path());
    service.update(|s|{
        for _ in 0..50{s.emit(Event::Usage(Usage::Refresh),Instant::now(),Utc::now());}
        assert_eq!(s.pending.len(),CAPACITY);
    });
    thread::sleep(Duration::from_millis(25));
    assert!(observed.try_recv().is_err());
    service.update(|s|{
        s.apply(&off,Apply::Submit);
        s.apply(&on,Apply::Read);
        assert!(s.pending.is_empty() && s.epoch(Channel::Usage).is_none());
        report(s,Area::Main,Fault::Settings,None,None);
    });
    let error=drain(&service,&mut observed);
    assert_eq!(error.channel,Channel::Error);
    assert!(one.ack.is_closed() || two.ack.is_closed());
    assert!(!root.path().join("telemetry-state.json").exists());
    let _=respond(error);
    service.update(|s|{
        s.apply(&on,Apply::Submit);
        assert!(s.epoch(Channel::Usage).is_none());
        s.apply(&on,Apply::Saved);
        old.complete(s,Outcome::Completed,None);
    });
    let (kind,active)=respond(drain(&service,&mut observed));
    assert_eq!(kind,Channel::Usage);
    assert_eq!(active["event"],"app_active");
    assert_ne!(active["properties"]["distinct_id"],first);
    service.finish();
    assert!(one.ack.is_closed() && two.ack.is_closed());
    assert!(observed.try_recv().is_err());
}

#[test]
fn queue_daily_activation_rate_limits_window_roles_and_expected_file_errors(){
    let mut state=State::new([true,true]);
    state.apply(&flags(true,true),Apply::Read);
    let active=state.pending.pop_front().unwrap();
    let now=Instant::now();
    state.last=Some((Key::menu("tools").unwrap(),true));
    for _ in 0..150{
        state.emit(Event::Usage(Usage::Speech(Format::Text,Voice::Standard)),now,active.at);
        report(&mut state,Area::Main,Fault::Stall,None,None);
        state.pending.clear();
    }
    assert_eq!(state.recent.each_ref().map(VecDeque::len),LIMIT);
    state.emit(Event::Usage(Usage::Refresh),now+MINUTE+Duration::from_secs(1),active.at+chrono::Duration::days(1));
    assert_eq!(state.pending.len(),2);
    assert_eq!(state.pending.pop_front().unwrap().event,Event::Usage(Usage::Active));
    let missing=anyhow::Error::new(std::io::Error::from(std::io::ErrorKind::NotFound));
    assert!(Fault::classify(&missing,Fault::Open).is_none());
    let denied=anyhow::Error::new(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
    assert!(Fault::classify(&denied,Fault::Operation).is_none());
}

#[test]
fn error_only_revocation_keeps_usage_and_no_error_from_an_old_task_is_collected(){
    let mut state=State::new([true,true]);
    state.apply(&flags(true,true),Apply::Read);
    let old=Activity::begin(&mut state,Feature::Viewer,Some(Format::Pdf));
    report(&mut state,Area::Viewer,Fault::Render,None,None);
    assert_eq!(state.pending.len(),3);
    state.apply(&flags(false,true),Apply::Submit);
    state.apply(&flags(true,true),Apply::Read);
    assert_eq!(state.pending.len(),2);
    state.apply(&flags(true,true),Apply::Saved);
    old.complete(&mut state,Outcome::Failed,Some(Fault::Open));
    assert_eq!(state.pending.len(),3);
    assert!(state.pending.iter().all(|e|matches!(e.event,Event::Usage(_))));
}

#[cfg(unix)]
#[test]
fn state_never_follows_a_link_or_overwrites_an_unrecognized_file(){
    let home=tempfile::tempdir().unwrap();
    let other=home.path().join("not-the-id");
    let path=home.path().join("telemetry-state.json");
    fs::write(&other,b"untouched").unwrap();
    std::os::unix::fs::symlink(&other,&path).unwrap();
    let mut id=Identity::new(home.path());
    id.sync(1,true,false);
    assert!(id.id.is_some());
    id.sync(2,false,true);
    assert!(path.is_symlink());
    assert_eq!(fs::read(other).unwrap(),b"untouched");
}

#[test]
fn one_stall_per_foreground_freeze_excludes_suspend_and_background(){
    let now=Instant::now();
    let mut state=State::new([true,false]);
    state.apply(&flags(true,false),Apply::Read);
    state.last=Some((Key::menu("organizer").unwrap(),true));
    state.heartbeat(Some((Area::Main,None)),now);
    for i in 1..=12{state.poll(now+POLL*i);}
    assert_eq!(state.pending.len(),1);
    let Event::Error(main)=state.pending.pop_front().unwrap().event else{panic!()};
    assert_eq!(main.last,state.last);
    state.heartbeat(Some((Area::Viewer,Some(Format::Pdf))),now);
    state.poll(now+STALL*6);
    assert!(state.pending.is_empty());
    state.heartbeat(None,now);
    for i in 1..=8{state.poll(now+POLL*i);}
    assert!(state.pending.is_empty());
    state.heartbeat(Some((Area::Viewer,Some(Format::Text))),now);
    for i in 1..=5{state.poll(now+POLL*i);}
    let Event::Error(book)=state.pending.pop_front().unwrap().event else{panic!()};
    assert_eq!(book.format,Some(Format::Text));
    assert_eq!(book.last,None);
}
