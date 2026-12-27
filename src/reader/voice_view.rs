use super::*;
use crate::{narration::options::{Engine,GOOGLE,OPENAI,voice_name},reader::voice::{Cmd,Sheet}};
use leaf::neural::{VOICES,PRESETS};
use Action::Voice;

fn button(cx:&Context<Reader>,id:impl Into<ElementId>,cmd:Cmd,text:impl crate::interface::Caption,on:bool)->Stateful<Div> {
    tap(cx,id,Voice(cmd),center().flex_none().min_w_0().h(px(30.)).px(px(8.)).rounded(px(7.))
        .bg(rgb(if on {chrome().tint}else{chrome().soft})).child(line(text,12.,600.,if on {chrome().accent}else{chrome().ink})))
        .hover(|n|n.bg(rgb(chrome().tint)))
}

fn adjust(cx:&Context<Reader>,id:usize,name:&str,value:String,a:Cmd,b:Cmd)->Div {
    row().h(px(30.)).w_full().flex_none().gap(px(4.))
        .child(line(name.to_owned(),12.,500.,chrome().muted).flex_1())
        .child(button(cx,("dec",id),a,"−",false))
        .child(center().w(px(98.)).overflow_hidden().child(line(value,12.,600.,chrome().ink)))
        .child(button(cx,("inc",id),b,"+",false))
}

impl Reader {
    pub(in crate::reader::view) fn voice_toolbar(&self,cx:&Context<Self>)->Div {
        let bar=&self.voice;
        let o=&bar.settings;
        let (running,paused,waiting)=bar.state();
        let narrow=self.viewport.w<890.;
        let tiny=self.viewport.w<660.;
        let status=if !bar.ready {"확인 중"}else if paused {"일시 정지"}else if waiting {"준비 중"}
            else if bar.preview.is_some() {"미리 듣는 중"}else if running {"읽는 중"}else{"읽어주기"};
        let play=running && !paused && bar.preview.is_none();
        row().w_full().flex_none().h(px(self.tool_layout().height)).bg(rgb(chrome().bg)).px(px(if tiny {5.}else{15.}))
            .gap(px(if narrow {4.}else{10.})).border_b_1().border_color(rgb(chrome().line))
            .when(!tiny,|d|d.child(row().flex_1().min_w_0().overflow_hidden().gap(px(8.))
                .child(icon("AudioLines",17.,chrome().accent)).child(label("TTS",13.,700.,chrome().ink))
                .when(!narrow,|n|n.child(line(self.session.name(),13.,600.,chrome().ink)))))
            .child(cluster()
                .child(tool(cx,"tts-prev","ChevronLeft",Voice(Cmd::Move(-1)),false,self.page>0))
                .child(tool(cx,"tts-play",if play {"Pause"}else{"Play"},Voice(Cmd::Play),play,bar.ready && self.count()>0))
                .child(tool(cx,"tts-stop","Square",Voice(Cmd::Stop),false,running))
                .child(tool(cx,"tts-next","ChevronRight",Voice(Cmd::Move(1)),false,self.neighbor(self.page,1).is_some())))
            .when(!tiny,|n|n.child(col().min_w(px(74.)).gap(px(1.))
                .child(label(status,11.,600.,if running {chrome().accent}else{chrome().muted}))
                .child(label(crate::interface::translated!("{} / {}쪽",self.page+1,self.count()),10.,500.,chrome().muted))))
            .child(tap(cx,"tts-voices",Voice(Cmd::Sheet(Sheet::Voices)),cluster().min_w_0().overflow_hidden()
                .w(px(if tiny {110.}else if narrow {150.}else{204.})).gap(px(5.)).px(px(9.))
                .child(line(if tiny {o.label(&bar.voices)} else {format!("{} · {}",o.engine.title(),o.label(&bar.voices))},12.,600.,chrome().ink).flex_1())
                .child(icon("ChevronDown",14.,chrome().muted))).hover(|n|n.bg(rgb(chrome().tint))))
            .child(button(cx,"tts-rate",Cmd::Sheet(Sheet::Rate),format!("{:.2}×",o.rate),self.panel==Panel::Speech && bar.sheet==Sheet::Rate))
            .when(o.engine==Engine::Supertonic,|d|d.child(tool(cx,"tts-styles","Settings",
                Voice(Cmd::Sheet(Sheet::Style)),self.panel==Panel::Speech && bar.sheet==Sheet::Style,true)))
            .child(button(cx,"tts-auto",Cmd::Auto,if tiny {"연속"}else{"자동 넘김"},o.auto_advance))
            .child(tool(cx,"tts-close","X",Voice(Cmd::Close),false,true))
    }

