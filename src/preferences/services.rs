//! Search settings share the main preferences draft. Service keys are
//! entered by explicit paste only and never placed in a text editor.
use super::*;
use crate::{providers as api,providers::Provider,publication::metadata::{Media,Key}};

mod view;
mod input;
#[cfg(feature="visual-checks")]
mod probe;

const MEDIA:[Media;4]=[Media::Comic,Media::Book,Media::Pdf,Media::Audio];
const ENGINES:[Key;2]=["Gemini","OpenAI"];
const REGIONS:[Key;5]=["iTunes 국가","iTunes 표지 해상도","Kobo 국가","Kobo 언어","Audible 지역"];
const EXCLUDE:[Key;3]=["제목에 포함되면 검색 결과에서 숨길 단어","장르나 태그가 일치하면 숨길 검색 결과","결과는 남기고 적용할 때만 제외할 태그"];

#[derive(Clone,Copy,PartialEq,Eq)]
pub(super) enum Choice {
    Source(usize),
    Region(usize),
    Engine,
}

#[derive(Clone,Copy,PartialEq,Eq)]
pub(super) enum Action {
    Switch(Provider),
    Help(Option<Provider>),
    Key(usize),
    Edit(usize),
    Type(usize),
    Clear,
}

#[derive(Clone,Copy,PartialEq,Eq)]
enum Dialog {
    Guide(Option<Provider>,usize),
    Clear(bool),
}

pub(super) struct State {
    pub draft:api::Draft,
    fields:[Entity<TextInput>;6],
    bound:bool,
    media:usize,
    dialog:Option<Dialog>,
}

impl State {
    pub fn new(settings:api::Policy,cx:&mut Context<Desk>)->Self {
        let fields=["gemini-2.5-flash","gpt-4.1-mini","원래 태그, 동의어 -> 바꿀 태그",
            "쉼표 또는 줄바꿈으로 구분","쉼표 또는 줄바꿈으로 구분","쉼표 또는 줄바꿈으로 구분"]
            .map(|hint|cx.new(|cx|TextInput::new(hint,cx)));
        for (i,field) in fields.iter().enumerate() {
            cx.observe(field,move|s,input,cx|{
                let p=&mut s.prefs;
                if p.opened && p.ready && let Some(state)=&mut p.search
                    && state.fields[i]==input && state.sync(i,cx)
                {
                    p.changed();
                    cx.notify();
                }
            }).detach();
        }
        Self {draft:api::Draft::new(settings),fields,bound:false,media:0,dialog:None}
    }

    pub fn composing(&self,cx:&App)->bool {
        self.fields.iter().any(|input|input.read(cx).marked_range.is_some())
    }

    fn engine(&self)->usize {usize::from(self.draft.current.ai==ENGINES[1])}

    fn sync(&mut self,i:usize,cx:&App)->bool {
        let input=self.fields[i].read(cx);
        if !self.bound || input.marked_range.is_some() {return false;}
        let text=input.content.as_ref();
        let current=&mut self.draft.current;
        if i>=3 {
            let media=api::type_key(api::TYPES[self.media]);
            let field=&mut current.filters.get_mut(media).unwrap().0[i-3];
            if text==field.join(", ") {return false;}
            let terms=api::split_tags(text);
            if *field==terms {return false;}
            *field=terms;
        } else {
            let (slot,value)=if i==2 {(&mut current.tag_rules,text)}
                else {(&mut current.models[i],text.trim())};
            if slot.as_str()==value {return false;}
            *slot=value.to_owned();
        }
        true
    }

    pub fn prepare(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        if !self.bound {self.bind(w,cx);}
    }

    pub fn acknowledge(&mut self,sent:&api::Draft,saved:api::Policy,w:&mut Window,cx:&mut Context<Desk>) {
        self.draft.acknowledge(sent,saved);
        if self.bound {self.bind(w,cx);}
    }

