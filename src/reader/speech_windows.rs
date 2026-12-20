//! SAPI runs on the UI apartment. Use plain-text synthesis so book passages
//! cannot supply SAPI markup, file names, or changes to system settings.
use std::cell::Cell;
use windows::{Win32::{Media::Speech::{ISpVoice,SpVoice,SPF_ASYNC,SPF_IS_NOT_XML,SPF_PURGEBEFORESPEAK,
    SPRS_IS_SPEAKING,SPVOICESTATUS},System::Com::{CoInitializeEx,CoUninitialize,CoCreateInstance,
    COINIT_APARTMENTTHREADED,CLSCTX_INPROC_SERVER}},core::PCWSTR};

struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: constructed after a successful CoInitializeEx on this
        // thread. Voice is dropped first, including on early returns.
        unsafe {CoUninitialize();}
    }
}

struct Voice {
    speaker:ISpVoice,
    _apartment:Apartment,
}

impl Voice {
    fn open()->windows::core::Result<Self> {
        // SAFETY: both initialization and cleanup are on GPUI's owning
        // thread, and the returned interface is never sent to a worker.
        unsafe {
            CoInitializeEx(None,COINIT_APARTMENTTHREADED).ok()?;
            let apartment=Apartment;
            let speaker=CoCreateInstance(&SpVoice,None,CLSCTX_INPROC_SERVER)?;
            Ok(Self{speaker,_apartment:apartment})
        }
    }
}

#[derive(Default)]
pub(crate) struct Speech {
    current:Option<Voice>,
    paused:Cell<bool>,
}

impl Speech {
    pub fn start(&mut self,content:&str,rate:i32)->bool {
        if content.trim().is_empty() {return false;}
        self.stop();
        let Ok(voice)=Voice::open() else {return false;};
        let data:Vec<_>=content.replace('\0'," ").encode_utf16().chain([0]).collect();
        // SAFETY: SAPI copies the NUL-terminated buffer during Speak.
        unsafe {
            let _=voice.speaker.SetRate(((rate-100)/10).clamp(-10,10));
            if voice.speaker.Speak(PCWSTR(data.as_ptr()),(SPF_ASYNC.0|SPF_IS_NOT_XML.0) as u32,None).is_err() {return false;}
        }
        self.current=Some(voice);
        true
    }

    pub fn toggle(&self) {
        let Some(v)=&self.current else {return;};
        let was=self.paused.get();
        // SAFETY: valid, retained voice in the current apartment.
        let result=unsafe {if was {v.speaker.Resume()} else {v.speaker.Pause()}};
        if result.is_ok() {self.paused.set(!was);}
    }

    pub fn status(&self)->(bool,bool) {
        let Some(v)=&self.current else {return (false,false);};
        let mut status=SPVOICESTATUS::default();
        // SAFETY: writable status buffer. No bookmark data is requested.
        let active=unsafe {v.speaker.GetStatus(&mut status,std::ptr::null_mut())}.is_ok()
            && status.dwRunningState==SPRS_IS_SPEAKING.0 as u32;
        (active || self.paused.get(),self.paused.get())
    }

    pub fn stop(&mut self) {
        if let Some(voice)=self.current.take() {
            // SAFETY: purge without adding a new utterance before releasing
            // the COM interface and its apartment.
            unsafe {let _=voice.speaker.Speak(PCWSTR::null(),SPF_PURGEBEFORESPEAK.0 as u32,None);}
        }
        self.paused.set(false);
    }
}

impl Drop for Speech {
    fn drop(&mut self) {self.stop();}
}
