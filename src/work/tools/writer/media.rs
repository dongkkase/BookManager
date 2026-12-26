use super::*;
use crate::{audio::cues::{Clip,Cues},writer::soundtrack::Attachment};
use serde_json::Value;

mod panel;

enum Mode {
    Video(bool),
    Audio(bool),
    Attach(Attachment),
}

pub(super) struct Form {
    mode:Mode,
    title:Entity<TextInput>,
    url:Entity<TextInput>,
    volume:Entity<TextInput>,
    asset:String,
    source:Option<usize>,
    background:bool,
    repeat:bool,
    controls:bool,
    owner:(String,u64),
    track:Cues,
    playing:bool,
    serial:u64,
    warning:String,
}

impl Form {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let mut input=|hint:&str|{
            let field=cx.new(|cx|TextInput::new(hint,cx));
            cx.observe(&field,|_,_,cx|cx.notify()).detach();
            field
        };
        Self{mode:Mode::Audio(false),title:input("제목"),url:input("YouTube 또는 Vimeo 주소"),volume:input("0~100"),
            asset:String::new(),source:None,background:false,repeat:false,controls:true,owner:Default::default(),
            track:Cues::default(),playing:false,serial:0,warning:String::new()}
    }

    pub fn stop(&mut self) {
        self.serial+=1;
        self.playing=false;
        self.track.stop();
    }

    pub fn clear(&mut self) {
        self.stop();
        self.mode=Mode::Audio(false);
        self.owner=Default::default();
    }

    pub fn composing(&self,cx:&App)->bool {
        [&self.title,&self.url,&self.volume].iter().any(|f|f.read(cx).marked_range.is_some())
    }

    fn load(&mut self,attrs:&Value,source:Option<usize>,w:&mut Window,cx:&mut Context<Desk>) {
        self.stop();
        self.warning.clear();
        self.source=source;
        self.asset=attrs["assetId"].as_str().unwrap_or_default().into();
        self.background=attrs["kind"]=="background";
        self.repeat=attrs["loop"]==true;
        self.controls=attrs["controls"].as_bool().unwrap_or(!matches!(self.mode,Mode::Attach(_)));
        let volume=(attrs["volume"].as_f64().unwrap_or(1.)*100.).round().to_string();
        self.volume.update(cx,|f,cx|f.set(&volume,w,cx));
        self.title.update(cx,|f,cx|f.set(attrs["title"].as_str().unwrap_or_default(),w,cx));
        self.url.update(cx,|f,cx|f.set(attrs["url"].as_str().unwrap_or_default(),w,cx));
    }

    fn volume(&self,cx:&App)->Result<f64> {
        let n=self.volume.read(cx).content.trim().parse::<u8>().ok().filter(|&n|n<=100).context("음량은 0~100 사이로 입력하세요.")?;
        Ok(n as f64/100.)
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
                    "loop":self.repeat,"controls":self.controls,"volume":self.volume(cx)?}))
            };
            match &self.mode {
                Mode::Video(_)=>unreachable!(),
                Mode::Attach(a)=>a.apply(&s.flow,&mut root,settings,self.source)?,
                Mode::Audio(edit)=>{
                    let mut v=settings.context("오디오 설정을 확인하세요.")?;
                    if *edit {
                        let row=s.flow.row(r.start);
                        let n=Node::edit(&mut root,&row.path)?;
                        ensure!(n.kind=="audio","오디오 위치를 확인하세요.");
                        for (k,value) in v.as_object().context("오디오 설정을 확인하세요.")? {n.attrs[k]=value.clone();}
                        row.start..row.end
                    } else {
                        v["id"]=json!(crate::writer::uid("n"));
                        s.flow.insert_blocks(&mut root,r.start,vec![Node::leaf("audio",v)])?
                    }
                }
            }
        };
        s.edited(root,next)
    }
}

impl Desk {
    pub(super) fn author_media(&mut self,video:bool,attach:bool,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&t.session else {return;};
        if s.composing {return;}
        let r=t.body.read(cx).range();
        let row=s.flow.row(r.start);
        let m=&mut t.media;
        let default=||{
            let asset=s.project().assets.iter().find(|a|a.kind=="audio");
            json!({"assetId":asset.map(|a|&a.id),"title":asset.map(|a|&a.name)})
        };
        let (mode,value)=if video {
            let editing=row.node.kind=="media";
            (Mode::Video(editing),if editing {row.node.attrs.clone()} else {Value::Null})
        } else if attach {
            let link=match s.flow.audio_attachment(&s.current().content,r) {
                Ok(v)=>v,
                Err(e)=>{self.message(e.to_string(),cx);return;}
            };
            let attrs=link.current.clone().unwrap_or_else(default);
            (Mode::Attach(link),attrs)
        } else {
            let editing=row.node.kind=="audio";
            (Mode::Audio(editing),if editing {row.node.attrs.clone()} else {default()})
        };
        m.owner=(s.current().id.clone(),s.project().revision);
        m.mode=mode;
        m.load(&value,None,w,cx);
        self.writer_prompt(Dialog::Media{video,attach},w,cx);
        if video {self.studio().media.url.focus_handle(cx).focus(w,cx);}
    }

