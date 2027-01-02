use super::installer::{self,Status};
use crate::{shared::{Shared,voice::Credentials},style::*};
use gpui::{prelude::*,App,Context,Window,WindowOptions,WindowHandle,WindowBounds,Bounds,FocusHandle,KeyDownEvent,
    px,size,div,Div,Stateful,ElementId,PathPromptOptions,rgb};
use std::{cell::Cell,time::Duration};

thread_local! {
    static LIVE:Cell<Option<WindowHandle<Manager>>>=const {Cell::new(None)};
    static OPENING:Cell<bool>=const {Cell::new(false)};
}

struct Manager {
    focus:FocusHandle,
    colors:Colors,
    link:Option<Shared>,
    current:Option<Credentials>,
    edit:[Option<String>;2],
    progress:Status,
    checking:bool,
    confirm:bool,
    pending:bool,
    automatic:bool,
    info:String,
}

pub(crate) fn open(link:Option<Shared>,colors:Colors,automatic:bool,cx:&mut App) {
    if let Some(window)=LIVE.get() && window.update(cx,|_,w,_|{if !automatic {w.activate_window();}}).is_ok() {return;}
    if OPENING.replace(true) {return;}
    let bounds=Bounds::centered(None,size(px(684.),px(632.)),cx);
    let window=cx.open_window(crate::titlebar::options(WindowOptions{
        window_bounds:Some(WindowBounds::Windowed(bounds)),window_min_size:Some(size(px(576.),px(442.))),
        focus:!automatic,..Default::default()
    }),move|w,cx|{
        crate::titlebar::init(w, crate::interface::tr("BookManager · 음성 읽기"));
        cx.new(|cx|{
            let focus=cx.focus_handle();
            w.focus(&focus,cx);
            let mut s=Manager{focus,colors,link,current:None,edit:Default::default(),progress:Status::default(),checking:true,
                confirm:false,pending:false,automatic,info:String::new()};
            s.load(cx);
            s.watch(cx);
            s
        })
    });
    cx.spawn(async move|cx|{
        let result=window.await;
        cx.update(|cx|{
            OPENING.set(false);
            if let Ok(window)=result {
                LIVE.set(Some(window));
                let _=window.update(cx,|_,w,cx|{
                    #[cfg(target_os="macos")]
                    if automatic {crate::runcheck::prepare_probe(w);}
                    if !automatic {w.activate_window();cx.activate(true);}
                });
            }
        });
    }).detach();
}

#[derive(Clone,Copy)]
enum Command { Verify,Install,Check,Cancel,Back,Paste(usize),Clear(usize),File,Save,Close,Reload }

impl Manager {
    fn load(&mut self,cx:&mut Context<Self>) {
        let Some(link)=self.link.clone() else {self.info="공유 서재를 열면 음성 인증 정보를 설정할 수 있습니다.".into();return;};
        self.pending=true;
        let task=cx.background_spawn(async move {link.voice_status()});
        cx.spawn(async move|weak,cx|{
            let result=task.await;
            let _=weak.update(cx,|s,cx|{
                s.pending=false;
                match result {
                    Ok(settings)=>{s.current=Some(settings);s.edit=Default::default();s.info.clear();}
                    Err(_)=>s.info="공용 설정을 확인할 수 없습니다. 다시 시도하세요.".into(),
                }
                cx.notify();
            });
        }).detach();
    }

    fn watch(&mut self,cx:&mut Context<Self>) {
        cx.spawn(async move|weak,cx|{
            loop {
                let status=cx.background_spawn(async {installer::status()}).await;
                if !matches!(weak.update(cx,|s,cx|{
                    s.checking=false;
                    s.progress=status;
                    cx.notify();
                    s.progress.busy
                }),Ok(true)) {break;}
                cx.background_executor().timer(Duration::from_millis(160)).await;
            }
        }).detach();
    }

    fn input(&mut self,i:usize,text:String,cx:&mut Context<Self>) {
        if self.current.is_none() || self.pending {return;}
        self.info=if text.trim().is_empty() || text.len()>128*1024 {
            "비어 있지 않은 인증 정보를 확인하세요.".into()
        } else {
            self.edit[i]=Some(text.trim().into());
            "적용하면 공용 설정에 저장됩니다.".into()
        };
        cx.notify();
    }

