use super::*;
use rodio::{Decoder,DeviceSinkBuilder,Player,Source};
use std::io::Cursor;
use crate::custom_media::Managed;

macro_rules! sounds {
    ($($file:literal),*)=>{
        pub(crate) const SOUNDS:&[(&str,&[u8])]=&[
            $(($file,include_bytes!(concat!("../../backup/legacy2/src/sounds/",$file)))),*
        ];
    }
}

sounds!("Default.wav","Ara Ara.mp3","complete.wav","Demons slayer Cap.mp3","Infinity Castle Gate opening sound.mp3",
    "Legend of Zelda - Rupee.mp3","MadeInAbyss.mp3","meow-1.mp3","Omae wa mou shindeiru.mp3","Ppyu.mp3","Thank you, Onii chan.wav",
    "Title Card I.mp3","Twinkle Sparkle.mp3","wow.mp3","YOWAI MO!!!.mp3");

impl Desk {
    pub(crate) fn work_sound(&self) {
        let opts=&self.work.rename.opts;
        if !opts.play_sound { return; }
        if self.automated {
            #[cfg(feature = "visual-checks")]
            self.work.completion_cues.set(self.work.completion_cues.get() + 1);
            return;
        }
        let after = self.work.impact.as_ref().and_then(comic_button::Impact::sound_end);
        let builtin = if self.prefs.random_chime() { SOUNDS[0].1 } else { completion(&opts.sound) };
        play(builtin, self.prefs.chime(false), None, Cue::Completion(after));
    }
}

pub(crate) struct Preview(Arc<AtomicBool>);

impl Drop for Preview {
    fn drop(&mut self){self.0.store(true,Ordering::Release);}
}

pub(crate) fn preview(name: &str, custom: Option<Managed>) -> (Preview, async_channel::Receiver<()>) {
    let token = Arc::new(AtomicBool::new(false));
    let (done, finished) = async_channel::bounded(1);
    play(completion(name), custom, Some(token.clone()), Cue::Preview { _done: done });
    (Preview(token), finished)
}

// Both cues are on one timeline. Stop it when the impact is interrupted.
const COMIC_CLICK: &[u8] = include_bytes!("../../assets/comic-click.wav");

pub(super) fn comic_click(started: Instant) -> Preview {
    let token = Arc::new(AtomicBool::new(false));
    play(COMIC_CLICK, None, Some(token.clone()), Cue::Click(started));
    Preview(token)
}

fn completion(name: &str) -> &'static [u8] {
    SOUNDS.iter().find(|v| v.0 == name).unwrap_or(&SOUNDS[0]).1
}

enum Cue {
    Click(Instant),
    Completion(Option<Instant>),
    // Closing the channel resets the row on finish, cancellation or device failure.
    Preview { _done: async_channel::Sender<()> },
}

type Chime = Decoder<Cursor<Cow<'static, [u8]>>>;

fn uploaded(bytes: Vec<u8>) -> Option<Chime> {
    // M4A can store its index after the audio packets. Both import and
    // playback need to seek back to the first packet after reading it.
    Decoder::builder().with_byte_len(bytes.len() as u64).with_seekable(true)
        .with_data(Cursor::new(Cow::Owned(bytes))).build().ok()
}

pub(crate) fn valid_upload(bytes: &[u8]) -> bool {
    uploaded(bytes.to_vec()).is_some_and(|mut decoder| decoder.next().is_some())
}

fn decode(bytes: &'static [u8], custom: Option<Managed>) -> Option<Chime> {
    let fallback = if let Some(file) = custom {
        if let Some(decoder) = file.read().ok().and_then(uploaded) { return Some(decoder); }
        SOUNDS[0].1
    } else { bytes };
    Decoder::try_from(Cursor::new(Cow::Borrowed(fallback))).ok()
}

