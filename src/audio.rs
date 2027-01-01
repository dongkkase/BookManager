//! Audio is decoded on demand. Opening an audiobook never acquires the sound device.
use super::*;
pub(crate) mod cues;
pub(crate) mod embedded;
use anyhow::{Context as _, Result, ensure};
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};
use serde_json::{Value, json};
use std::{fs::File, path::Path, thread};
use unicode_normalization::UnicodeNormalization;

pub(crate) mod state;
mod transport;
mod track;
pub(crate) use track::codec;
mod window;
mod artwork;
mod controls;
mod mini;
#[cfg(feature="visual-checks")]
mod probe;

use state::{SKIPS,SPEEDS,Sleep,Status};
use transport::{Command,Transport};
use std::sync::Arc;

use leaf::audiobook::{Stream,open as stream};

pub(crate) const EXTENSIONS:&[&str]=&[
    "3gp","aac","aif","aiff","amr","caf","flac","m4a","m4b","mp3","oga","ogg","opus","wav","wave","webm",
];

pub fn supports(path: &Path) -> bool {
    EXTENSIONS.contains(&crate::publication::extension(path).as_str())
}

pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.) as u64;
    if s < 3600 { format!("{}:{:02}", s / 60, s % 60) }
    else { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) }
}

pub struct Prepared {
    key: String,
    path: PathBuf,
    queue: Vec<PathBuf>,
    status: Status,
    decoder: Stream,
    lock: File,
    progress: Option<shared::Progress>,
}

pub fn prepare(path: PathBuf, mut queue: Vec<PathBuf>, snapshot: Option<PathBuf>,
    shared: Option<shared::Shared>) -> Result<Prepared> {
    let key = path.to_string_lossy().nfd().collect::<String>();
    let mut decoder = stream(&path, 0.)?;
    let (lock,mut saved)=reader::storage::audio_resume(&key)?;
    let mut progress=None;
    let mut remote=None;
    if let Some(link)=shared {
        if let Some((record,state))=shared::Progress::begin(&link,&path)? {
            if record.no_record() {
                if saved.imported.is_object() {remote=Some(saved.imported.clone());}
                else {remote=Some(Value::Null);}
            } else {remote=Some(state);}
            progress=Some(record);
        }
    } else if let Some(root)=snapshot && saved.local.is_null() {
        saved.local=snapshot::Snapshot::reading_state(&root,&path)?.unwrap_or_default();
    }
    let status=Status::restore(saved,remote.as_ref(),decoder.total_duration().map(|d|d.as_secs_f64()));
    if status.position>0. && !status.finished {
        decoder.try_seek(Duration::try_from_secs_f64(status.position)?).context("이어들을 위치를 찾을 수 없습니다.")?;
    }
    queue.retain(|p| supports(p) && p.parent() == path.parent());
    queue.push(path.clone());
    queue.sort_by(|a, b| leaf::comic::natural(&a.to_string_lossy(), &b.to_string_lossy()).then(a.cmp(b)));
    queue.dedup();
    Ok(Prepared { key, path, queue, status, decoder, progress, lock })
}

#[derive(Clone)]
struct Playlist {
    queue:Arc<Vec<PathBuf>>,
    index:usize,
    ready:bool,
    failed:bool,
}

impl Playlist {
    fn new(queue:Vec<PathBuf>,path:&Path,ready:bool)->Self {
        let index=queue.iter().position(|p|p==path).expect("the current track is always in the queue");
        Self{queue:Arc::new(queue),index,ready,failed:false}
    }
    fn path(&self)->&Path {&self.queue[self.index]}
    fn adjacent(&self,delta:isize)->Option<usize> {
        self.index.checked_add_signed(delta).filter(|i|*i<self.queue.len())
    }
}

#[derive(Clone)]
struct Now {
    id:u64,
    playlist:Playlist,
    details:Arc<track::Details>,
    reading_details: bool,
    status:Status,
    commands:Sender<Command>,
    busy:bool,
    error:Option<String>,
}

pub struct Audio {
    now:Now,
    next:Option<(PathBuf,bool)>,
    pending_end:bool,
    worker:Option<thread::JoinHandle<Result<()>>>,
    window:Option<WindowHandle<window::Panel>>,
    mini:bool,
}

impl Audio {
    pub fn path(&self)->&Path {self.now.playlist.path()}
    pub(crate) fn loading(&self)->bool {self.now.busy || (!self.mini && self.window.is_none())}

    fn stop(&mut self)->Result<()> {
        if let Some(worker)=self.worker.take() {
            let _=self.now.commands.send(Command::Stop);
            worker.join().map_err(|_|anyhow::anyhow!("재생 작업이 예기치 않게 끝났습니다."))??;
        }
        Ok(())
    }

    fn refresh(&self,c:Colors,cx:&mut App) {
        if let Some(handle)=self.window {
            let _=handle.update(cx,|player,w,cx|player.sync(self.now.clone(),c,w,cx));
        }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {let _=self.stop();}
}

impl Desk {
    pub(crate) fn mini_visible(&self) -> bool {
        self.audio.as_ref().is_some_and(|a| a.mini)
    }

