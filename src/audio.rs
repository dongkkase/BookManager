//! Audio is decoded on demand. Opening an audiobook never acquires the sound device.
use super::*;
pub(crate) mod cues;
pub(crate) mod embedded;
use anyhow::{Context as _, Result, ensure};
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};
use serde_json::{Value, json};
use std::{fs::File, io::BufReader, path::Path, thread};
use unicode_normalization::UnicodeNormalization;

const SPEEDS: [f32; 7] = [1., 1.1, 1.25, 1.5, 1.75, 2., 0.8];
type Stream = Decoder<BufReader<File>>;

pub fn supports(path: &Path) -> bool {
    matches!(path.extension().unwrap_or_default().to_string_lossy().to_lowercase().as_str(),
        "mp3" | "m4a" | "m4b" | "wav" | "wave" | "flac" | "ogg" | "oga" | "aif" | "aiff")
}

pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.) as u64;
    if s < 3600 { format!("{}:{:02}", s / 60, s % 60) }
    else { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) }
}

#[derive(Clone, Copy)]
struct Status {
    position: f64,
    duration: f64,
    playing: bool,
    finished: bool,
    speed: usize,
    volume: u8,
    bookmark: Option<f64>,
}

impl Status {
    fn json(self) -> Value {
        json!({
            "durationSeconds": self.duration, "positionSeconds": self.position,
            "speed": self.speed, "volume": self.volume, "bookmark": self.bookmark,
            "completed": self.finished, "updatedAt": chrono::Local::now().timestamp_millis()
        })
    }

    fn probe(self, stage: &str) {
        println!("BM {}", json!({"stage":stage, "paused":!self.playing, "duration":self.duration,
            "position":self.position, "bookmark":self.bookmark.is_some()}));
    }
}

#[derive(Clone, Copy)]
enum Command {
    Toggle,
    Seek(f64),
    Rate,
    Volume(i32),
    Mark,
    Stop,
}

pub struct Prepared {
    key: String,
    path: PathBuf,
    queue: Vec<PathBuf>,
    status: Status,
    decoder: Stream,
    progress: Option<shared::Progress>,
}

fn stream(path: &Path, seconds: f64) -> Result<Stream> {
    let file = leaf::book_file::open(path).context("오디오 파일을 찾을 수 없습니다.")?;
    ensure!(file.metadata()?.is_file(), "오디오 파일을 선택해 주세요.");
    let mut source = Decoder::try_from(file).context("지원하지 않거나 손상된 오디오입니다.")?;
    if seconds > 0. {
        source.try_seek(Duration::try_from_secs_f64(seconds)?).context("이 파일은 해당 위치로 이동할 수 없습니다.")?;
    }
    Ok(source)
}

pub fn prepare(path: PathBuf, mut queue: Vec<PathBuf>, snapshot: Option<PathBuf>,
    shared: Option<shared::Shared>) -> Result<Prepared> {
    let key = path.to_string_lossy().nfd().collect::<String>();
    let mut decoder = stream(&path, 0.)?;
    let mut previous = match reader::storage::audio_resume(&key)? {
        Some(state) => state,
        None => match snapshot {
            Some(root) => snapshot::Snapshot::reading_state(&root, &path)?.unwrap_or_default(),
            None => Value::Null,
        },
    };
    let mut progress = None;
    if let Some(link) = shared
        && let Some((record, state)) = shared::Progress::begin(&link, &path)? {
        for name in ["positionSeconds", "durationSeconds", "completed"] {
            previous[name] = state[name].clone();
        }
        progress = Some(record);
    }
    let duration = decoder.total_duration().map(|d| d.as_secs_f64()).unwrap_or_else(||
        previous["durationSeconds"].as_f64().unwrap_or_default().max(0.));
    let mut position = previous["positionSeconds"].as_f64().unwrap_or_default().max(0.);
    if previous["completed"] == true || (duration > 0. && position >= duration) { position = 0.; }
    if position > 0. {
        decoder.try_seek(Duration::try_from_secs_f64(position)?).context("이어들을 위치를 찾을 수 없습니다.")?;
    }
    let status = Status {
        duration, position, playing: false, finished: false,
        speed: (previous["speed"].as_u64().unwrap_or(0) as usize).min(SPEEDS.len() - 1),
        volume: previous["volume"].as_u64().unwrap_or(75).min(100) as u8,
        bookmark: previous["bookmark"].as_f64().filter(|&v| v >= 0. && (duration == 0. || v < duration)),
    };
    queue.retain(|p| supports(p) && p.parent() == path.parent());
    queue.push(path.clone());
    queue.sort_by(|a, b| leaf::comic::natural(&a.to_string_lossy(), &b.to_string_lossy()).then(a.cmp(b)));
    queue.dedup();
    Ok(Prepared { key, path, queue, status, decoder, progress })
}

