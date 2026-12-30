use super::*;

impl Desk {
    pub(in crate::preferences) fn preference_speech(&self,cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let c=self.c;
        let notice=form::notice("모델 설치는 확인 후 시작되며, 하단의 ‘적용’ 버튼과 별개로 진행됩니다.",c);
        let mut local=form::fieldset(c,(self.width*0.015).clamp(14.,22.)).gap(px(14.))
            .child(row().flex_none().gap(px(7.)).mb(px(2.)).child(icon("AudioLines",17.,c.muted))
                .child(label("Supertonic 3 (로컬)",13.,700.,c.ink).line_height(px(interface::size(13.)*1.5)).whitespace_normal()))
            .child(col().flex_none()
                .when(!p.speech.model.as_ref().is_some_and(|m|m.valid),|n|n.child(notice))
                .child(form::copy("낭독할 텍스트를 외부로 보내지 않고 기기에서 음성을 생성합니다. 최초 모델 설치에는 인터넷 연결이 필요합니다.",c)));
        if let Some(model)=&p.speech.model {
            if p.speech.retrying {
                local=local.child(form::copy("설치 상태 확인 중",c));
            } else if model.unknown {
                local=local.child(row().w_full().flex_none().gap(px(16.))
                    .child(form::copy("모델 설치 상태를 확인할 수 없습니다.",c).flex_1())
                    .child(self.speech_button(Action::Retry,"다시 확인",false,cx)));
            } else if model.busy {
                let meter=div().flex_none().w_full().h(px(7.)).rounded(px(4.)).bg(rgb(c.line))
                    .child(div().h_full().w(relative(model.percent as f32/100.)).rounded(px(4.)).bg(rgb(c.accent)));
                let height=px((interface::size(12.)*1.42).round());
                let phase=match model.message.as_str() {
                    "모델 내려받기"=>"모델 다운로드",
                    "모델 검증 중"=>"모델 파일 확인",
                    other=>other,
                };
                let action=PrefAction::Speech(Action::Stop);
                let mut line=row().gap(px(9.))
                    .child(label(interface::tr(phase).to_owned(),12.,400.,c.ink).line_height(height).flex_1().whitespace_normal());
                if let Some(index)=p.form.slot(action) {
                    let stop=p.form.mark(center().relative().rounded(px(4.)).px(px(6.)).h(height)
                        .child(label("중단",11.,500.,c.muted)),index)
                        .when(p.keyboard_nav && p.focus==Focus::Body(index),|n|n.child(keyboard_ring(c,8.,4.)));
                    line=line.child(self.form_button(stop,action,cx));
                }
                local=local.child(col().gap(px(9.)).flex_none().child(line
                    .child(label(format!("{}%",model.percent),12.,700.,c.ink).line_height(height))).child(meter));
            } else if model.valid {
                let status=center().py(px(5.)).px(px(10.)).rounded(px(6.)).bg(rgb(mix(c.bg,c.good,0.10)))
                    .child(label("설치됨",11.,650.,c.good).line_height(px(interface::size(11.)*1.65)));
                local=local.child(row().flex_none().child(explain(click(status,"speech-installed",cx,move|s,_,cx|{
                    s.run_install(false,cx);
                }).hover(|n|n.bg(rgb(mix(c.bg,c.good,0.16)))),"설치 파일 확인",c)));
                if let Some(path)=&model.directory {
                    local=local.child(form::copy(path.display().to_string(),c));
                }
            } else {
                let (status,caption)=if model.corrupt {("복구 필요","다시 설치")}else{("설치되지 않음","모델 다운로드 및 설치")};
                local=local.child(row().gap(px(16.)).w_full().flex_none()
                    .child(self.speech_button(Action::Install,caption,true,cx).flex_1().min_w_0())
                    .child(form::copy(status,c)));
            }
            if !model.busy && !model.unknown && !model.message.is_empty() {
                local=local.child(form::copy(interface::tr(&model.message).to_owned(),c));
            }
        }else{local=local.child(form::copy("설치 상태 확인 중",c));}
        let panel=self.form_page().child(local.child(form::copy("모델: Supertonic OpenRAIL-M · 추론 코드: MIT",c)));
        let mut cloud=self.form_group("TTS API");
        if p.speech.editor.is_some() {
            cloud=cloud.child(self.credential_input(Secret::Voice(0),"OpenAI TTS API Key",cx))
                .child(self.credential_input(Secret::Voice(1),"Google TTS 인증 정보",cx))
                .child(form::copy("BookManager의 Google TTS를 사용하려면 서비스 계정 JSON 내용 또는 해당 파일 경로를 입력하세요.",c))
                .child(explain(form::copy("음성 읽기에 사용하는 인증 정보이며, AI 표지 제목 검색과는 별도 항목으로 저장됩니다.",c)
                    .mt(px(2.)).id("cloud-voice-notice"),
                    "클라우드 음성을 재생하면 선택한 서비스로 낭독할 문장이 전송됩니다. 이용 요금이 발생할 수 있습니다.",c));
        } else {
            cloud=cloud.child(form::copy("공유 서재를 열면 음성 인증 정보를 설정할 수 있습니다.",c));
        }
        panel.child(cloud)
    }

    fn speech_button(&self,item:Action,title:&'static str,primary:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let action=PrefAction::Speech(item);
        let p=&self.prefs;
        let node=outline(c).min_h(px(interface::size(28.).max(36.))).h_auto().py(px(8.)).px(px(12.))
            .rounded(px(6.)).border_color(rgb(c.edge))
            .when(primary,|n|n.bg(rgb(c.accent)).border_color(rgb(c.accent)))
            .child(label(title,12.,500.,if primary {c.button}else{c.ink}).line_height(px(interface::size(12.)*1.25)).whitespace_normal());
        let Some(index)=p.form.slot(action) else {return node.opacity(0.55);};
        let node=p.form.mark(node,index)
            .when(p.keyboard_nav && p.focus==Focus::Body(index),|n|n.child(keyboard_ring(c,11.,6.)));
        if !primary {return self.form_button(node,action,cx);}
        let install=click(node,"speech-install",cx,move|s,w,cx|{
            s.prefs.keyboard_nav=false;
            s.preference_action(action,1,w,cx);
        }).hover(|n|n.bg(rgb(c.accent))).active(|n|n.opacity(0.85));
        col().child(install)
    }

    pub(in crate::preferences) fn speech_question(&self,yes:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut actions=row().w_full().justify_end().flex_none().gap(px(10.)).flex_wrap();
        for (i,title) in ["아니오","예"].into_iter().enumerate() {
            let option=outline(c).h(px(interface::row_height(36.)))
                .when(yes==(i==1),|n|n.border_2().border_color(rgb(c.accent)))
                .child(label(title,12.5,610.,c.ink));
            actions=actions.child(button(option,("speech-confirm",i),c,cx,move|s,_,cx|s.speech_confirm(i==1,cx)));
        }
        let dialog=card(c).w(px((self.width-60.).clamp(270.,520.))).max_h(px((self.height-72.).max(220.)))
            .p(px(20.)).gap(px(15.)).child(label("Supertonic 3 (로컬)",16.,690.,c.ink).whitespace_normal().flex_none())
            .child(col().id("speech-details").overflow_y_scroll()
                .child(super::super::view::help(Question::Install.message(),c)))
            .child(actions);
        center().absolute().inset_0().occlude().child(crate::style::backdrop(c.scrim(),5.)).child(dialog)
    }
}
