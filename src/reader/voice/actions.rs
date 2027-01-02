use super::*;
use super::choices::select;
use leaf::neural::Custom;
use gpui::PathPromptOptions;

pub(super) fn role(s:&mut Settings,i:usize)->&mut Profile {
    match i {1=>&mut s.dialogue,2=>&mut s.thought,_=>&mut s.narration}
}

enum Sample {
    Voice,
    Role(usize),
    All,
}

// Only modify the copy used for this preview. A selected role reads the
// whole sample, even when its text contains no dialogue or thought quotes.
fn preview_line(options: &mut Options, sample: Sample) -> &'static str {
    use crate::interface::tr;
    let greeting = tr("안녕하세요! 오늘 하루 어떠세요?");
    if options.engine != Engine::Supertonic { return greeting; }
    let settings = &mut options.supertonic_reading;
    if matches!(sample, Sample::All) {
        return tr("그는 조용히 문을 열었다. ‘아무도 없겠지.’ “여기 있었구나. 하하하! 으아아아아악!”");
    }
    settings.dialogue_enabled = false;
    settings.thought_enabled = false;
    if let Sample::Role(index) = sample {
        settings.narration = role(settings, index).clone();
        tr(match index {
            1 => "여기 있었구나! 한참 찾았잖아. 준비됐으면 같이 나갈까?",
            2 => "이상하다. 분명 여기 두었는데. 조금 더 생각해 보자.",
            _ => "저녁 햇살이 창가에 머물렀다. 그는 읽던 책을 덮고, 천천히 고개를 들었다.",
        })
    } else {
        settings.narration.voice.clear();
        settings.narration.custom_style = None;
        greeting
    }
}

impl Reader {
    fn load_voice(&mut self,then:Cmd,w:&mut Window,cx:&mut Context<Self>) {
        if self.voice.loading {return;}
        if self.automated {
            self.voice.ready=true;
            self.voice.settings=Arc::new(Options::parse(&Value::Null,self.prefs.speech_rate));
            if then!=Cmd::Open {self.voice_cmd(then,w,cx);}
            return;
        }
        self.voice.loading=true;
        let original=self.prefs.speech_rate;
        let token=self.voice.epoch;
        let page=self.page;
        let task=cx.background_spawn(async move {Options::load(original)});
        cx.spawn_in(w,async move |weak,cx|{
            let options=task.await;
            let _=weak.update_in(cx,|s,w,cx|{
                if s.saved {return;}
                s.voice.loading=false;
                match options {
                    Ok(mut options)=>{
                        let voices = system_voices(&mut options.voice_uri);
                        s.voice.voices=voices;
                        s.voice.settings=Arc::new(options);
                        s.voice.ready=true;
                        if then!=Cmd::Open && token==s.voice.epoch && page==s.page && s.voice.open {
                            s.voice_cmd(then,w,cx);
                        }
                    }
                    Err(_)=>s.notify_message(Tone::Error, "낭독 설정을 읽지 못했습니다. 기존 설정 파일을 확인하세요.",cx),
                }
                cx.notify();
            });
        }).detach();
    }

    fn save_voice(&mut self,cx:&mut Context<Self>) {
        if self.automated || !self.voice.ready {return;}
        if self.voice.saves.is_none() {
            let (tx,rx)=crossbeam_channel::unbounded::<Arc<Options>>();
            let (error,alerts)=async_channel::bounded(1);
            let result=std::thread::Builder::new().name("reader-voice-settings".into()).spawn(move||{
                while let Ok(mut o)=rx.recv() {
                    for next in rx.try_iter() {o=next;}
                    if o.save().is_err() {let _=error.try_send(());}
                }
            });
            if result.is_err() {self.notify_message(Tone::Error, "낭독 설정을 저장할 수 없습니다.",cx);return;}
            self.voice.saves=Some(tx);
            cx.spawn(async move|weak,cx|{
                while alerts.recv().await.is_ok() {
                    if weak.update(cx,|s,cx|s.notify_message(Tone::Error, "낭독 설정을 저장할 수 없습니다.",cx)).is_err() {break;}
                }
            }).detach();
        }
        if self.voice.saves.as_ref().unwrap().send(self.voice.settings.clone()).is_err() {
            self.notify_message(Tone::Error, "낭독 설정을 저장할 수 없습니다.",cx);
        }
    }

