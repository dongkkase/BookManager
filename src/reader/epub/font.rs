use super::{container::{Package, resolve}, css::{self, Style}};
#[cfg(target_os = "macos")]
use memmap2::Mmap;
use rustybuzz::{Face, UnicodeBuffer};
use std::{collections::HashMap, fs::File, sync::Arc};
use swash::{FontRef, CacheKey, scale::{Render, ScaleContext, Source, StrikeWith, image::{Image,Content}}, zeno::{Angle, Transform, Vector}};

mod picker;
pub use picker::{BUNDLED,Typeface,installed_families};

enum Data {
    #[cfg(target_os = "macos")]
    System(Mmap),
    Asset(&'static [u8]),
    Embedded(Vec<u8>),
}

impl Data {
    fn slice(&self)->&[u8] {
        match self {
            #[cfg(target_os = "macos")]
            Self::System(a)=>a,
            Self::Asset(a)=>a, Self::Embedded(a)=>a,
        }
    }

    #[cfg(target_os = "macos")]
    fn system(path:&'static str) -> Option<Arc<Data>> {
        // These constants refer exclusively to Apple's read-only system volume.
        // Files supplied by books and user fonts are never memory mapped.
        let file=File::open(format!("/System/Library/Fonts/{path}")).ok()?;
        let map=unsafe { Mmap::map(&file).ok()? };
        Some(Arc::new(Self::System(map)))
    }

    #[cfg(windows)]
    fn system(path: &'static str) -> Option<Arc<Data>> {
        let name = match path {
            "Supplemental/Times New Roman.ttf" => "times.ttf",
            "Supplemental/Times New Roman Bold.ttf" => "timesbd.ttf",
            "Supplemental/Arial.ttf" => "arial.ttf",
            "Supplemental/Arial Bold.ttf" => "arialbd.ttf",
            "Supplemental/AppleMyungjo.ttf" => "batang.ttc",
            "AppleSDGothicNeo.ttc" => "malgun.ttf",
            "Apple Color Emoji.ttc" => "seguiemj.ttf",
            "Apple Symbols.ttf" => "seguisym.ttf",
            "Supplemental/Songti.ttc" => "simsun.ttc",
            "ヒラギノ角ゴシック W3.ttc" => "meiryo.ttc",
            _ => return None,
        };
        let path = std::path::PathBuf::from(std::env::var_os("SystemRoot")?).join("Fonts").join(name);
        let file = File::open(path).ok()?;
        let info = file.metadata().ok()?;
        if !info.is_file() || info.len() > 32 * 1024 * 1024 { return None; }
        use std::io::Read;
        let mut bytes = Vec::new();
        file.take(32 * 1024 * 1024).read_to_end(&mut bytes).ok()?;
        Some(Arc::new(Self::Embedded(bytes)))
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    fn system(_: &'static str) -> Option<Arc<Data>> { None }
}

struct Font {
    data:Arc<Data>,
    index:u32,
    offset:u32,
    key:CacheKey,
}

impl Font {
    fn new(data:Arc<Data>,index:u32) -> Option<Self> {
        let face=FontRef::from_index(data.slice(),index as usize)?;
        Face::from_slice(data.slice(),index)?;
        let (offset,key)=(face.offset,face.key);
        Some(Self{data,index,offset,key})
    }

    fn reference(&self) -> FontRef<'_> {
        FontRef{data:self.data.slice(),offset:self.offset,key:self.key}
    }
}

#[derive(Clone, Copy)]
struct Member {
    face: u8,
    weight: u16,
    italic: bool,
}

#[derive(Default)]
struct Family(Vec<Member>,Vec<(std::ops::RangeInclusive<u32>,Member)>);

fn unicode_ranges(value:&str)->Vec<std::ops::RangeInclusive<u32>> {
    value.split(',').take(128).filter_map(|range|{
        let code=range.trim().strip_prefix("u+").or_else(||range.trim().strip_prefix("U+"))?;
        let (lo,hi)=code.split_once('-').unwrap_or((code,code));
        if lo.len()>6 || hi.len()>6 {return None;}
        let lo=u32::from_str_radix(&lo.replace('?', "0"),16).ok()?;
        let hi=u32::from_str_radix(&hi.replace('?', "f"),16).ok()?.min(0x10ffff);
        (lo<=hi).then_some(lo..=hi)
    }).collect()
}

impl Family {
    fn pair(regular: u8, bold: u8) -> Self {
        Self(vec![Member{face: regular, weight: 400, italic: false},
            Member{face: bold, weight: 700, italic: false}],vec![])
    }

