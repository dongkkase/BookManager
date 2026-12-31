//! Search and metadata settings share the Apply and Cancel boundary.
use super::*;
use crate::{providers as api,providers::Provider,publication::metadata::{Media,Key}};

mod view;
mod cards;
mod input;
mod filters;
#[cfg(feature="visual-checks")]
mod probe;

const MIN_RULE_HEIGHT:f32=155.;
const RULE_HINTS:[&str;3]=[
    "Shounen, 소년만화 -> 소년\nAction -> 액션",
    "Shounen, Shonen -> Shonen\nAction -> Action",
    "Shounen, 少年漫画 -> 少年\nAction -> アクション",
];
const MEDIA:[Media;4]=[Media::Comic,Media::Book,Media::Pdf,Media::Audio];
const ENGINES:[Key;2]=["Gemini","OpenAI"];
const REGIONS:[Key;5]=["iTunes 국가","iTunes 표지 해상도","Kobo 스토어 국가","Kobo 도서 언어","Audible / AudNexus 지역"];
#[derive(Clone,Copy,PartialEq,Eq)]
pub(super) enum Choice {
    Source(usize),
    Region(usize),
    Engine,
    Media,
}

#[derive(Clone,Copy,PartialEq,Eq)]
pub(super) enum Action {
    Switch(Provider),
    Help(Option<Provider>),
    Edit(usize),
    Remove(usize,usize),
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
    rule_height:f32,
    pub(super) reveal:Option<usize>,
    cards:cards::Cards,
    bound:bool,
    media:usize,
    pending:[bool;3],
    dialog:Option<Dialog>,
    help_scroll:ScrollHandle,
}

impl State {
    pub fn new(settings:api::Policy,cx:&mut Context<Desk>)->Self {
        let fields=["gemini-2.5-flash","gpt-4.1-mini",RULE_HINTS[interface::current()],
            "입력 후 Enter...","입력 후 Enter...","입력 후 Enter..."]
            .map(|hint|cx.new(|cx|TextInput::new(hint,cx)));
        for (i,field) in fields.iter().enumerate() {
            cx.observe(field,move|s,input,cx|{
                let p=&mut s.prefs;
                if p.opened && p.ready && let Some(state)=&mut p.search
                    && state.fields[i]==input && state.sync(i,cx)
                {
                    if i>=3 && state.pending[i-3] {
                        p.form.terms[i-3].scroll_to_item(state.terms()[i-3].len());
                    }
                    p.changed();
                    cx.notify();
                }
            }).detach();
        }
        Self {draft:api::Draft::new(settings),fields,rule_height:MIN_RULE_HEIGHT,reveal:None,cards:cards::Cards::default(),bound:false,media:0,pending:[false;3],dialog:None,help_scroll:ScrollHandle::new()}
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
            let pending=!text.trim().is_empty();
            if pending==self.pending[i-3] {return false;}
            self.pending[i-3]=pending;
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
        let hint=RULE_HINTS[interface::current()];
        let height=self.rule_height-18.;
        self.fields[2].update(cx,|input,cx|input.textarea(height,interface::size(16.),cx));
        if self.fields[2].read(cx).placeholder.as_ref()!=hint {
            self.fields[2].update(cx,|input,cx|{input.placeholder=hint.into();cx.notify();});
        }
        self.finish_terms(false,w,cx);
    }

    pub fn acknowledge(&mut self,sent:&api::Draft,saved:api::Policy,w:&mut Window,cx:&mut Context<Desk>) {
        self.draft.acknowledge(sent,saved);
        if self.bound {self.bind(w,cx);}
    }

