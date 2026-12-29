//! Typefaces chosen by the reader. Only family names from the system's
//! font database can open a local file. EPUB CSS cannot call this resolver.
use super::*;
use crate::epub::Layout;
use std::sync::OnceLock;

pub const BUNDLED:[&str;4]=["Noto Sans KR","Nanum Gothic","Nanum Gothic Coding","Jua"];

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Typeface {
    name:[u8;128],
    enabled:bool,
    face:Option<u16>,
}

impl Default for Typeface {
    fn default()->Self {Self{name:[0;128],enabled:false,face:None}}
}

fn valid(s:&str)->bool {
    s.len()<=128 && !s.chars().any(char::is_control) && !s.contains(['/', '\\', ':'])
}

impl Typeface {
    pub fn selected(value:&str)->Self {
        let mut result=Self{enabled:true,..Default::default()};
        let value=value.trim();
        if valid(value) {result.name[..value.len()].copy_from_slice(value.as_bytes());}
        result
    }

    fn label(&self)->&str {
        std::str::from_utf8(&self.name).unwrap_or_default().trim_end_matches('\0')
    }

    pub(crate) fn family(&self)->Option<u16> {self.face}
}

pub(super) struct Selected {
    name:String,
    at:usize,
    id:u16,
}

fn installed()->&'static fontdb::Database {
    static INSTALLED:OnceLock<fontdb::Database>=OnceLock::new();
    INSTALLED.get_or_init(||{
        let mut db=fontdb::Database::new();
        db.load_system_fonts();
        db
    })
}

pub fn installed_families()->Vec<String> {
    let mut names=installed().faces().filter_map(|face|face.families.first().map(|f|&f.0))
        .filter(|name|!name.starts_with('.') && valid(name) && !name.is_empty() && !BUNDLED.contains(&name.as_str()))
        .cloned().collect::<Vec<_>>();
    names.sort_by_cached_key(|name|name.to_lowercase());
    names.dedup();
    names
}

fn system_face(name:&str,weight:u16)->Option<Font> {
    let db=installed();
    let query=fontdb::Query{families:&[fontdb::Family::Name(name)],weight:fontdb::Weight(weight),..Default::default()};
    let id=db.query(&query)?;
    let face=db.face(id)?;
    let fontdb::Source::File(path)=&face.source else {return None;};
    const MAX:u64=40*1024*1024;
    let meta=std::fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.len()>MAX {return None;}
    use std::io::Read;
    let mut data=Vec::new();
    File::open(path).ok()?.take(MAX+1).read_to_end(&mut data).ok()?;
    if data.len() as u64!=meta.len() {return None;}
    Font::new(Arc::new(Data::Embedded(data)),face.index)
}

fn files(name:&str)->&'static [(u16,&'static [u8])] {
    macro_rules! asset {
        ($file:literal)=>{include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),"/assets/reader-fonts/",$file,".ttf")) as &[u8]};
    }
    match name {
        "Nanum Gothic"=>&[(400,asset!("NanumGothic-Regular")),(700,asset!("NanumGothic-Bold")),(800,asset!("NanumGothic-ExtraBold"))],
        "Nanum Gothic Coding"=>&[(400,asset!("NanumGothicCoding-Regular")),(700,asset!("NanumGothicCoding-Bold"))],
        "Jua"=>&[(400,asset!("Jua-Regular"))],
        "Noto Sans KR"=>&[(400,asset!("NotoSansKR-Regular"))],
        _=>&[],
    }
}

impl Fonts {
    pub fn choices(&self)->Vec<String> {
        let mut list=self.linked.values().flat_map(|m|m.iter()).map(|(name,&id)|(id,name))
            .filter(|(_,name)|valid(name)).collect::<Vec<_>>();
        list.sort_by_key(|v|v.0);
        let mut found=std::collections::HashSet::new();
        list.into_iter().filter(|(_,name)|found.insert(*name)).map(|(_,name)|self.labels.get(name).unwrap_or(name).clone()).collect()
    }

    pub(super) fn reader_noto(&self, font: u8) -> bool {
        self.selected.as_ref().is_some_and(|face| face.at == font as usize && face.name == "Noto Sans KR")
    }

    fn choose(&mut self,label:&str)->u16 {
        let name=label.to_lowercase();
        if let Some(embedded)=self.linked.values().flat_map(|m|m.iter())
            .filter(|(key,_)|name.is_empty() || **key==name).map(|(_,&id)|id).min() {return embedded;}
        let label=match name.as_str() {
            ""|"noto sans kr"=>"Noto Sans KR",
            "nanumgothic"|"nanum gothic"|"나눔고딕"=>"Nanum Gothic",
            "nanumgothiccoding"|"nanum gothic coding"|"나눔고딕코딩"=>"Nanum Gothic Coding",
            "jua"|"배민 주아"=>"Jua",
            _=>label,
        };
        if let Some(active)=&self.selected && active.name==label {return active.id;}
        if let Some(old)=self.selected.take() {
            self.fonts.truncate(old.at);
            self.families.truncate(old.id as usize);
        }
        if files(label).is_empty() && let Some(&id)=self.names.get(&name) {return id;}
        let at=self.fonts.len();
        let id=self.families.len() as u16;
        let mut members=Vec::new();
        let mut add=|font:Font,weight:u16|{
            let face=self.fonts.len() as u8;
            self.fonts.push(font);
            members.push(Member{face,weight,italic:false});
        };
        if files(label).is_empty() {
            for weight in [400,700] {
                if let Some(font)=system_face(label,weight) {add(font,weight);}
            }
        } else {
            for &(weight,bytes) in files(label) {
                if let Some(font)=Font::new(Arc::new(Data::Asset(bytes)),0) {add(font,weight);}
            }
        }
        if members.is_empty() {return 3;}
        self.families.push(Family(members,vec![]));
        self.selected=Some(Selected{name:label.into(),at,id});
        id
    }

    pub fn activate(&mut self,layout:&mut Layout) {
        if layout.optimized && layout.typeface.enabled {
            layout.typeface.face=Some(self.choose(layout.typeface.label()));
        }
    }
}