    fn pick(&self, weight: u16, italic: bool, ch:Option<char>) -> u8 {
        let conditional=self.1.iter().rev().filter_map(|(range,font)|{
            range.contains(&(ch? as u32)).then_some(font)
        });
        conditional.chain(self.0.iter().rev()).min_by_key(|f| {
            // CSS prefers 500 over 300 for 400; above 500 search heavier faces first.
            let rank = if (400..=500).contains(&weight) {
                if (weight..=500).contains(&f.weight) { 0 } else if f.weight < weight { 1 } else { 2 }
            } else {
                u8::from((weight < 400 && f.weight > weight) || (weight > 500 && f.weight < weight))
            };
            (italic != f.italic, rank, f.weight.abs_diff(weight))
        }).map_or(if ch.is_some() {u8::MAX}else{6}, |f| f.face)
    }
}

pub struct Fonts {
    selected:Option<picker::Selected>,
    labels:HashMap<String,String>,
    fonts: Vec<Font>,
    families: Vec<Family>,
    fallback: Vec<u8>,
    emoji: Option<u8>,
    names: HashMap<String,u16>,
    linked: HashMap<String,HashMap<String,u16>>,
}

fn weight_index(data:&Data, target:u16)->u32 {
    let bytes=data.slice();
    (0..ttf_parser::fonts_in_collection(bytes).unwrap_or(1)).filter_map(|idx|{
        let face=ttf_parser::Face::parse(bytes,idx).ok()?;
        Some((face.is_italic(),face.weight().to_number().abs_diff(target),idx))
    }).min().map_or(0,|pair|pair.2)
}

impl Fonts {
    pub fn system() -> Self {
        let base=Arc::new(Data::Asset(include_bytes!("../../../assets/Reader500.ttf")));
        let bold=Arc::new(Data::Asset(include_bytes!("../../../assets/Reader700.ttf")));
        let mut fonts=vec![];
        let kr=Data::system("AppleSDGothicNeo.ttc");
        for (i,name) in ["Supplemental/Times New Roman.ttf","Supplemental/Times New Roman Bold.ttf",
            "Supplemental/Arial.ttf","Supplemental/Arial Bold.ttf","Supplemental/AppleMyungjo.ttf",
            "Supplemental/AppleMyungjo.ttf","",""].into_iter().enumerate() {
            let fallback=if i%2==0 {&base} else {&bold};
            let data=if name.is_empty() {kr.clone()} else {Data::system(name)};
            let font=data.and_then(|data|{
                let index=weight_index(&data,if i%2==0 {400}else{700});
                Font::new(data,index)
            }).unwrap_or_else(||Font::new(fallback.clone(),0).expect("bundled font"));
            fonts.push(font);
        }
        fonts.push(Font::new(base,0).expect("regular"));
        fonts.push(Font::new(bold,0).expect("bold"));
        let mut families = vec![Family::pair(6,7),Family::pair(2,3),Family::pair(4,5),
            Family::pair(8,9),Family::pair(0,1)];
        if let Some(kr) = kr {
            for weight in [100,200,300,500,600,800,900] {
                if let Some(face) = Font::new(kr.clone(), weight_index(&kr,weight)) {
                    families[0].0.push(Member{face:fonts.len() as u8,weight,italic:false});
                    fonts.push(face);
                }
            }
        }
        let mut fallback = vec![4,2,0];
        // macOS uses Helvetica before CJK fallback fonts for missing Latin
        // symbols, including the superscript and subscript figures.
        if let Some(face)=Data::system("Helvetica.ttc")
            .and_then(|data|Font::new(data.clone(),weight_index(&data,400))) {
            fallback.push(fonts.len() as u8);
            fonts.push(face);
        }
        if let Some(face)=Data::system("Supplemental/Songti.ttc")
            .and_then(|data|Font::new(data.clone(),weight_index(&data,400))) {
            fallback.push(fonts.len() as u8);
            fonts.push(face);
        }
        for file in ["Apple Symbols.ttf","CJKSymbolsFallback.ttc","STHeiti Light.ttc",
            "ヒラギノ角ゴシック W3.ttc","Supplemental/Arial Unicode.ttf"] {
            if let Some(face) = Data::system(file).and_then(|data| Font::new(data,0)) {
                fallback.push(fonts.len() as u8);
                fonts.push(face);
            }
        }
        let emoji=Data::system("Apple Color Emoji.ttc").and_then(|data|Font::new(data,0)).map(|font|{
            let id=fonts.len() as u8;
            fonts.push(font);
            fallback.push(id);
            id
        });
        #[cfg(not(target_os = "macos"))]
        if let Some(face) = Font::new(Arc::new(Data::Asset(include_bytes!("../../../assets/NotoSansKR.ttf"))), 0) {
            fallback.push(fonts.len() as u8);
            fonts.push(face);
        }
        let mut result = Self{selected:None,labels:HashMap::new(),fonts,families,fallback,emoji,names:HashMap::new(),linked:HashMap::new()};
        for (name,id) in [("apple sd gothic neo",0),("applesdgothicneo",0),("sans-serif",0),
            ("system-ui",0),("-apple-system",0),("arial",1),("serif",2),("applemyungjo",2),
            ("apple 명조",2),("times new roman",4)] {
            result.names.insert(name.into(),id);
        }
        result
    }