    fn save(&mut self,cx:&mut Context<Self>) {
        if self.automatic && !crate::runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false) {return;}
        let (Some(link),Some(previous))=(self.link.clone(),self.current.clone()) else {return;};
        if self.edit.iter().all(Option::is_none) {return;}
        self.pending=true;
        let changes=self.edit.clone();
        let task=cx.background_spawn(async move{link.save_voice_keys(&previous,changes)});
        cx.spawn(async move|weak,cx|{
            let result=task.await;
            let _=weak.update(cx,|s,cx|{
                s.pending=false;
                match result {
                    Ok(now)=>{s.current=Some(now);s.edit=Default::default();s.info="낭독용 인증 정보를 저장했습니다.".into();}
                    Err(e)=>s.info=e.to_string(),
                }
                cx.notify();
            });
        }).detach();
    }

    fn act(&mut self,cmd:Command,w:&mut Window,cx:&mut Context<Self>) {
        if self.pending && !matches!(cmd,Command::Close|Command::Cancel) {return;}
        match cmd {
            Command::Check if !self.checking && !self.progress.busy=>{
                self.checking=true;
                self.watch(cx);
            }
            Command::Install|Command::Verify if self.checking || self.progress.unknown=>return,
            Command::Install if !self.confirm=>self.confirm=true,
            Command::Install|Command::Verify=>{
                if self.progress.busy || self.automatic {return;}
                self.confirm=false;
                match installer::start(matches!(cmd,Command::Install)) {
                    Err(e)=>self.info=e.to_string(),
                    Ok(())=>{
                        self.progress=Status{busy:true,..Default::default()};
                        self.watch(cx);
                    }
                }
            }
            Command::Cancel=>{if !self.automatic {installer::cancel();}}
            Command::Back=>self.confirm=false,
            Command::Paste(i) if !self.automatic=>{
                self.input(i,cx.read_from_clipboard().and_then(|v|v.text()).unwrap_or_default(),cx);
            }
            Command::Clear(i)=>{
                self.edit[i]=if self.edit[i].is_some() {None}else{Some(String::new())};
                self.info=if self.edit[i].is_some() {"적용하면 저장된 인증 정보가 삭제됩니다.".into()}else{String::new()};
            }
            Command::File if !self.automatic=>{
                let select=cx.prompt_for_paths(PathPromptOptions{files:true,directories:false,multiple:false,prompt:Some("서비스 계정 JSON 선택".into())});
                cx.spawn(async move |weak,cx|{
                    if let Ok(Ok(Some(paths)))=select.await && let Some(path)=paths.first() {
                        let _=weak.update(cx,|s,cx|s.input(1,path.to_string_lossy().into_owned(),cx));
                    }
                }).detach();
            }
            Command::Save=>self.save(cx),
            Command::Close=>{LIVE.set(None);w.remove_window();return;}
            Command::Reload=>self.load(cx),
            _=>{}
        }
        cx.notify();
    }

    fn button(&self,id:impl Into<ElementId>,title:&'static str,cmd:Command,primary:bool,cx:&Context<Self>)->Stateful<Div> {
        let c=self.colors;
        center().flex_none().h(px(32.)).px(px(12.)).rounded(px(7.)).bg(rgb(if primary {c.accent}else{c.soft}))
            .child(label(title,12.,600.,if primary {c.button}else{c.ink}))
            .id(id).cursor_pointer().hover(move |n| n.bg(rgb(if primary { c.primary_fill(1.) } else { c.hover })))
            .on_click(cx.listener(move|s,_,w,cx|s.act(cmd,w,cx)))
    }

    fn model(&self,cx:&Context<Self>)->Div {
        let c=self.colors;
        let s=&self.progress;
        let mut section=card(c).flex().flex_col().p(px(18.)).gap(px(11.)).w_full().flex_none()
            .child(row().gap(px(8.)).child(icon("AudioLines",18.,c.accent))
                .child(label("Supertonic 3 (로컬)",15.,670.,c.ink)).child(grow())
                .child(label(if self.checking {"설치 상태 확인 중"}else if s.unknown {"모델 설치 상태를 확인할 수 없습니다."}else if s.busy {"작업 중"}else if s.valid {"설치됨"}else if s.corrupt {"복구 필요"}else{"설치되지 않음"},12.,600.,if s.valid {c.good}else{c.muted})))
            .child(hint("기기에서 음성을 생성합니다. 책의 본문을 외부로 보내지 않습니다.",c));
        let mut actions=row().w_full().gap(px(8.));
        if self.checking {
            return section;
        } else if s.unknown {
            actions=actions.child(grow()).child(self.button("tts-check","다시 확인",Command::Check,false,cx));
        } else if s.busy {
            let pct=s.percent as f32/100.;
            actions=actions.child(div().flex_1().h(px(6.)).rounded(px(3.)).bg(rgb(c.edge))
                .child(div().h_full().w(gpui::relative(pct)).rounded(px(3.)).bg(rgb(c.accent))))
                .child(label(format!("{}%",s.percent),12.,600.,c.accent))
                .child(self.button("tts-abort","중단",Command::Cancel,false,cx));
        } else if s.valid {
            actions=actions.child(line("724fb5a · 음성 10종",12.,570.,c.muted)).child(grow())
                .child(self.button("tts-verify","설치 파일 확인",Command::Verify,false,cx));
        } else if self.confirm {
            section=section.child(hint("GitHub에서 371 MB를 내려받습니다. 설치 중 약 800 MB의 디스크 여유 공간이 필요합니다. 기존 앱의 모델은 유지됩니다.",c));
            actions=actions.child(grow()).child(self.button("tts-back","취소",Command::Back,false,cx))
                .child(self.button("tts-start","다운로드 시작",Command::Install,true,cx));
        } else {
            actions=actions.child(label("371 MB",12.,600.,c.muted)).child(grow())
                .child(self.button("tts-install",if s.corrupt {"다시 설치"}else{"모델 다운로드 및 설치"},Command::Install,true,cx));
        }
        section.child(actions).when(!s.message.is_empty(),|n|n.child(hint(&s.message,c)))
            .child(hint("모델  Supertonic OpenRAIL-M    ·    추론 코드  MIT",c))
    }

    fn cloud(&self,cx:&Context<Self>)->Div {
        let c=self.colors;
        let mut body=card(c).flex().flex_col().w_full().flex_none().gap(px(10.)).p(px(18.))
            .child(label("TTS API",15.,670.,c.ink));
        for i in 0..2 {
            let has=self.current.as_ref().is_some_and(|k|k.present(i));
            let field=match self.edit[i].as_deref() {
                Some("")=>"삭제 예정",Some(_)=>"••••••••••  ·  변경 예정",
                _ if has=>"••••••••••  ·  등록됨",_=>"미등록",
            };
            let mut controls=row().gap(px(6.)).w_full().child(row().h(px(34.)).px(px(11.)).flex_1().rounded(px(6.))
                .border_1().border_color(rgb(c.edge)).bg(rgb(c.bg)).child(line(field,12.,520.,c.muted)));
            if self.current.is_some() && !self.pending {
                controls=controls.child(self.button(("tts-paste",i),"붙여넣기",Command::Paste(i),false,cx));
                if i==1 {controls=controls.child(self.button("tts-file","파일 선택",Command::File,false,cx));}
                if has || self.edit[i].is_some() {
                    controls=controls.child(self.button(("tts-clear",i),if self.edit[i].is_some() {"되돌리기"}else{"삭제"},Command::Clear(i),false,cx));
                }
            }
            body=body.child(label(["OpenAI TTS API Key","Google TTS 인증 정보"][i],12.,610.,c.ink)).child(controls);
        }
        body.child(hint("Google은 서비스 계정 JSON 또는 해당 파일 경로를 사용합니다. 두 항목은 AI 표지 판독 키와 별도로 저장됩니다.",c))
            .child(hint("클라우드 음성을 재생하면 선택한 서비스로 낭독할 문장이 전송됩니다. 이용 요금이 발생할 수 있습니다.",c))
    }
}

