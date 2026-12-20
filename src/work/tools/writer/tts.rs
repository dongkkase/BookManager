use super::*;
use crate::{reader::speech::Speech,writer::tts::{self,Span,Word}};
use serde_json::Value;

mod actions;
mod panel;

pub(super) struct Voice {
    span:Option<Span>,
    revision:u64,
    mode:&'static str,
    modified:bool,
    replacement:Entity<TextInput>,
    source:Entity<TextInput>,
    reading:Entity<TextInput>,
    initial:Vec<Word>,
    entries:Vec<Word>,
    active:Option<usize>,
    fresh:String,
    original:Entity<Manuscript>,
    spoken:Entity<Manuscript>,
    full:bool,
    pending:bool,
    waiting:bool,
    version:u64,
    player:Speech,
    speaking:bool,
    limit:bool,
    ticket:u64,
    spoken_text:String,
    warning:String,
    confirm:bool,
}

impl Voice {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let mut field=|hint:&str|{
            let value=cx.new(|cx|TextInput::new(hint,cx));
            cx.observe(&value,|s,f,cx|{
                if s.menu==Menu::Writer && s.studio().dialog==Dialog::Pronunciation && f.read(cx).marked_range.is_none() {
                    let v=&mut s.studio_mut().voice;
                    if f.entity_id()==v.replacement.entity_id() && v.mode=="replace" && v.span.as_ref().is_some_and(|span|
                        span.current.as_ref().and_then(|m|m["text"].as_str()).unwrap_or_default()!=f.read(cx).content.as_ref()) {
                        v.modified=true;
                    }
                    v.recalculate();
                    cx.notify();
                }
            }).detach();
            value
        };
        Self{span:None,revision:0,mode:"auto",modified:false,replacement:field("바꿔 읽을 발음"),
            source:field("원문"),reading:field("발음"),initial:vec![],entries:vec![],active:None,fresh:String::new(),
            original:cx.new(|cx|Manuscript::new(Default::default(),true,false,cx)),
            spoken:cx.new(|cx|Manuscript::new(Default::default(),true,false,cx)),
            full:false,pending:false,waiting:false,version:0,player:Speech::default(),speaking:false,
            limit:false,ticket:0,spoken_text:String::new(),warning:String::new(),confirm:false}
    }

    fn stop(&mut self) {
        self.ticket+=1;
        self.speaking=false;
        self.player.stop();
    }

    pub fn reset(&mut self) {
        self.stop();
        self.version+=1;
        self.pending=false;
        self.waiting=false;
        self.span=None;
        self.confirm=false;
        self.initial.clear();
        self.spoken_text.clear();
        self.entries.clear();
        self.warning.clear();
    }

    fn recalculate(&mut self) {
        self.stop();
        self.warning.clear();
        self.pending=true;
        self.version+=1;
    }

    pub fn busy(&self)->bool {self.pending || self.waiting}
    pub fn composing(&self,cx:&App)->bool {
        [&self.source,&self.reading,&self.replacement].iter().any(|f|f.read(cx).marked_range.is_some())
    }

    fn selected(&mut self,i:Option<usize>,w:&mut Window,cx:&mut Context<Desk>) {
        self.active=i;
        let item=i.and_then(|i|self.entries.get(i));
        self.fresh=crate::writer::uid("tts");
        for (field,value) in [(&self.source,item.map_or("",|v|v.source.as_str())),(&self.reading,item.map_or("",|v|v.replacement.as_str()))] {
            field.update(cx,|v,cx|v.set(value,w,cx));
        }
        self.recalculate();
    }

    fn edited_words(&self,cx:&App)->Vec<Word> {
        let mut list=self.entries.clone();
        let source=self.source.read(cx).content.to_string();
        let replacement=self.reading.read(cx).content.to_string();
        if let Some(item)=self.active.and_then(|i|list.get_mut(i)) {
            item.source=source;
            item.replacement=replacement;
        } else if !source.is_empty() || !replacement.is_empty() {
            list.push(Word{id:self.fresh.clone(),source,replacement});
        }
        list
    }

    pub fn dirty(&self,cx:&App)->bool {self.modified || self.edited_words(cx)!=self.initial}

    fn prepare(&self,s:&Session,cx:&App)->Result<Draft> {
        ensure!(self.revision==s.project().revision,"작업 중 원고가 바뀌었습니다. 다시 선택하세요.");
        let words=self.edited_words(cx);
        let settings=if words==self.initial {s.project().tts.clone()} else {tts::settings(&words)?};
        let span=self.span.as_ref().context("낭독할 범위를 확인하세요.")?;
        let mut root=s.current().content.clone();
        if self.modified {span.change(&s.flow,&mut root,self.mode,self.replacement.read(cx).content.as_ref())?;}
        Ok(Draft{root,words,settings})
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
    pub(super) fn voice_report(&self,cx:&App)->Value {
        let t=self.studio();
        let Some(s)=t.session.as_ref() else {return Value::Null;};
        let v=&t.voice;
        let mut count=0;
        s.current().content.visit(&mut |n|if n.marks.iter().any(|m|m.kind=="tts") {count+=1;});
        let visible=v.span.is_some();
        json!({"words":tts::words(s.project()).unwrap_or_default().len(),"parts":count,
            "confirm":v.confirm,"warning":!v.warning.is_empty(),"mode":v.mode,
            "original":visible.then(||v.original.read(cx).text().to_string()),
            "spoken":visible.then(||v.spoken.read(cx).text().to_string())})
    }

    pub(super) fn exercise_voice(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        match op {
            "voice-panel"=>{
                self.studio().body.update(cx,|m,cx|m.show(0.."하늘을".len(),false,w,cx));
                self.writer_voice(w,cx);
                self.voice_mode("replace",w,cx);
                let v=&mut self.studio_mut().voice;
                v.full=true;
                for (f,text) in [(&v.replacement,"파란 하늘을"),(&v.source,"새벽"),(&v.reading,"이른 아침")] {
                    f.update(cx,|f,cx|f.set(text,w,cx));
                }
                v.recalculate();
            }
            "voice-add"=>self.voice_word(None,false,w,cx),
            "voice-focus"=>{
                self.studio().body.update(cx,|m,cx|m.show(3..3,false,w,cx));
                self.writer_voice(w,cx);
            }
            "voice-save"=>self.writer_target(folder.join("Voice.bmepub"),true,w,cx),
            _=>panic!("unknown pronunciation check"),
        }
    }
}