    pub fn new(package:&mut Package)->Self {
        let mut result = Self::system();
        let mut sources = Vec::new();
        let mut seen = HashMap::new();
        let mut requested = String::new();
        for (path,css) in &package.styles {
            let has_fonts = *seen.entry(css.as_ptr()).or_insert_with(|| {
                let lower=css.to_lowercase();
                requested.push_str(&lower);
                lower.contains("@font-face")
            });
            if has_fonts {
                sources.push((path.clone(),css.clone()));
            }
        }
        // Styles in XHTML use the chapter path as the base URL.
        let selector = scraper::Selector::parse("style").unwrap();
        for section in &package.spine {
            if !section.html.contains("<style") && !section.html.contains("<STYLE") {continue;}
            let html = scraper::Html::parse_document(&section.html);
            for node in html.select(&selector).take(128) {
                let value = node.text().collect::<String>();
                if value.len()>1024*1024 {continue;}
                let lower = value.to_lowercase();
                if requested.len() < 12*1024*1024 {requested.push_str(&lower);}
                if lower.contains("@font-face") {
                    sources.push((section.path.clone(),Arc::from(value)));
                }
            }
        }
        result.local_faces(&requested);
        let mut files: HashMap<String,Option<u8>>=HashMap::new();
        let mut remaining = 112*1024*1024;
        for (path,style) in sources {
            for (sel,body) in css::rules(&style) {
                if !sel.eq_ignore_ascii_case("@font-face") || result.fonts.len()>=128 {continue;}
                let rules:HashMap<_,_>=css::declarations(&body).into_iter().collect();
                let (Some(family),Some(src))=(rules.get("font-family"),rules.get("src")) else {continue};
                let name=css::family_name(family);
                if name.is_empty() || name.len()>512 || result.families.len()>=2048 {continue;}
                let weight=rules.get("font-weight").and_then(|s|css::weight(s,400)).unwrap_or(400);
                let italic=rules.get("font-style").is_some_and(|s|matches!(s.as_str(),"italic"|"oblique"));
                for part in src.split("url(").skip(1).take(8) {
                    let Some((raw,_))=part.split_once(')') else {continue};
                    let Some(key)=resolve(&path,css::unquote(raw)) else {continue};
                    let face = files.entry(key.clone()).or_insert_with(|| {
                        let limit = remaining.min(24*1024*1024);
                        let bytes = package.archive.data(&key,limit).ok()?;
                        let bytes = if bytes.starts_with(b"wOFF") || bytes.starts_with(b"wOF2") {
                            super::woff::unpack(&bytes,limit)?
                        } else {bytes};
                        remaining -= bytes.len();
                        let font = Font::new(Arc::new(Data::Embedded(bytes)),0)?;
                        let id = result.fonts.len() as u8;
                        result.fonts.push(font);
                        Some(id)
                    });
                    let Some(face) = *face else {continue};
                    result.labels.entry(name.clone()).or_insert_with(||css::family_label(family));
                    let group = result.linked.entry(path.clone()).or_default();
                    let family = *group.entry(name.clone()).or_insert_with(|| {
                        result.families.push(Family::default());
                        (result.families.len()-1) as u16
                    });
                    let entry=&mut result.families[family as usize];
                    let member=Member{face,weight,italic};
                    if let Some(value)=rules.get("unicode-range") {
                        let room=4096usize.saturating_sub(entry.1.len());
                        for range in unicode_ranges(value).into_iter().take(room) {entry.1.push((range,member));}
                    }else{entry.0.push(member);}
                    break;
                }
            }
        }
        result
    }

