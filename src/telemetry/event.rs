//! Only closed categories can enter the queue. No path, title, note, query,
//! stack, account name, free-form message or text from a book fits in a record.
use chrono::{DateTime,Utc};
use serde_json::{Value,json};
use std::time::Duration;
use uuid::Uuid;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) enum Channel { Error,Usage }

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum Area { Main,Viewer }

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum Fault { Render,Open,Io,Worker,Settings,Stall,Operation }

impl Fault {
    pub(crate) fn classify(error:&anyhow::Error,other:Self)->Option<Self>{
        use std::io::ErrorKind::*;
        let Some(e)=error.downcast_ref::<std::io::Error>() else{return Some(other);};
        match e.kind(){
            NotFound|PermissionDenied|StorageFull|Interrupted|AlreadyExists|InvalidInput|NotADirectory
            |IsADirectory|ReadOnlyFilesystem|QuotaExceeded=>None,
            _=>Some(Self::Io),
        }
    }

    fn details(self)->(&'static str,&'static str){
        match self{
            Self::Render=>("RENDER_FAILED","Could not render window contents"),
            Self::Open=>("VIEWER_OPEN_FAILED","Could not open viewer"),
            Self::Io=>("IO_ERROR","Unexpected input or output failure"),
            Self::Worker=>("WORKER_FAILED","Background worker stopped unexpectedly"),
            Self::Settings=>("CONFIG_SAVE_FAILED","Could not save settings"),
            Self::Stall=>("UNRESPONSIVE","Application event loop did not respond"),
            Self::Operation=>("TASK_FAILED","Operation did not finish"),
        }
    }
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum Feature { Organizer,Renamer,Metadata,Cleaner,Export,Save,Import,Optimize,Viewer,Sharing }

impl Feature {
    fn key(self)->&'static str{
        match self{
            Self::Organizer=>"archive-organizer",Self::Renamer=>"archive-renamer",Self::Metadata=>"metadata-save",
            Self::Cleaner=>"text-cleaner",Self::Export=>"epub-export",Self::Save=>"epub-save",Self::Import=>"epub-import",
            Self::Optimize=>"epub-optimize",Self::Viewer=>"viewer-open",Self::Sharing=>"sharing-start",
        }
    }
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum Format { Pdf,Epub,Comic,Text,Audio }

impl Format {
    pub(crate) fn book(path:&std::path::Path)->Self{
        if crate::audio::supports(path){return Self::Audio;}
        match path.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase().as_str(){
            "pdf"=>Self::Pdf,"epub"=>Self::Epub,"txt"=>Self::Text,_=>Self::Comic,
        }
    }
    fn key(self)->&'static str{
        match self{Self::Pdf=>"pdf",Self::Epub=>"epub",Self::Comic=>"comic",Self::Text=>"text",Self::Audio=>"audio"}
    }
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum Outcome { Completed,Cancelled,Failed }

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) enum Voice { System,Supertonic,Mini,Standard,Google }

