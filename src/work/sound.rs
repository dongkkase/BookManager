use super::*;
use rodio::{Decoder,DeviceSinkBuilder,Player,Source};
use std::io::Cursor;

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
        play(completion(&opts.sound), None, Cue::Completion(after));
    }
}

pub(crate) struct Preview(Arc<AtomicBool>);

impl Drop for Preview {
    fn drop(&mut self){self.0.store(true,Ordering::Release);}
}

pub(crate) fn preview(name:&str)->Preview {
    let token=Arc::new(AtomicBool::new(false));
    play(completion(name), Some(token.clone()), Cue::Completion(None));
    Preview(token)
}

// Both cues are on one timeline. Stop it when the impact is interrupted.
const COMIC_CLICK: &[u8] = include_bytes!("../../assets/comic-click.wav");

pub(super) fn comic_click(started: Instant) -> Preview {
    let token = Arc::new(AtomicBool::new(false));
    play(COMIC_CLICK, Some(token.clone()), Cue::Click(started));
    Preview(token)
}

fn completion(name: &str) -> &'static [u8] {
    SOUNDS.iter().find(|v| v.0 == name).unwrap_or(&SOUNDS[0]).1
}

enum Cue {
    Click(Instant),
    Completion(Option<Instant>),
}

fn play(bytes: &'static [u8], stop: Option<Arc<AtomicBool>>, cue: Cue) {
    let name = if matches!(cue, Cue::Click(_)) { "comic-click" } else { "completion" };
    let _=std::thread::Builder::new().name(name.into()).spawn(move||{
        // A fast job can finish before the button reappears. Only its chime waits.
        if let Cue::Completion(Some(end)) = cue && let Some(wait) = end.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        if let Ok(decoder)=Decoder::try_from(Cursor::new(bytes)) && let Ok(mut device)=DeviceSinkBuilder::open_default_sink() {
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
    fn every_bundled_choice_decodes_without_a_playback_device() {
        for (name,bytes) in SOUNDS {
            let mut audio=Decoder::try_from(Cursor::new(*bytes)).unwrap();
            assert!(audio.any(|s|s.abs()>0.0001),"empty sound {name}");
        }
    }
}
