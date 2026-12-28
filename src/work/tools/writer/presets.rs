//! A template draft has its own manuscript, resources and history. Only the
//! Insert action is allowed to change the underlying project.
use super::*;
use crate::writer::presets::{Entry,Format,Template,Resources,Library};
use serde_json::Value;

mod actions;
mod draft;
mod panel;
mod options;
mod footer;

const INPUTS:[(&str,&str,&str);8]=[
    ("fontSize","글자 크기","10~72px"),("lineHeight","줄 간격","1~3"),
    ("spaceBefore","문단 앞","0~5em"),("spaceAfter","문단 뒤","0~5em"),
    ("indentLevel","들여쓰기","0~8단계"),("firstLineIndent","첫 줄","-3~3em"),
    ("color","글자색","#RRGGBB"),("backgroundColor","배경색","#RRGGBB"),
];

#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) enum Choice {BuiltIn(usize),User(usize),Fresh}

#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) enum Action {Show(Choice),Capture(bool),Duplicate,Close,Delete,Reload}

#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) enum Page {Formats,Templates}

pub(super) struct Manager {
    pub formats:Option<Library<Format>>,
    templates:Option<Library<Template>>,
    builtins:Vec<Template>,
    page:Page,
    pick:Choice,
    query:Entity<TextInput>,
    filter:usize,
    expanded: bool,
    previous: Option<FocusHandle>,
    pub(super) details: ScrollHandle,
    name:Entity<TextInput>,
    description:Entity<TextInput>,
    inputs:[Entity<TextInput>;8],
    format:Format,
    source:Format,
    template:Template,
    session:Option<Session>,
    body:Entity<Manuscript>,
    confirm:Option<Action>,
    info:String,
    error:String,
    unsaved:bool,
}

impl Manager {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let body=cx.new(Manuscript::template);
        cx.subscribe(&body,|s,_,event,cx|s.draft_signal(event,cx)).detach();
        cx.observe(&body,|s,_,cx|if s.menu==Menu::Writer {cx.notify()}).detach();
        let mut input=|hint:&str|{
            let i=cx.new(|cx|TextInput::new(hint,cx));
            cx.observe(&i,|_,_,cx|cx.notify()).detach();
            i
        };
        let query = input("템플릿 검색");
        let name = input("");
        let description = input("");
        let inputs: [_; 8] = std::array::from_fn(|_| input("기본 설정 따르기"));
        for color in &inputs[6..] { color.update(cx, |f, _| f.max_length = Some(7)); }
        name.update(cx, |f, _| f.max_length = Some(80));
        description.update(cx, |f, _| f.max_length = Some(240));
        let format=Format::new();
        Self{formats:None,templates:None,builtins:vec![],page:Page::Formats,pick:Choice::Fresh,
            query, filter: 0, expanded: false, previous: None, details: ScrollHandle::new(), name, description,
            inputs, source:format.clone(),format,
            template:Template::new(),session:None,body,confirm:None,info:String::new(),error:String::new(),unsaved:false}
    }

    fn body_mode(&self)->bool {self.page==Page::Templates}
    fn locked(&self)->bool {matches!(self.pick,Choice::BuiltIn(_))}
    pub fn composing(&self,cx:&App)->bool {
        [&self.name,&self.description,&self.query].into_iter().chain(self.inputs.iter()).any(|f|f.read(cx).marked_range.is_some())
            || self.body.read(cx).composing()
    }

    fn fields(&self,cx:&App)->(String,String) {
        (self.name.read(cx).content.trim().to_owned(),self.description.read(cx).content.trim().to_owned())
    }

    fn parsed(&self,cx:&App)->Result<Format> {
        let (name,description)=self.fields(cx);
        let mut v=self.format.0.clone();
        v["name"]=json!(name);
        v["description"]=json!(description);
        for (input,(key,label,_)) in self.inputs.iter().zip(INPUTS) {
            let raw=input.read(cx).content.trim();
            v[key]=if raw.is_empty() {
                if key=="indentLevel" {json!(0)} else {Value::Null}
            } else if matches!(key,"color"|"backgroundColor") {
                let hex=raw.trim_start_matches('#');
                ensure!(hex.len()==6 && hex.bytes().all(|c|c.is_ascii_hexdigit()),"{label}은 여섯 자리 HEX 값으로 입력하세요.");
                json!(format!("#{}",hex.to_ascii_lowercase()))
            } else if matches!(key,"fontSize"|"indentLevel") {
                json!(raw.parse::<u32>().with_context(||crate::interface::translated!("{}에는 정수를 입력하세요.",crate::interface::tr(label)))?)
            } else {
                let f=raw.parse::<f64>().with_context(||crate::interface::translated!("{}에는 숫자를 입력하세요.",crate::interface::tr(label)))?;
                ensure!(f.is_finite(),"{label}을 확인하세요.");
                if f.fract()==0. {json!(f as i64)} else {json!(f)}
            };
        }
        Ok(Format(v))
    }

    fn can_save(&self, cx: &App) -> bool {
        if self.locked() || self.confirm.is_some() || self.name.read(cx).content.trim().is_empty() { return false; }
        if self.pick != Choice::Fresh && !self.dirty(cx) { return false; }
        if self.body_mode() { return self.templates.is_some() && self.session.is_some(); }
        self.formats.is_some() && self.parsed(cx).is_ok_and(|f| f.validate().is_ok())
    }

    pub fn dirty(&self,cx:&App)->bool {
        if self.locked() {return false;}
        if self.unsaved {return true;}
        if !self.body_mode() {return !self.parsed(cx).is_ok_and(|v|v==self.source);}
        let (name,description)=self.fields(cx);
        name!=self.template.name || description!=self.template.description ||
            self.session.as_ref().is_some_and(|s|s.current().content!=self.template.content)
    }

    fn input_values(&mut self,pick:Choice,name:&str,description:&str,w:&mut Window,cx:&mut Context<Desk>) {
        self.pick=pick;
        self.info.clear();
        self.error.clear();
        self.confirm=None;
        self.unsaved=false;
        self.previous = None;
        let locked = self.locked();
        for (input, value) in [(&self.name, name), (&self.description, description)] {
            input.update(cx, |f, cx| {
                f.set(value, w, cx);
                f.set_read_only(locked);
            });
        }
        self.details.set_offset(Point::default());
    }

    fn set_format(&mut self,pick:Choice,item:Format,w:&mut Window,cx:&mut Context<Desk>) {
        self.input_values(pick,item.name(),item.description(),w,cx);
        for (input,(key,_,_)) in self.inputs.iter().zip(INPUTS) {
            let value=&item.0[key];
            let s=if value.is_null() {String::new()} else if let Some(t)=value.as_str() {t.to_owned()} else {value.to_string()};
            input.update(cx,|f,cx|f.set(&s,w,cx));
        }
        self.source=item.clone();
        self.format=item;
    }

    fn set_body(&mut self,pick:Choice,item:Template,data:Resources,w:&mut Window,cx:&mut Context<Desk>) {
        self.input_values(pick,item.name(),item.description(),w,cx);
        let mut book=item.book(data);
        book.project.style = json!({
            "font":"serif", "fontSize":16, "lineHeight":1.7, "paragraphGap":0.8, "indent":0,
            "color":"#282923", "accent":"#486452", "background":"#ffffff", "headingScale":1.9
        });
        self.session=Some(Session::new(Recovery::new(book)));
        self.template=item;
        self.sync(w,cx);
    }

    pub fn sync(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        if !self.body_mode() { return; }
        let locked=self.locked();
        let Some(s)=&mut self.session else {return;};
        if s.painted!=Some(s.project().revision) {
            self.body.update(cx,|m,cx|m.paper(&s.work.book,0,s.flow.clone(),cx));
            s.painted=Some(s.project().revision);
        }
        if s.reload {
            s.reload=false;
            self.body.update(cx,|m,cx|{m.read_only(locked);m.load(s.flow.text.clone(),s.select.clone(),w,cx);});
        }
    }

    pub fn reset(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.session=None;
        self.body.update(cx,|m,cx|{m.clear_paper(w,cx);m.load(Default::default(),0..0,w,cx);});
        self.template=Template::new();
        self.templates=None;
        self.confirm=None;
        self.unsaved=false;
        self.filter=0;
        self.previous = None;
        self.expanded = false;
        self.query.update(cx,|f,cx|f.set("",w,cx));
    }
}

