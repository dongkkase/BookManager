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
        let bytes=SOUNDS.iter().find(|v|v.0==opts.sound).unwrap_or(&SOUNDS[0]).1;
        let _=std::thread::Builder::new().name("completion".into()).spawn(move||{
            if let Ok(decoder)=Decoder::try_from(Cursor::new(bytes)) && let Ok(mut device)=DeviceSinkBuilder::open_default_sink() {
                device.log_on_drop(false);
                let player=Player::connect_new(device.mixer());
                player.append(decoder);
                player.sleep_until_end();
            }
        });
    }
}
