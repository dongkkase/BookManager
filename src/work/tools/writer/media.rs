use super::*;
use crate::{audio::cues::preview::{Action,AudioSample,Sample},writer::soundtrack::Attachment};
use serde_json::Value;

mod panel;
mod choices;
mod preview;

enum Mode {
    Video(bool),
    Attach(Attachment),
}

pub(super) struct Form {
    mode:Mode,
    title:Entity<TextInput>,
    url:Entity<TextInput>,
    volume:u8,
    asset:String,
    source:Option<usize>,
    background:bool,
    repeat:bool,
    controls:bool,
    owner:(String,u64),
    track: Option<AudioSample>,
    sample: Sample,
    pub(super) sliders: [FocusHandle; 2],
    options: choices::Options,
    serial:u64,
    warning:String,
}

impl Form {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let mut input=|hint:&str, limit|{
            let field=cx.new(|cx|TextInput::new(hint,cx));
            field.update(cx, |v, _| v.max_length = Some(limit));
            cx.observe(&field,|_,_,cx|cx.notify()).detach();
            field
        };
        Self{mode:Mode::Video(false),title:input("", 2000),url:input("https://www.youtube.com/watch?v=…", 2048),volume:100,
            asset:String::new(),source:None,background:false,repeat:false,controls:true,owner:Default::default(),
            track:None,sample:Sample::default(),sliders:std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),serial:0,warning:String::new(),options:choices::Options::default()}
    }

    pub fn stop(&mut self) {
        self.serial+=1;
        self.track = None;
        self.sample = Sample::default();
    }

    pub fn clear(&mut self) {
        self.stop();
        self.mode=Mode::Video(false);
        self.options.clear();
        self.owner=Default::default();
    }

    pub fn composing(&self,cx:&App)->bool {
        [&self.title,&self.url].iter().any(|f|f.read(cx).marked_range.is_some())
    }

    fn load(&mut self,attrs:&Value,source:Option<usize>,w:&mut Window,cx:&mut Context<Desk>) {
        self.stop();
        self.warning.clear();
        self.source=source;
        self.asset=attrs["assetId"].as_str().unwrap_or_default().into();
        self.background=attrs["kind"]=="background";
        self.repeat=attrs["loop"]==true;
        self.controls=attrs["controls"].as_bool().unwrap_or(!matches!(self.mode,Mode::Attach(_)));
        self.volume=(attrs["volume"].as_f64().unwrap_or(1.)*100.).round().clamp(0., 100.) as u8;
        self.title.update(cx,|f,cx|f.set(attrs["title"].as_str().unwrap_or_default(),w,cx));
        self.url.update(cx,|f,cx|f.set(attrs["url"].as_str().unwrap_or_default(),w,cx));
    }

    pub(super) fn heading(&self) -> &'static str {
        match &self.mode {
            Mode::Video(true) => "미디어 수정",
            Mode::Video(false) => "미디어 삽입",
            Mode::Attach(a) if a.current.is_some() => "연결 오디오 설정",
            Mode::Attach(_) => "텍스트에 오디오 연결",
        }
    }

    fn enabled(&self, cx: &App) -> bool {
        match &self.mode {
            Mode::Video(_) => crate::writer::video(self.url.read(cx).content.trim()).is_some(),
            Mode::Attach(a) => a.warning.is_none() && !self.asset.is_empty(),
        }
    }

    fn edit(&self,s:&mut Session,r:Range<usize>,remove:bool,cx:&App)->Result<()> {
        ensure!(self.owner.0==s.current().id && self.owner.1==s.project().revision,"장 또는 원고가 변경됐습니다. 다시 선택하세요.");
        let title=self.title.read(cx).content.trim();
        let mut root=s.current().content.clone();
        let next=if let Mode::Video(edit)=self.mode {
            s.flow.media(&mut root,r,self.url.read(cx).content.trim(),title,edit)?
        } else {
            let settings=if remove {None} else {
                ensure!(s.project().asset(&self.asset).is_some_and(|a|a.kind=="audio"),"오디오를 선택하세요.");
                ensure!(title.encode_utf16().count()<=2000,"제목은 2,000자까지 입력하세요.");
                Some(json!({"assetId":self.asset,"title":title,"kind":if self.background {"background"} else {"effect"},
                    "loop":self.repeat,"controls":self.controls,"volume":f64::from(self.volume) / 100.}))
            };
            match &self.mode {
                Mode::Video(_)=>unreachable!(),
                Mode::Attach(a)=>a.apply(&s.flow,&mut root,settings,self.source)?,
            }
        };
        s.edited(root,next)
    }
}

impl Desk {
    pub(super) fn video_unavailable(&mut self, cx: &mut Context<Self>) {
        let text = ["재생기를 열 수 없습니다. 브라우저에서 열기를 사용해 주세요.",
            "The player could not open. Use Open in browser.",
            "プレーヤーを開けません。ブラウザーで開くを使用してください。"];
        self.message(text[interface::current()], cx);
    }