    pub(crate) fn transfer_audio(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(audio) = &mut self.audio {
            audio.mini = true;
            self.close_audio_window(cx);
            if !self.automated { w.activate_window(); cx.activate(true); }
            cx.notify();
        }
    }

    pub(crate) fn finish_audio(&mut self,cx:&mut App)->Result<()>{
        self.close_audio_window(cx);
        if let Some(mut player)=self.audio.take(){player.stop()?;}
        Ok(())
    }

    pub fn start_audio(&mut self,mut prepared:Prepared,w:&mut Window,cx:&mut Context<Self>)->Result<()> {
        static NEXT:std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(1);
        let id=NEXT.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
        let path=prepared.path.clone();
        let mut play=false;
        let mut mini=false;
        let mut window=None;
        if let Some(old)=&mut self.audio {
            prepared.status.sleep=old.now.status.sleep;
            prepared.status.muted=old.now.status.muted;
            play=old.next.as_ref().is_some_and(|(_,play)|*play);
            mini=old.mini && play;
            if prepared.status.expired(Instant::now()) {play=false;}
            old.stop()?;
            window=old.window;
        }
        let playlist=Playlist::new(std::mem::take(&mut prepared.queue),&path,false);
        let (commands,rx)=crossbeam_channel::bounded(64);
        let (tx,events)=async_channel::unbounded();
        let now=Now{id,playlist,details:Arc::new(track::Details::fallback(&path)),status:prepared.status.clone(),
            commands,busy:false,reading_details:true,error:None};
        let transport=Transport::new(prepared,self.automated);
        let worker=thread::Builder::new().name("audio-book".into()).spawn(move ||transport.run(rx,tx))?;
        let audio=Audio{now,next:None,pending_end:false,worker:Some(worker),window,mini};
        if play {let _=audio.now.commands.try_send(Command::Toggle);}
        self.audio=Some(audio);
        if mini {
            if self.automated { self.audio.as_ref().unwrap().now.status.probe("audio"); }
        } else if play && window.is_some() {
            self.audio.as_ref().unwrap().refresh(self.c,cx);
        } else {self.show_audio_window(w,cx)?;}
        self.watch_track(id,path,w,cx);
        cx.spawn_in(w,async move |desk,cx|{
            while let Ok(event)=events.recv().await {
                let keep=desk.update_in(cx,|s,w,cx|s.receive_audio(id,event,w,cx));
                if !matches!(keep,Ok(true)) {break;}
            }
        }).detach();
        cx.notify();
        Ok(())
    }

    fn receive_audio(&mut self,id:u64,event:transport::Event,w:&mut Window,cx:&mut Context<Self>)->bool {
        let Some(a)=self.audio.as_mut().filter(|a|a.now.id==id) else {return false;};
        if matches!(a.now.status.sleep,Sleep::Timer(..)) && event.status.sleep==Sleep::Off
            && let Some((_,play))=&mut a.next {
            *play=false;
        }
        a.now.status=event.status;
        if event.error.is_some() || event.response {a.now.error=event.error.clone();}
        let mut load=None;
        let mut advance=false;
        if let Some(err)=event.error {
            a.now.busy=false;
            a.next=None;
            if self.automated {println!("BM {{\"stage\":\"failed\",\"step\":\"audio\"}}");}
            a.refresh(self.c,cx);
            self.message(err,cx);
        } else {
            if event.paused && let Some((path,_))=&a.next {
                load=Some((path.clone(),a.now.playlist.queue.clone()));
            } else if event.advance && !a.now.busy {
                if a.now.playlist.ready {
                    advance=a.now.playlist.adjacent(1).is_some();
                    if self.automated && !advance {a.now.status.probe("audio-seek");}
                }else{a.pending_end=true;}
            } else if event.response {
                a.pending_end=false;
                if self.automated {a.now.status.probe("audio-seek");}
            }
            a.refresh(self.c,cx);
        }
        if let Some((path,queue))=load {
            let snapshot=self.lib.snapshot.as_ref().map(|s|s.root.clone());
            let shared=self.lib.shared.clone();
            let task=cx.background_spawn(async move {prepare(path,queue.as_ref().clone(),snapshot,shared)});
            cx.spawn_in(w,async move |weak,cx|{
                let result=task.await;
                let _=weak.update_in(cx,|desk,w,cx|{
                    if !desk.audio.as_ref().is_some_and(|a|a.now.id==id && a.now.busy) {return;}
                    if let Err(err)=result.and_then(|p|desk.start_audio(p,w,cx)) {
                        if let Some(a)=&mut desk.audio {
                            a.now.busy=false;
                            a.next=None;
                            a.now.error=Some(err.to_string());
                            a.refresh(desk.c,cx);
                        }
                        if desk.automated {println!("BM {{\"stage\":\"failed\",\"step\":\"track\"}}");}
                        desk.message(err.to_string(),cx);
                    }
                    cx.notify();
                });
            }).detach();
        } else if advance {self.next_audio(1,true,cx);}
        cx.notify();
        true
    }

