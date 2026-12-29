//! The paged reader's CSS subset. Style rules never trigger requests or script execution.
#[path="border.rs"]
mod border;
use super::{Layout,lists::Marker};
use scraper::{ElementRef, Selector};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Align {
    #[default]
    Left, Center, Right, Justify,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Wrap {
    #[default]
    Normal, Keep, All,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Vertical {
    #[default]
    Baseline, Middle, Top, Bottom, TextTop, TextBottom, Raise(f32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Leading {
    #[default]
    Normal, Factor(f32), Length(f32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Float {
    #[default]
    None, Left, Right,
}

#[derive(Clone,Copy,Debug,Default,PartialEq)]
pub enum BorderLine {
    #[default]
    Hidden, Solid, Double, Dashed, Dotted,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Border {
    pub width: f32,
    pub ink: u32,
    pub line:BorderLine,
}

#[derive(Clone,Copy,Debug,Default,PartialEq)]
pub enum Scale {
    #[default]
    Natural,
    Cover,
    Contain,
    Dimensions(f32,f32),
}

#[derive(Clone,Copy,Debug)]
pub struct Backdrop {
    pub index:Option<u16>,
    pub scale:Scale,
    pub position:[f32;2],
    pub repeat:[bool;2],
    pub alpha:f32,
}

impl Default for Backdrop {
    fn default()->Self {
        Self{index:None,scale:Scale::Natural,position:[0.;2],repeat:[true;2],alpha:1.}
    }
}

pub fn url(raw:&str)->Option<&str> {
    let value=unquote(raw.split_once("url(")?.1.split_once(')')?.0);
    (!value.is_empty() && value.len()<=4096).then_some(value)
}

fn background_position(raw:&str)->[f32;2] {
    let mut values=raw.split_ascii_whitespace();
    let x=values.next().unwrap_or("");
    let y=values.next().unwrap_or("center");
    let (x,y)=if matches!(x,"top"|"bottom") {(y,x)}else{(x,y)};
    [x,y].map(|v|match v {
        "center"=>0.5,"right"|"bottom"=>1.,_=>percent(v).unwrap_or(0.),
    })
}


#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextShadow {
    pub dx:f32,
    pub dy:f32,
    pub blur:f32,
    pub ink:u32,
    pub alpha:u8,
}

// The chapter headings in the library use a single offset/blur/color layer.
// Other layers have no impact on line metrics.
fn shadow(raw:&str,ink:u32,unit:impl Fn(&str)->Option<f32>)->Option<TextShadow> {
    if raw=="none" || raw=="transparent" {return None;}
    let mut pigment=ink;
    let mut alpha=255;
    let mut lengths=vec![];
    let mut start=None;
    let mut inside=false;
    for (i,c) in raw.char_indices().chain(std::iter::once((raw.len(),','))) {
        if c=='(' {inside=true;}
        if c==')' {inside=false;}
        if !inside && (c==',' || c.is_ascii_whitespace()) {
            if let Some(begin)=start.take() {
                let word=&raw[begin..i];
                if let Some(n)=unit(word) {
                    if lengths.len()==3 {return None;}
                    lengths.push(n);
                } else if word!="currentcolor" {
                    pigment=color(word)?;
                    if let Some(s)=word.strip_prefix("rgba(").and_then(|v|v.strip_suffix(')')) {
                        let a=s.rsplit(',').next()?.trim().parse::<f32>().ok()?;
                        alpha=(a.clamp(0.,1.)*255.).round() as u8;
                    } else if let Some(hex)=word.strip_prefix('#') && hex.is_ascii() {
                        if hex.len()==8 {alpha=u8::from_str_radix(&hex[6..],16).ok()?;}
                        if hex.len()==4 {alpha=u8::from_str_radix(&hex[3..],16).ok()?*17;}
                    }
                }
            }
            if c==',' {break;}
        } else if start.is_none() {start=Some(i);}
    }
    let blur=lengths.get(2).copied().unwrap_or(0.);
    if lengths.len()<2 || blur<0. || alpha==0 {return None;}
    Some(TextShadow{dx:lengths[0],dy:lengths[1],blur:blur.min(24.),ink:pigment,alpha})
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Style {
    pub backdrop: Backdrop,
    pub shadow: Option<TextShadow>,
    pub radius:[f32;4],
    pub fonts: [u16;6],
    pub language: Option<&'static str>,
    pub size: f32,
    pub leading: Leading,
    pub space: f32,
    pub word_space: f32,
    pub ink: u32,
    pub weight: u16,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub pre: bool,
    pub nowrap: bool,
    pub wrap: Wrap,
    pub align: Align,
    pub indent: f32,
    pub indent_percent: Option<f32>,
    pub margin: [f32;4],
    pub auto_left: bool,
    pub auto_right: bool,
    pub padding: [f32;4],
    pub border: [Border;4],
    pub border_box: bool,
    pub width: f32,
    pub height: f32,
    pub figure_container: bool,
    pub restricted_image: bool,
    pub max_width: f32,
    pub min_width: f32,
    pub max_height: f32,
    pub min_height: f32,
    pub block: bool,
    pub marker: Marker,
    pub list_item: bool,
    pub positioned: bool,
    pub hidden: bool,
    pub concealed: bool,
    pub break_before: bool,
    pub break_after: bool,
    pub avoid_inside: bool,
    pub avoid_before: bool,
    pub avoid_after: bool,
    pub keep_next: f32,
    pub trailing_inset: f32,
    pub vertical: Vertical,
    pub vertical_flow:bool,
    pub float: Float,
    pub clear: bool,
    pub contain: bool,
    pub inline_box: bool,
    pub ruby_under: bool,
    pub table: bool,
    pub cell: bool,
    pub flex: bool,
    pub flex_column: bool,
    pub legacy_box: bool,
    pub end_align: bool,
    pub end_box: bool,
    pub center_box: bool,
    pub middle_box: bool,
    pub background: Option<u32>,
    pub widows: usize,
    pub orphans: usize,
}

impl Style {
    pub fn root(layout: Layout) -> Self {
        Self {
            fonts:[if layout.optimized {layout.typeface.family().unwrap_or(if layout.sans {3}else{2})}else{0},0,0,0,0,0],
            size:layout.font_size,
            vertical_flow:layout.vertical(),
            space:layout.typesetting().map_or(0.,|t|t.spacing),
            align:layout.typesetting().map_or(Align::Left,|t|t.alignment()),
            wrap:layout.typesetting().map_or(Wrap::Normal,|t|t.wrap()),
            leading: if layout.optimized {Leading::Factor(layout.leading)} else {Leading::Normal},
            ink:layout.ink, weight:400, widows:2, orphans:2,
            ..Self::default()
        }
    }

    fn inherit(self) -> Self {
        Self {
            vertical_flow:self.vertical_flow,fonts:self.fonts,language:self.language,size:self.size,leading:self.leading,
            space:self.space,word_space:self.word_space,ink:self.ink,weight:self.weight,italic:self.italic,
            shadow:self.shadow,underline:self.underline,strike:self.strike,pre:self.pre,nowrap:self.nowrap,wrap:self.wrap,
            align:self.align,ruby_under:self.ruby_under,indent:self.indent,indent_percent:self.indent_percent,
            widows:self.widows,orphans:self.orphans,marker:self.marker,
            ..Self::default()
        }
    }
}

// LayoutUnit uses six fractional bits in the reference engine. Quantize dimensions,
// never font sizes or unshaped glyph advances.
pub fn units(x: f32) -> f32 { (x*64.).trunc()/64. }

pub fn weight(raw:&str, parent:u16) -> Option<u16> {
    match raw {
        "normal" => Some(400), "bold" => Some(700),
        "bolder" => Some(match parent {0..=349=>400,350..=549=>700,_=>900}),
        "lighter" => Some(match parent {0..=549=>100,550..=749=>400,_=>700}),
        "inherit" => Some(parent),
        _ => raw.parse::<u16>().ok().filter(|w| (1..=1000).contains(w)),
    }
}

#[derive(Clone)]
struct Declaration {
    key:String,
    value:String,
    important:bool,
    image:Option<u16>,
}

// The optimized reader decides whether a picture is interactive before
// converting relative dimensions to pixels. A narrow wrapper counts too.
fn restricts_image(raw: &str) -> bool {
    let value = raw.trim();
    if matches!(value, "" | "auto" | "none" | "inherit" | "initial" | "unset") || value.starts_with("calc(") {
        return false;
    }
    let split = value.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(value.len());
    let (number, unit) = value.split_at(split);
    let Ok(amount) = number.parse::<f64>() else { return true; };
    if !amount.is_finite() { return false; }
    match unit {
        "%" => amount < 95.,
        "vh" | "vw" | "vmin" | "vmax" => amount > 0. && amount < 70.,
        "" | "px" | "em" | "rem" | "pt" | "pc" | "cm" | "mm" | "in" => amount > 0.,
        _ => true,
    }
}

fn parse(css:&str)->Vec<Declaration> {parse_rules(css,false)}

fn parse_rules(css:&str,descriptor:bool)->Vec<Declaration> {
    let mut out=vec![];
    for line in css.split(';').take(256) {
        let Some((key,value))=line.split_once(':') else {continue};
        let key=key.trim().to_ascii_lowercase();
        let key=match key.as_str() {
            "-webkit-margin-start"=>"margin-left".to_owned(),
            "-webkit-margin-end"=>"margin-right".to_owned(),
            "-webkit-margin-before"=>"margin-top".to_owned(),
            "-webkit-margin-after"=>"margin-bottom".to_owned(),
            "-webkit-padding-start"=>"padding-left".to_owned(),
            "-webkit-padding-end"=>"padding-right".to_owned(),
            "-webkit-padding-before"=>"padding-top".to_owned(),
            "-webkit-padding-after"=>"padding-bottom".to_owned(),
            _=>key,
        };
        let mut value=value.trim();
        let important=value.rsplit_once('!').is_some_and(|(_,s)|s.trim().eq_ignore_ascii_case("important"));
        if important {value=value.rsplit_once('!').unwrap().0.trim_end();}
        if key.is_empty() || value.is_empty() {continue;}
        let value=if key=="src" || key.contains("background") || descriptor && key=="font-family" {value.to_string()} else {value.to_ascii_lowercase()};
        out.push(Declaration{key,value,important,image:None});
    }
    out
}

enum Hint {
    Any, Tag(String), Class(String), Id(String),
}

impl Hint {
    fn new(name:&str)->Self {
        // Only narrow unescaped, single identifiers on the right of a
        // combinator. The selector engine still verifies every candidate.
        if name.contains(['\\','[',':','(',')']) {return Self::Any;}
        let last=name.rsplit([' ','\t','\n','>','+','~']).next().unwrap_or("");
        let token=last.trim_start_matches(['.','#']);
        if token.is_empty() || !token.chars().all(|c|c.is_alphanumeric() || matches!(c,'-'|'_')) {
            return Self::Any;
        }
        if last.starts_with('.') {Self::Class(token.to_owned())}
        else if last.starts_with('#') {Self::Id(token.to_owned())}
        else {Self::Tag(token.to_ascii_lowercase())}
    }
}

#[derive(Default)]
struct Index {
    any:Vec<usize>,
    tags:HashMap<String,Vec<usize>>,
    classes:HashMap<String,Vec<usize>>,
    ids:HashMap<String,Vec<usize>>,
}

struct Rule {
    hint: Hint,
    selector: Selector,
    specificity: usize,
    declarations: std::sync::Arc<[Declaration]>,
}

pub struct Sheet {
    rules: Vec<Rule>,
    index: Option<Index>,
    backgrounds: Vec<(String,String)>,
    pub check_next: bool,
    pub fixed:bool,
    fonts: HashMap<String,u16>,
}

pub fn declarations(css: &str) -> Vec<(String,String)> {
    parse_rules(css,true).into_iter().map(|d|(d.key,d.value)).collect()
}

pub fn unquote(v: &str) -> &str { v.trim().trim_matches(['\'','"']) }

// Publisher styles may spell the same Korean family with escaped Unicode in
// @font-face and with literal characters in subsequent font-family rules.
pub fn family_name(raw:&str)->String { family_label(raw).to_lowercase() }

pub fn family_label(raw:&str)->String {
    let value=unquote(raw);
    if !value.contains('\\') {return value.to_string();}
    let mut chars=value.chars().peekable();
    let mut output=String::new();
    while let Some(c)=chars.next() {
        if c!='\\' {output.push(c);continue;}
        let mut n=0;
        let mut digits=0;
        while digits<6 {
            let Some(v)=chars.peek().and_then(|c|c.to_digit(16)) else {break;};
            n=n*16+v;
            digits+=1;
            chars.next();
        }
        if digits==0 {
            if let Some(ch)=chars.next() && !matches!(ch,'\n'|'\r') {output.push(ch);}
        } else {
            output.push(char::from_u32(n).filter(|&v|v!='\0').unwrap_or('\u{fffd}'));
            if chars.peek().is_some_and(|v|v.is_ascii_whitespace()) {chars.next();}
        }
    }
    output
}

fn media_ok(query:&str,layout:Layout)->bool {
    let width=layout.width-2.*layout.pad_x;
    let height=layout.height-2.*layout.pad_y;
    let orientation=if width>height {"landscape"} else {"portrait"};
    query.to_ascii_lowercase().split(',').any(|group|{
        let group=group.trim();
        let (negate,group)=group.strip_prefix("not ").map_or((false,group),|s|(true,s.trim()));
        let mut parts=group.split('(');
        let medium=parts.next().unwrap_or_default().trim();
        let enabled=matches!(medium.trim_start_matches("only ").trim_end_matches("and").trim(),""|"all"|"screen");
        let matches=enabled && parts.all(|test|{
            let Some((condition,tail))=test.split_once(')') else {return false;};
            if !matches!(tail.trim(),""|"and") {return false;}
            let Some((name,value))=condition.split_once(':') else {return false;};
            let (name,value)=(name.trim(),value.trim());
            let dimension=match name {
                "orientation"=>return value==orientation,
                "min-width"|"max-width"|"width"=>width,
                "min-height"|"max-height"|"height"=>height,
                _=>return false,
            };
            let Some(bound)=length(value,16.,dimension,16.) else {return false;};
            if name.starts_with("min-") {dimension>=bound}
            else if name.starts_with("max-") {dimension<=bound}
            else {(dimension-bound).abs()<0.01}
        });
        matches!=negate
    })
}

fn read_rules(css:&str, layout:Option<Layout>) -> Vec<(String, String)> {
    let mut stripped=String::new();
    let mut rest=css;
    while let Some((before,after))=rest.split_once("/*") {
        stripped.push_str(before);
        rest=after.split_once("*/").map_or("",|(_,a)|a);
    }
    stripped.push_str(rest);
    let mut result=vec![];
    let mut start=0;
    let mut names="";
    let mut scopes=vec![true];
    let mut quoted=None;
    let mut escaped=false;
    for (i,c) in stripped.char_indices() {
        if escaped {escaped=false;continue;}
        if c=='\\' {escaped=true;continue;}
        if let Some(q)=quoted {
            if c==q {quoted=None;}
            continue;
        }
        if matches!(c,'\''|'"'){quoted=Some(c);continue;}
        if c=='{' {
            names=stripped[start..i].rsplit(';').next().unwrap_or_default().trim();
            let enabled=*scopes.last().unwrap() && (!names.get(..6).is_some_and(|s|s.eq_ignore_ascii_case("@media"))
                || layout.is_none_or(|l|media_ok(&names[6..],l)));
            scopes.push(enabled);
            start=i+1;
        } else if c=='}' {
            if *scopes.last().unwrap() && !names.is_empty() && names.len()<4096 && i-start<262144 {
                result.push((names.to_string(),stripped[start..i].to_string()));
            }
            if scopes.len()>1 {scopes.pop();}
            start=i+1;
            names="";
        }
        if result.len()>=12000 || scopes.len()>64 {break;}
    }
    result
}

pub fn rules(css:&str) -> Vec<(String,String)> {read_rules(css,None)}


fn length(raw: &str, em: f32, total: f32, root: f32) -> Option<f32> {
    let v = raw.trim();
    if let Some(expression)=v.strip_prefix("calc(").and_then(|s|s.strip_suffix(')')) {
        if expression.contains(['(',')']) {return None;}
        let mut tokens=expression.split_ascii_whitespace();
        let mut sum=length(tokens.next()?,em,total,root)?;
        while let Some(op)=tokens.next() {
            let term=length(tokens.next()?,em,total,root)?;
            sum+=match op {"+"=>term,"-"=> -term,_=>return None};
        }
        return Some(sum.clamp(-8192.,8192.));
    }
    let n = v.find(|c:char| !c.is_ascii_digit() && !matches!(c,'.'|'-'|'+')).unwrap_or(v.len());
    let value = v[..n].parse::<f32>().ok()?;
    let scale = match v[n..].trim() {
        "em" => em, "rem" => root, "pt" => 96./72., "%" => total*0.01, "ex" => em*0.52,
        "px"|"" => 1., "cm" => 96./2.54, "in" => 96., "mm" => 96./25.4, _ => return None,
    };
    let x = value * scale;
    x.is_finite().then(|| x.clamp(-8192.,8192.))
}

pub fn color(raw: &str) -> Option<u32> {
    let raw=raw.trim().to_ascii_lowercase();
    if let Some(hex) = raw.strip_prefix('#') {
        return match hex.len() {
            3|4 if hex.is_ascii() => {
                let mut out=0;
                for c in hex.chars().take(3) {out=(out<<8)+c.to_digit(16)?*17;}
                Some(out)
            }
            6|8 if hex.is_ascii() => u32::from_str_radix(&hex[..6],16).ok(),
            _=>None,
        };
    }
    if raw.starts_with("rgb") {
        let mut parts = raw.split_once('(')?.1.trim_end_matches(')').split([',',' ']).filter(|v| !v.is_empty());
        let mut channel = || parts.next()?.parse::<u8>().ok().map(u32::from);
        return Some((channel()?<<16)|(channel()?<<8)|channel()?);
    }
    match raw.as_str() {
        "black"=>Some(0),"white"=>Some(0xffffff),"red"=>Some(0xff0000),"blue"=>Some(0x0000ee),
        "gray"|"grey"=>Some(0x808080),"green"=>Some(0x008000),"navy"=>Some(0x80),"brown"=>Some(0xa52a2a),
        _=>None,
    }
}

fn edges<T: Copy>(parts: &[T]) -> Option<[T;4]> {
    Some(match parts {
        [a] => [*a;4], [a,b] => [*a,*b,*a,*b], [a,b,c] => [*a,*b,*c,*b],
        [a,b,c,d] => [*a,*b,*c,*d], _ => return None,
    })
}

fn side(k:&str) -> Option<usize> {
    match k {
        "top"|"block-start"=>Some(0), "right"|"inline-end"=>Some(1),
        "bottom"|"block-end"=>Some(2), "left"|"inline-start"=>Some(3), _=>None,
    }
}

fn align(v:&str) -> Option<Align> {
    match v {
        "left"|"start"|"-webkit-left"=>Some(Align::Left),
        "center"|"-webkit-center"=>Some(Align::Center),
        "end"|"right"|"-webkit-right"=>Some(Align::Right),
        "justify"=>Some(Align::Justify), _=>None,
    }
}

fn percent(v:&str) -> Option<f32> {
    v.strip_suffix('%')?.parse::<f32>().ok().filter(|x|x.is_finite()).map(|x|x.clamp(-1000.,1000.)*0.01)
}

impl Sheet {
    pub fn new(fonts: HashMap<String,u16>) -> Self {
        Self {rules:vec![],index:None,backgrounds:vec![],check_next:false,fixed:false,fonts}
    }

    pub fn background(&self,id:u16)->Option<(&str,&str)> {
        self.backgrounds.get(id as usize).map(|(base,path)|(base.as_str(),path.as_str()))
    }

    pub fn add(&mut self, css:&str, layout:Layout, path:&str) {
        for (selector,values) in read_rules(css,Some(layout)) {
            if selector.starts_with('@') || self.rules.len()>=6000 {continue;}
            let mut parsed=parse(&values);
            for d in &mut parsed {
                self.check_next|=d.key.ends_with("break-before") && d.value.starts_with("avoid");
                if matches!(d.key.as_str(),"background"|"background-image") &&
                    let Some(src)=url(&d.value) && self.backgrounds.len()<2048 {
                    d.image=Some(self.backgrounds.len() as u16);
                    self.backgrounds.push((path.to_string(),src.to_string()));
                }
            }
            let decl: std::sync::Arc<[_]> = parsed.into();
            for part in selector.split(',').take(256) {
                if self.rules.len()>=6000 || part.len()>512 {break;}
                let name=part.trim();
                let checked;
                let name=if name.contains(":checked") {
                    checked=name.replace(":checked","[checked]");
                    &checked
                } else {name};
                if let Ok(selector)=Selector::parse(name) {
                    let tags=name.split([' ', '\t','\n','>','+','~']).filter(|segment|
                        segment.starts_with(|c:char|c.is_alphabetic())).count();
                    let specificity=name.matches('#').count()*1_000_000
                        + name.matches(['.',':','[']).count()*1000 + tags;
                    self.rules.push(Rule{hint:Hint::new(name),selector,specificity,declarations:decl.clone()});
                }
            }
        }
    }

    pub fn compile(&mut self) {
        self.rules.sort_by_key(|r|r.specificity);
        if self.rules.len()<16 {return;}
        let mut index=Index::default();
        for (i,r) in self.rules.iter().enumerate() {
            match &r.hint {
                Hint::Any=>index.any.push(i),
                Hint::Tag(name)=>index.tags.entry(name.clone()).or_default().push(i),
                Hint::Class(name)=>index.classes.entry(name.clone()).or_default().push(i),
                Hint::Id(name)=>index.ids.entry(name.clone()).or_default().push(i),
            }
        }
        self.index=Some(index);
    }

    fn families(&self,raw:&str)->[u16;6] {
        let mut fonts=raw.split(',').filter_map(|family|{
            let key=family_name(family);
            let face=self.fonts.get(&key).copied()?;
            // Quoted names do not select CSS generic families.
            if family.trim_start().starts_with(['\'','"']) && face<=4 &&
                matches!(key.as_str(),"serif"|"sans-serif"|"system-ui") {return None;}
            Some(face)
        });
        std::array::from_fn(|_|fonts.next().unwrap_or(0))
    }

    pub fn compute(&self, el:ElementRef<'_>, parent:Style, layout:Layout, area:f32) -> Style {
        self.resolve_style(el,parent,layout,area,None).0
    }

    pub(super) fn resolve_style(&self,el:ElementRef<'_>,parent:Style,layout:Layout,area:f32,frame:Option<crate::Rect>)
        ->(Style,super::fixed::Position) {
        let tag=el.value().name();
        let mut s=parent.inherit();
        if let Some(lang)=el.attr("lang").or_else(||el.attr("xml:lang")) {
            let tag=lang.split(['-','_']).next().unwrap_or("");
            s.language=["ko","ja","zh","en","de","fr","es","it","vi","ru","ar","th"]
                .into_iter().find(|code|tag.eq_ignore_ascii_case(code));
        }
        s.block=matches!(tag,"html"|"body"|"section"|"article"|"header"|"footer"|"nav"|"main"|"p"|"div"|"aside"
            |"h1"|"h2"|"h3"|"h4"|"h5"|"h6"|"ul"|"ol"|"menu"|"li"|"blockquote"|"pre"|"figure"|"figcaption"
            |"table"|"tr"|"hr"|"dl"|"dt"|"dd"|"address"|"center"|"caption");
        let mut top = 0.;
        match tag {
            "body" if !layout.optimized => s.margin=[8.;4],
            "h1"|"h2"|"h3"|"h4"|"h5"|"h6" => {
                let depth=if tag=="h1" {
                    el.ancestors().filter_map(ElementRef::wrap)
                        .filter(|a|matches!(a.value().name(),"article"|"aside"|"nav"|"section")).take(5).count()
                } else {0};
                let level=(tag.as_bytes()[1]-b'1') as usize+depth;
                s.size *= [2.,1.5,1.17,1.,0.83,0.67][level];
                s.weight=700;
                top=[0.67,0.83,1.,1.33,1.67,2.33][level];
            }
            "p"|"dl"|"pre" => top=if layout.optimized {0.52} else {1.},
            "hr" => {
                top=0.5;
                if !layout.optimized {
                    s.auto_left=true;
                    s.auto_right=true;
                    s.border=[Border{width:1.,ink:if layout.tint {s.ink}else{0x808080},line:BorderLine::Solid};4];
                }
            }
            "blockquote"|"figure" => {s.margin=[0.,40.,0.,40.];top=1.;}
            "ul"|"ol"|"menu" => {
                s.padding[3]=40.;
                let nesting=el.ancestors().filter_map(ElementRef::wrap)
                    .filter(|node|matches!(node.value().name(),"ul"|"ol"|"menu")).take(2).count();
                if nesting==0 {top=1.;}
                s.marker=if tag=="ol" {Marker::Decimal}else{[Marker::Disc,Marker::Circle,Marker::Square][nesting]};
            }
            "li"=>s.list_item=true,
            "dd" => s.margin[3]=40.,
            "b"|"strong"|"th"=>s.weight=700,
            "i"|"em"|"cite"=>s.italic=true,
            "small"=>s.size/=1.2,
            "rt"=>{
                s.size=parent.size*0.5;
                s.leading=Leading::Normal;
                s.indent=0.;
                s.indent_percent=None;
            }
            "sub"|"sup"=>{
                s.size/=1.2;
                s.vertical=Vertical::Raise(if tag=="sup" {(parent.size/3.).floor()+1.}else{-(parent.size/5.).floor()-1.});
            }
            "a" if el.attr("href").is_some()=>{if !layout.tint && !layout.optimized {s.ink=0x0000ee;}s.underline=true;}
            "u"=>s.underline=true,
            "del"|"s"|"strike"=>s.strike=true,
            "center"=>s.align=Align::Center,
            _=>{}
        }
        if tag=="pre" {s.pre=true;}
        if matches!(tag,"ul"|"ol"|"li") && let Some(attr)=el.attr("type") {s.marker=s.marker.html(attr);}
        if let Some(a)=el.attr("align").and_then(align) {s.align=a;}
        let inline=el.attr("style").map(parse).unwrap_or_default();
        let mut list=vec![];
        let apply=|index:usize| {
            let r=&self.rules[index];
            if r.selector.matches(&el) {list.extend(r.declarations.iter());}
        };
        if let Some(idx)=&self.index {
            let mut keys=idx.any.clone();
            if let Some(ids)=idx.tags.get(tag) {keys.extend(ids);}
            if let Some(ids)=el.value().id().and_then(|id|idx.ids.get(id)) {keys.extend(ids);}
            for class in el.value().classes() {
                if let Some(ids)=idx.classes.get(class) {keys.extend(ids);}
            }
            keys.sort_unstable();
            keys.into_iter().for_each(apply);
        } else {
            (0..self.rules.len()).for_each(apply);
        }
        list.extend(inline.iter());
        if list.iter().any(|d|d.important) {list.sort_by_key(|d|d.important);}
        if layout.optimized {
            s.figure_container = tag == "body" || matches!(tag, "article" | "div" | "section")
                && el.child_elements().any(|child| matches!(child.value().name(),
                    "article" | "blockquote" | "dd" | "div" | "dl" | "dt" | "figcaption" | "figure" | "h1" | "h2" |
                    "h3" | "h4" | "h5" | "h6" | "hr" | "li" | "ol" | "p" | "pre" | "section" | "table" | "ul"));
        }
        if layout.optimized && tag != "html" && !s.figure_container {
            s.restricted_image = parent.restricted_image || ["width", "height", "max-width", "max-height"]
                .into_iter().any(|key| {
                    if let Some(d) = list.iter().rev().find(|d| d.key == key) {
                        restricts_image(&d.value)
                    } else {
                        matches!(key, "width" | "height") && el.attr(key).is_some_and(|v| restricts_image(&v.to_ascii_lowercase()))
                    }
                });
        }
        for d in &list {
            let raw=&d.value;
            if d.key=="font-size" && (!layout.optimized || raw.ends_with("em") || raw.ends_with('%')) {
                if let Some(px)=length(raw,parent.size,parent.size,layout.font_size) {
                    if px>=0. {s.size=px;}
                } else {
                    s.size=match raw.as_str() {
                        "xx-small"=>9.,"x-small"=>10.,"small"=>13.,"medium"=>16.,"large"=>18.,
                        "x-large"=>24.,"xx-large"=>32.,"smaller"=>parent.size/1.2,"larger"=>parent.size*1.2,
                        "inherit"|"unset"=>parent.size,_=>s.size,
                    };
                }
            } else if d.key=="color" && !layout.tint && !layout.optimized {
                s.ink=color(raw).unwrap_or(s.ink);
            }
        }
        s.size=s.size.clamp(0.,160.);
        if top>0. {
            s.margin[0]=units(top*s.size);
            s.margin[2]=s.margin[0];
        }
        let heading = matches!(tag, "h1" | "h2" | "h3" | "h4" | "h5" | "h6");
        if tag == "p" && let Some(t) = layout.typesetting() {
            s.margin[0] = t.paragraph;
            s.margin[2] = 0.;
        } else if layout.optimized && (matches!(tag, "p" | "pre" | "blockquote") || heading && layout.typesetting().is_none()) {
            s.margin[0] = 0.;
            s.margin[2] = if heading { 21. * layout.unit() } else { layout.typesetting().map_or(28., |t| t.paragraph) };
        }
        let mut pos=super::fixed::Position::default();
        let (area,parent_height)=if let Some(rect)=frame {
            let position=list.iter().rev().find(|d|d.key=="position").map(|d|d.value.as_str());
            pos.absolute=matches!(position,Some("absolute"|"fixed"));
            pos.relative=position==Some("relative");
            if pos.absolute {(rect.w,rect.h)}else{(area,parent.height)}
        }else{(area,parent.height)};
        let vw=(layout.width-2.*layout.pad_x).floor();
        let vh=(layout.height-2.*layout.pad_y).floor();
        let relative=|v:&str,base:f32| {
            if let Ok(n)=v.parse::<f32>() && n!=0. {return None;}
            for (key,x) in [("vw",vw),("vh",vh),("vmax",vw.max(vh)),("vmin",vw.min(vh))] {
                if let Some(n)=v.strip_suffix(key) {
                    return n.parse::<f32>().ok().filter(|n|n.is_finite()).map(|n|units((n*x*0.01).clamp(-8192.,8192.)));
                }
            }
            length(v,s.size,base,layout.font_size).map(units)
        };
        let len=|v:&str|relative(v,area);
        let vertical=|v:&str|relative(v,parent_height);
        let dimension=|v:&str,base:f32|length(v,s.size,base,layout.font_size).map(units);
        s.width=el.attr("width").and_then(|v|dimension(v,area)).unwrap_or(0.);
        s.height=el.attr("height").and_then(|v|dimension(v,parent_height)).unwrap_or(0.);
        let mut invisible=false;
        let mut borders=None;
        for d in list {
            let raw=d.value.as_str();
            let key=d.key.as_str();
            match (key,raw) {
                ("list-style"|"list-style-type",v)=>s.marker=s.marker.css(v),
                ("display","none")=>s.hidden=true,
                ("visibility","hidden"|"collapse")=>invisible=true,
                ("visibility","visible")=>invisible=false,
                ("display","block"|"table"|"list-item"|"flex"|"-webkit-flex"|"-webkit-box"|"grid"|"table-row"|"table-cell")=>{
                    s.list_item=raw=="list-item";
                    s.block=true;s.hidden=false;s.table=raw=="table";s.cell=raw=="table-cell";
                    s.flex=matches!(raw,"flex"|"-webkit-flex");
                    s.legacy_box=raw=="-webkit-box";s.inline_box=false;
                }
                ("display","inline"|"inline-block"|"contents")=>{
                    s.list_item=false;
                    s.block=false;s.hidden=false;s.inline_box=raw=="inline-block";s.table=false;s.flex=false;s.legacy_box=false;
                }
                ("page-break-before"|"break-before"|"page-break-after"|"break-after",v)=>{
                    let force=matches!(v,"always"|"page"|"column"|"left"|"right");
                    let avoid=matches!(v,"avoid"|"avoid-page"|"avoid-column");
                    if key.ends_with("before") {(s.break_before,s.avoid_before)=(force,avoid);}
                    else {(s.break_after,s.avoid_after)=(force,avoid);}
                }
                ("page-break-inside"|"break-inside",v)=>s.avoid_inside=matches!(v,"avoid"|"avoid-page"|"avoid-column"),
                ("widows"|"orphans",v)=>{
                    if let Ok(n)=v.parse::<usize>() {
                        if key=="widows" {s.widows=n.clamp(1,32);}else{s.orphans=n.clamp(1,32);}
                    }
                }
                ("font-weight",v)=>s.weight=weight(v,parent.weight).unwrap_or(s.weight),
                ("font-style","italic"|"oblique")=>s.italic=true,
                ("font-style","normal")=>s.italic=false,
                ("text-decoration"|"text-decoration-line",v)=>{
                    s.underline=v.contains("underline");
                    s.strike=v.contains("line-through");
                }
                ("text-align",v)=>s.align=align(v).unwrap_or(s.align),
                ("white-space",v)=>{
                    s.pre=matches!(v,"pre"|"pre-wrap"|"break-spaces");
                    s.nowrap=matches!(v,"pre"|"nowrap");
                }
                ("word-break","break-all")|("overflow-wrap"|"word-wrap","anywhere")=>s.wrap=Wrap::All,
                ("word-break","keep-all")=>s.wrap=Wrap::Keep,
                ("word-break","normal"|"break-word")=>s.wrap=Wrap::Normal,
                ("box-sizing",v)=>s.border_box=v=="border-box",
                ("position",v) if !layout.optimized=>s.positioned=matches!(v,"relative"|"absolute"|"fixed"),
                ("top"|"right"|"bottom"|"left",v) if pos.absolute || pos.relative=>{
                    if let Some(edge)=side(key) {
                        pos.edges[edge]=if edge%2==0 {vertical(v)}else{len(v)};
                    }
                }
                ("inset",v) if pos.absolute || pos.relative=>{
                    if let Some(raw)=edges(&v.split_ascii_whitespace().take(4).collect::<Vec<_>>()) {
                        pos.edges=[vertical(raw[0]),len(raw[1]),vertical(raw[2]),len(raw[3])];
                    }
                }
                ("width" | "height" | "max-width" | "max-height", v)
                    if layout.optimized && tag == "img" && v.starts_with("calc(") => {}
                ("width","inherit")=>s.width=parent.width,
                ("width",v)=>s.width=len(v).unwrap_or(0.),
                ("min-width",v)=>s.min_width=len(v).unwrap_or(0.),
                ("height",v)=>s.height=vertical(v).unwrap_or(0.),
                ("min-height",v)=>s.min_height=vertical(v).unwrap_or(0.),
                ("max-width",v)=>s.max_width=len(v).unwrap_or(0.),
                ("max-height",v)=>s.max_height=vertical(v).unwrap_or(0.),
                ("object-fit","contain"|"scale-down")=>s.contain=true,
                ("vertical-align",v)=>s.vertical=match v {
                    "top"=>Vertical::Top,"bottom"=>Vertical::Bottom,"middle"=>Vertical::Middle,
                    "text-top"=>Vertical::TextTop,"text-bottom"=>Vertical::TextBottom,
                    "super"=>Vertical::Raise((parent.size/3.).floor()+1.),
                    "sub"=>Vertical::Raise(-(parent.size/5.).floor()-1.),
                    "baseline"=>Vertical::Baseline,
                    _=>relative(v,match s.leading {
                        Leading::Factor(r)=>s.size*r,Leading::Length(n)=>n,Leading::Normal=>s.size*1.2,
                    }).map(Vertical::Raise).unwrap_or(s.vertical),
                },
                ("ruby-position"|"-webkit-ruby-position",v)=>s.ruby_under=matches!(v,"under"|"after"),
                ("float",v)=>s.float=match v {"left"=>Float::Left,"right"=>Float::Right,_=>Float::None},
                ("clear","both"|"left"|"right")=>s.clear=true,
                ("clear","none")=>s.clear=false,
                ("flex-direction"|"-webkit-flex-direction",v)=>s.flex_column=v.starts_with("column"),
                ("justify-content"|"-webkit-justify-content"|"-webkit-box-pack","center")=>s.center_box=true,
                ("justify-content"|"-webkit-justify-content"|"-webkit-box-pack","end"|"flex-end")=>s.end_box=true,
                ("align-items"|"-webkit-align-items"|"-webkit-box-align","center")=>s.middle_box=true,
                ("align-items"|"-webkit-align-items"|"-webkit-box-align","flex-end"|"end")=>s.end_align=true,
                _ if layout.optimized && !(heading && layout.typesetting().is_some()
                    && matches!(key, "margin" | "margin-top" | "margin-bottom")) => {},
                ("font-family",v) if v!="inherit" && v!="unset"=>{
                    s.fonts=self.families(v);
                }
                ("line-height",v)=>{
                    s.leading=match v {
                        "inherit"|"unset"=>parent.leading,
                        "normal"|"initial"=>Leading::Normal,
                        _=>if let Ok(r)=v.parse::<f32>() {
                            if r.is_finite() && r>=0. {Leading::Factor(r.min(32.))}else{s.leading}
                        }else if let Some(h)=relative(v,s.size).filter(|h|*h>=0.) {
                            Leading::Length(h)
                        }else{s.leading},
                    };
                }
                ("letter-spacing",v) if !v.contains('%') && v!="inherit"=>s.space=length(v,s.size,area,layout.font_size).unwrap_or(0.).clamp(-8.,64.),
                ("word-spacing",v)=>s.word_space=len(v).unwrap_or(0.).clamp(-8.,64.),
                ("text-indent",v) if v!="inherit"=>{s.indent=len(v).unwrap_or(0.);s.indent_percent=percent(v);}
                ("text-shadow",v) if !layout.tint && v!="inherit"=>s.shadow=shadow(v,s.ink,len),
                ("background-color",v) if !layout.tint=>s.background=color(v),
                ("background"|"background-image",v) if !layout.tint=>{
                    if key=="background" {
                        s.background=color(v).or_else(||v.split_ascii_whitespace().find_map(color));
                        if v.contains("no-repeat") {s.backdrop.repeat=[false;2];}
                        if v.contains("center") {s.backdrop.position=[0.5;2];}
                        if v.contains("cover") {s.backdrop.scale=Scale::Cover;}
                        if v.contains("contain") {s.backdrop.scale=Scale::Contain;}
                    }
                    s.backdrop.index=d.image.or_else(||url(v).map(|_|u16::MAX));
                }
                ("background-size",v)=>{
                    s.backdrop.scale=match v {
                        "cover"=>Scale::Cover,"contain"=>Scale::Contain,
                        _=>{
                            let mut values=v.split_ascii_whitespace();
                            let mut axis=||{
                                let t=values.next().unwrap_or("auto");
                                if let Some(r)=percent(t) {-r.max(0.)}else{len(t).unwrap_or(0.).max(0.)}
                            };
                            Scale::Dimensions(axis(),axis())
                        }
                    };
                }
                ("background-position",v)=>s.backdrop.position=background_position(v),
                ("background-repeat",v)=>s.backdrop.repeat=[matches!(v,"repeat"|"repeat-x"),matches!(v,"repeat"|"repeat-y")],
                ("opacity",v)=>{
                    if let Ok(alpha)=v.parse::<f32>() && alpha.is_finite() {s.backdrop.alpha=alpha.clamp(0.,1.);}
                }
                ("border-radius",v)=>{
                    let radii=v.split_ascii_whitespace().take(4)
                        .map(|t|len(t).unwrap_or(0.).max(0.)).collect::<Vec<_>>();
                    if let Some(r)=edges(&radii) {s.radius=r;}
                }
                ("margin"|"padding",v)=>{
                    let p:Vec<_>=v.split_whitespace().take(4).collect();
                    let Some(values)=edges(&p) else {continue};
                    let a=values.map(|t|len(t).unwrap_or(0.));
                    if key=="margin" {
                        s.margin=a;s.auto_left=values[3]=="auto";s.auto_right=values[1]=="auto";
                    } else {s.padding=a.map(|x|x.max(0.));}
                }
                (k,v) if k.starts_with("margin-")||k.starts_with("padding-")=>{
                    let Some(i)=side(&k[k.find('-').unwrap()+1..]) else {continue};
                    if k.starts_with("margin") {
                        if v!="auto" && len(v).is_none() {continue;}
                        s.margin[i]=len(v).unwrap_or(0.);
                        if i==3 {s.auto_left=v=="auto";} else if i==1 {s.auto_right=v=="auto";}
                    } else {s.padding[i]=len(v).unwrap_or(0.).max(0.);}
                }
                (k,v) if k=="border" || k.starts_with("border-")=>{
                    let rules=borders.get_or_insert_with(||border::Edges::new(s.border,s.ink,layout.tint));
                    rules.apply(k,v,&len);
                }
                _=>{}
            }
        }
        if let Some(t)=layout.typesetting() {
            if matches!(tag,"body"|"section"|"div"|"article"|"p"|"pre"|"blockquote"|"li") {s.align=t.alignment();}
            // HTML blocks inherit normal Unicode line breaking. Plain text uses keep-all.
            if t.character_wrap { s.wrap = Wrap::All; }
            else if tag == "html" || tag == "body" { s.wrap = Wrap::Normal; }
        }
        if let Some(rules)=borders {s.border=rules.finish();}
        s.concealed=invisible && !s.hidden;
        s.hidden|=invisible;
        if tag=="html" {s.width=vw;s.height=vh;s.margin=[0.;4];s.padding=[0.;4];}
        if s.flex && s.flex_column {
            s.flex=false;
            std::mem::swap(&mut s.center_box,&mut s.middle_box);
        }
        if s.float!=Float::None {s.block=true;}
        if tag=="tr" {s.table=true;}
        if matches!(tag,"td"|"th"){s.cell=true;s.block=true;}
        (s,pos)
    }
}