    pub(super) fn author_video(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.studio_mut();
        let Some(s) = &t.session else { return; };
        if s.composing { return; }
        let row = s.flow.row(t.body.read(cx).range().start);
        let editing = row.node.kind == "media";
        t.media.owner = (s.current().id.clone(), s.project().revision);
        t.media.mode = Mode::Video(editing);
        t.media.load(if editing { &row.node.attrs } else { &Value::Null }, None, w, cx);
        self.writer_prompt(Dialog::Media, w, cx);
        self.studio().media.url.focus_handle(cx).focus(w, cx);
    }

    pub(super) fn insert_writer_audio(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.attach_writer_audio(true, w, cx);
    }

    pub(super) fn attach_writer_audio(&mut self, insert: bool, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.studio_mut();
        let Some(s) = &t.session else { return; };
        if s.composing { return; }
        let range = t.body.read(cx).range();
        let link = match s.flow.audio_snapshot(&s.current().content, range) {
            Ok(v) => v,
            Err(e) => { self.message(e.to_string(), cx); return; }
        };
        if insert && link.current.is_none() && link.excerpt.is_empty() {
            self.pick_writer_asset(assets::AssetUse::Audio, w, cx);
            return;
        }
        let value = link.current.clone().unwrap_or_else(|| {
            let first = s.project().assets.iter().find(|a| a.kind == "audio");
            json!({"assetId":first.map(|a| &a.id), "title":first.map(|a| &a.name)})
        });
        t.media.owner = (s.current().id.clone(), s.project().revision);
        t.media.mode = Mode::Attach(link);
        t.media.options.collect(s);
        t.media.load(&value, None, w, cx);
        self.writer_prompt(Dialog::Media, w, cx);
        if matches!(&self.studio().media.mode, Mode::Attach(a) if a.warning.is_none()) {
            self.studio().selects.controls[0].focus(w, cx);
        }
    }

    pub(super) fn save_media(&mut self,remove:bool,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&mut t.session else {return;};
        let range=t.body.read(cx).range();
        let form=&mut t.media;
        if form.composing(cx) || (!remove && !form.enabled(cx)) {return;}
        s.select=range.clone();
        match form.edit(s,range,remove,cx) {
            Ok(())=>{
                t.changed();
                t.toolbar.take();
                self.close_writer_prompt(w,cx);
                self.writer_sync(w,cx);
            }
            Err(e)=>{form.warning=e.to_string();cx.notify();}
        }
    }

    fn pick_track(&mut self,source:Option<usize>,id:&str,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&t.session else {return;};
        if let Some(row)=source.and_then(|i|s.flow.rows.get(i)) {t.media.load(&row.node.attrs,source,w,cx);}
        else if let Some(a)=s.project().asset(id) {
            let m = &mut t.media;
            m.stop();
            m.warning.clear();
            m.source = None;
            m.asset.clone_from(&a.id);
            m.title.update(cx, |f, cx| f.set(&a.name, w, cx));
        }
        cx.notify();
    }

    fn import_track(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated {return;}
        if self.studio().dialog != Dialog::Media || !matches!(self.studio().media.mode, Mode::Attach(_)) { return; }
        let t=self.studio_mut();
        let Some(s)=&t.session else {return;};
        let mut book=s.work.book.clone();
        let owner=t.media.owner.clone();
        t.media.stop();
        let select=cx.prompt_for_paths(PathPromptOptions{files:true,directories:false,multiple:false,prompt:Some("오디오 불러오기".into())});
        cx.spawn_in(w,async move|view,cx|{
            let Ok(Ok(Some(files)))=select.await else {return;};
            let Some(path)=files.first().cloned() else {return;};
            let _=view.update_in(cx,|d,w,cx|{
                if d.menu!=Menu::Writer || d.studio().media.owner!=owner {return;}
                d.run_job("오디오 확인",w,cx,move|p|Ok((||{
                    let id=book.register(&path)?;
                    ensure!(book.project.asset(&id).is_some_and(|a|a.kind=="audio"),"MP3 또는 AAC 오디오가 있는 M4A를 선택하세요.");
                    ensure!(p.finish(),"중단");
                    Ok::<_,anyhow::Error>((book,id))
                })()),move|d,result,w,cx|{
                    d.writer_prompt(Dialog::Media,w,cx);
                    let t=d.studio_mut();
                    let Some(s)=t.session.as_mut() else {return;};
                    if s.current().id!=owner.0 || s.project().revision!=owner.1 {t.media.warning="원고가 바뀌었습니다.".into();return;}
                    match result {
                        Ok((book,id))=>{
                            if s.project().assets.len()!=book.project.assets.len() {
                                s.work.book=book;
                                s.bump();
                                t.media.owner.1=s.project().revision;
                                t.changed();
                            }
                            if let Some(s) = t.session.as_ref() { t.media.options.collect(s); }
                            d.pick_track(None,&id,w,cx);
                        }
                        Err(e)=>t.media.warning=e.to_string(),
                    }
                });
            });
        }).detach();
    }

}