fn hint(text:&str,c:Colors)->Div {
    gpui::div().w_full().text_size(px(12.)).line_height(px(19.)).text_color(rgb(c.muted)).child(crate::interface::tr(text).to_owned())
}

impl Render for Manager {
    fn render(&mut self,w:&mut Window,cx:&mut Context<Self>)->impl IntoElement {
        let c=self.colors;
        let body = col().size_full().gap(px(12.)).p(px(18.)).bg(rgb(c.bg)).font_family("BM Reader 500")
            .track_focus(&self.focus).on_key_down(cx.listener(|s,e:&KeyDownEvent,w,cx|{
                if e.keystroke.key=="escape" {s.act(if s.confirm {Command::Back}else{Command::Close},w,cx);}
            }))
            .child(row().flex_none().gap(px(10.)).child(icon("Headphones",19.,c.accent)).child(label("음성 읽기",20.,700.,c.ink)))
            .child(crate::style::scroll::Area(col().id("tts-settings-list").overflow_y_scroll().min_h_0().flex_1().w_full().gap(px(14.)).p(px(2.))
                .child(self.model(cx)).child(self.cloud(cx))))
            .child(row().gap(px(8.)).flex_none().w_full()
                .child(line(crate::interface::tr(if self.pending {"설정 확인 중"}else{&self.info}).to_owned(),12.,550.,c.ink).flex_1())
                .when(self.link.is_some() && !self.pending,|n|n.child(self.button("tts-refresh","다시 불러오기",Command::Reload,false,cx)))
                .child(self.button("tts-close","닫기",Command::Close,false,cx))
                .when(self.edit.iter().any(Option::is_some) && !self.pending,|n|n.child(self.button("tts-save","적용",Command::Save,true,cx))));
        crate::titlebar::frame(w, body)
    }
}