impl Voice {
    fn key(self)->(&'static str,&'static str){
        match self{
            Self::System=>("system","system"),Self::Supertonic=>("supertonic","supertonic-3"),
            Self::Mini=>("openai","gpt-4o-mini-tts"),Self::Standard=>("openai","tts-1"),
            Self::Google=>("google","google-cloud-default"),
        }
    }
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) struct Key(&'static str);

impl Key {
    pub(super) fn menu(value:&str)->Option<Self>{
        ["folder","dashboard","authors","annotations","organizer","renamer","metadata","tools","sharing",
            "releases","settings"].into_iter().find(|&s|s==value).map(Self)
    }
    pub(super) fn tool(value:&str)->Option<Self>{
        ["text-cleaner","epub-editor","filename-optimizer","cover-editor","epub-optimizer"]
            .into_iter().find(|&s|s==value).map(Self)
    }
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) enum Usage {
    Active,
    Menu(Key),
    Tool(Key),
    Refresh,
    Started(Feature,Option<Format>),
    Ended(Feature,Outcome,Duration),
    Speech(Format,Voice),
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) struct Report {
    pub area:Area,
    pub fault:Fault,
    pub feature:Option<Feature>,
    pub format:Option<Format>,
    pub quitting:bool,
    pub last:Option<(Key,bool)>,
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) enum Event { Error(Report),Usage(Usage) }

impl Event {
    pub(super) fn channel(self)->Channel{
        match self{Self::Error(_)=>Channel::Error,Self::Usage(_)=>Channel::Usage}
    }
}

#[derive(Clone,Copy,Debug)]
pub(super) struct Record {
    pub epoch:u64,
    pub event:Event,
    pub at:DateTime<Utc>,
    pub language:usize,
}

const PLATFORM:&str=if cfg!(target_os="macos"){"darwin"}else if cfg!(windows){"win32"}else{"linux"};
const VERSION:&str=env!("CARGO_PKG_VERSION");

impl Usage {
    pub(super) fn body(self,record:&Record,id:Uuid,token:&str)->Vec<u8>{
        let mut props=json!({
            "distinct_id":id.to_string(),"app_version":VERSION,"os":PLATFORM,
            "app_language":crate::interface::LANGUAGES.get(record.language).map_or("ko",|a|a.0),
            "$process_person_profile":false,"$geoip_disable":true,"$ip":null
        });
        let name=match self{
            Self::Active=>"app_active",
            Self::Menu(key)=>{
                props["menu"]=key.0.into();
                props["source"]="navigation".into();
                "menu_opened"
            }
            Self::Tool(key)=>{
                props["tool"]=key.0.into();
                props["source"]="catalog".into();
                "tool_opened"
            }
            Self::Refresh=>{
                props["feature"]="daily-recommendation-refresh".into();
                props["source"]="navigation".into();
                "feature_used"
            }
            Self::Started(feature,format)=>{
                props["feature"]=feature.key().into();
                if let Some(fmt)=format{props["format"]=fmt.key().into();}
                "feature_started"
            }
            Self::Ended(feature,outcome,elapsed)=>{
                props["feature"]=feature.key().into();
                props["duration_ms"]=u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX).into();
                match outcome{
                    Outcome::Completed=>"feature_completed",Outcome::Cancelled=>"feature_cancelled",
                    Outcome::Failed=>"feature_failed",
                }
            }
            Self::Speech(format,voice)=>{
                let (engine,model)=voice.key();
                props["feature"]="viewer-tts".into();
                props["format"]=format.key().into();
                props["tts_model"]=model.into();
                props["tts_engine"]=engine.into();
                "viewer_tts_used"
            }
        };
        json!({"api_key":token,"event":name,"uuid":Uuid::new_v4().to_string(),"properties":props,
            "timestamp":record.at.to_rfc3339()}).to_string().into_bytes()
    }
}

impl Report {
    fn tags(self)->Value{
        let area=match self.area{Area::Main=>"main",Area::Viewer=>"viewer"};
        let source=match self.fault{Fault::Stall=>"renderer-unresponsive",Fault::Open=>"viewer-load",_=>area};
        let mut tags=json!({"os":PLATFORM,"source":source,"window_type":area,
            "app_lifecycle":if self.quitting{"quitting"}else{"running"},"code":self.fault.details().0});
        if let Some(feature)=self.feature {tags["feature"]=feature.key().into();}
        if let Some(format)=self.format {tags["format"]=format.key().into();}
        if self.area==Area::Main && let Some((tab,busy))=self.last{
            tags["menu"]=tab.0.into();
            tags["task_state"]=if busy{"busy"}else{"idle"}.into();
        }
        tags
    }

    // An envelope contains one event. No default SDK integration, session,
    // breadcrumbs, machine identifier, hostname or captured exception text.
    pub(super) fn body(self,record:&Record,dsn:&str,packaged:bool)->Vec<u8>{
        let id=Uuid::new_v4().simple().to_string();
        let header=json!({"event_id":id,"dsn":dsn});
        let (code,message)=self.fault.details();
        let tags=self.tags();
        let payload=json!({
            "event_id":id,"timestamp":record.at.timestamp_millis() as f64/1000.,
            "platform":"native","level":"error","release":format!("bookmanager@{VERSION}"),
            "environment":if packaged{"production"}else{"development"},"tags":tags,
            "fingerprint":["bookmanager",self.feature.map_or("app",Feature::key),tags["source"],code],
            "exception":{"values":[{"type":"Error","value":format!("Error ({code}): {message}")}]}
        }).to_string();
        let item=json!({"type":"event","length":payload.len()});
        format!("{header}\n{item}\n{payload}\n").into_bytes()
    }
}
