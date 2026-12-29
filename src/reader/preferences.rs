//! Import only the fields understood by the native reader. The original
//! preferences are per format and are never written back to Chromium.
use super::*;

const SIZES:[&str;12]=["shinguk","a5","46","a6","poetry","paperback","crown","b5","46-double","a4","square","screen"];
const THEMES:[&str;7]=["original","dark","black","paper","sepia","white","green"];

#[derive(Clone,Copy,Serialize,Deserialize)]
pub(super) struct Sheet {
    theme:usize,
    pad_x:i32,
    pad_y:i32,
}

impl Sheet {
    fn imported(v:&Value,optimized:bool)->Self {
        let (theme,x,y)=if optimized {("theme","horizontalPadding","verticalPadding")}
            else {("epubOriginalTheme","epubOriginalHorizontalPadding","epubOriginalVerticalPadding")};
        let index=THEMES.iter().position(|s|v[theme]==*s).unwrap_or_default();
        Self{theme:index.max(usize::from(optimized)),
            pad_x:number(&v[x],0,80,if optimized {42}else{40}),
            pad_y:number(&v[y],0,80,if optimized {36}else{40})}
    }
}

#[derive(Clone,Serialize,Deserialize)]
#[serde(default)]
pub(super) struct TextStyle {
    pub font_family:String,
    pub spacing:i32,
    pub paragraph:i32,
    pub align:usize,
    pub vertical:bool,
    pub character_wrap:bool,
    pub header:bool,
    pub footer:bool,
    pub scale:Option<i32>,
}

impl Default for TextStyle {
    fn default()->Self {
        Self{font_family:String::new(),spacing:0,paragraph:28,align:0,vertical:false,
            character_wrap:false,header:true,footer:true,scale:None}
    }
}

// Older native preference files store whole percentages as JSON integers.
pub(super) fn serialize_zoom<S: serde::Serializer>(value: &f64, s: S) -> Result<S::Ok, S::Error> {
    if value.fract() == 0. { s.serialize_i32(*value as i32) } else { s.serialize_f64(*value) }
}

fn numeric(v:&Value)->Option<f64> {
    v.as_f64().or_else(||v.as_str()?.parse().ok()).filter(|n|n.is_finite())
}

fn number(v:&Value,min:i32,max:i32,default:i32)->i32 {
    numeric(v).map_or(default,|n|(n.round() as i32).clamp(min,max))
}

impl TextStyle {
    fn imported(v:&Value)->Self {
        let migrated=numeric(&v["fontSize"]).map_or(100,|n|((n/14.*100.).round() as i32).clamp(50,200));
        Self{
            font_family:v["fontFamily"].as_str().map(str::trim)
                .filter(|s|s.len()<=128 && !s.contains(['/', '\\', ':']) && !s.chars().any(char::is_control))
                .unwrap_or_default().to_string(),
            spacing:number(&v["letterSpacing"],0,20,0),
            paragraph:number(&v["paragraphSpacing"],0,120,28),
            align:match v["textAlign"].as_str(){Some("justify")=>1,Some("right")=>2,_=>0},
            vertical:v["textDirection"]=="vertical",
            character_wrap:v["wrapMode"]=="char",
            header:v["showHeader"]!=false,footer:v["showFooter"]!=false,
            scale:Some(number(&v["fontScale"],50,200,migrated)),
        }
    }
}

impl Preferences {
    pub(super) fn for_kind(kind:&str)->Self {
        Self::imported(kind,&Value::Null)
    }