struct Transport {
    path: PathBuf,
    key: String,
    status: Status,
    decoder: Option<Stream>,
    progress: Option<shared::Progress>,
    player: Option<Player>,
    output: Option<MixerDeviceSink>,
    origin: f64,
    elapsed: f64,
    tick: Instant,
    changed: bool,
}

impl Transport {
    fn update(&mut self) {
        let delta = self.tick.elapsed().as_secs_f64();
        self.tick = Instant::now();
        if let Some(player) = &self.player && self.status.playing {
            self.elapsed += delta.min(1.);
            self.status.position = self.origin + player.get_pos().as_secs_f64() * f64::from(SPEEDS[self.status.speed]);
            if self.status.duration > 0. {
                self.status.position = self.status.position.min(self.status.duration);
            }
            if player.empty() {
                self.status.playing = false;
                self.status.finished = true;
                self.player = None;
                self.output = None;
            }
            self.changed = true;
        }
    }

    fn start(&mut self) -> Result<()> {
        if self.status.finished { self.seek(0.)?; }
        if let Some(player) = &self.player {
            player.play();
        } else {
            if self.output.is_none() {
                let mut out = DeviceSinkBuilder::open_default_sink().context("사용 가능한 오디오 출력 장치가 없습니다.")?;
                out.log_on_drop(false);
                self.output = Some(out);
            }
            let player = Player::connect_new(self.output.as_ref().unwrap().mixer());
            player.set_volume(f32::from(self.status.volume) / 100.);
            player.set_speed(SPEEDS[self.status.speed]);
            self.origin = self.status.position;
            player.append(self.decoder.take().context("오디오 파일을 다시 여세요.")?);
            self.player = Some(player);
        }
        self.status.playing = true;
        self.tick = Instant::now();
        Ok(())
    }

    fn seek(&mut self, position: f64) -> Result<()> {
        let end = if self.status.duration > 0. { (self.status.duration - 0.05).max(0.) } else { f64::MAX };
        let pos = position.clamp(0., end);
        // Decode and validate the new position before replacing the active stream.
        let next = stream(&self.path, pos)?;
        let was_playing = self.status.playing;
        if let Some(player) = self.player.take() { player.stop(); }
        self.decoder = Some(next);
        self.status.finished = false;
        self.status.playing = false;
        self.status.position = pos;
        if was_playing { self.start()?; }
        Ok(())
    }

    fn command(&mut self, command: Command) -> Result<()> {
        match command {
            Command::Toggle if self.status.playing => {
                if let Some(player) = &self.player { player.pause(); }
                self.status.playing = false;
            }
            Command::Toggle => self.start()?,
            Command::Seek(seconds) => self.seek(seconds)?,
            Command::Volume(delta) => {
                self.status.volume = (i32::from(self.status.volume) + delta).clamp(0, 100) as u8;
                if let Some(p) = &self.player { p.set_volume(f32::from(self.status.volume) / 100.); }
            }
            Command::Rate => {
                let old = self.status.speed;
                self.status.speed = (old + 1) % SPEEDS.len();
                if self.player.is_some() && let Err(e) = self.seek(self.status.position) {
                    self.status.speed = old;
                    return Err(e);
                }
            }
            Command::Mark => {
                self.status.bookmark = if self.status.bookmark.is_some() { None } else { Some(self.status.position) };
            }
            Command::Stop => return Ok(()),
        }
        self.changed = true;
        Ok(())
    }