    // Map common installed fonts without giving a document control of a file path.
    // Mutable user fonts are copied to bounded buffers; only system files use mmap.
    fn local_faces(&mut self, requested:&str) {
        for (names,regular,bold) in [
            (&["helvetica"][..],"Helvetica.ttc","Helvetica.ttc"),
            (&["times"][..],"Times.ttc","Times.ttc"),
            (&["applegothic","apple 고딕"][..],"Supplemental/AppleGothic.ttf","Supplemental/AppleGothic.ttf"),
            (&["georgia"][..],"Supplemental/Georgia.ttf","Supplemental/Georgia Bold.ttf"),
            (&["monospace","menlo"][..],"Menlo.ttc","Menlo.ttc"),
            (&["courier new"][..],"Supplemental/Courier New.ttf","Supplemental/Courier New Bold.ttf"),
            (&["nanumgothic","나눔고딕"][..],"NanumGothic.otf","NanumGothicBold.otf"),
            (&["nanummyeongjo","나눔명조"][..],"NanumMyeongjo.otf","NanumMyeongjoBold.otf"),
            (&["noto sans kr"][..],"NotoSansKR-Regular.otf","NotoSansKR-Bold.otf"),
            (&["noto serif kr"][..],"NotoSerifKR-Regular.otf","NotoSerifKR-Bold.otf"),
        ] {
            if !names.iter().any(|n|requested.contains(n)) {continue;}
            let mut family = Family::default();
            for (name,weight) in [(regular,400),(bold,700)] {
                let data = Data::system(name).or_else(|| {
                    let home = std::env::var_os("HOME")?;
                    let path = std::path::PathBuf::from(home).join("Library/Fonts").join(name);
                    let info = path.symlink_metadata().ok()?;
                    if !info.file_type().is_file() || info.len()>12*1024*1024 {return None;}
                    use std::io::Read;
                    let mut bytes = Vec::new();
                    File::open(path).ok()?.take(12*1024*1024).read_to_end(&mut bytes).ok()?;
                    Some(Arc::new(Data::Embedded(bytes)))
                });
                let Some(data)=data else {continue};
                let Some(font)=Font::new(data.clone(),weight_index(&data,weight)) else {continue};
                family.0.push(Member{face:self.fonts.len() as u8,weight,italic:false});
                self.fonts.push(font);
            }
            if !family.0.is_empty() {
                for name in names {self.names.insert(name.to_string(),self.families.len() as u16);}
                self.families.push(family);
            }
        }
    }

    pub fn names(&self, sources:&[(String,String)], chapter:&str)->HashMap<String,u16> {
        let mut map = self.names.clone();
        for (path,_) in sources {
            if let Some(linked)=self.linked.get(if path.is_empty(){chapter}else{path}) {
                map.extend(linked.clone());
            }
        }
        map
    }