    pub(super) fn save_media(&mut self,remove:bool,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&mut t.session else {return;};
        let range=t.body.read(cx).range();
        let form=&mut t.media;
        if form.composing(cx) {return;}
        s.select=range.clone();
        match form.edit(s,range,remove,cx) {
            Ok(())=>{
                t.changed();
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
            t.media.load(&json!({"assetId":id,"title":a.name}),None,w,cx);
        }
        cx.notify();
    }

    fn import_track(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated {return;}
        let Dialog::Media{video:false,attach}=self.studio().dialog else {return;};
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
                    d.writer_prompt(Dialog::Media{video:false,attach},w,cx);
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
                            d.pick_track(None,&id,w,cx);
                        }
                        Err(e)=>t.media.warning=e.to_string(),
                    }
                });
            });
        }).detach();
    }

    fn preview_track(&mut self,cx:&mut Context<Self>) {
        let silent=self.automated;
        let t=self.studio_mut();
        let Some(s)=&t.session else {return;};
        let m=&mut t.media;
        if m.playing {m.stop();return;}
        let Some(bytes)=s.work.book.resources.get(&m.asset).cloned() else {m.warning="오디오를 선택하세요.".into();return;};
        let volume=match m.volume(cx) {Ok(v)=>v as f32,Err(e)=>{m.warning=e.to_string();return;}};
        m.serial+=1;
        let serial=m.serial;
        let item=Clip{key:format!("{}-{serial}",m.asset),bytes,repeat:m.repeat,volume};
        if let Err(e)=m.track.present(vec![item],silent) {m.warning=e.to_string();return;}
        m.playing=true;
        m.warning.clear();
        cx.spawn(async move|view,cx|loop {
            cx.background_executor().timer(Duration::from_millis(90)).await;
            let keep=view.update(cx,|d,cx|{
                let visible=d.menu==Menu::Writer && matches!(d.studio().dialog,Dialog::Media{..});
                let m=&mut d.studio_mut().media;
                if serial!=m.serial {return false;}
                if !visible {m.stop();return false;}
                let (playing,error)=m.track.status();
                if !playing {m.playing=false;m.warning=error.unwrap_or_default();cx.notify();}
                playing
            }).unwrap_or(false);
            if !keep {break;}
        }).detach();
        cx.notify();
    }
}

#[cfg(feature="visual-checks")]
impl Desk {
    pub(super) fn media_report(&self)->Value {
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
        json!({"audio":audio,"video":videos,"groups":ids.len(),"parts":pieces,"warning":!t.media.warning.is_empty(),
            "editing":matches!(t.dialog,Dialog::Media{video:true,..}) && matches!(t.media.mode,Mode::Video(true))})
    }

    pub(super) fn exercise_media(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        let select=|d:&Desk,r:Range<usize>,w:&mut Window,cx:&mut Context<Self>|d.studio().body.update(cx,|m,cx|m.show(r,false,w,cx));
        match op {
            "clip-file"=>self.register_writer_assets(vec![folder.join("Voice.mp3")],None,w,cx),
            "clip-block"=>{
                let end=self.studio().body.read(cx).text().len_bytes();
                select(self,end..end,w,cx);
                self.author_media(false,false,w,cx);
            }
            "clip-attach"=>{
                let s=self.studio().session.as_ref().unwrap();
                let source=s.flow.rows.iter().position(|r|r.node.kind=="audio");
                select(self,0..s.flow.rows[1].end,w,cx);
                self.author_media(false,true,w,cx);
                self.pick_track(source,"",w,cx);
            }
            "clip-tune"=>{
                let f=&mut self.studio_mut().media;
                f.volume.update(cx,|v,cx|v.set("45",w,cx));
                f.title.update(cx,|v,cx|v.set("바닷소리",w,cx));
                f.controls=false;
                f.repeat=true;
                f.background=true;
            }
            "clip-check"=>self.preview_track(cx),
            "clip-edit"=>{
                select(self,3..3,w,cx);
                self.author_media(false,true,w,cx);
            }
            "clip-remove"=>self.save_media(true,w,cx),
            "clip-web"=>{
                let end=self.studio().body.read(cx).text().len_bytes();
                select(self,end..end,w,cx);
                self.author_media(true,false,w,cx);
                let form=&self.studio().media;
                form.url.update(cx,|v,cx|v.set("https://youtu.be/dQw4w9WgXcQ?t=2m3s",w,cx));
                form.title.update(cx,|v,cx|v.set("미디어 보기",w,cx));
            }
            "clip-reveal"=>{
                let t=self.studio();
                let at=t.session.as_ref().unwrap().flow.rows.iter().find(|row|row.node.kind=="media").unwrap().start;
                t.body.update(cx,|m,cx|m.show(at..at,true,w,cx));
            }
            "clip-card-edit"=>self.studio().body.update(cx,|m,cx|m.check_video_edit(w,cx)),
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