    fn import_style(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.automated || self.voice.style_import == StyleImport::Reading { return; }
        self.voice.import += 1;
        let token = self.voice.import;
        let select = cx.prompt_for_paths(PathPromptOptions {
            files: true, directories: false, multiple: false,
            prompt: Some(crate::interface::tr("음성 스타일 JSON 선택").into()),
        });
        cx.spawn_in(w, async move |weak, cx| {
            let Ok(Ok(Some(files))) = select.await else { return; };
            let Some(path) = files.into_iter().next() else { return; };
            if weak.update_in(cx, |s, _, cx| {
                if !s.accepts_style(token) { return false; }
                s.voice.style_import = StyleImport::Reading;
                cx.notify();
                true
            }).ok() != Some(true) { return; }
            let result = cx.background_spawn(async move { Custom::read(&path) }).await;
            let _ = weak.update_in(cx, |s, _, cx| {
                if s.accepts_style(token) { s.apply_imported_style(i, result, cx); }
            });
        }).detach();
    }

    fn accepts_style(&self, token: u64) -> bool {
        !self.saved && token == self.voice.import && self.voice.open
            && self.panel == Panel::Speech && self.voice.sheet == Sheet::Style
    }

    pub(in crate::reader) fn apply_imported_style(&mut self, i: usize, result: Result<Arc<Custom>>, cx: &mut Context<Self>) {
        match result {
            Ok(style) => {
                self.stop_reading();
                self.voice.style_import = StyleImport::Ready;
                role(&mut Arc::make_mut(&mut self.voice.settings).supertonic_reading, i).custom_style = Some(style);
                self.save_voice(cx);
            }
            Err(_) => self.voice.style_import = StyleImport::Failed,
        }
        cx.notify();
    }

    fn voice_start(&mut self,cmd:Cmd,w:&mut Window,cx:&mut Context<Self>)->Result<()> {
        let mut start=Start{mode:Mode::Read,from:self.first_of(self.page),direction:1,text:None};
        let mut o=self.voice.settings.clone();
        match cmd {
            Cmd::Play if self.voice.preview.is_none() && self.voice.current.is_some()=>{
                self.voice.current.as_mut().unwrap().toggle();
                return Ok(());
            }
            Cmd::Play if self.selection.is_some()=>{
                start.mode=Mode::Selection;
                start.text=Some(self.speech_text()?);
                self.panel=Panel::None;
            }
            Cmd::Move(d)=>{
                let Some(page)=self.neighbor(self.page,d) else {return Ok(());};
                let resume=self.voice.current.as_ref().is_some_and(|p|!p.paused && p.mode==Mode::Read);
                start.from=page;
                start.direction=d;
                if !resume {start.mode=Mode::Seek;}
                self.selection=None;
            }
            Cmd::Listen(engine, i) => {
                if self.voice.listening == Some((engine, i)) { self.stop_reading(); return Ok(()); }
                let options = Arc::make_mut(&mut o);
                select(options, &self.voice.voices, engine, i);
                start.mode = Mode::Preview(None);
                start.text = Some(preview_line(options, Sample::Voice).into());
                self.play_text(start, o, w, cx)?;
                self.voice.listening = Some((engine, i));
                return Ok(());
            }
            Cmd::Preview(idx)=>{
                if self.voice.preview == Some(idx) && self.voice.listening.is_none() {self.stop_reading();return Ok(());}
                start.mode=Mode::Preview(idx);
                let sample = idx.map_or(Sample::All, Sample::Role);
                start.text = Some(preview_line(Arc::make_mut(&mut o), sample).into());
            }
            _=>{}
        }
        self.play_text(start,o,w,cx)
    }