    pub fn inline_fonts(&self,chapter:&str)->bool {self.linked.contains_key(chapter)}

    pub fn shaper(&self)->Shaper<'_> {
        let faces=self.fonts.iter().map(|f|Face::from_slice(f.data.slice(),f.index).unwrap()).collect();
        Shaper{faces,buffer:UnicodeBuffer::new(),lookup:HashMap::new(),families:&self.families,
            fallback:&self.fallback}
    }
}

use super::vertical::{SIDEWAYS,UPRIGHT,upright};

pub const UNDERLINE:u8=1;
pub const STRIKE:u8=8;
const ITALIC:u8=2;
const BOLD:u8=4;

#[derive(Clone, Copy)]
pub struct Glyph {
    pub x:f32,
    pub y:f32,
    pub advance:f32,
    pub size:f32,
    pub ink:u32,
    pub offset:u32,
    pub id:u16,
    pub font:u8,
    pub flags:u8,
}

pub struct Shaper<'a> {
    faces:Vec<Face<'a>>,
    buffer:UnicodeBuffer,
    families: &'a [Family],
    fallback: &'a [u8],
    lookup: HashMap<([u8;6],bool,char),u8>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Metrics {
    pub above: f32,
    pub below: f32,
    pub ascent: f32,
    pub descent: f32,
    pub middle: f32,
}

impl Metrics {
    pub fn height(self) -> f32 {self.above+self.below}
}

impl Shaper<'_> {
    fn face(&self, id: u16, style: Style) -> u8 {
        self.families.get(id as usize).unwrap_or(&self.families[0]).pick(style.weight,style.italic,None)
    }

    pub fn ascent(&self, glyph:Glyph) -> f32 {
        let face=&self.faces[glyph.font as usize];
        let scale=glyph.size/face.units_per_em().max(1) as f32;
        (f32::from(face.ascender())*scale).round().clamp(0.,glyph.size*4.)
    }

    pub fn unpaired_advance(&self,g:Glyph)->Option<f32> {
        let face=&self.faces[g.font as usize];
        let width=face.glyph_hor_advance(rustybuzz::ttf_parser::GlyphId(g.id))?;
        Some(f32::from(width)*(g.size/face.units_per_em().max(1) as f32))
    }

    pub fn metrics(&self, style: Style) -> Metrics {
        self.metrics_for(self.face(style.fonts[0],style),style)
    }

    pub fn metrics_for(&self, font:u8, style:Style) -> Metrics {
        let face = &self.faces[font as usize];
        let scale = style.size / face.units_per_em().max(1) as f32;
        let ascent = (f32::from(face.ascender())*scale).round().clamp(0.,style.size*4.);
        let descent = (-f32::from(face.descender())*scale).round().clamp(0.,style.size*4.);
        let full = ascent+descent;
        let height = match style.leading {
            css::Leading::Normal => full+(f32::from(face.line_gap())*scale).round().max(0.),
            css::Leading::Factor(r) => css::units(r*style.size),
            css::Leading::Length(h) => h,
        }.clamp(0.,2048.);
        let above = ascent+((height-full)*0.5).floor();
        let middle = face.x_height().map_or(style.size*0.5,|x|f32::from(x)*scale)*0.5;
        Metrics{above,below:height-above,ascent,descent,middle}
    }

    fn font(&mut self,c:char,stack:[u8;6],bold:bool)->u8 {
        let key=(stack,bold,c);
        if let Some(&v)=self.lookup.get(&key) {return v;}
        let korean = 6 + u8::from(bold);
        let font=stack.into_iter().chain([korean]).chain(self.fallback.iter().copied()).find(|&idx|{
            self.faces.get(idx as usize).is_some_and(|f|f.glyph_index(c).is_some() ||
                (c=='\u{a0}' && f.glyph_index(' ').is_some()))
        }).unwrap_or(korean);
        if self.lookup.len()<65_536 {self.lookup.insert(key,font);}
        font
    }


