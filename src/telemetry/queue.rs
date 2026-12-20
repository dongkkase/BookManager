use super::{event::{Channel,Event,Record,Usage},identity::Identity,wire::Routes};
use crate::preferences::Values;
use chrono::{DateTime,NaiveDate,Utc};
use std::{collections::VecDeque,path::PathBuf,sync::{Arc,Mutex,MutexGuard,mpsc},time::{Duration,Instant}};
use tokio::{sync::watch,task::JoinSet};

const CAPACITY:usize=40;
const LIMIT:[usize;2]=[20,120];
const MINUTE:Duration=Duration::from_secs(60);
const REQUEST:Duration=Duration::from_secs(3);
const FLUSH:Duration=Duration::from_secs(1);
const POLL:Duration=Duration::from_secs(4);
const STALL:Duration=Duration::from_secs(16);

struct Pulse {
    at:Instant,
    polled:Instant,
    area:super::Area,
    format:Option<super::Format>,
}

#[derive(PartialEq,Clone,Copy)]
pub(super) enum Apply { Read,Submit,Saved }

pub(super) struct State {
    connected:[bool;2],
    allowed:[bool;2],
    revoked:[bool;2],
    epochs:[u64;2],
    known:bool,
    reset:bool,
    language:usize,
    pending:VecDeque<Record>,
    recent:[VecDeque<Instant>;2],
    active:Option<NaiveDate>,
    pub last:Option<(super::event::Key,bool)>,
    pulse:Option<Pulse>,
    pub quitting:bool,
    end:Option<Instant>,
}

impl State {
    pub(super) fn new(connected:[bool;2])->Self{
        Self{connected,allowed:[false;2],revoked:[false;2],epochs:[0;2],known:false,reset:false,language:0,
            pending:VecDeque::new(),recent:Default::default(),active:None,last:None,pulse:None,quitting:false,end:None}
    }

    pub(super) fn epoch(&self,channel:Channel)->Option<u64>{
        let n=channel as usize;
        (self.allowed[n] && self.end.is_none()).then_some(self.epochs[n])
    }

    pub(super) fn heartbeat(&mut self,focused:Option<(super::Area,Option<super::Format>)>,now:Instant){
        self.pulse=focused.filter(|_|self.epoch(Channel::Error).is_some()).map(|(area,format)|
            Pulse{at:now,polled:now,area,format});
    }

    fn poll(&mut self,now:Instant){
        let Some(beat)=&mut self.pulse else{return;};
        // Sleeping or suspending the entire process is not a stalled UI.
        if now.saturating_duration_since(beat.polled)>POLL*2{
            self.pulse=None;
            return;
        }
        beat.polled=now;
        if now.saturating_duration_since(beat.at)>=STALL {
            let (area,format)=(beat.area,beat.format);
            self.pulse=None;
            super::report(self,area,super::Fault::Stall,None,format);
        }
    }

    fn valid(&self,record:Record)->bool{
        let n=record.event.channel() as usize;
        self.allowed[n] && self.epochs[n]==record.epoch
    }

    pub(super) fn apply(&mut self,v:&Values,mode:Apply){
        if self.end.is_some(){return;}
        self.known=true;
        if mode!=Apply::Submit{self.language=crate::interface::language(&v.language);}
        for (n,on) in [v.telemetry_error_reports,v.telemetry_usage_stats].into_iter().enumerate(){
            // Opt-outs are effective at submission, even if the configuration
            // write subsequently fails. Opt-ins wait for a successful save.
            match mode{
                Apply::Submit if !on=>self.revoked[n]=true,
                Apply::Saved=>self.revoked[n]=false,
                _=>{}
            }
            let enabled=self.connected[n] && on && !self.revoked[n] && (mode!=Apply::Submit || self.allowed[n]);
            if enabled==self.allowed[n]{continue;}
            self.allowed[n]=enabled;
            self.epochs[n]=self.epochs[n].wrapping_add(1);
            if !enabled{
                if n==Channel::Error as usize{self.pulse=None;self.last=None;}
                self.pending.retain(|entry|entry.event.channel() as usize!=n);
                if n==Channel::Usage as usize{self.active=None;self.reset=true;}
            }else if n==Channel::Usage as usize{
                self.emit(Event::Usage(Usage::Active),Instant::now(),Utc::now());
            }
        }
    }

