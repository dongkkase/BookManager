use super::*;
use crate::{art::Picture,publication::artwork::Candidate};
use serde_json::Value;

mod panel;
mod controls;
mod calendar;
mod element;

pub(super) fn inspector_step() -> f32 {
    (interface::size(11.) * 1.45).round()
}

fn property_height(i: usize) -> f32 {
    let base = interface::size(28.);
    match i {
        5 => (3. * inspector_step() + 16.).max(65.),
        9 | 10 | 16..19 => base.max(31.),
        _ => base.max(32.),
    }
}

pub(super) fn detail_input(input: &Entity<TextInput>, multiline: bool, c: Colors, w: &Window, cx: &App) -> Div {
    let field = row().relative().w_full().min_w_0().px(px(9.)).h(px(property_height(if multiline { 5 } else { 0 })))
        .text_size(px(interface::size(11.))).bg(rgb(c.soft)).border_1().border_color(rgb(c.line)).rounded(px(5.))
        .when(input.focus_handle(cx).is_focused(w), |n| n.child(style::visible_ring(c.accent, 9., 4.)));
    if multiline { field.child(input.clone()) } else { TextInput::padded(input, field) }
}

pub(super) fn action_height() -> f32 {
    (interface::size(12.) * 1.43).round().max(18.) + 14.
}

const META:[(&str,&str);8]=[("title","책 제목"),("author","저자"),("language","언어"),
    ("publisher","출판사"),("date","발행일"),("description","책 소개"),("rights","권리"),("isbn","ISBN (선택)")];
const COVER:[(&str,&str);3]=[("subtitle","표지 부제"),("background","배경색"),("color","글자색")];
const NUMBERS:[(&str,&str,f64,f64,f64);5]=[("fontSize","글자 크기",10.,32.,1.),("lineHeight","줄 간격",1.,3.,0.05),
    ("paragraphGap","문단 간격",0.,3.,0.1),("indent","첫 줄 들여쓰기",0.,3.,0.1),("headingScale","제목 배율",1.,3.,0.1)];
const COLORS:[(&str,&str);3]=[("color","글자색"),("accent","제목·강조색"),("background","배경색")];

fn property(i:usize)->(&'static str,&'static str) {
    match i {
        0..8=>META[i],
        19=>("identifier","발행 식별자"),
        8..11=>COVER[i-8],
        11..16=>{let (k,n,..)=NUMBERS[i-11];(k,n)}
        _=>COLORS[i-16],
    }
}

fn read(p:&Project,i:usize)->&Value {
    let key=property(i).0;
    match i {0..8|19=>&p.metadata[key],8..11=>&p.cover[key],_=>&p.style[key]}
}

fn inspector_hex(raw: &str) -> Option<String> {
    (raw.len() == 7 && raw.starts_with('#') && raw[1..].bytes().all(|b| b.is_ascii_hexdigit())).then(|| raw.to_ascii_lowercase())
}

fn parse(i:usize,raw:&str)->Result<Value> {
    Ok(match i {
        9|10|16..19=>json!(typography::color::hex(raw).context("색상을 HEX 값으로 입력하세요.")?),
        11..16=>{
            let (_,label,lo,hi,_)=NUMBERS[i-11];
            let number=raw.trim().parse::<f64>().unwrap_or(f64::NAN);
            ensure!((lo..=hi).contains(&number),"{label}은 {lo}~{hi} 사이입니다.");
            if number.fract()==0. {json!(number as i64)} else {json!(number)}
        }
        _=>{
            let max=match i {5=>20_000,8=>300,_=>2000};
            ensure!(raw.encode_utf16().count()<=max && !raw.chars().any(|c|matches!(c,'\0'..='\x08'|'\x0b'|'\x0c'|'\x0e'..='\x1f'|'\u{fffe}'|'\u{ffff}')),
                "{} 입력을 확인하세요. 최대 {}자까지 저장합니다.",property(i).1,number(max));
            json!(raw)
        }
    })
}

pub(super) struct Inspector {
    owner:String,
    pub(super) fields:[Entity<TextInput>;20],
    invalid:[bool;20],
    sliders: [FocusHandle; 8],
    pub(super) details: element::Details,
    color_focus: Option<usize>,
    calendar: calendar::Calendar,
    pub(super) publication: calendar::DateInput,
    error:String,
    selection:Option<(String,String)>,
    picture:Option<Picture>,
    loading:bool,
}