    pub fn shape(&mut self, text:&str, s:Style, offset:usize, out:&mut Vec<Glyph>) {
        let mut start=0;
        let mut last=0;
        let mut straight=false;
        let system=self.face(0,s);
        let mut stack=[system;6];
        let mut ranges=[(0,&self.families[0]);6];
        let mut n=0;
        for (i,id) in s.fonts.into_iter().enumerate() {
            if id==0 {continue;}
            if let Some(family)=self.families.get(id as usize) {
                if family.1.is_empty() {
                    stack[i]=family.pick(s.weight,s.italic,None);
                } else {
                    ranges[n]=(i,family);
                    n+=1;
                }
            }
        }
        for (i,ch) in text.char_indices() {
            for &(pos,family) in &ranges[..n] {
                stack[pos]=family.pick(s.weight,s.italic,Some(ch));
            }
            let f=if i>0 && matches!(ch,'\u{fe0e}'|'\u{fe0f}'|'\u{200d}') {
                last
            } else {self.font(ch,stack,s.weight>=600)};
            let vertical=s.vertical_flow && if i>0 && matches!(ch,'\u{fe0e}'|'\u{fe0f}'|'\u{200d}'|'\u{300}'..='\u{36f}') {
                straight
            }else{upright(ch)};
            if start<i && (last!=f || straight!=vertical) {
                self.run(&text[start..i],s,last,offset+start,straight,out);
                start=i;
            }
            last=f;
            straight=vertical;
        }
        if start<text.len(){self.run(&text[start..],s,last,offset+start,straight,out);}
    }

    fn run(&mut self, text:&str, s:Style, font:u8, offset:usize, straight:bool, out:&mut Vec<Glyph>) {
        let face=&self.faces[font as usize];
        // Embedded fonts can have a separate advance for a non-breaking space.
        if text.contains('\u{a0}') && face.glyph_index('\u{a0}').is_none() {
            // Use this face's space rather than moving the whole gap to a
            // fallback face. Keep source offsets and line breaking unchanged.
            for (pos,c) in text.char_indices() {
                self.buffer.add(if c=='\u{a0}' {' '}else{c},pos as u32);
            }
        } else {
            self.buffer.push_str(text);
        }
        // Language-specific OpenType features can even change the space
        // glyph. Script inference alone does not select Korean locl data.
        let lang=s.language.or_else(||text.chars().any(|ch|matches!(ch,'\u{ac00}'..='\u{d7a3}')).then_some("ko"));
        if let Some(lang)=lang && let Ok(value)=lang.parse() {self.buffer.set_language(value);}
        if straight {self.buffer.set_direction(rustybuzz::Direction::TopToBottom);}
        self.buffer.guess_segment_properties();
        // Spaces and punctuation measured alone have no script. Use the
        // Korean localized advances that the same glyphs get inside a line.
        if lang == Some("ko") && self.buffer.script() == rustybuzz::script::UNKNOWN {
            self.buffer.set_script(rustybuzz::script::HANGUL);
        }
        let shaped=rustybuzz::shape(face,&[],std::mem::take(&mut self.buffer));
        let factor=s.size/(face.units_per_em().max(1) as f32);
        let synthetic_bold=s.weight>=600 && !matches!(font,4|5) && !face.is_bold() && face.weight().to_number()<600;
        let flags=((s.underline as u8)*UNDERLINE) | (((s.italic && !face.is_italic()) as u8)*ITALIC)
            | ((synthetic_bold as u8)*BOLD) | ((s.strike as u8)*STRIKE)
            | if straight {UPRIGHT}else if s.vertical_flow {SIDEWAYS}else{0};
        let start=out.len();
        for (info,pos) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
            let (x,y,advance)=if straight {
                (-(pos.y_offset as f32)*factor,-(pos.x_offset as f32)*factor-s.size*0.36,-(pos.y_advance as f32)*factor)
            }else{
                (pos.x_offset as f32*factor,-(pos.y_offset as f32)*factor,pos.x_advance as f32*factor)
            };
            out.push(Glyph {
                id:info.glyph_id as u16, font, ink:s.ink, size:s.size, offset:offset as u32+info.cluster,
                x,y,advance:(advance+s.space+
                    if text.as_bytes().get(info.cluster as usize)==Some(&b' ') {s.word_space}else{0.}
                ).clamp(0.,s.size*5.+64.), flags,
            });
        }
        // Layout is in source order. This also keeps selection offsets monotonic for RTL runs.
        if out[start..].windows(2).any(|g|g[0].offset>g[1].offset) {
            out[start..].sort_by_key(|g|g.offset);
        }
        self.buffer=shaped.clear();
    }
}