    pub(super) fn emit(&mut self,event:Event,now:Instant,at:DateTime<Utc>){
        let channel=event.channel();
        let Some(epoch)=self.epoch(channel) else{return;};
        if channel==Channel::Usage {
            let active=event==Event::Usage(Usage::Active);
            let same=self.active==Some(at.date_naive());
            if active && same{return;}
            if !active && !same{self.emit(Event::Usage(Usage::Active),now,at);}
        }
        if self.pending.len()>=CAPACITY{return;}
        let n=channel as usize;
        let recent=&mut self.recent[n];
        while recent.front().is_some_and(|then|now.saturating_duration_since(*then)>=MINUTE){recent.pop_front();}
        if recent.len()>=LIMIT[n]{return;}
        recent.push_back(now);
        if event==Event::Usage(Usage::Active){self.active=Some(at.date_naive());}
        self.pending.push_back(Record{at,event,epoch,language:self.language});
    }
}

struct Hub {
    state:Mutex<State>,
    signal:watch::Sender<()>,
    routes:Routes,
}

impl Hub {
    fn state(&self)->MutexGuard<'_,State>{
        self.state.lock().unwrap_or_else(|e|e.into_inner())
    }

    async fn deliver(self:Arc<Self>,record:Record,id:Option<uuid::Uuid>){
        let mut changes=self.signal.subscribe();
        let invalid=async{
            loop {
                if !self.state().valid(record){break;}
                if changes.changed().await.is_err(){break;}
            }
        };
        tokio::select!{
            biased;
            _=invalid=>{},
            _=tokio::time::timeout(REQUEST,self.routes.send(record,id))=>{},
        }
    }

    async fn run(self:Arc<Self>,root:PathBuf){
        let mut changes=self.signal.subscribe();
        let mut jobs=JoinSet::new();
        let mut identity=Identity::new(&root);
        let mut timer=tokio::time::interval(POLL);
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop{
            let (policy,next,end)={
                let mut state=self.state();
                let n=Channel::Usage as usize;
                let policy=(state.known && state.connected[n]).then_some((state.epochs[n],state.allowed[n],state.reset));
                let next=if jobs.len()<2 {state.pending.pop_front()}else{None};
                (policy,next,state.end)
            };
            // The filesystem and network are exclusively on this runtime,
            // outside the state lock and off the GPUI thread.
            if let Some((epoch,on,reset))=policy{identity.sync(epoch,on,reset);}
            if end.is_some_and(|until|Instant::now()>=until){break;}
            if let Some(record)=next{
                let id=if record.event.channel()==Channel::Usage{identity.id}else{None};
                jobs.spawn(self.clone().deliver(record,id));
                continue;
            }
            if jobs.is_empty() && end.is_some(){break;}
            tokio::select!{
                _=changes.changed()=>{},
                _=timer.tick(),if self.routes.reports_enabled()=>self.state().poll(Instant::now()),
                _=jobs.join_next(),if !jobs.is_empty()=>{},
                _=tokio::time::sleep_until(end.unwrap_or_else(Instant::now).into()),if end.is_some()=>break,
            }
        }
        jobs.shutdown().await;
    }
}

pub(super) struct Service {
    hub:Arc<Hub>,
    finished:Mutex<mpsc::Receiver<()>>,
}

impl Service {
    pub(super) fn start(routes:Routes,root:PathBuf)->Option<Self>{
        let (signal,_)=watch::channel(());
        let hub=Arc::new(Hub{state:Mutex::new(State::new(routes.connected())),signal,routes});
        let (tx,rx)=mpsc::channel();
        let runtime=tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
        let worker=hub.clone();
        std::thread::Builder::new().name("bm-events".into()).spawn(move||{
            runtime.block_on(worker.run(root));
            runtime.shutdown_timeout(Duration::from_millis(30));
            let _=tx.send(());
        }).ok()?;
        Some(Self{hub,finished:Mutex::new(rx)})
    }

    pub(super) fn state(&self)->MutexGuard<'_,State>{self.hub.state()}

    pub(super) fn update<R>(&self,change:impl FnOnce(&mut State)->R)->R{
        let result=change(&mut self.hub.state());
        self.hub.signal.send_replace(());
        result
    }

    pub(super) fn connected(&self)->[bool;2]{self.hub.routes.connected()}

    pub(super) fn finish(&self){
        let started=self.update(|state|{
            if state.end.is_some(){return false;}
            state.end=Some(Instant::now()+FLUSH);
            true
        });
        if started && let Ok(wait)=self.finished.lock(){
            let _=wait.recv_timeout(FLUSH+Duration::from_millis(50));
        }
    }
}

impl Drop for Service {
    fn drop(&mut self){self.finish();}
}

#[cfg(test)]
mod tests;