impl Inspector {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let fields=std::array::from_fn(|i|{
            let f=cx.new(|cx|{
                let mut field=TextInput::new("",cx);
                if i==5 {field.lines(3,cx);}
                if matches!(i, 9 | 10 | 16..19) { field.max_length = Some(7); }
                field
            });
            cx.observe(&f,move|d,f,cx|{
                if d.work.tools.current==Tool::Writer && f.read(cx).marked_range.is_none() {
                    let value=f.read(cx).content.clone();
                    d.writer_property(i,value.as_ref(),cx);
                }
            }).detach();
            f
        });
        let sliders = std::array::from_fn(|_| cx.focus_handle().tab_stop(true));
        Self{fields,sliders,details:element::Details::new(cx),publication:calendar::DateInput::default(),calendar:calendar::Calendar::default(),color_focus:None,invalid:[false;20],error:String::new(),owner:String::new(),selection:None,picture:None,loading:false}
    }

    pub fn reset(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.owner.clear();
        self.selection=None;
        self.loading=false;
        self.error.clear();
        self.invalid.fill(false);
        self.color_focus = None;
        if let Some(img)=self.picture.take() {cx.drop_image(img,Some(w));}
    }

    fn load(&mut self,project:&Project,range:Range<usize>,w:&mut Window,cx:&mut Context<Desk>) {
        for i in range {
            self.invalid[i]=false;
            let v=read(project,i);
            let text=v.as_str().map(str::to_owned).unwrap_or_else(||v.to_string());
            if i == 4 { self.publication.load(&text); }
            self.fields[i].update(cx,|f,cx|f.set(&text,w,cx));
        }
        if !self.invalid.contains(&true) {self.error.clear();}
    }

    pub(super) fn focus_bounds(&self, input: &Entity<TextInput>, multiline: bool, viewport: Bounds<Pixels>, cx: &Context<Desk>) -> Option<Bounds<Pixels>> {
        let mut bounds = input.read(cx).rendered_bounds()?;
        // Tab reveals the first line of a textarea, not the whole multi-line field.
        if multiline || input == &self.fields[5] {
            bounds.size.height = px(inspector_step());
        } else if bounds.top() < viewport.bottom() && bounds.bottom() > viewport.top() {
            let index = self.fields.iter().position(|f| f == input).unwrap_or(0);
            let height = px(property_height(index));
            bounds.origin.y += (bounds.size.height - height) * 0.5;
            bounds.size.height = height;
        }
        Some(bounds)
    }

    pub fn waiting(&self)->bool {self.loading}
    pub fn valid(&self)->bool {!self.invalid.contains(&true)}
}

impl Desk {
    fn writer_property(&mut self,i:usize,raw:&str,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=t.session.as_mut() else {return;};
        let f=&mut t.inspector;
        if f.owner!=s.work.id {return;}
        // An in-progress ColorField draft must not overwrite the last complete RGB value.
        // Imported settings and programmatic color assignments also accept short HEX.
        if f.color_focus == Some(i) && inspector_hex(raw).is_none() { return; }
        if i == 4 && f.publication.iso() != raw { f.publication.load(raw); }
        let value=match parse(i,raw) {
            Ok(v)=>v,
            Err(e)=>{f.invalid[i]=true;f.error=e.to_string();cx.notify();return;}
        };
        f.invalid[i]=false;
        if f.valid() {f.error.clear();}
        let old=read(s.project(),i);
        if old==&value || old.is_number() && old.as_f64()==value.as_f64() || matches!(i,9|10|16..19) && old.as_str()==Some(raw) {cx.notify();return;}
        let p=&mut s.work.book.project;
        let key=property(i).0;
        match i {0..8|19=>p.metadata[key]=value,8..11=>p.cover[key]=value,_=>p.style[key]=value}
        s.bump();
        t.changed();
        cx.notify();
    }