    pub(super) fn voice_panel(&self,cx:&Context<Self>)->Div {
        let sheet=self.voice.sheet;
        let o=&self.voice.settings;
        let (name,width,height)=match sheet {
            Sheet::Voices=>("음성 선택",394.,596.),
            Sheet::Rate=>("재생 속도",340.,167.),
            Sheet::Style=>("Supertonic 낭독 스타일",986.,if self.voice.advanced.contains(&true) {702.}else{566.}),
        };
        let width=f32::min(width,self.viewport.w-24.);
        let height=f32::min(height,self.viewport.h-70.);
        let left=if sheet==Sheet::Style {(self.viewport.w-width)*0.5} else {(self.viewport.w-width-52.).max(12.)};
        let panel=at(left,57.,width,height).flex().flex_col().bg(rgb(chrome().card)).border_1().border_color(rgb(chrome().line))
            .rounded(px(14.)).p(px(14.)).gap(px(10.)).occlude().shadow(shadow(0x142b3b38,4.,22.))
            .child(self.header(cx,name));
        let body=col().id("tts-list").w_full().flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.panel_scroll).gap(px(8.));
        match sheet {
            Sheet::Voices=>panel.child(body.child(self.voices_list(cx))).child(row().flex_none().gap(px(7.))
                .child(button(cx,"voice-config",Cmd::Manage,"음성 설정",false))
                .child(line(o.label(&self.voice.voices),12.,600.,chrome().ink).flex_1())
                .child(button(cx,"voice-demo",Cmd::Preview(None),if self.voice.preview.is_some() {"미리 듣기 정지"}else{"미리 듣기"},true))),
            Sheet::Rate=>panel.child(body.child(adjust(cx,0,"배속",format!("{:.2}×",o.rate),Cmd::Rate(-1),Cmd::Rate(1)))
                .child(row().gap(px(4.)).children([50,75,100,125,150,200].map(|r|
                    button(cx,("rate",r as usize),Cmd::Value(r),format!("{}×",r as f64/100.),(o.rate*100.).round() as i32==r))))),
            Sheet::Style=>panel.child(body.child(self.styles(cx,width))).child(row().w_full().flex_none().gap(px(10.))
                .child(button(cx,"style-reset",Cmd::Reset,"초기화",false)).child(grow())
                .child(button(cx,"style-demo",Cmd::Preview(None),if self.voice.preview==Some(None) {"정지"}else{"전체 미리 듣기"},true))),
        }
    }

    fn voices_list(&self,cx:&Context<Self>)->Div {
        let bar=&self.voice;
        let o=&bar.settings;
        let item=|e:Engine,i:usize,name:String,info:&str,selected:bool|{
            let active=o.engine==e && selected;
            tap(cx,("voice-select",e as usize*10000+i),Voice(Cmd::Pick(e,i)),
                row().flex_none().h(px(32.)).w_full().rounded(px(6.)).px(px(8.)).gap(px(7.))
                    .when(active,|d|d.bg(rgb(chrome().tint)).child(icon("Check",13.,chrome().accent)))
                    .child(line(name,12.,if active {650.}else{500.},if active {chrome().accent}else{chrome().ink}).flex_1())
                    .child(label(crate::interface::tr(info).to_owned(),11.,500.,chrome().muted))).hover(|n|n.bg(rgb(chrome().tint)))
        };
        let lang=self.places(self.page).into_iter().filter_map(|p|self.text_at(p.index))
            .find(|page|page.value.chars().any(char::is_alphabetic))
            .map_or("ko",|page|leaf::neural::language(&page.value,"ko"));
        let mut list=col().w_full().flex_none().pr(px(4.)).gap(px(3.));
        let mut engines=[Engine::System,Engine::Supertonic,Engine::Openai,Engine::Google];
        engines.sort_by_key(|e|*e!=o.engine);
        for e in engines {
            list=list.child(title(e.title()));
            if matches!(e,Engine::Google|Engine::Openai) {
                list=list.child(hint("재생 시 이 서비스로 낭독 문장을 전송합니다. 이용 요금이 발생할 수 있습니다."));
            }
            match e {
                Engine::System=>{
                    list=list.child(item(e,0,"기본 음성".into(),"시스템",o.voice_uri.is_empty()));
                    if !bar.voices.iter().any(|v|v.supports(lang)) {
                        list=list.child(hint("현재 언어와 일치하는 시스템 음성을 찾지 못했습니다."));
                    } else if !o.voice_uri.is_empty() && !bar.voices.iter().any(|v|v.id==o.voice_uri && v.supports(lang)) {
                        list=list.child(hint("저장된 음성이 현재 언어와 달라 기본 음성을 사용합니다."));
                    }
                    for (i,v) in bar.voices.iter().enumerate().filter(|(_,v)|v.lang.is_empty() || v.supports(lang)) {
                        list=list.child(item(e,i+1,v.name.clone(),&v.lang,o.voice_uri==v.id));
                    }
                }
                Engine::Supertonic=>for (i,code) in VOICES.into_iter().enumerate() {
                    list=list.child(item(e,i,voice_name(code).to_string(),code,o.supertonic_voice==code));
                },
                Engine::Openai=>for (i,name) in OPENAI.into_iter().enumerate() {
                    list=list.child(item(e,i,name.into(),"클라우드",o.openai_voice==name));
                },
                Engine::Google=>for (i,code) in GOOGLE.into_iter().enumerate() {
                    list=list.child(item(e,i,["한국어","영어(미국)","일본어"][i].into(),code,o.google_voice==code));
                },
            }
        }
        list
    }

    fn role_card(&self,i:usize,cx:&Context<Self>)->Div {
        let bar=&self.voice;
        let s=&bar.settings.supertonic_reading;
        let p=bar.role(i);
        let active=[true,s.dialogue_enabled,s.thought_enabled][i];
        let advanced=bar.advanced[i];
        let id=i*10;
        let mut card=col().min_w_0().p(px(12.)).rounded(px(9.)).border_1().border_color(rgb(chrome().line)).gap(px(9.))
            .child(row().w_full().h(px(30.)).gap(px(4.))
                .child(label(["일반 문장","대사","속마음"][i],14.,650.,chrome().ink)).child(grow())
                .when(i>0,|n|n.child(button(cx,("role-on",i),Cmd::Allow(i),if active {"자동 구분 켬"}else{"자동 구분 끔"},active))))
            .child(adjust(cx,id,"음성",p.custom_style.as_ref().map_or_else(||voice_name(&p.voice).into(),|v|v.name.clone()),
                Cmd::RoleVoice(i,-1),Cmd::RoleVoice(i,1)))
            .child(adjust(cx,id+1,"스타일",p.preset().map_or("사용자 설정",|n|PRESETS[n].0).into(),Cmd::Preset(i,-1),Cmd::Preset(i,1)))
            .child(row().gap(px(6.)).child(button(cx,("role-adv",i),Cmd::Advanced(i),"고급 설정",advanced))
                .child(grow()).child(button(cx,("role-try",i),Cmd::Preview(Some(i)),
                    if bar.preview==Some(Some(i)) {"정지"}else{"미리 듣기"},true)));
        if advanced {
            card=card.child(adjust(cx,id+2,"합성 속도",format!("{:.2}×",p.speed),Cmd::Speed(i,-1),Cmd::Speed(i,1)))
                .child(adjust(cx,id+3,"구간 쉼",crate::interface::translated!("{}초",format_args!("{:.2}",p.pause)),Cmd::Pause(i,-1),Cmd::Pause(i,1)))
                .child(row().gap(px(5.)).child(button(cx,("role-import",i),Cmd::Import(i),"스타일 JSON 가져오기",false))
                    .when(p.custom_style.is_some(),|n|n.child(button(cx,("role-clear",i),Cmd::Clear(i),"해제",false))));
        }
        card
    }

    fn styles(&self,cx:&Context<Self>,width:f32)->Div {
        let s=&self.voice.settings.supertonic_reading;
        let stack=width<907.;
        let cards=div().flex().w_full().gap(px(10.)).when(stack,|n|n.flex_col())
            .children((0..3).map(|i|self.role_card(i,cx).when(!stack,|d|d.flex_1()).when(stack,|d|d.w_full())));
        let mut effects=col().flex_none().w_full().p(px(12.)).rounded(px(9.)).border_1().border_color(rgb(chrome().line)).gap(px(10.))
            .child(adjust(cx,40,"합성 단계",s.total_step.to_string(),Cmd::Steps(-1),Cmd::Steps(1)))
            .child(row().gap(px(5.)).flex_wrap().child(subtitle("비명 표현")).child(grow())
                .children(["원문대로","짧고 작게","생략"].into_iter().enumerate().map(|(i,text)|
                    button(cx,("effects",i),Cmd::Effects(i),text,s.effects_mode==["original","shorten","skip"][i]))));
        if s.effects_mode=="shorten" {
            effects=effects.child(adjust(cx,41,"음량",format!("{:.0}%",s.effects_volume*100.),Cmd::Volume(-1),Cmd::Volume(1)))
                .child(adjust(cx,42,"최대 길이",crate::interface::translated!("{}초",format_args!("{:.1}",s.effects_max_seconds)),Cmd::Maximum(-1),Cmd::Maximum(1)))
                .child(row().child(subtitle("고음 완화")).child(grow())
                    .child(button(cx,"fx-soften",Cmd::Soften,if s.effects_soften {"켬"}else{"끔"},s.effects_soften)));
        }
        col().w_full().flex_none().gap(px(12.)).pr(px(3.)).child(cards).child(effects)
    }
}