    fn bind(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        let state=&self.draft.current;
        for (i,field) in self.fields[..3].iter().enumerate() {
            let value=match i {
                0|1=>state.models[i].clone(),
                _=>state.tag_rules.clone(),
            };
            if self.bound {
                let input=field.read(cx);
                let text=input.content.as_ref();
                if text==value || input.marked_range.is_some() || (i<2 && text.trim()==value) {continue;}
            }
            field.update(cx,|input,cx|{
                input.set(&value,w,cx);
                if i==2 {input.move_to(0,w,cx);}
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
                let key_actions=|i:usize|{
                    let key=api::API_FIELDS[i].0;
                    let clear=self.draft.staged(key).is_some() || self.draft.current.keys_present.contains(key);
                    Secret::Search(i).actions(clear)
                };
                fields.push(item(Help(None)));
                fields.extend(key_actions(4));
                fields.extend(key_actions(5));
                for p in api::ALL {
                    if let Some(key)=p.key() && let Some(i)=api::API_FIELDS.iter().position(|v|v.0==key) {
                        fields.extend(key_actions(i));
                    }
                    fields.push(item(Switch(p)));
                    fields.push(item(Help(Some(p))));
                    for &i in regions(p) {fields.push(select(Choice::Region(i)));}
                }
            }
            2=>{
                let engine=self.engine();
                let key=api::API_FIELDS[6+engine].0;
                fields.push(select(Choice::Engine));
                fields.extend(Secret::Search(6+engine).actions(self.draft.staged(key).is_some() || self.draft.current.keys_present.contains(key)));
            }
            3=>fields.push(item(Edit(2))),
            4=>{
                fields.push(select(Choice::Media));
                for (group,terms) in self.terms().iter().enumerate() {
                    fields.extend((0..terms.len()).map(|index|item(Remove(group,index))));
                    fields.push(item(Edit(group+3)));
                }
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

// Match legacy2 Intl.DisplayNames. Region codes are uppercase in this
// table, language codes lowercase. Existing iTunes entries may be outside
// the quick list, so unknown codes still display as entered.
fn locale_name(code:&str,language:usize)->Option<Key> {
    use std::{collections::HashMap,sync::OnceLock};
    static NAMES:OnceLock<HashMap<Key,[Key;3]>>=OnceLock::new();
    let names=NAMES.get_or_init(||include_str!("../../assets/provider-names.tsv").lines().filter_map(|line|{
        let mut fields=line.split('\t');
        Some((fields.next()?,[fields.next()?,fields.next()?,fields.next()?]))
    }).collect());
    names.get(code)?.get(language).copied()
}

pub(super) fn region_caption(i:usize,value:&str)->String {
    let name=match (i,value) {
        (1,"high")=>Some(interface::tr("고해상도")),
        (1,"standard")=>Some(interface::tr("기본 해상도")),
        (3,"all")=>Some(interface::tr("모든 언어")),
        (3,_)=>locale_name(value,interface::current()),
        _=>locale_name(&value.to_ascii_uppercase(),interface::current()),
    };
    name.unwrap_or(value).to_owned()
}

impl Choice {
    pub(super) fn title(self)->Key {
        match self {
            Self::Source(i)=>["만화책","전자책","PDF","오디오북"][i],
            Self::Region(i)=>REGIONS[i],
            Self::Media=>"책 유형",
            Self::Engine=>"AI 모델 선택:",
        }
    }

    pub(super) fn values(self,state:&State)->Vec<&str> {
        let v=&state.draft.current;
        match self {
            Self::Source(i)=>v.list(MEDIA[i]).into_iter().map(Provider::display_name).collect(),
            Self::Region(i)=>{
                let mut values:Vec<&str>=api::PROVIDER_OPTIONS[i].to_vec();
                if !values.contains(&v.options[i].as_str()) {
                    // An existing two-letter country may be outside the quick list.
                    values.push(v.options[i].as_str());
                }
                values
            }
            Self::Media=>api::TYPES.into_iter().map(api::type_name).collect(),
            Self::Engine=>ENGINES.to_vec(),
        }
    }

    pub(super) fn index(self,state:&State)->usize {
        let v=&state.draft.current;
        let current=match self {
            Self::Source(i)=>v.preferences[MEDIA[i].kind()].display_name(),
            Self::Region(i)=>v.options[i].as_str(),
            Self::Media=>return state.media,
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
            Self::Media=>if index<api::TYPES.len() {state.media=index;},
            Self::Engine=>if let Some(engine)=ENGINES.get(index) {v.ai=engine;},
        }
    }
}

fn links(source:Option<Provider>)->Vec<(String,Key)> {
    let (guide,register)=source.map_or(api::NAVER_PHOTO,Provider::guide);
    let mut links=vec![];
    if let Some(url)=register {
        let title=source.map_or("NAVER API HUB",Provider::display_name);
        links.push((format!("{} · {}",interface::tr(title),interface::tr("API 등록 / 키 발급")),url));
    }
    if register!=Some(guide) && !guide.is_empty() {
        let title=source.map_or_else(||interface::tr("NAVER API HUB 공식 등록 안내").to_owned(),
            |p|format!("{} · {}",interface::tr(p.display_name()),interface::tr("설정 안내 / 사이트")));
        links.push((title,guide));
    }
    links
}

#[cfg(test)]
mod tests {
    use super::{api,interface,region_caption,Provider};

    #[test]
    fn option_labels_keep_country_and_language_codes_separate() {
        for lang in 0..interface::LANGUAGES.len() {
            interface::with_language(lang,||{
                for (i,choices) in api::PROVIDER_OPTIONS.iter().enumerate() {
                    for &code in *choices {
                        let label=region_caption(i,code);
                        assert!(!label.is_empty());
                        assert_ne!(label,code);
                    }
                }
            });
        }
        interface::with_language(0,||{
            assert_eq!(region_caption(0,"DK"),"덴마크");
            assert_eq!(region_caption(2,"de"),"독일");
            assert_eq!(region_caption(3,"de"),"독일어");
            assert_eq!(region_caption(4,"uk"),"영국");
            assert_eq!(region_caption(0,"XX"),"XX");
        });
        assert_eq!((Provider::Vine.name(),Provider::Vine.display_name()),("Vine","Comic Vine"));
        assert_eq!((Provider::Anilist.name(),Provider::Anilist.display_name()),("Anilist","AniList"));
    }
}
