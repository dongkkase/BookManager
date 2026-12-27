use super::*;

#[derive(Clone,Copy,PartialEq,Eq,Debug,Hash)]
pub(crate) enum Kind {Image,Font,Audio,Text,Other}

impl Kind {
    pub const ALL:[Self;5]=[Self::Image,Self::Font,Self::Text,Self::Audio,Self::Other];
    pub fn title(self)->&'static str {
        match self {Self::Image=>"이미지",Self::Font=>"폰트",Self::Audio=>"오디오",Self::Text=>"본문·스타일",Self::Other=>"기타"}
    }
    pub(super) fn classify(media:&str,name:&str)->Self {
        if media.starts_with("image/") {Self::Image}
        else if media.contains("font") || media.contains("opentype") || media.contains("woff")
            || matches!(extension(Path::new(name)).as_str(),"otf"|"ttf"|"woff"|"woff2") {Self::Font}
        else if media.starts_with("audio/") {Self::Audio}
        else if media.starts_with("text/") || media.contains("xml") || media.contains("ncx") || media.contains("opf") {Self::Text}
        else {Self::Other}
    }
}

#[derive(Clone,Copy,Default,PartialEq,Eq)]
pub(crate) struct Exception {
    pub enable:Option<bool>,
    pub remove:Option<bool>,
    pub quality:Option<u8>,
    pub dimension:Option<u32>,
}

#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub(crate) struct General {
    pub manual:bool,
    pub images:bool,
    pub fonts:bool,
    pub repack:bool,
    pub cover_excluded:bool,
    pub quality:u8,
    pub dimension:u32,
    pub remove:[bool;3],
}

impl Default for General {
    fn default()->Self {
        Self{manual:false,images:true,fonts:true,repack:true,cover_excluded:true,quality:82,dimension:2048,remove:[false;3]}
    }
}

pub(crate) fn dimension(n:u32)->u32 {if n==0 {0} else {n.clamp(256,8192)}}

#[derive(Clone,PartialEq,Eq,Default)]
pub(crate) struct Settings {
    pub general:General,
    pub resources:HashMap<String,Exception>,
}

#[derive(Clone,Copy,Debug)]
pub(crate) struct Action {
    pub remove:bool,
    pub convert:bool,
    pub repack:bool,
    pub quality:u8,
    pub dimension:u32,
}

#[derive(Clone,Copy,Default)]
pub(crate) struct Estimate {
    pub likely:u64,
    pub maximum:u64,
    pub candidates:[usize;3],
    pub candidate_bytes: [u64; 3],
    pub remove:[usize;3],
    pub bytes:[u64;3],
    pub total:[u64;5],
}

impl Settings {
    pub fn preset(&mut self,i:usize) {
        let mut general=General{manual:self.general.manual,..Default::default()};
        match i {
            1=>{general.quality=72;general.dimension=1600;}
            2=>general.images=false,
            _=>{}
        }
        self.resources.clear();
        self.general=general;
    }

    pub fn action(&self,resource:&Resource,fixed:bool)->Action {
        let g=self.general;
        let one=if g.manual {self.resources.get(&resource.name).copied().unwrap_or_default()}
            else {Exception::default()};
        let remove=resource.removable() && one.remove.unwrap_or_else(||g.remove[resource.kind as usize]);
        let convert=!remove && !resource.encrypted && (!resource.cover || !g.cover_excluded)
            && one.enable!=Some(false) && resource.reason.is_empty() && match resource.kind {
                Kind::Image=>g.images,
                Kind::Font=>g.fonts,
                _=>false,
            };
        Action{remove,convert,quality:one.quality.unwrap_or(g.quality).clamp(40,100),
            dimension:if fixed && !g.manual {0} else {dimension(one.dimension.unwrap_or(g.dimension))},
            repack:g.repack && resource.repackable() && !remove}
    }

    pub fn estimate(&self,book:&Analysis)->Estimate {
        let mut result=Estimate::default();
        let mut savings=0.;
        let mut deleted=0;
        for r in &book.resources {
            let i=r.kind as usize;
            let action=self.action(r,book.fixed);
            result.total[i]+=r.packed;
            if r.removable() {
                result.candidates[i] += 1;
                result.candidate_bytes[i] += r.packed;
            }
            if action.remove {
                deleted+=r.packed;
                result.remove[i]+=1;
                result.bytes[i]+=r.packed;
                continue;
            }
            let reduction=if action.convert && r.kind==Kind::Image {
                let long=r.dimensions.map_or(0,|(w,h)|w.max(h));
                let scale=if action.dimension==0 || long==0 {1.} else {(action.dimension as f64/long as f64).min(1.)};
                if r.media=="image/jpeg" {
                    let by_quality=((100-action.quality) as f64/90.).min(0.55);
                    1.-scale*scale*(1.-by_quality)
                } else {(1.-scale*scale)*0.90}
            } else if action.convert && r.kind==Kind::Font {0.12}
            else if action.repack && r.kind==Kind::Text {if r.size==r.packed {0.65} else {0.08}}
            else {0.};
            savings+=r.packed as f64*reduction.clamp(0.,0.95);
        }
        result.likely=book.stamp.size.min(deleted+(savings/2.).round() as u64);
        result.maximum=book.stamp.size.min(deleted+savings.round() as u64);
        result
    }
}
