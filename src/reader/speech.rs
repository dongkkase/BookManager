//! Optional system narration. This service is only initialized by the TTS button.
//! Page layout, rendering, selection and animation never depend on it.
use objc2::rc::Retained;
use objc2_foundation::NSString;
use objc2_avf_audio::{AVSpeechSynthesizer,AVSpeechBoundary,AVSpeechUtterance,AVSpeechSynthesisVoice};

#[derive(Default)]
pub(crate) struct Speech {
    synth:Option<Retained<AVSpeechSynthesizer>>,
}

pub(crate) fn voices()->Vec<crate::narration::options::Voice> {
    // SAFETY: The array and its voices stay retained while their metadata
    // is copied into owned strings on the GPUI thread.
    unsafe {
        let values=AVSpeechSynthesisVoice::speechVoices();
        (0..values.count()).map(|i|{
            let v=values.objectAtIndex(i);
            crate::narration::options::Voice{id:v.identifier().to_string(),lang:v.language().to_string(),name:v.name().to_string()}
        }).collect()
    }
}

impl Speech {
    pub fn start(&mut self,content:&str,rate:i32,id:&str)->bool {
        let text=content.trim();
        if text.is_empty(){return false;}
        self.stop();
        let lang=leaf::neural::language(text,"ko");
        let language=NSString::from_str(match lang {"ja"=>"ja-JP","en"=>"en-US",_=>"ko-KR"});
        let text=NSString::from_str(text);
        // SAFETY: called only on the main GPUI thread. All Foundation objects
        // remain retained for the call and an utterance is never reused.
        unsafe {
            let voice=if id.is_empty() {AVSpeechSynthesisVoice::voiceWithLanguage(Some(&language))}
                else {AVSpeechSynthesisVoice::voiceWithIdentifier(&NSString::from_str(id))};
            let Some(voice)=voice else {return false;};
            let synth=AVSpeechSynthesizer::new();
            let phrase=AVSpeechUtterance::speechUtteranceWithString(&text);
            phrase.setVoice(Some(&voice));
            phrase.setRate((rate as f32*0.005).clamp(0.25,1.));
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
