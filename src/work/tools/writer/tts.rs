use super::*;
use crate::{reader::speech::Speech,writer::tts::{self,Span,Word}};
use serde_json::Value;

mod actions;
mod panel;

struct Entry {
    id: String,
    source: Entity<TextInput>,
    reading: Entity<TextInput>,
}

fn field(value: &str, limit: usize, w: &mut Window, cx: &mut Context<Desk>) -> Entity<TextInput> {
    let field = cx.new(|cx| {
        let mut f = TextInput::new("", cx);
        f.max_length = Some(limit);
        f.set(value, w, cx);
        f
    });
    observe(&field, cx);
    field
}

fn observe(input: &Entity<TextInput>, cx: &mut Context<Desk>) {
    let mut previous = input.read(cx).content.clone();
    cx.observe(input, move |s, field, cx| {
        let f = field.read(cx);
        if f.marked_range.is_some() || f.content == previous { return; }
        previous = f.content.clone();
        if s.menu != Menu::Writer || s.studio().dialog != Dialog::Pronunciation { return; }
        let v = &mut s.studio_mut().voice;
        if field.entity_id() == v.replacement.entity_id() {
            let before = v.span.as_ref().and_then(|s| s.current.as_ref()).and_then(|m| m["text"].as_str()).unwrap_or_default();
            if v.mode == "replace" && previous.as_ref() != before { v.modified = true; }
        }
        v.recalculate();
        cx.notify();
    }).detach();
}

impl Entry {
    fn new(word: &Word, w: &mut Window, cx: &mut Context<Desk>) -> Self {
        Self {
            id: word.id.clone(),
            source: field(&word.source, 200, w, cx),
            reading: field(&word.replacement, 2000, w, cx),
        }
    }

    fn word(&self, cx: &App) -> Word {
        Word {
            id: self.id.clone(),
            source: self.source.read(cx).content.to_string(),
            replacement: self.reading.read(cx).content.to_string(),
        }
    }
}

pub(super) struct Voice {
    span: Option<Span>,
    revision: u64,
    mode: &'static str,
    modified: bool,
    replacement: Entity<TextInput>,
    initial: Vec<Word>,
    entries: Vec<Entry>,
    removed: Option<usize>,
    reveal_new: bool,
    heights: [Option<f32>; 3],
    original: Entity<Manuscript>,
    spoken: Entity<Manuscript>,
    pending: bool,
    waiting: Option<u64>,
    version: u64,
    player: Speech,
    speaking: bool,
    limit: bool,
    speech_limit: bool,
    speech_error: bool,
    ticket: u64,
    spoken_text: String,
    warning: String,
    invalid: Option<&'static str>,
}

impl Voice {
    pub fn new(cx: &mut Context<Desk>) -> Self {
        let replacement = cx.new(|cx| {
            let mut f = TextInput::new("예: 현재 체력은 백입니다.", cx);
            f.max_length = Some(2000);
            f.textarea(64., 21., cx);
            f
        });
        observe(&replacement, cx);
        Self {
            span: None, revision: 0, mode: "auto", modified: false, replacement,
            initial: vec![], entries: vec![], removed: None, reveal_new: false,
            heights: [None; 3],
            original: cx.new(|cx| Manuscript::text_preview(Default::default(), cx)),
            spoken: cx.new(|cx| Manuscript::text_preview(Default::default(), cx)),
            pending: false, waiting: None, version: 0, player: Speech::default(), speaking: false,
            limit: false, speech_limit: false, speech_error: false, ticket: 0, spoken_text: String::new(),
            warning: String::new(), invalid: None,
        }
    }

    fn stop(&mut self) {
        self.ticket += 1;
        self.speaking = false;
        self.player.stop();
    }

    pub fn reset(&mut self) {
        self.stop();
        self.version += 1;
        self.pending = false;
        self.waiting = None;
        self.span = None;
        self.heights.fill(None);
        self.modified = false;
        self.limit = false;
        self.speech_limit = false;
        self.speech_error = false;
        self.invalid = None;
        self.initial.clear();
        self.spoken_text.clear();
        self.entries.clear();
        self.removed = None;
        self.reveal_new = false;
        self.warning.clear();
    }

    fn recalculate(&mut self) {
        self.stop();
        self.warning.clear();
        self.speech_error = false;
        self.pending = true;
        self.version += 1;
    }

    pub fn busy(&self) -> bool { self.pending || self.waiting.is_some() || self.reveal_new }
    fn fields(&self) -> impl Iterator<Item=&Entity<TextInput>> {
        self.entries.iter().flat_map(|row| [&row.source, &row.reading])
    }
    pub fn composing(&self, cx: &App) -> bool {
        self.replacement.read(cx).marked_range.is_some() || self.fields().any(|f| f.read(cx).marked_range.is_some())
    }

    pub fn dictionary_focused(&self, w: &Window, cx: &App) -> bool {
        self.fields().any(|f| f.focus_handle(cx).is_focused(w))
    }

    pub fn dirty(&self, cx: &App) -> bool {
        self.modified || self.initial.len() != self.entries.len()
            || self.initial.iter().zip(&self.entries).any(|(old, row)| {
                old.id != row.id || old.source != row.source.read(cx).content.as_ref()
                    || old.replacement != row.reading.read(cx).content.as_ref()
            })
    }