    pub(in crate::reader) fn voice_cmd(&mut self,cmd:Cmd,w:&mut Window,cx:&mut Context<Self>) {
        self.scroller.stop();
        if let Cmd::PickStyle(field, index) = cmd {
            self.close_style_menu(cx);
            if self.voice.style_index(field) == index { return; }
        } else if !matches!(cmd, Cmd::StyleMenu(_)) {
            self.voice.dropdown = None;
        }
        // After closing a speech sheet, keyboard users can still activate
        // its trigger. A pointer action on the transport returns Space to
        // playback instead of reopening that previously focused sheet.
        // Escape can close the strip from a control that stays mounted,
        // including the toolbar toggle, an EPUB link or a page thumbnail.
        let keep_focus = cmd == Cmd::Close && w.last_input_was_keyboard()
            && self.controls.current(w).is_some_and(|(id, _)| !id.starts_with("tts-") && !id.starts_with("voice-"));
        if !self.voice.open || (cmd == Cmd::Close && !keep_focus)
            || !w.last_input_was_keyboard() && matches!(cmd, Cmd::Move(_) | Cmd::Auto | Cmd::Play | Cmd::Stop) {
            w.focus(&self.focus, cx);
        }
        cx.notify();
        if cmd==Cmd::Close {
            self.stop_reading();
            self.voice.show(false, Instant::now());
            self.voice.history=Default::default();
            self.voice.import+=1;
            self.panel=Panel::None;
            return;
        }
        if cmd==Cmd::Stop {self.stop_reading();return;}
        if !self.voice.open {
            self.voice.show(true, Instant::now());
            if !matches!(self.panel,Panel::Selection(_)) {self.panel=Panel::None;}
        }
        if !self.voice.ready {self.load_voice(cmd,w,cx);return;}
        match cmd {
            Cmd::Open|Cmd::Close|Cmd::Stop=>{}
            Cmd::Manage=>{
                if self.voice.preview.is_some() {self.stop_reading();}
                self.panel=Panel::None;
                self.controls.focus("tts-voices",w,cx);
                let link=self.session.shared.clone();
                let automatic=self.automated;
                let keyboard=w.last_input_was_keyboard();
                cx.defer(move |cx|{
                    if let Some(main)=cx.windows().into_iter().find_map(|win|win.downcast::<crate::Desk>())
                        && main.update(cx,|s,w,cx|s.show_speech_preferences(keyboard,w,cx)).is_ok() {
                        return;
                    }
                    crate::narration::manage::open(link,chrome(),automatic,cx);
                });
            }
            Cmd::Play|Cmd::Move(_)|Cmd::Preview(_)|Cmd::Listen(..)=>{
                if cmd==Cmd::Play && matches!(self.panel,Panel::Selection(_)) &&
                    matches!(self.voice.settings.engine,Engine::Openai|Engine::Google) {
                    self.panel=Panel::None;
                    self.message("재생을 누르면 선택한 문장이 클라우드 음성 서비스로 전송됩니다.",cx);
                    return;
                }
                if let Err(e)=self.voice_start(cmd,w,cx) {self.notify_message(Tone::Error, e.to_string(),cx);}
            }
            Cmd::Sheet(sheet)=>{
                self.voice.import += 1;
                self.voice.style_import = StyleImport::Ready;
                self.voice.cleared_role = None;
                self.panel=if self.voice.sheet==sheet && self.panel==Panel::Speech {Panel::None} else {Panel::Speech};
                self.panel_scroll=ScrollHandle::new();
                self.voice.sheet=sheet;
                // The disclosure rows belong to the mounted style panel.
                // Resetting synthesis preferences keeps the rows open.
                if self.panel == Panel::Speech && sheet == Sheet::Style {
                    self.voice.advanced = [false; 3];
                }
                self.voice.focus_selected = self.panel == Panel::Speech && sheet == Sheet::Voices;
                if self.voice.focus_selected { self.refresh_voice_choices(cx); }
                self.controls.focus(match sheet {
                    Sheet::Voices => "tts-voices", Sheet::Rate => "tts-rate", Sheet::Style => "tts-styles",
                }, w, cx);
                if self.voice.preview.is_some() {self.stop_reading();}
            }
            Cmd::StyleMenu(id) => self.toggle_style_menu(id, w, cx),
            Cmd::Advanced(i)=>self.voice.advanced[i] = !self.voice.advanced[i],
            Cmd::Import(i)=>self.import_style(i,w,cx),
            _=>{
                self.voice.import+=1;
                if self.voice.style_import == StyleImport::Reading || cmd == Cmd::Reset
                    || matches!(cmd, Cmd::PickStyle(id, _) if id.is_multiple_of(2)) {
                    self.voice.style_import = StyleImport::Ready;
                }
                let rate=matches!(cmd,Cmd::Value(_));
                let keep=rate && self.voice.settings.engine!=Engine::System;
                let resume=(rate || cmd==Cmd::Auto) && !keep
                    && self.voice.current.as_ref().is_some_and(|p|p.mode==Mode::Read && !p.paused);
                if !keep {self.stop_reading();}
                let o=Arc::make_mut(&mut self.voice.settings);
                let s=&mut o.supertonic_reading;
                match cmd {
                    Cmd::Value(n)=>o.rate=(n as f64/100.).clamp(0.5,2.),
                    Cmd::Auto=>o.auto_advance = !o.auto_advance,
                    Cmd::Pick(engine,i)=>{
                        select(o, &self.voice.voices, engine, i);
                        self.controls.focus("tts-voices", w, cx);
                        self.panel=Panel::None;
                    }
                    Cmd::Reset=>*s=Settings::read(&Value::Null),
                    Cmd::Allow(1)=>s.dialogue_enabled = !s.dialogue_enabled,
                    Cmd::Allow(_)=>s.thought_enabled = !s.thought_enabled,
                    Cmd::PickStyle(field, i) => {
                        let p = role(s, field / 2);
                        if field.is_multiple_of(2) {
                            p.select(i);
                        } else if i <= VOICES.len() {
                            p.voice = if i == 0 { String::new() } else { VOICES[i - 1].into() };
                            p.custom_style = None;
                        }
                        self.controls.focus_index("role-field", field, w, cx);
                    }
                    Cmd::Adjust(option, value) => option.apply(s, value),
                    Cmd::Clear(i) => {
                        role(s, i).custom_style = None;
                        self.voice.cleared_role = Some(i);
                        w.focus(&self.focus, cx);
                    }
                    Cmd::Effects(i) => {
                        s.effects_mode = ["original", "shorten", "skip"][i].into();
                        cx.on_next_frame(w, |r, w, cx| {
                            if r.panel == Panel::Speech && r.voice.sheet == Sheet::Style {
                                r.controls.focus("effects", w, cx);
                                r.reveal_control(w, cx);
                                cx.notify();
                            }
                        });
                    }
                    Cmd::Soften=>s.effects_soften = !s.effects_soften,
                    _=>return,
                }
                if rate {
                    self.prefs.speech_rate=(o.rate*100.).round() as i32;
                    if let Some(p)=self.voice.current.as_ref().and_then(|p|p.player.as_ref()) {p.set_speed(o.rate as f32);}
                }
                self.save_voice(cx);
                if resume && let Err(e)=self.voice_start(Cmd::Play,w,cx) {self.notify_message(Tone::Error, e.to_string(),cx);}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leaf::neural::Quotes;

    #[test]
    fn samples_use_the_viewer_language_and_leave_book_profiles_untouched() {
        let book = Arc::new(Options::parse(&serde_json::json!({
            "engine": "supertonic",
            "supertonicVoice": "F4",
            "supertonicReading": {
                "narration": {"voice": "M3"},
                "dialogue": {"voice": "F5", "speed": 1.2},
                "thought": {"voice": "M2"},
            }
        }), 100));
        let saved = serde_json::to_value(&book).unwrap();
        for (locale, greeting) in ["안녕하세요! 오늘 하루 어떠세요?", "Hello! How are you today?", "こんにちは！今日はどうですか？"].into_iter().enumerate() {
            crate::interface::with_language(locale, || {
                let preview = |sample| {
                    let mut options = book.clone();
                    let line = preview_line(Arc::make_mut(&mut options), sample);
                    let requests = options.supertonic_reading.requests(line, &options.supertonic_voice, language(), &mut Quotes::default());
                    assert!(!requests.is_empty());
                    assert!(requests.iter().all(|r| r.lang == language()));
                    (line, requests)
                };
                let (line, voices) = preview(Sample::Voice);
                assert_eq!(line, greeting);
                assert!(voices.iter().all(|r| r.part.voice == "F4"));
                for (role, voice) in ["M3", "F5", "M2"].into_iter().enumerate() {
                    let (_, parts) = preview(Sample::Role(role));
                    assert!(parts.iter().all(|r| r.part.voice == voice));
                    if role == 1 { assert_eq!(parts[0].part.speed, 1.2); }
                }
                let (_, all) = preview(Sample::All);
                for voice in ["M3", "M2", "F5"] {
                    assert!(all.iter().any(|r| r.part.voice == voice), "{}: {voice}", language());
                }
            });
        }
        assert_eq!(serde_json::to_value(&book).unwrap(), saved);
    }
}