    pub(super) fn writer_inspect_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&t.session else {return;};
        let active = t.mode() == header::View::Edit && t.right == Some(Panel::Properties);
        t.inspector.details.sync(s, t.body.read(cx).range(), active, w, cx);
        let f=&mut t.inspector;
        if t.illustration.active() {
            let body = t.body.read(cx);
            if let Some((bounds, font)) = body.caption(body.range().start) {
                let height = f32::from(bounds.size.height) - 8.;
                t.illustration.fields[0].update(cx, |text, cx| text.textarea(height, f32::from(font) * 1.5, cx));
            }
        }
        if active && t.illustration.active() {
            let step = inspector_step();
            t.illustration.fields[1].update(cx, |text, cx| text.textarea(3. * step, step, cx));
        }
        if t.right == Some(Panel::Book) {
            let step = inspector_step();
            f.fields[5].update(cx, |text, cx| text.textarea(3. * step, step, cx));
        }
        if f.owner!=s.work.id {
            f.reset(w,cx);
            f.owner=s.work.id.clone();
            f.load(s.project(),0..20,w,cx);
        }
        let editing = [9, 10, 16, 17, 18].into_iter().find(|&i| f.fields[i].focus_handle(cx).is_focused(w));
        if editing != f.color_focus {
            if let Some(i) = f.color_focus { f.load(s.project(), i..i + 1, w, cx); }
            f.color_focus = editing;
        }
        let cover=&s.project().cover;
        let id=cover["assetId"].as_str().unwrap_or_default();
        let selected=(t.right==Some(Panel::Book) && cover["mode"]=="image" && !id.is_empty())
            .then(||(s.work.id.clone(),id.to_string()));
        if f.selection==selected {return;}
        if let Some(img)=f.picture.take() {cx.drop_image(img,Some(w));}
        f.selection=selected.clone();
        f.loading=false;
        let Some(data)=selected.as_ref().and_then(|(_,id)|s.work.book.resources.get(id)).cloned() else {return;};
        f.loading=true;
        let render=cx.background_spawn(async move {Candidate::new(&data).and_then(|c|c.preview()).ok()});
        cx.spawn_in(w,async move|view,cx|{
            let picture=render.await;
            let _=view.update_in(cx,|d,w,cx|{
                let f=&mut d.studio_mut().inspector;
                if f.selection==selected {
                    if let Some(old)=f.picture.take() {cx.drop_image(old,Some(w));}
                    f.loading=false;
                    f.picture=picture;
                    cx.notify();
                }
            });
        }).detach();
    }

    pub(super) fn set_book(&mut self,key:&str,value:&str,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=t.session.as_mut() else {return;};
        let p=&mut s.work.book.project;
        match key {
            "preset"=>{
                p.style=crate::writer::preset(value);
                t.inspector.load(p,11..19,w,cx);
            }
            "font"=>p.style["font"]=json!(value),
            "mode"=>{
                p.cover["mode"]=json!(value);
            }
            "image"=>p.cover["assetId"]=json!(value),
            _=>return,
        }
        s.bump();
        t.changed();
        cx.notify();
    }

    fn number_step(&mut self,i:usize,minus:bool,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio();
        let Some(s)=&t.session else {return;};
        let (_,_,lo,hi,step)=NUMBERS[i-11];
        let current=read(s.project(),i).as_f64().unwrap_or(lo);
        let value=(((current+if minus {-step} else {step})*100.).round()/100.).clamp(lo,hi);
        t.inspector.fields[i].update(cx,|f,cx|f.set(&value.to_string(),w,cx));
    }

    pub(super) fn inspector_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let t=self.studio();
        if self.menu != Menu::None { return false; }
        let editing = t.mode() == header::View::Edit;
        if editing && event.keystroke.key == "escape"
            && self.toolbar_target(w).is_some_and(|(name, _)| name.starts_with("book-") || name.starts_with("element-")
                || matches!(name, "write-local" | "inspector-color" | "write-to-format" | "write-toc"
                    | "opt-img" | "edit-pixels" | "image-unit" | "image-decor")) {
            if t.illustration.active() { t.body.update(cx, |body, cx| body.reveal_picture_edge(cx)); }
            t.body.focus_handle(cx).focus(w, cx);
            cx.stop_propagation();
            return true;
        }
        if t.right == Some(Panel::Properties) { return self.detail_key(event, w, cx); }
        if !matches!(t.right, Some(Panel::Styles | Panel::Book)) { return false; }
        if let Some(j) = t.inspector.sliders[..5].iter().position(|f| f.is_focused(w)) {
            return self.style_slider_key(j, event, w, cx);
        }
        let Some(i)=t.inspector.fields.iter().position(|f|f.focus_handle(cx).is_focused(w)) else {return false;};
        if i == 4 { return self.publication_key(event, w, cx); }
        let key=&event.keystroke;
        let field=&t.inspector.fields[i];
        if field.read(cx).marked_range.is_some() {return true;}
        let cmd=key.modifiers.platform || key.modifiers.control;
        match key.key.as_str() {
            "s" if cmd=>return false,
            "enter" if !cmd && i==5=>field.update(cx,|f,cx|f.newline(w,cx)),
            "up"|"down" if i==5 && !cmd=>field.update(cx,|f,cx|f.vertical(key.key=="down",key.modifiers.shift,w,cx)),
            "up"|"down" if (11..16).contains(&i)=>self.number_step(i,key.key=="down",w,cx),
            "escape" if editing=>{
                if t.inspector.invalid[i] && let Some(s)=&t.session {
                    let v=read(s.project(),i);
                    let text=v.as_str().map(str::to_owned).unwrap_or_else(||v.to_string());
                    field.update(cx,|f,cx|f.set(&text,w,cx));
                }
                t.body.focus_handle(cx).focus(w,cx);
            }
            _=>return true,
        }
        cx.stop_propagation();
        true
    }
}