    fn prepare(&mut self, s: &Session, preview: bool, cx: &App) -> Result<Draft> {
        ensure!(self.revision == s.project().revision, "작업 중 원고가 바뀌었습니다. 다시 선택하세요.");
        let span = self.span.as_ref().context("낭독할 범위를 확인하세요.")?;
        let text = self.replacement.read(cx).content.as_ref();
        let mut words: Vec<_> = self.entries.iter().map(|row| row.word(cx)).collect();
        let replace = self.modified && self.mode == "replace";
        self.invalid = tts::draft_error(&words, replace.then_some(text));
        if let Some(message) = self.invalid {
            ensure!(preview, "{message}");
            let mut seen = std::collections::HashSet::new();
            // The editor's live preview uses the last valid reading for duplicate keys.
            words.reverse();
            words.retain(|word| word.valid_text() && seen.insert(word.source.clone()));
            words.reverse();
        }
        let mut root = s.current().content.clone();
        if self.modified {
            // Preview ignores an invalid replacement mark. Saving still requires a valid draft.
            let mode = if replace && tts::draft_error(&[], Some(text)).is_some() { "auto" } else { self.mode };
            span.change(&s.flow, &mut root, mode, text)?;
        }
        let settings = if preview { Value::Null } else if words == self.initial { s.project().tts.clone() }
            else { tts::settings(&words)? };
        Ok(Draft { root, words, settings })
    }
}

struct Draft {
    root:Arc<Node>,
    words:Vec<Word>,
    settings:Value,
}

impl Session {
    fn apply_voice(&mut self,draft:Draft,range:Range<usize>)->Result<()> {
        let Draft{root,settings,..}=draft;
        if self.project().tts==settings {return self.edited(root,range);}
        let mut ch=self.current().clone();
        ch.content=root;
        ch.validate()?;
        let scope=Scope::Book;
        let before=SavedPoint::narration(self.project(),self.i,self.select.clone());
        *self.update()=ch;
        self.work.book.project.tts=settings;
        self.bump();
        self.choose(self.i,Some(range));
        let after=SavedPoint::narration(self.project(),self.i,self.select.clone());
        self.history.push(scope,before,after,false);
        Ok(())
    }
}

#[cfg(feature="visual-checks")]
impl Desk {
    pub(super) fn voice_caption_point(&self, name: &str, cx: &App) -> Point<Pixels> {
        let voice = &self.studio().voice;
        let bounds = match name {
            "voice-original-label" => voice.original.read(cx).code_bounds(),
            "voice-spoken-label" => voice.spoken.read(cx).code_bounds(),
            _ => voice.replacement.read(cx).rendered_bounds().unwrap(),
        };
        let target = point(bounds.left() + px(10.), bounds.top() - px(16.));
        assert!(self.keys.scroll.bounds().contains(&target), "voice field off screen: {name}");
        target
    }

    pub(super) fn voice_report(&self, w: &Window, cx: &App)->Value {
        let t=self.studio();
        let Some(s)=t.session.as_ref() else {return Value::Null;};
        let v=&t.voice;
        let mut count=0;
        s.current().content.visit(&mut |n|if n.marks.iter().any(|m|m.kind=="tts") {count+=1;});
        let visible=v.span.is_some();
        let last_visible = v.entries.last().and_then(|entry| entry.source.read(cx).rendered_bounds()).is_some_and(|bounds| {
            [&self.keys.inner, &self.keys.scroll].iter().all(|s| s.bounds().top() <= bounds.top() && s.bounds().bottom() >= bounds.bottom())
        });
        json!({"words":tts::words(s.project()).unwrap_or_default().len(),"parts":count,
            "field":v.fields().position(|f| f.focus_handle(cx).is_focused(w)),
            "input":if v.replacement.focus_handle(cx).is_focused(w) { Some("replacement") }
                else if v.original.focus_handle(cx).is_focused(w) { Some("original") }
                else if v.spoken.focus_handle(cx).is_focused(w) { Some("spoken") } else { None },
            "windowScroll":-f32::from(self.keys.scroll.offset().y),"windowLimit":f32::from(self.keys.scroll.max_offset().y),
            "listScroll":-f32::from(self.keys.inner.offset().y),"listLimit":f32::from(self.keys.inner.max_offset().y),
            "replaceHover":self.bar_hover.amount(shell::BarButton::Context(Menu::Writer, "voice-mode", 2)),
            "lastVisible":last_visible,"dirty":v.dirty(cx),"rows":v.entries.len(),"warning":v.invalid.is_some() || !v.warning.is_empty(),"mode":v.mode,
            "original":visible.then(||v.original.read(cx).text().to_string()),
            "spoken":visible.then(||v.spoken.read(cx).text().to_string())})
    }

    pub(super) fn exercise_voice(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        match op {
            "voice-panel"=>{
                self.studio().body.update(cx,|m,cx|m.show(0.."하늘을".len(),false,w,cx));
                self.writer_voice(w,cx);
                self.voice_mode("replace",cx);
                self.add_voice_word(w, cx);
                let v=&mut self.studio_mut().voice;
                let entry = &v.entries[0];
                for (f,text) in [(&v.replacement,"파란 하늘을"),(&entry.source,"새벽"),(&entry.reading,"이른 아침")] {
                    f.update(cx,|f,cx|f.set(text,w,cx));
                }
                v.recalculate();
            }
            "voice-add" => self.add_voice_word(w, cx),
            "voice-repeat" => {
                let v = &self.studio().voice;
                let entry = v.entries.last().unwrap();
                entry.source.update(cx, |f, cx| f.set("새벽", w, cx));
                entry.reading.update(cx, |f, cx| f.set("다시", w, cx));
            }
            "voice-whole" => {
                self.studio().body.update(cx, |m, cx| {
                    let end = m.text().len_bytes();
                    m.show(end..end, false, w, cx);
                });
                self.writer_voice(w, cx);
            }
            "voice-focus"=>{
                self.studio().body.update(cx,|m,cx|m.show(3..3,false,w,cx));
                self.writer_voice(w,cx);
            }
            "voice-save"=>self.writer_target(folder.join("Voice.bmepub"),true,w,cx),
            _=>panic!("unknown pronunciation check"),
        }
    }
}