#[cfg(feature = "visual-checks")]
impl Desk {
    pub(super) fn media_report(&self,cx:&App)->Value {
        let t=self.studio();
        let Some(s)=&t.session else {return Value::Null;};
        let mut audio=0;
        let mut videos=0;
        let mut pieces=0;
        let mut ids=std::collections::HashSet::new();
        s.current().content.visit(&mut |n|{
            audio+=usize::from(n.kind=="audio");
            videos+=usize::from(n.kind=="media");
            for m in &n.marks {
                if m.kind=="audioRange" {pieces+=1;ids.insert(m.attrs["id"].to_string());}
            }
        });
        json!({"audio":audio,"video":videos,"playing":t.body.read(cx).video_playing(),"groups":ids.len(),"parts":pieces,"warning":!t.media.warning.is_empty(),
            "form": (self.menu == Menu::Writer && t.dialog == Dialog::Media).then(|| json!([t.media.heading(), t.media.enabled(cx), t.selects.current().map(|(k, i)| (k == 1, i)), t.media.source, t.media.volume, t.media.repeat, t.media.controls, t.media.background, t.media.title.read(cx).content.as_ref()])),
            "editing":matches!(t.dialog,Dialog::Media) && matches!(t.media.mode,Mode::Video(true))})
    }

    pub(super) fn exercise_media(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        let select=|d:&Desk,r:Range<usize>,w:&mut Window,cx:&mut Context<Self>|d.studio().body.update(cx,|m,cx|m.show(r,false,w,cx));
        match op {
            "clip-empty" => self.attach_writer_audio(false, w, cx),
            "clip-selection" => self.insert_writer_audio(w, cx),
            "clip-media" => self.author_video(w, cx),
            "clip-error" | "clip-valid" => {
                let value = if op == "clip-error" { "abc" } else { "https://vimeo.com/123456" };
                self.studio().media.url.update(cx, |f, cx| f.set(value, w, cx));
            }
            "clip-file"=>self.register_writer_assets(vec![folder.join("Voice.mp3")],None,w,cx),
            "clip-block"=>{
                let end=self.studio().body.read(cx).text().len_bytes();
                select(self,end..end,w,cx);
                let id = self.studio().session.as_ref().unwrap().project().assets.iter()
                    .find(|a| a.kind == "audio").unwrap().id.clone();
                self.writer_edit(w, cx, move |s, _| s.insert_assets(end, &[id]));
            }
            "clip-attach"=>{
                let s=self.studio().session.as_ref().unwrap();
                let source=s.flow.rows.iter().position(|r|r.node.kind=="audio");
                select(self,0..s.flow.rows[1].end,w,cx);
                self.insert_writer_audio(w,cx);
                self.pick_track(source,"",w,cx);
            }
            "clip-tune"=>{
                let f=&mut self.studio_mut().media;
                f.volume=45;
                f.title.update(cx,|v,cx|v.set("바닷소리",w,cx));
                f.controls=false;
                f.repeat=true;
                f.background=true;
            }
            "clip-check"=>self.track_action(Action::Toggle,cx),
            "clip-edit"=>{
                select(self,3..3,w,cx);
                self.insert_writer_audio(w,cx);
            }
            "clip-remove"=>self.save_media(true,w,cx),
            "clip-web"=>{
                let end=self.studio().body.read(cx).text().len_bytes();
                select(self,end..end,w,cx);
                self.author_video(w,cx);
                let form=&self.studio().media;
                form.url.update(cx,|v,cx|v.set("https://youtu.be/dQw4w9WgXcQ?t=2m3s",w,cx));
                form.title.update(cx,|v,cx|v.set("미디어 보기",w,cx));
            }
            "clip-reveal"=>{
                let t=self.studio();
                let at=t.session.as_ref().unwrap().flow.rows.iter().find(|row|row.node.kind=="media").unwrap().start;
                t.body.update(cx,|m,cx|m.show(at..at,true,w,cx));
            }
            "clip-card-play" => self.studio().body.update(cx, |m, cx| m.check_video_click(true, w, cx)),
            "clip-card-select" => self.studio().body.update(cx, |m, cx| m.check_video_click(false, w, cx)),
            "clip-card-edit" => self.author_command(shortcuts::Command::EditMedia, w, cx),
            "clip-change"=>{
                let f=&self.studio().media;
                assert_eq!(f.title.read(cx).content.as_ref(),"미디어 보기");
                assert_eq!(f.url.read(cx).content.as_ref(),"https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=123");
                f.title.update(cx,|v,cx|v.set("두 번째 영상",w,cx));
                f.url.update(cx,|v,cx|v.set("https://www.youtube.com/embed/dQw4w9WgXcQ?start=135",w,cx));
            }
            "clip-save"=>self.writer_target(folder.join("Soundtrack.bmepub"),true,w,cx),
            _=>panic!("unknown media check"),
        }
    }
}