#[derive(Default)]
pub struct Painter {
    context:ScaleContext,
    cache:HashMap<(CacheKey,u16,u16,u8,u8),Image>,
    bytes:usize,
}

impl Painter {
    pub fn shadow(&mut self,fonts:&Fonts,pix:&mut tiny_skia::Pixmap,glyphs:&[Glyph],
        style:css::TextShadow,scale:f32,budget:&mut usize) {
        if glyphs.is_empty() || *budget==0 {return;}
        let (width,height)=(pix.width() as i32,pix.height() as i32);
        let sigma=(style.blur*scale*0.5).min(8.);
        let margin=3.*sigma+1.;
        let (mut left,mut top,mut right,mut bottom)=(width,height,0,0);
        for g in glyphs {
            let x=(g.x+style.dx)*scale;
            let y=(g.y+style.dy)*scale;
            let pad=g.size*scale+margin;
            left=left.min((x-pad).floor() as i32);
            top=top.min((y-pad*1.5).floor() as i32);
            right=right.max((x+g.advance*scale+pad).ceil() as i32);
            bottom=bottom.max((y+pad).ceil() as i32);
        }
        let (left,top)=(left.max(0),top.max(0));
        let (right,bottom)=(right.min(width),bottom.min(height));
        if right<=left || bottom<=top {return;}
        let w=(right-left) as u32;
        let h=(bottom-top) as u32;
        let area=w as usize*h as usize;
        if area>*budget {return;}
        *budget-=area;
        // White on zero produces a coverage mask. Limit the temporary buffer
        // to the affected run so a short heading does not blur the whole page.
        let Some(mut mask)=tiny_skia::Pixmap::new(w,h) else {return;};
        for g in glyphs {
            let glyph=Glyph{x:g.x+style.dx-left as f32/scale,y:g.y+style.dy-top as f32/scale,
                ink:0xffffff,..*g};
            self.paint(fonts,&mut mask,&glyph,scale);
        }
        let coverage=mask.data().as_chunks::<4>().0.iter().map(|p|p[0]).collect();
        let Some(mask)=image::GrayImage::from_raw(w,h,coverage) else {return;};
        let mask=if sigma>0.01 {image::imageops::blur(&mask,sigma)}else{mask};
        let rgb=[style.ink>>16&255,style.ink>>8&255,style.ink&255];
        for (j,row) in mask.as_raw().chunks_exact(w as usize).enumerate() {
            let i=((top as usize+j)*width as usize+left as usize)*4;
            for (&v,px) in row.iter().zip(pix.data_mut()[i..].as_chunks_mut::<4>().0) {
                if v==0 {continue;}
                let alpha=(u32::from(v)*u32::from(style.alpha)+127)/255;
                for (channel,ink) in px.iter_mut().zip(rgb) {
                    *channel=((u32::from(*channel)*(255-alpha)+ink*alpha+127)/255) as u8;
                }
            }
        }
    }