    fn watch_track(&mut self,id:u64,path:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        let current=path.clone();
        let files=cx.background_spawn(async move {track::directory(&current)});
        cx.spawn_in(w,async move |desk,cx|{
            let files=files.await;
            let _=desk.update(cx,|s,cx|{
                let Some(a)=s.audio.as_mut().filter(|a|a.now.id==id) else {return;};
                match files {
                    Ok(queue)=>a.now.playlist=Playlist::new(queue,a.path(),true),
                    Err(_)=>{
                        a.now.playlist.ready=true;
                        a.now.playlist.failed=true;
                    }
                }
                a.refresh(s.c,cx);
                if std::mem::take(&mut a.pending_end) && !a.now.busy {s.next_audio(1,true,cx);}
                cx.notify();
            });
        }).detach();
        cx.spawn_in(w,async move |desk,cx|{
            let mut previous=None;
            loop {
                let current=path.clone();
                let last=previous.take();
                let task=cx.background_executor().spawn(async move {
                    let changed=leaf::book_file::locate(&current).ok()
                        .and_then(|(file,_)|import::identity(&file).ok().flatten());
                    if last.is_some() && changed==last {return None;}
                    track::Details::read(&current).ok()
                });
                let details=task.await;
                let keep=desk.update(cx,|s,cx|{
                    let Some(a)=s.audio.as_mut().filter(|a|a.now.id==id) else {return false;};
                    // The first read releases the opening screen even if the
                    // metadata is unavailable. Queue enumeration is independent.
                    let first = std::mem::take(&mut a.now.reading_details);
                    if first || details.is_some() {
                        if let Some(info) = details { a.now.details = Arc::new(info); }
                        a.refresh(s.c,cx);
                        cx.notify();
                    }
                    previous=a.now.details.version.clone();
                    true
                });
                if !matches!(keep,Ok(true)) {break;}
                cx.background_executor().timer(Duration::from_secs(3)).await;
            }
        }).detach();
    }

    pub(crate) fn select_track(&mut self,path:PathBuf,play:bool,cx:&mut Context<Self>) {
        let Some(a)=&mut self.audio else {return;};
        if a.now.busy {return;}
        if path==a.path() || snapshot::key(&path)==snapshot::key(a.path()) {
            if let Some(handle)=a.window {let _=handle.update(cx,|_,w,_|w.activate_window());}
            if self.automated {a.now.status.probe("audio");}
            return;
        }
        if a.now.commands.try_send(Command::Pause).is_err() {
            self.message("재생 작업을 마친 뒤 다시 시도하세요.",cx);
            return;
        }
        a.next=Some((path,play));
        a.now.busy=true;
        a.now.error=None;
        a.refresh(self.c,cx);
        cx.notify();
    }

    fn next_audio(&mut self,delta:isize,play:bool,cx:&mut Context<Self>) {
        if let Some(a)=&self.audio && let Some(i)=a.now.playlist.adjacent(delta) {
            self.select_track(a.now.playlist.queue[i].clone(),play,cx);
        }
    }

    pub fn stop_audio(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if let Some(mut a)=self.audio.take() {
            if let Some(handle)=a.window.take() {let _=handle.update(cx,|_,w,_|w.remove_window());}
            if let Err(err)=a.stop() {self.message(err.to_string(),cx);}
        }
        if reader::storage::refresh(&mut self.lib).is_err() {self.message("오디오 기록을 불러오지 못했습니다.",cx);}
        if matches!(self.browser.route,Route::Reading|Route::Recent|Route::Finished) {self.refresh(w,cx);}
        cx.notify();
    }

    pub fn audio_probe_seek(&self) {
        if let Some(a)=&self.audio {
            let _=a.now.commands.try_send(Command::Seek((a.now.status.duration/2.).min(23.)));
        } else {println!("BM {{\"stage\":\"failed\",\"step\":\"audio\"}}");}
    }
}

#[cfg(test)]
mod tests {
    use super::{File, clock, stream};
    use std::io::Write;

    #[test]
    fn seek_wav_without_output_device() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.wav");
        let mut file = File::create(&path).unwrap();
        file.write_all(b"RIFF").unwrap();
        file.write_all(&32036u32.to_le_bytes()).unwrap();
        file.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x01\0").unwrap();
        file.write_all(&8000u32.to_le_bytes()).unwrap();
        file.write_all(&16000u32.to_le_bytes()).unwrap();
        file.write_all(b"\x02\0\x10\0data").unwrap();
        file.write_all(&32000u32.to_le_bytes()).unwrap();
        file.write_all(&[0u8; 32000]).unwrap();
        let mut decoder = stream(&path, 1.).unwrap();
        assert_eq!(decoder.total_duration().unwrap().as_secs(), 2);
        assert_eq!(decoder.next(), Some(0.));
        assert_eq!(clock(3601.), "1:00:01");
        assert_eq!(clock(65.1), "1:05");
    }
}
