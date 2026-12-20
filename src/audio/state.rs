use super::{Value, json, Instant, Duration};
use std::sync::Arc;

pub(super) const SPEEDS:[f32;6]=[0.75,1.,1.25,1.5,1.75,2.];
pub(super) const SKIPS:[u8;5]=[5,10,15,30,60];
pub(super) const MINUTES:[u8;7]=[5,10,15,30,45,60,120];
pub(crate) const MAX_MARKS:usize=65_536;

fn speed(value:&Value)->Option<usize> {
    let rate=value.as_f64()? as f32;
    SPEEDS.iter().position(|v|*v==rate)
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct Preferences {
    pub speed:usize,
    pub volume:u8,
    pub back:u8,
    pub forward:u8,
    pub continuous:bool,
}

impl Preferences {
    pub(crate) fn read(p:&Value)->Self {
        let skip=|key:&str,default:u8|p[key].as_u64().and_then(|s|u8::try_from(s).ok())
            .filter(|s|SKIPS.contains(s)).unwrap_or(default);
        Self {
            speed:speed(&p["playbackRate"]).unwrap_or(1),
            volume:(p["volume"].as_f64().unwrap_or(1.).clamp(0.,1.)*100.).round() as u8,
            back:skip("skipBackward",15),
            forward:skip("skipForward",30),
            continuous:p["continuousPlayback"]!=false,
        }
    }

    pub(crate) fn json(self)->Value {
        json!({"playbackRate":SPEEDS[self.speed],"volume":f64::from(self.volume)/100.,
            "skipBackward":self.back,"skipForward":self.forward,"continuousPlayback":self.continuous})
    }
}

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub(super) enum Sleep {
    #[default]
    Off,
    End,
    Timer(u8,Instant),
}

impl Sleep {
    pub(super) fn timer(minutes:u8,now:Instant)->Self {
        if MINUTES.contains(&minutes) {Self::Timer(minutes,now+Duration::from_secs(u64::from(minutes)*60))}
        else {Self::Off}
    }

    pub(super) fn remaining(self,now:Instant)->Option<u64> {
        let Self::Timer(_,end)=self else {return None;};
        Some(end.saturating_duration_since(now).as_secs_f64().ceil() as u64)
    }
}

#[derive(Clone,Debug)]
pub(super) struct Status {
    pub position:f64,
    pub duration:f64,
    pub playing:bool,
    pub finished:bool,
    pub prefs:Preferences,
    pub sleep:Sleep,
    pub muted:bool,
    pub marks:Arc<Vec<f64>>,
}

#[derive(Default)]
pub(crate) struct Saved {
    pub local:Value,
    pub imported:Value,
    pub prefs:Value,
    pub marks:Option<Vec<f64>>,
}

pub(crate) fn archive(value:&Value)->Option<Value> {
    let updated=value["updatedAt"].as_i64().or_else(||{
        chrono::DateTime::parse_from_rfc3339(value["updatedAt"].as_str()?).ok().map(|v|v.timestamp_millis())
    })?;
    if updated<=0 || updated>chrono::Utc::now().timestamp_millis()+300_000 {return None;}
    let position=value["positionSeconds"].as_f64()?.max(0.);
    let duration=value["durationSeconds"].as_f64().unwrap_or_default().max(0.);
    Some(json!({"positionSeconds":position,"durationSeconds":duration,"updatedAt":updated,
        "playbackRate":speed(&value["playbackRate"]).map(|n|SPEEDS[n])}))
}

pub(crate) fn insert(marks:&mut Vec<f64>,time:f64)->bool {
    if !time.is_finite() || time<0. || marks.len()>=MAX_MARKS {return false;}
    let i=marks.partition_point(|m|*m<time);
    if marks[i.saturating_sub(1)..(i+1).min(marks.len())].iter().any(|m|(m-time).abs()<1.) {return false;}
    marks.insert(i,time);
    true
}

impl Status {
    pub(super) fn restore(saved:Saved,remote:Option<&Value>,seconds:Option<f64>)->Self {
        let Saved{local,imported,prefs,marks}=saved;
        let mut settings=Preferences::read(&prefs);
        let has_prefs=prefs.is_object();
        let old_index=local["speed"].as_u64().and_then(|n|[1,1,2,3,4,5,0].get(n as usize).copied());
        if !has_prefs && let Some(v)=local["volume"].as_u64() {
            settings.volume=v.min(100) as u8;
        }
        let timestamp=|v:&Value|v["updatedAt"].as_i64().unwrap_or(0);
        let newest=if timestamp(&imported)>timestamp(&local) {&imported} else {&local};
        settings.speed=speed(&newest["playbackRate"]).or_else(||speed(&local["playbackRate"]))
            .or(old_index).unwrap_or(settings.speed);
        // Shared resets and removals must not resurrect an older local seek.
        // Only a newer position imported from Chromium can outrank a live record.
        let previous=match remote {
            Some(db) if timestamp(db)>0 && timestamp(&imported)>timestamp(db) => &imported,
            Some(db)=>db,
            None=>newest,
        };
        let duration=seconds.filter(|d|*d>0.).or_else(||previous["durationSeconds"].as_f64())
            .unwrap_or_default().max(0.);
        let mut position=previous["positionSeconds"].as_f64().unwrap_or_default().max(0.);
        if duration>0. {position=position.min((duration-0.1).max(0.));}
        let mut marks=marks.unwrap_or_else(||local["bookmark"].as_f64().into_iter().collect());
        marks.retain(|time|time.is_finite() && *time>=0.);
        marks.sort_by(f64::total_cmp);
        marks.dedup_by(|a,b|(*a-*b).abs()<1.);
        marks.truncate(MAX_MARKS);
        Self{position,duration,playing:false,finished:previous["completed"]==true,prefs:settings,
            sleep:Sleep::Off,muted:false,marks:Arc::new(marks)}
    }

    pub(super) fn volume(&self)->f32 {
        if self.muted {0.} else {f32::from(self.prefs.volume)/100.}
    }

    pub(super) fn rate(&self)->f32 { SPEEDS[self.prefs.speed] }

    pub(super) fn expired(&mut self,now:Instant)->bool {
        if self.sleep.remaining(now)!=Some(0) {return false;}
        self.sleep=Sleep::Off;
        self.playing=false;
        true
    }

    pub(super) fn ended(&mut self,now:Instant)->bool {
        self.playing=false;
        self.finished=true;
        if self.duration>0. {self.position=self.duration;}
        if self.sleep==Sleep::End || self.expired(now) {
            self.sleep=Sleep::Off;
            return false;
        }
        self.prefs.continuous
    }

    pub(super) fn json(&self)->Value {
        json!({"durationSeconds":self.duration,"positionSeconds":self.position,
            "playbackRate":self.rate(),"completed":self.finished,"updatedAt":chrono::Utc::now().timestamp_millis()})
    }

    pub(super) fn probe(&self,stage:&str) {
        println!("BM {}",json!({"stage":stage,"paused":!self.playing,"duration":self.duration,
            "position":self.position,"bookmark":!self.marks.is_empty(),"marks":self.marks.len(),
            "rate":self.rate(),"volume":self.prefs.volume,"muted":self.muted,
            "back":self.prefs.back,"forward":self.prefs.forward,"continuous":self.prefs.continuous,
            "seconds":self.sleep.remaining(Instant::now()),"end":self.sleep==Sleep::End}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_positions_use_newest_time_and_keep_playback_rate() {
        let old=json!({"positionSeconds":10.,"speed":3,"volume":67,"bookmark":8.,"updatedAt":12});
        let imported=archive(&json!({"positionSeconds":18,"updatedAt":18,"extra":"drop","playbackRate":1.25})).unwrap();
        assert!(imported.get("extra").is_none());
        let local=Status::restore(Saved{local:old.clone(),..Default::default()},None,Some(21.));
        assert_eq!((local.rate(),local.prefs.volume,local.position),(1.5,67,10.));
        assert_eq!(*local.marks,vec![8.]);
        let status=|db:Value|Status::restore(Saved{local:old.clone(),imported:imported.clone(),marks:Some(vec![]),
            prefs:json!({"volume":0.4,"skipBackward":5,"skipForward":60,"continuousPlayback":false})},Some(&db),Some(21.));
        let s=status(json!({"updatedAt":15,"positionSeconds":12}));
        assert_eq!((s.position,s.rate(),s.prefs.volume,s.prefs.back,s.prefs.forward),(18.,1.25,40,5,60));
        assert!(!s.prefs.continuous && s.marks.is_empty());
        assert_eq!(Preferences::read(&s.prefs.json()),s.prefs);
        assert_eq!(status(json!({"updatedAt":18,"positionSeconds":20})).position,20.);
        assert_eq!(status(Value::Null).position,0.);
    }

    #[test]
    fn bookmarks_deduplicate_only_within_one_second_and_sort() {
        let mut marks=vec![];
        for time in [10.,10.5,11.,3.,9.1,2.,f64::NAN,-1.] {insert(&mut marks,time);}
        assert_eq!(marks,[2.,3.,10.,11.]);
        marks.remove(2);
        assert!(insert(&mut marks,10.));
        assert_eq!(marks,[2.,3.,10.,11.]);
    }

    #[test]
    fn sleep_during_pause_and_end_prevent_advancing() {
        let start=Instant::now();
        let mut s=Status::restore(Saved::default(),None,Some(10.));
        for n in MINUTES {
            s.sleep=Sleep::timer(n,start);
            assert_eq!(s.sleep.remaining(start+Duration::from_millis(2100)),Some(u64::from(n)*60-2));
        }
        s.sleep=Sleep::End;
        assert!(!s.ended(start));
        assert_eq!(s.sleep,Sleep::Off);
        assert!(s.ended(start));
        let later=start+Duration::from_secs(300);
        s.sleep=Sleep::timer(5,start);
        assert!(s.expired(later));
        assert_eq!(s.sleep,Sleep::Off);
        s.sleep=Sleep::timer(5,start);
        assert!(!s.ended(later));
        s.sleep=Sleep::timer(5,start);
        s.sleep=Sleep::Off;
        assert!(!s.expired(later));
        s.prefs.continuous=false;
        assert!(!s.ended(start));
    }
}