#[cfg(feature="visual-checks")]
impl Desk {
    pub(super) fn book_ranges(&self) -> Value {
        json!(self.studio().session.as_ref().map(|s| NUMBERS.map(|(name, ..)| &s.project().style[name])))
    }

    pub(super) fn book_report(&self)->Value {
        let t=self.studio();
        let Some(s)=&t.session else {return Value::Null;};
        let p=s.project();
        json!({"valid":t.inspector.valid(),"picture":t.inspector.picture.is_some(),"mode":p.cover["mode"],
            "description":p.meta("description").chars().count(),"font":p.style["font"].as_str().is_some_and(|v|v.starts_with("font-")),
            "size":p.style["fontSize"],"title":!p.meta("title").is_empty()})
    }

    pub(super) fn book_probe(&mut self,cmd:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        let input=|s:&Desk,i:usize,value:&str,w:&mut Window,cx:&mut Context<Desk>|{
            s.studio().inspector.fields[i].update(cx,|v,cx|v.set(value,w,cx));
        };
        match cmd {
            "book-reveal" => {
                let scroll = self.writer_panel_scroll(55);
                scroll.set_offset(point(px(0.), -scroll.max_offset().y));
                cx.notify();
            }
            "book-modern" | "book-quiet" | "book-literary" => self.set_book("preset", &cmd[5..], w, cx),
            "book-assets"=>self.register_writer_assets(vec![folder.join("sample.png"),folder.join("Type.ttf")],None,w,cx),
            "book-empty"=>{
                self.studio_mut().right=Some(Panel::Book);
                input(self,0,"",w,cx);
            }
            "book-metadata"=>{
                for (i,value) in ["섬과 바람","김하늘","ko-KR","봄 출판사","2026-11-30",&"책 이야기\n".repeat(1200),
                    "무단 전재 금지","9781234567897","첫 번째 여행","#164135","#fefef0"].into_iter().enumerate() {
                    input(self,i,value,w,cx);
                }
            }
            "book-style"=>{
                self.studio_mut().right=Some(Panel::Styles);
                self.set_book("preset","quiet",w,cx);
                self.number_step(11,false,w,cx);
                input(self,14,"0.3",w,cx);
                input(self,16,"#342",w,cx);
            }
            "book-invalid"=>input(self,11,"33",w,cx),
            "book-font"=>{
                input(self,11,"19",w,cx);
                let a=self.studio().session.as_ref().unwrap().project().assets.iter().find(|a|a.kind=="font").unwrap();
                self.set_book("font",&format!("font-{}",a.id),w,cx);
            }
            "book-cover-import" => self.register_writer_files(vec![folder.join("sample.png")], None, assets::AssetUse::Cover, w, cx),
            "book-image"|"book-none"|"book-design"=>{
                self.studio_mut().right=Some(Panel::Book);
                self.set_book("mode",&cmd[5..],w,cx);
            }
            "book-save"=>self.writer_target(folder.join("Book.bmepub"),true,w,cx),
            "book-open"=>self.active_tool_files(vec![folder.join("Book.bmepub")],true,w,cx),
            "book-other"=>self.writer_target(folder.join("Other.bmepub"),true,w,cx),
            "book-final"=>self.writer_target(folder.join("Cover.bmepub"),true,w,cx),
            _=>panic!("unknown inspector command"),
        }
    }
}
