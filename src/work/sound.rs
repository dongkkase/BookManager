use super::*;
use rodio::{Decoder,DeviceSinkBuilder,Player};
use std::io::Cursor;

macro_rules! sounds {
    ($($file:literal),*)=>{
        pub(crate) const SOUNDS:&[(&str,&[u8])]=&[
            $(($file,include_bytes!(concat!("../../backup/legacy2/src/sounds/",$file)))),*
        ];
    }
}

sounds!("Default.wav","complete.wav","Ara Ara.mp3","Demons slayer Cap.mp3","Infinity Castle Gate opening sound.mp3",
    "Legend of Zelda - Rupee.mp3","MadeInAbyss.mp3","Omae wa mou shindeiru.mp3","Ppyu.mp3","Thank you, Onii chan.wav",
    "Title Card I.mp3","Twinkle Sparkle.mp3","YOWAI MO!!!.mp3","meow-1.mp3","wow.mp3");

impl Desk {
    pub(crate) fn work_sound(&self) {
        let opts=&self.work.rename.opts;
        if self.automated || !opts.play_sound {return;}
        play(&opts.sound,None);
    }
}

pub(crate) struct Preview(Arc<AtomicBool>);

impl Drop for Preview {
    fn drop(&mut self){self.0.store(true,Ordering::Release);}
}

pub(crate) fn preview(name:&str)->Preview {
    let token=Arc::new(AtomicBool::new(false));
    play(name,Some(token.clone()));
    Preview(token)
}

fn play(name:&str,stop:Option<Arc<AtomicBool>>){
    let bytes=SOUNDS.iter().find(|v|v.0==name).unwrap_or(&SOUNDS[0]).1;
    let _=std::thread::Builder::new().name("completion".into()).spawn(move||{
        if let Ok(decoder)=Decoder::try_from(Cursor::new(bytes)) && let Ok(mut device)=DeviceSinkBuilder::open_default_sink() {
            device.log_on_drop(false);
            if stop.as_ref().is_some_and(|s|s.load(Ordering::Acquire)){return;}
            let player=Player::connect_new(device.mixer());
            player.append(decoder);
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
    use super::{Decoder,Cursor,SOUNDS};

    #[test]
    fn every_bundled_choice_decodes_without_a_playback_device() {
        for (name,bytes) in SOUNDS {
            let mut audio=Decoder::try_from(Cursor::new(*bytes)).unwrap();
            assert!(audio.any(|s|s.abs()>0.0001),"empty sound {name}");
        }
    }
}