#[cfg(feature="visual-checks")]
pub(crate) fn exercise(op:&str,link:Option<Shared>,colors:Colors,cx:&mut App) {
    assert!(crate::runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
    if op=="open" {open(link,colors,true,cx);return;}
    let Some(window)=LIVE.get() else {return;};
    let _=window.update(cx,|s,w,cx|{
        assert!(s.automatic);
        let cmd=match op {
            "key"=>{s.input(0,"fixture-only".into(),cx);return;}
            "invalid"=>{s.input(1,"{".into(),cx);return;}
            "save"=>Command::Save,
            "undo"=>Command::Clear(1),
            "delete"=>Command::Clear(0),
            "download"=>Command::Install,
            "back"=>Command::Back,
            "close"=>Command::Close,
            "progress"|"error"|"complete"=>{
                s.confirm=false;
                s.progress=Status{directory:None,unknown:false,busy:op=="progress",corrupt:op=="error",valid:op=="complete",
                    percent:if op=="complete" {100}else{68},message:match op {
                        "progress"=>"모델 내려받기","error"=>"크기나 SHA-256이 일치하지 않습니다. 다시 시도하세요.",
                        _=>"파일 17개를 모두 확인했습니다.",
                    }.into()};
                cx.notify();
                return;
            }
            _=>return,
        };
        s.act(cmd,w,cx);
    });
}

#[cfg(feature="visual-checks")]
pub(crate) fn state(cx:&App)->serde_json::Value {
    let Some(window)=LIVE.get() else {return serde_json::Value::Null;};
    let Ok(s)=window.read(cx) else {return serde_json::Value::Null;};
    serde_json::json!({"present":s.current.as_ref().map(|v|[v.present(0),v.present(1)]),
        "edited":[s.edit[0].is_some(),s.edit[1].is_some()],"notice":!s.info.is_empty(),"confirm":s.confirm,
        "valid":s.progress.valid,"corrupt":s.progress.corrupt,"busy":s.progress.busy})
}

pub(crate) fn stop_installation() {
    installer::cancel();
}

pub(crate) fn close(cx:&mut App) {
    if let Some(window)=LIVE.take() {
        let _=window.update(cx,|_,w,_|w.remove_window());
    }
}

pub(crate) fn working(cx:&App)->bool {
    waiting(cx) || installer::busy()
}

pub(crate) fn waiting(cx:&App)->bool {
    OPENING.get() || LIVE.get().is_some_and(|window|window.read(cx).is_ok_and(|s|s.pending || s.checking))
}

#[cfg(feature="visual-checks")]
pub(crate) fn capture(path:&std::path::Path,cx:&mut App) {
    if let Some(window)=LIVE.get() && window.read(cx).is_ok_and(|s|s.automatic) {
        let _=cx.update_window(window.into(),|_,w,cx|{
            w.draw(cx).clear(cx);
            w.render_to_image().expect("voice settings").save(path).expect("settings image");
        });
    }
}
