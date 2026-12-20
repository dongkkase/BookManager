//! Commands accepted only by the isolated desktop test build.
use super::*;
use super::window::{Action,Panel,Sheet};

impl Desk {
    pub(crate) fn audio_check(&mut self,op:&str,cx:&mut Context<Self>) {
        let Some(a)=self.audio.as_ref().filter(|_|self.automated) else {return;};
        let Some(handle)=a.window else {return;};
        let _=handle.update(cx,|panel,w,cx|{
            let cmd=op.trim_start_matches("audio-");
            let number=cmd.split('-').next_back().and_then(|n|n.parse::<usize>().ok()).unwrap_or(0);
            let action=match cmd {
                "list"=>Some(Action::Sheet(Sheet::List)),
                "marks"=>Some(Action::Sheet(Sheet::Bookmarks)),
                "settings"=>Some(Action::Sheet(Sheet::Settings)),
                "info"=>Some(Action::Sheet(Sheet::Info)),
                "end"=>Some(Action::Send(Command::Sleep(Sleep::End))),
                "off"=>Some(Action::Send(Command::Sleep(Sleep::Off))),
                "continuous"=>Some(Action::Send(Command::Continuous)),
                _ if cmd.starts_with("timer-")=>Some(Action::Timer(number as u8)),
                _ if cmd.starts_with("skip-back-")=>Some(Action::Send(Command::Interval(false,number as u8))),
                _ if cmd.starts_with("skip-ahead-")=>Some(Action::Send(Command::Interval(true,number as u8))),
                _ if cmd.starts_with("rate-")=>Some(Action::Send(Command::Rate(number))),
                _ if cmd.starts_with("track-") && number<panel.now.playlist.queue.len()=>Some(Action::Open(number)),
                _ if cmd.starts_with("advance-")=>Some(Action::Send(Command::Advance(number as u32))),
                _ if cmd.starts_with("ms-")=>Some(Action::Send(Command::Seek(number as f64/1000.))),
                _ if cmd.starts_with("jump-")=>panel.now.status.marks.get(number).map(|t|Action::Send(Command::Seek(*t))),
                _ if cmd.starts_with("remove-")=>panel.now.status.marks.get(number).map(|t|Action::Send(Command::Delete(*t))),
                _ if cmd.starts_with("key-")=>panel.shortcut(&cmd[4..],false),
                _=>None,
            };
            if let Some(mode)=action {
                let expected=match mode {
                    Action::Adjacent(delta)=>panel.now.playlist.adjacent(delta).is_some(),
                    Action::Open(i)=>panel.now.playlist.index!=i,
                    Action::Timer(_)|Action::Send(_)=>true,
                    _=>false,
                };
                panel.act(mode,w,cx);
                if expected {return;}
            }
            let op=op.to_owned();
            cx.notify();
            cx.on_next_frame(w,move|s,w,cx|s.after_frame(op,Instant::now(),w,cx));
        });
    }
}

impl Panel {
    fn after_frame(&self,op:String,start:Instant,w:&mut Window,cx:&mut Context<Self>) {
        cx.notify();
        cx.on_next_frame(w,move|s,w,cx|{
            let list=&s.now.playlist;
            let details=&s.now.details;
            if (!list.ready || details.version.is_none()) && start.elapsed()<Duration::from_secs(4) {
                s.after_frame(op,start,w,cx);
                return;
            }
            if let Some(folder)=std::env::var_os("BM_GPUI_PICTURES")
                && op.bytes().all(|b|b.is_ascii_alphanumeric() || b==b'-')
                && op.len()<=64 {
                let target=PathBuf::from(folder).join(format!("{op}.png"));
                if !target.exists() && !target.is_symlink() && let Ok(picture)=w.render_to_image() {
                    let _=picture.save(target);
                }
            }
            let status=&s.now.status;
            println!("BM {}",json!({"stage":op,"tracks":list.queue.len(),"index":list.index,"list":list.ready,
                "bookmarks":status.marks.as_ref(),"position":status.position,"volume":status.prefs.volume,
                "duration":status.duration,"paused":!status.playing,"sheet":s.sheet!=Sheet::None,"codec":details.fields.contains_key("codec"),
                "info":details.version.is_some(),"cover":details.cover.is_some(),"seconds":status.sleep.remaining(Instant::now())}));
        });
    }
}