fn play(bytes: &'static [u8], custom: Option<Managed>, stop: Option<Arc<AtomicBool>>, cue: Cue) {
    let name = if matches!(cue, Cue::Click(_)) { "comic-click" } else { "completion" };
    let _=std::thread::Builder::new().name(name.into()).spawn(move||{
        // A fast job can finish before the button reappears. Only its chime waits.
        if let Cue::Completion(Some(end)) = cue && let Some(wait) = end.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        if stop.as_ref().is_some_and(|s|s.load(Ordering::Acquire)){return;}
        if let Some(decoder)=decode(bytes, custom) && let Ok(mut device)=DeviceSinkBuilder::open_default_sink() {
            device.log_on_drop(false);
            if stop.as_ref().is_some_and(|s|s.load(Ordering::Acquire)){return;}
            let player=Player::connect_new(device.mixer());
            // Opening the default device can take part of the initial silence.
            if let Cue::Click(start) = cue {
                player.append(decoder.skip_duration(start.elapsed()));
            } else {
                player.append(decoder);
            }
            if let Some(stop)=stop {
                while !player.empty() && !stop.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(30));
                }
                player.stop();
            } else {player.sleep_until_end();}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{COMIC_CLICK, Decoder, Cursor, SOUNDS, Source};

    #[test]
    fn comic_cues_match_the_split_and_reveal_with_a_quiet_hold() {
        let decoder = Decoder::try_from(Cursor::new(COMIC_CLICK)).unwrap();
        assert_eq!(decoder.channels().get(), 1);
        let rate = decoder.sample_rate().get() as usize;
        let samples: Vec<_> = decoder.collect();
        assert_eq!(samples.len(), rate * super::super::comic_button::CLICK_MS as usize / 1000);
        let peak = |a, b| samples[rate * a / 1000..rate * b / 1000].iter()
            .map(|s| s.abs()).fold(0., f32::max);
        assert!(peak(70, 160) > 0.08);
        assert!(peak(380, 485) < 0.01);
        assert!(peak(530, 650) > 0.08);
    }

    #[test]
    fn custom_chimes_decode_the_managed_copy_and_fall_back_if_missing_or_damaged() {
        use crate::custom_media::{Kind, Upload};
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("알림.wav");
        std::fs::write(&original, COMIC_CLICK).unwrap();
        let file = Upload::prepare(Kind::Sound, dir.path(), &original, || true).unwrap();
        std::fs::remove_file(&original).unwrap();
        let samples = |source| super::decode(SOUNDS[1].1, source).unwrap().take(8192).collect::<Vec<_>>();
        let expected = |data| Decoder::try_from(Cursor::new(data)).unwrap().take(8192).collect::<Vec<_>>();
        assert_eq!(samples(Some(file.file.clone())), expected(COMIC_CLICK));
        assert_eq!(samples(None), expected(SOUNDS[1].1));
        let stored = dir.path().join("notification-sounds").join(&file.item.id);
        std::fs::write(&stored, b"not an audio file").unwrap();
        assert_eq!(samples(Some(file.file.clone())), expected(SOUNDS[0].1));
        std::fs::remove_file(stored).unwrap();
        assert_eq!(samples(Some(file.file.clone())), expected(SOUNDS[0].1));
    }

    #[test]
    fn uploaded_m4a_can_seek_back_after_a_trailing_index() {
        // 310 ms of silence, mono AAC at 44.1 kHz without fast-start.
        let data = include_bytes!("../../tests/fixtures/silent-tail-index.m4a");
        let atom = |name: &[u8]| data.windows(4).position(|v| v == name).unwrap();
        assert!(atom(b"mdat") < atom(b"moov"));
        assert!(super::valid_upload(data));
        let stream = super::uploaded(data.to_vec()).unwrap();
        assert_eq!(stream.sample_rate().get(), 44100);
        assert!(stream.count() >= 13000);
    }

    #[test]
    fn every_bundled_choice_decodes_without_a_playback_device() {
        for (name,bytes) in SOUNDS {
            let mut audio=Decoder::try_from(Cursor::new(*bytes)).unwrap();
            assert!(audio.any(|s|s.abs()>0.0001),"empty sound {name}");
        }
    }
}