    pub(super) fn imported(kind:&str,prefs:&Value)->Self {
        let reader=&prefs["readerSettings"];
        let background=&prefs["viewerBackground"];
        let scroll=&prefs["scrollSettings"];
        let mode=match prefs["flowMode"].as_str() {
            Some("spread")=>Flow::Spread,Some("scroll")=>Flow::Scroll,Some("auto")=>Flow::Auto,_=>Flow::Single,
        };
        let fit=match prefs["viewMode"].as_str() {
            Some("height")=>Fit::Height,Some("width")=>Fit::Width,Some("actual")=>Fit::Actual,_=>Fit::Full,
        };
        let effect=match reader["pageEffect"].as_str() {
            Some("page")=>Effect::Page,Some("slide")=>Effect::Slide,Some("fade")=>Effect::Fade,_=>Effect::None,
        };
        let optimized=kind=="text" || (kind=="epub" && reader["epubStyle"]=="optimized");
        let sheet=Sheet::imported(reader,optimized);
        let step=number(&reader["lineHeightStep"],1,16,4);
        let seconds=number(&scroll["autoSeconds"],0,60,20);
        let mut text=TextStyle::imported(reader);
        if kind=="epub" && text.font_family=="Noto Sans KR" {text.font_family.clear();}
        let zoom=numeric(&prefs["zoom"]).filter(|n|*n!=0.).unwrap_or(100.);
        let keyboard=numeric(&scroll["keyboardPercent"]).filter(|n|*n>0.).unwrap_or(85.);
        Self{
            mode,fit,effect,zoom:zoom.clamp(10.,500.),
            rtl:prefs["readingDirection"]=="rtl",arrows_ltr:reader["arrowKeyMode"]=="ltr",
            cover_alone:kind=="comic" && prefs["spreadCoverFirst"]!=false,
            tray:prefs["slideNavOpen"]!=false,
            optimized,theme:sheet.theme,pad_x:sheet.pad_x,pad_y:sheet.pad_y,
            alternate:Some(Sheet::imported(reader,!optimized)),
            paper:SIZES.iter().position(|s|reader["paperSize"]==*s).unwrap_or_default(),
            font:(text.scale.unwrap_or(100)*16+50)/100,
            sans:!matches!(text.font_family.as_str(),"Noto Serif KR"|"NanumMyeongjo"|"나눔명조"|"명조"),
            leading:100+number(&reader["lineHeightPercent"],0,200,((step-1)*200+7)/15),
            background:layout::BACKGROUNDS.iter().position(|(_,color)|background["color"]==format!("#{color:06x}")).unwrap_or_default(),
            immersive:background["mode"]=="immersive",
            smooth:scroll["behavior"]=="smooth",
            wheel:match scroll["wheelAmount"].as_str() {Some("slow")=>1,Some("fast")=>2,Some("faster")=>3,_=>0},
            keyboard:((keyboard/5.).round() as usize).clamp(2,20)*5,
            auto_seconds:match seconds {40|30|20|12|8=>seconds as u32,_=>20},
            text,..Self::default()
        }
    }

    pub(super) fn style(&mut self,optimized:bool) {
        if self.optimized==optimized {return;}
        let prev=Sheet{theme:self.theme,pad_x:self.pad_x,pad_y:self.pad_y};
        let next=self.alternate.replace(prev).unwrap_or_else(||Sheet::imported(&Value::Null,optimized));
        self.optimized=optimized;
        self.theme=next.theme;
        self.pad_x=next.pad_x;
        self.pad_y=next.pad_y;
    }

    pub(super) fn reset_reader(&mut self, kind: &str) {
        // The legacy readerSettings object is independent of the viewer's
        // background, toolbar, flow, zoom, scrolling and playback controls.
        let defaults = Self::for_kind(kind);
        self.paper = defaults.paper;
        self.pad_x = defaults.pad_x;
        self.pad_y = defaults.pad_y;
        self.theme = defaults.theme;
        if kind == "epub" && !self.optimized { return; }
        self.optimized = defaults.optimized;
        self.alternate = defaults.alternate;
        self.text = defaults.text;
        self.font = defaults.font;
        self.sans = defaults.sans;
        self.leading = defaults.leading;
        self.effect = defaults.effect;
        self.arrows_ltr = defaults.arrows_ltr;
    }

    pub(super) fn set_mode(&mut self,mode:Flow) {
        self.mode=mode;
        if !matches!(mode,Flow::Auto|Flow::Spread) && self.effect==Effect::Page {self.effect=Effect::Slide;}
    }

    pub(super) fn set_effect(&mut self,effect:Effect) {
        self.effect=effect;
        if effect==Effect::Page && self.mode!=Flow::Auto {self.mode=Flow::Spread;}
    }

