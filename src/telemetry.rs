//! Optional, independently revocable diagnostics and usage counters.
//! There is no collector on a demo, snapshot, test run or unconfigured build.
mod event;
mod identity;
mod queue;
mod wire;

pub(crate) use event::{Area,Fault,Feature,Format,Outcome};
use event::{Channel,Event,Key,Report,Usage,Voice};
use crate::{preferences::Values,narration::options::Engine};
use queue::{Apply,Service,State};
use std::{sync::OnceLock,time::Instant};
use chrono::Utc;

static LIVE:OnceLock<Service>=OnceLock::new();

pub(crate) fn install(){
    if let Some(routes)=wire::Routes::configured()
        && let Some(service)=Service::start(routes,crate::profile::root()){
        let _=LIVE.set(service);
    }
}

pub(crate) fn connected()->[bool;2]{LIVE.get().map_or([false;2],Service::connected)}

pub(crate) fn restore(v:&Values){apply(v,Apply::Read);}
pub(crate) fn submit(v:&Values){apply(v,Apply::Submit);}
pub(crate) fn saved(v:&Values){apply(v,Apply::Saved);}

fn apply(v:&Values,mode:Apply){
    if let Some(service)=LIVE.get(){service.update(|state|state.apply(v,mode));}
}

pub(crate) fn finish(){
    if let Some(service)=LIVE.get(){service.finish();}
}

pub(crate) fn quitting(yes:bool){
    if let Some(service)=LIVE.get(){service.state().quitting=yes;}
}

fn note(event:Usage){
    if let Some(service)=LIVE.get(){
        service.update(|state|state.emit(Event::Usage(event),Instant::now(),Utc::now()));
    }
}

pub(crate) fn menu(key:&str){if let Some(item)=Key::menu(key){note(Usage::Menu(item));}}
pub(crate) fn tool(key:&str){if let Some(item)=Key::tool(key){note(Usage::Tool(item));}}
pub(crate) fn recommendation(){note(Usage::Refresh);}

pub(crate) fn speech(format:Format,engine:Engine,fallback:bool){
    if !matches!(format,Format::Text|Format::Epub){return;}
    let voice=match engine{
        Engine::System=>Voice::System,
        Engine::Supertonic=>Voice::Supertonic,
        Engine::Openai if fallback=>Voice::Standard,
        Engine::Openai=>Voice::Mini,
        Engine::Google=>Voice::Google,
    };
    note(Usage::Speech(format,voice));
}

fn report(state:&mut State,area:Area,fault:Fault,feature:Option<Feature>,format:Option<Format>){
    let last=if fault==Fault::Stall && area==Area::Main{state.last}else{None};
    let record=Report{area,fault,feature,format,last,quitting:state.quitting};
    state.emit(Event::Error(record),Instant::now(),Utc::now());
}

pub(crate) fn fault(area:Area,fault:Fault,format:Option<Format>){
    if let Some(service)=LIVE.get(){service.update(|state|report(state,area,fault,None,format));}
}

pub(crate) struct Activity {
    feature:Feature,
    format:Option<Format>,
    started:Instant,
    epochs:[Option<u64>;2],
}

impl Activity {
    fn begin(state:&mut State,feature:Feature,format:Option<Format>)->Self{
        let epochs=[state.epoch(Channel::Error),state.epoch(Channel::Usage)];
        let started=Instant::now();
        state.emit(Event::Usage(Usage::Started(feature,format)),started,Utc::now());
        Self{feature,format,started,epochs}
    }

    pub(crate) fn start(feature:Feature,format:Option<Format>)->Self{
        if let Some(service)=LIVE.get(){service.update(|s|Self::begin(s,feature,format))}
        else{Self{feature,format,started:Instant::now(),epochs:[None;2]}}
    }

    fn complete(self,state:&mut State,outcome:Outcome,error:Option<Fault>){
        let valid=|mode:Channel|self.epochs[mode as usize].is_some_and(|epoch|state.epoch(mode)==Some(epoch));
        let (usage,errors)=(valid(Channel::Usage),valid(Channel::Error));
        if usage{
            let event=Usage::Ended(self.feature,outcome,self.started.elapsed());
            state.emit(Event::Usage(event),Instant::now(),Utc::now());
        }
        if errors && outcome==Outcome::Failed && let Some(failure)=error{
            let area=if self.feature==Feature::Viewer{Area::Viewer}else{Area::Main};
            report(state,area,failure,Some(self.feature),self.format);
        }
    }

    pub(crate) fn end(self,outcome:Outcome,error:Option<Fault>){
        if let Some(service)=LIVE.get(){service.update(|state|self.complete(state,outcome,error));}
    }

    pub(crate) fn result<T>(self,result:anyhow::Result<T>,cancelled:bool)->anyhow::Result<T>{
        let other=if self.feature==Feature::Viewer{Fault::Open}else{Fault::Operation};
        if cancelled{
            self.end(Outcome::Cancelled,None);
        }else if let Err(e)=&result{
            self.end(Outcome::Failed,Fault::classify(e,other));
        }else{
            self.end(Outcome::Completed,None);
        }
        result
    }
}

pub(crate) fn watch(win:gpui::WindowHandle<crate::Desk>,cx:&mut gpui::App){
    let Some(service)=LIVE.get().filter(|s|s.connected()[0]) else{return;};
    cx.spawn(async move|cx|{
        loop{
            cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
            if service.state().epoch(Channel::Error).is_none(){continue;}
            if win.update(cx,|s,w,cx|{
                let main=w.is_window_active();
                let focused=if main {Some((Area::Main,None))}
                    else {crate::reader::focused_format(cx).map(|fmt|(Area::Viewer,Some(fmt)))};
                let mut state=service.state();
                state.last=if main {Key::menu(s.work.tab.id()).map(|key|(key,s.work_busy()))}else{None};
                state.heartbeat(focused,Instant::now());
            }).is_err(){break;}
        }
    }).detach();
}