    pub fn paint(&mut self, fonts:&Fonts, pixmap:&mut tiny_skia::Pixmap, g:&Glyph, scale:f32) {
        let size=(g.size*scale).clamp(1.,512.);
        let rotated=g.flags&SIDEWAYS!=0;
        let left=if rotated {g.y}else{g.x}*scale;
        let left=(left*4.).round()*0.25;
        let q=(left.rem_euclid(1.)*4.) as u8;
        let r=g.ink>>16 & 255;
        let green=g.ink>>8 & 255;
        let b=g.ink&255;
        let dark=54*r+183*green+19*b<128*256;
        // A new reader typeface may reuse the previous face's numeric slot.
        let key=(fonts.fonts[g.font as usize].key,g.id,(size*16.).round() as u16,q,g.flags | (u8::from(dark)<<7));
        if self.bytes>6*1024*1024 || self.cache.len()>=18_000 {
            self.bytes=0;
            self.cache.clear();
        }
        let img=if let Some(img)=self.cache.get(&key) {img} else {
            let mut scaler=self.context.builder(fonts.fonts[g.font as usize].reference())
                .size(size).hint(false).build();
            let mut render=if fonts.emoji==Some(g.font) {
                Render::new(&[Source::ColorBitmap(StrikeWith::BestFit)])
            } else {Render::new(&[Source::Outline])};
            render.offset(Vector::new(q as f32*0.25,0.));
            if g.flags&ITALIC!=0 {render.transform(Some(Transform::skew(Angle::from_degrees(12.),Angle::from_degrees(0.))));}
            // The reader's Noto Sans KR has one weight. Match the stroke coverage
            // of the web reader at small sizes without changing line advances.
            if fonts.reader_noto(g.font) && !dark {
                let strength = if g.flags & BOLD != 0 { size / 64. } else { (size / 66.).min(0.26) };
                render.embolden(strength);
            } else if g.flags & BOLD != 0 {
                render.embolden((size / 42.).max(0.35));
            }
            let Some(mut img)=render.render(&mut scaler,g.id) else {return};
            // Compensate for the lighter unhinted outline masks when compositing
            // dark type on paper. Adjust coverage once, not glyph metrics.
            if dark && img.content==Content::Mask {
                for alpha in &mut img.data {
                    *alpha=alpha.saturating_add(((*alpha as u16*3/4).min(20)) as u8);
                }
            }
            self.bytes+=img.data.len();
            self.cache.entry(key).or_insert(img)
        };
        let width=pixmap.width() as i32;
        let height=pixmap.height() as i32;
        let pixels=pixmap.data_mut();
        let (aw,ah)=(img.placement.width as i32,img.placement.height as i32);
        let (x,y,w,h)=if rotated {
            ((g.x*scale).round() as i32+img.placement.top-ah,left.floor() as i32+img.placement.left,ah,aw)
        }else{
            (left.floor() as i32+img.placement.left,(g.y*scale).round() as i32-img.placement.top,aw,ah)
        };
        let color=img.content==Content::Color;
        if img.data.len()!=(w*h) as usize*if color {4}else{1} {return;}
        for row in (-y).max(0)..h.min(height-y) {
            for col in (-x).max(0)..w.min(width-x) {
                let k=if rotated {(ah-1-col)*aw+row}else{row*w+col} as usize;
                let (a,ink)=if color {
                    let p=&img.data[4*k..];
                    (p[3] as u32,[p[0] as u32,p[1] as u32,p[2] as u32])
                } else {(img.data[k] as u32,[r,green,b])};
                if a==0 {continue;}
                let i=((row+y)*width+x+col) as usize*4;
                let px=&mut pixels[i..i+3];
                for (channel,color) in px.iter_mut().zip(ink) {
                    *channel=((*channel as u32*(255-a)+color*a+127)/255) as u8;
                }
            }
        }
    }
}

#[cfg(feature = "layout-audit")]
impl Fonts {
    pub(super) fn identities(&self)->Vec<serde_json::Value> {
        self.fonts.iter().map(|font|{
            let face=ttf_parser::Face::parse(font.data.slice(),font.index).unwrap();
            let mut names=std::collections::BTreeSet::new();
            for name in face.names().into_iter().take(1024) {
                if !matches!(name.name_id,1|4|6|16|21) || name.name.len()>=512 {continue;}
                if let Some(value)=name.to_string() {
                    names.insert(value);
                } else if name.platform_id==ttf_parser::PlatformId::Macintosh && name.encoding_id==0 {
                    names.insert(encoding_rs::MACINTOSH.decode(name.name).0.into_owned());
                }
            }
            let embedded=matches!(font.data.as_ref(),Data::Embedded(_));
            serde_json::json!({"names":names,"embedded":embedded,"weight":face.weight().to_number(),
                "italic":face.is_italic()})
        }).collect()
    }
}