    fn save(&mut self) -> Result<()> {
        if self.changed {
            reader::storage::audio_save(&self.key, &self.status.json(), self.elapsed, self.progress.as_mut())?;
            self.changed = false;
            self.elapsed = 0.;
        }
        Ok(())
    }

    fn run(mut self, commands: Receiver<Command>, events: async_channel::Sender<(Status, Option<String>)>) {
        loop {
            let received = if self.status.playing {
                commands.recv_timeout(Duration::from_millis(350))
            } else {
                commands.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            self.update();
            let error = match received {
                Ok(Command::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(command) => self.command(command).and_then(|_| self.save()).err(),
                Err(RecvTimeoutError::Timeout) if !self.status.playing || self.elapsed >= 10. => self.save().err(),
                Err(RecvTimeoutError::Timeout) => None,
            };
            if events.try_send((self.status, error.map(|e| e.to_string()))).is_err() && events.is_closed() { break; }
        }
        if let Some(p) = self.player.take() { p.stop(); }
        let _ = self.save();
    }
}

pub struct Audio {
    id: u64,
    queue: Vec<PathBuf>,
    index: usize,
    title: String,
    status: Status,
    commands: Sender<Command>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Audio {
    pub fn path(&self) -> &Path { &self.queue[self.index] }
}

impl Drop for Audio {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(worker) = self.worker.take() { let _ = worker.join(); }
    }
}

impl Desk {
    pub fn start_audio(&mut self, prepared: Prepared, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let Prepared { key, path, queue, status, decoder, progress } = prepared;
        let index = queue.iter().position(|p| *p == path).unwrap();
        let title = path.file_name().unwrap_or_default().to_string_lossy().nfc().collect();
        let transport = Transport { path, key, status, progress, decoder: Some(decoder), player: None, output: None,
            origin: status.position, elapsed: 0., tick: Instant::now(), changed: false };
        let (commands, rx) = crossbeam_channel::bounded(32);
        let (tx, events) = async_channel::bounded(16);
        let worker = thread::Builder::new().name("audio-book".into()).spawn(move || transport.run(rx, tx))?;
        let id = self.open_request;
        self.audio = Some(Audio { id, queue, index, title, status, commands, worker: Some(worker) });
        if self.automated { status.probe("audio"); }
        cx.spawn_in(w, async move |desk, cx| {
            while let Ok((status, error)) = events.recv().await {
                let keep = desk.update(cx, |s, cx| {
                    let Some(audio) = s.audio.as_mut().filter(|a| a.id == id) else { return false };
                    audio.status = status;
                    if let Some(err) = error {
                        if s.automated { println!("BM {{\"stage\":\"failed\",\"step\":\"audio\"}}"); }
                        s.message(err, cx);
                    } else if s.automated {
                        status.probe("audio-seek");
                    }
                    cx.notify();
                    true
                });
                if !matches!(keep, Ok(true)) { break; }
            }
        }).detach();
        Ok(())
    }

    pub fn stop_audio(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.audio = None;
        if reader::storage::refresh(&mut self.lib).is_err() { self.message("오디오 기록을 불러오지 못했습니다.", cx); }
        if matches!(self.browser.route, Route::Reading | Route::Recent | Route::Finished) { self.refresh(w, cx); }
        cx.notify();
    }

    pub fn audio_probe_seek(&self) {
        if let Some(a) = &self.audio {
            let _ = a.commands.try_send(Command::Seek((a.status.duration / 2.).min(23.)));
        } else {
            println!("BM {{\"stage\":\"failed\",\"step\":\"audio\"}}");
        }
    }

    fn adjacent_audio(&mut self, delta: isize, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(a) = &self.audio && let Some(i) = a.index.checked_add_signed(delta)
            && let Some(path) = a.queue.get(i) {
            self.open_file(path.clone(), a.queue.clone(), w, cx);
        }
    }

    pub fn audio_bar(&self, cx: &Context<Self>) -> Div {
        let a = self.audio.as_ref().unwrap();
        let s = a.status;
        let c = self.c;
        let action = |node: Div, id: &'static str, command: Command| {
            let tx = a.commands.clone();
            button(node, id, c, cx, move |_, _, _| { let _ = tx.try_send(command); })
        };
        let title_width = (self.width * 0.23).clamp(140., 360.);
        let mut bar = row().w_full().h(px(64.)).flex_none().gap(px(6.)).px(px(18.))
            .border_t_1().border_color(rgb(c.line)).bg(rgb(c.panel))
            .child(icon("Headphones", 18., c.accent))
            .child(col().w(px(title_width)).flex_none().gap(px(2.))
                .child(line(a.title.clone(), 13., 660., c.ink))
                .child(line(format!("{}  /  {}", clock(s.position), clock(s.duration)), 11., 530., c.muted)));
        if a.index > 0 {
            bar = bar.child(button(square("previous_page", c), "audio-prev", c, cx, |d, w, cx| d.adjacent_audio(-1, w, cx)));
        }
        bar = bar.child(action(chip("RotateCcw", "15초", c), "rewind", Command::Seek(s.position - 15.)))
            .child(action(square(if s.playing { "Pause" } else { "Play" }, c).bg(rgb(c.tint)), "audio-play", Command::Toggle))
            .child(action(chip("RotateCw", "15초", c), "forward", Command::Seek(s.position + 15.)));
        if a.index + 1 < a.queue.len() {
            bar = bar.child(button(square("next_page", c), "audio-next", c, cx, |d, w, cx| d.adjacent_audio(1, w, cx)));
        }
        let progress = (s.position / s.duration.max(1.)).clamp(0., 1.) as f32;
        let commands = a.commands.clone();
        let area = std::rc::Rc::new(std::cell::Cell::new(None));
        let measured = area.clone();
        let track = row().on_children_prepainted(move |children, _, _| measured.set(children.first().copied()))
            .id("audio-track").flex_1().min_w(px(35.)).h(px(28.)).px(px(4.)).cursor_pointer()
            .child(row().w_full().h(px(6.)).rounded(px(3.)).bg(rgb(c.line))
                .child(div().w(relative(progress)).h_full().rounded(px(3.)).bg(rgb(c.accent))))
            .on_click(move |event, _, _| {
                let Some(bounds) = area.get() else { return };
                let ratio = f32::from(event.position().x - bounds.origin.x) / f32::from(bounds.size.width).max(1.);
                if s.duration > 0. { let _ = commands.try_send(Command::Seek(s.duration * f64::from(ratio.clamp(0., 1.)))); }
            });
        bar = bar.child(track)
            .child(action(center().w(px(43.)).h(px(30.)).child(label(format!("{}×", SPEEDS[s.speed]), 12., 630., c.ink)),
                "audio-rate", Command::Rate))
            .child(action(square(if s.bookmark.is_some() { "BookmarkFill" } else { "Bookmark" }, c), "audio-mark", Command::Mark));
        if let Some(seconds) = s.bookmark {
            bar = bar.child(action(center().h(px(30.)).child(label(clock(seconds), 11., 580., c.accent)),
                "audio-return", Command::Seek(seconds)));
        }
        if self.width > 920. {
            bar = bar.child(action(square("Minus", c), "vol-down", Command::Volume(-5)))
                .child(label(format!("{}%", s.volume), 11., 520., c.muted))
                .child(action(square("Plus", c), "vol-up", Command::Volume(5)));
        }
        bar.child(button(square("X", c), "audio-close", c, cx, Self::stop_audio))
    }
}

#[cfg(test)]
mod tests {
    use super::{File, Source, clock, stream};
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