    fn bind(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        let state=&self.draft.current;
        let filters=&state.filter(api::TYPES[self.media]).0;
        for (i,field) in self.fields.iter().enumerate() {
            let value=match i {
                0|1=>state.models[i].clone(),
                2=>state.tag_rules.clone(),
                _=>filters[i-3].join(", "),
            };
            if self.bound {
                let input=field.read(cx);
                let text=input.content.as_ref();
                if text==value || input.marked_range.is_some() || (i<2 && text.trim()==value)
                    || (i>=3 && api::split_tags(text)==filters[i-3]) {continue;}
            }
            field.update(cx,|input,cx|{
                if i>=2 {input.lines(if i==2 {9}else{3},cx);}
                input.set(&value,w,cx);
            });
        }
        self.bound=true;
    }

    pub fn active(&self)->bool {self.dialog.is_some()}

    pub fn actions(&self,section:usize)->Vec<PrefAction> {
        use self::Action::*;
        let mut fields=vec![];
        let select=|item|PrefAction::Show(List::Search(item));
        let item=PrefAction::Service;
        match section {
            0=>fields.extend((0..MEDIA.len()).map(|i|select(Choice::Source(i)))),
            1=>{
                fields.extend([item(Help(None)),item(Key(4)),item(Key(5))]);
                for p in api::ALL {
                    fields.push(item(Switch(p)));
                    fields.push(item(Help(Some(p))));
                    if let Some(key)=p.key() && let Some(i)=api::API_FIELDS.iter().position(|v|v.0==key) {
                        fields.push(item(Key(i)));
                    }
                    for &i in regions(p) {fields.push(select(Choice::Region(i)));}
                }
            }
            2=>{
                let engine=self.engine();
                fields.extend([select(Choice::Engine),item(Key(6+engine)),item(Edit(engine))]);
            }
            3=>fields.push(item(Edit(2))),
            4=>{
                fields.extend((0..api::TYPES.len()).map(|i|item(Type(i))));
                fields.extend((3..6).map(|i|item(Edit(i))));
            }
            _=>fields.push(item(Clear)),
        }
        fields
    }
}

fn regions(provider:Provider)->&'static [usize] {
    match provider {
        Provider::Itunes=>&[0,1],
        Provider::Kobo=>&[2,3],
        Provider::Audible=>&[4],
        _=>&[],
    }
}

impl Choice {
    pub(super) fn title(self)->Key {
        match self {
            Self::Source(i)=>["만화","전자책 · TXT","PDF","오디오북"][i],
            Self::Region(i)=>REGIONS[i],
            Self::Engine=>"표지 제목 판독 서비스",
        }
    }

    pub(super) fn values(self,state:&State)->Vec<&str> {
        let v=&state.draft.current;
        match self {
            Self::Source(i)=>v.list(MEDIA[i]).into_iter().map(Provider::name).collect(),
            Self::Region(i)=>{
                let mut values:Vec<&str>=api::PROVIDER_OPTIONS[i].to_vec();
                if !values.contains(&v.options[i].as_str()) {
                    // An existing two-letter country may be outside the quick list.
                    values.push(v.options[i].as_str());
                }
                values
            }
            Self::Engine=>ENGINES.to_vec(),
        }
    }

    pub(super) fn index(self,state:&State)->usize {
        let v=&state.draft.current;
        let current=match self {
            Self::Source(i)=>v.preferences[MEDIA[i].kind()].name(),
            Self::Region(i)=>v.options[i].as_str(),
            Self::Engine=>v.ai,
        };
        self.values(state).iter().position(|&name|name==current).unwrap_or_default()
    }

    pub(super) fn select(self,state:&mut State,index:usize) {
        let v=&mut state.draft.current;
        match self {
            Self::Source(i)=>{
                let media=MEDIA[i];
                if let Some(&source)=v.list(media).get(index) {
                    v.preferences.insert(media.kind(),source);
                }
            }
            Self::Region(i)=>if let Some(value)=api::PROVIDER_OPTIONS[i].get(index) {
                v.options[i]=(*value).into();
            }
            Self::Engine=>if let Some(engine)=ENGINES.get(index) {v.ai=engine;},
        }
    }
}

fn urls(provider:Option<Provider>)->(Key,Option<Key>) {
    match provider {
        Some(p)=>p.guide(),
        None=>api::NAVER_PHOTO,
    }
}