#[cfg(feature="visual-checks")]
impl Manager {
    pub(super) fn probe(&self,cx:&App)->Value {
        json!({"changed":self.dirty(cx),"confirm":self.confirm.is_some(),"error":!self.error.is_empty(),
            "formats":self.formats.as_ref().map(|l|l.records.len()),"templates":self.templates.as_ref().map(|l|l.records.len()),
            "name": self.name.read(cx).content.as_ref(), "filter": self.filter, "save": self.can_save(cx),
            "viewport": if self.body_mode() { f32::from(self.body.read(cx).viewport().size.height) } else { 0. },
            "base":self.format.0["base"], "user":matches!(self.pick,Choice::User(_)),"resources":self.template.assets.len(),"readonly":self.locked()})
    }
}

#[cfg(feature="visual-checks")]
impl Desk {
    pub(super) fn preset_probe(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        match op {
            "preset-format"=>{
                self.studio().body.update(cx,|m,cx|m.show(0..0,false,w,cx));
                self.open_presets(Page::Formats,true,w,cx);
            }
            "preset-style"=>{
                let m=&mut self.studio_mut().presets;
                m.format.0["base"]=json!("heading3");
                m.format.0["font"]=json!("serif");
                m.format.0["alignment"]=json!("center");
                for (f,value) in [(&m.name,"바다"),(&m.description,"새 문단"),(&m.inputs[0],"23"),(&m.inputs[2],"0.2"),(&m.inputs[6],"#445588")] {
                    f.update(cx,|v,cx|v.set(value,w,cx));
                }
            }
            "preset-manager"=>self.open_presets(Page::Formats,false,w,cx),
            "preset-book"=>self.open_presets(Page::Templates,false,w,cx),
            "preset-clone"=>self.preset_request(Action::Duplicate,w,cx),
            "preset-title"=>{
                let m=&mut self.studio_mut().presets;
                m.name.update(cx,|v,cx|v.set("한 장과 그림",w,cx));
            }
            "preset-show"=>self.preset_request(Action::Show(Choice::User(0)),w,cx),
            "preset-chapter"=>self.preset_request(Action::Capture(false),w,cx),
            "preset-save"=>self.write_preset(false,w,cx),
            "preset-delete"=>self.preset_request(Action::Delete,w,cx),
            "preset-confirm"=>self.choose_preset(self.studio().presets.confirm.unwrap(),w,cx),
            "preset-mark"=>{
                let m=&self.studio().presets;
                m.body.update(cx,|v,cx|v.show(0.."하늘".len(),false,w,cx));
                self.draft_edit(draft::Edit::Text(format::Style::Mark("underline")),w,cx);
            }
            _=>panic!("unknown preset command"),
        }
    }
}
