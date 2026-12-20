//! Optional system narration. This service is only initialized by the TTS button.
//! Page layout, rendering, selection and animation never depend on it.
use objc2::rc::Retained;
use objc2_foundation::NSString;
use objc2_avf_audio::{AVSpeechSynthesizer,AVSpeechBoundary,AVSpeechUtterance,AVSpeechSynthesisVoice};

#[derive(Default)]
pub(crate) struct Speech {
    synth:Option<Retained<AVSpeechSynthesizer>>,
}

impl Speech {
    pub fn start(&mut self,content:&str,rate:i32)->bool {
        let text=content.trim();
        if text.is_empty(){return false;}
        self.stop();
        let text=NSString::from_str(text);
        let language=NSString::from_str("ko-KR");
        // SAFETY: called only on the main GPUI thread. All Foundation objects
        // remain retained for the call and an utterance is never reused.
        unsafe {
            let Some(voice)=AVSpeechSynthesisVoice::voiceWithLanguage(Some(&language)) else {return false;};
            let synth=AVSpeechSynthesizer::new();
            let phrase=AVSpeechUtterance::speechUtteranceWithString(&text);
            phrase.setVoice(Some(&voice));
            phrase.setRate((rate as f32*0.005).clamp(0.25,0.82));
            synth.speakUtterance(&phrase);
            self.synth=Some(synth);
        }
        true
    }

    pub fn toggle(&self) {
        if let Some(s)=&self.synth {
            // SAFETY: same retained synthesizer on its owner thread.
            unsafe {
                if s.isPaused() {s.continueSpeaking();}else{s.pauseSpeakingAtBoundary(AVSpeechBoundary::Immediate);}
            }
        }
    }

    pub fn status(&self)->(bool,bool) {
        // SAFETY: read-only queries on our main-thread object.
        self.synth.as_ref().map_or((false,false),|s|unsafe{(s.isSpeaking(),s.isPaused())})
    }

    pub fn stop(&mut self) {
        if let Some(s)=self.synth.take() {
            // SAFETY: stopped on its creating thread, prior to releasing our last reference.
            unsafe {s.stopSpeakingAtBoundary(AVSpeechBoundary::Immediate);}
        }
    }
}

impl Drop for Speech {
    fn drop(&mut self){self.stop();}
}