    pub(super) fn page_effect(&self,spread:bool)->Effect {
        if self.mode==Flow::Scroll {Effect::None}
        else if self.effect==Effect::Page && !spread {Effect::Slide}
        else {self.effect}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_legacy_fields_are_scoped_to_a_format_and_switch_back_without_reset() {
        let old=json!({
            "flowMode":"auto","viewMode":"width","readingDirection":"rtl","zoom":241,
            "viewerBackground":{"mode":"immersive","color":"#101927"},
            "scrollSettings":{"behavior":"smooth","wheelAmount":"faster","keyboardPercent":53,"autoSeconds":8},
            "readerSettings":{"epubStyle":"original","epubOriginalHorizontalPadding":8,"epubOriginalTheme":"sepia",
                "paperSize":"46-double","fontSize":21,"lineHeightStep":16,"letterSpacing":2,
                "showFooter":false,"textDirection":"vertical","pageEffect":"page","arrowKeyMode":"ltr"}
        });
        let mut p=Preferences::imported("epub",&old);
        assert!(p.rtl && p.arrows_ltr && !p.cover_alone && p.immersive && p.smooth);
        assert_eq!((p.mode,p.fit,p.effect,p.zoom),(Flow::Auto,Fit::Width,Effect::Page,241.));
        assert_eq!((p.wheel,p.keyboard,p.auto_seconds,p.background),(3,55,8,4));
        assert_eq!((p.paper,p.pad_x,p.theme,p.font,p.leading),(8,8,4,24,300));
        assert_eq!(p.text.scale,Some(150));
        assert!(p.text.vertical && !p.text.footer);
        p.style(true);
        assert_eq!((p.pad_x,p.pad_y,p.theme),(42,36,1));
        p.pad_x=70;
        p.style(false);
        assert_eq!((p.pad_x,p.theme),(8,4));
        let mut p:Preferences=serde_json::from_value(serde_json::to_value(p).unwrap()).unwrap();
        p.style(true);
        assert_eq!(p.pad_x,70);
        let text=Preferences::for_kind("text");
        assert!(text.optimized && !text.cover_alone);
        assert_eq!((text.pad_x,text.pad_y,text.theme,text.mode,text.effect),(42,36,1,Flow::Single,Effect::None));
        let p=Preferences::imported("comic",&json!({"zoom":9999,"readerSettings":{"fontFamily":"../../private.ttf"}}));
        assert!(p.cover_alone && p.text.font_family.is_empty());
        assert_eq!(p.zoom,500.);
    }

    #[test]
    fn manual_comic_zoom_preserves_a_fraction_after_automatic_fitting() {
        let mut prefs = Preferences::imported("comic", &json!({"zoom":69.2}));
        assert_eq!(prefs.zoom, 69.2);
        let saved = serde_json::to_value(&prefs).unwrap();
        assert_eq!(saved["zoom"], 69.2);
        assert_eq!(serde_json::from_value::<Preferences>(saved).unwrap().zoom, prefs.zoom);
        prefs.zoom = 100.;
        assert_eq!(serde_json::to_value(&prefs).unwrap()["zoom"], 100);
    }

    #[test]
    fn original_epub_reset_only_changes_paper_and_original_sheet() {
        let mut p = Preferences::imported("epub", &json!({
            "viewerBackground":{"mode":"immersive"}, "flowMode":"spread", "zoom":155, "slideNavOpen":false,
            "readerSettings":{"epubOriginalVerticalPadding":6,"verticalPadding":10,"pageEffect":"page"}
        }));
        p.reset_reader("epub");
        assert_eq!(p.pad_y, 40);
        assert!(p.mode == Flow::Spread && p.effect == Effect::Page && p.immersive && !p.tray);
        p.style(true);
        assert_eq!(p.pad_y, 10);
        p.reset_reader("epub");
        assert!(!p.optimized && p.mode == Flow::Spread && p.effect == Effect::None && p.immersive && !p.tray);
        assert_eq!(p.zoom, 155.);
        p.style(true);
        assert_eq!(p.pad_y, 36);
    }

    #[test]
    fn auto_keeps_the_choice_but_manual_single_downgrades_page_to_slide() {
        let mut p=Preferences::for_kind("pdf");
        p.set_effect(Effect::Page);
        assert_eq!(p.mode,Flow::Spread);
        p.set_mode(Flow::Auto);
        p.set_effect(Effect::Page);
        assert_eq!(p.mode,Flow::Auto);
        assert_eq!(p.page_effect(false),Effect::Slide);
        assert_eq!(p.page_effect(true),Effect::Page);
        p.set_mode(Flow::Single);
        assert_eq!(p.effect,Effect::Slide);
        p.set_mode(Flow::Scroll);
        assert_eq!(p.page_effect(false),Effect::None);
    }
}
