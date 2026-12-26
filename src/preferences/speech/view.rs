use super::*;

impl Desk {
    pub(in crate::preferences) fn preference_speech(&self,cx:&Context<Self>)->Stateful<Div> {
        let p=&self.prefs;
        let c=self.c;
        let notice=row().w_full().flex_none().items_start().gap(px(8.)).px(px(14.)).py(px(12.))
            .rounded(px(6.)).border_1().border_color(rgb(c.line)).bg(rgb(c.soft)).child(icon("Info",15.,c.muted))
            .child(form::copy("모델 설치는 확인 후 바로 시작합니다. 아래 ‘적용’ 버튼은 설정을 저장할 때만 사용합니다.",c)
                .flex_1().text_color(rgb(c.ink)));
        let local=form::fieldset(c,(self.width*0.015).clamp(14.,22.)).gap(px(12.))
            .child(row().flex_none().gap(px(7.)).mb(px(4.)).child(icon("AudioLines",16.,c.ink))
                .child(label("Supertonic 3 (로컬)",14.,700.,c.ink).whitespace_normal()))
            .child(notice)
            .child(form::copy("기기에서 음성을 생성합니다. 책의 본문을 외부로 보내지 않습니다.",c));
        let mut panel=self.form_page();
        if let Some(model)=&p.speech.model {
            let mut controls=row().gap(px(12.)).w_full().flex_none().flex_wrap();
            if model.busy {
                let meter=div().flex_1().min_w(px(108.)).h(px(6.)).rounded(px(3.)).bg(rgb(c.edge))
                    .child(div().h_full().w(relative(model.percent as f32/100.)).rounded(px(3.)).bg(rgb(c.accent)));
                controls=controls.child(meter).child(label(format!("{}%",model.percent),12.,600.,c.accent))
                    .child(self.speech_button(Action::Stop,"중단",false,cx));
            } else {
                let (status,action,caption)=if model.valid {("설치됨",Action::Verify,"설치 파일 확인")}
                    else if model.corrupt {("복구 필요",Action::Install,"다시 설치")}
                    else {("설치되지 않음",Action::Install,"모델 다운로드 및 설치")};
                controls=controls.child(self.speech_button(action,caption,!model.valid,cx).flex_grow(1.))
                    .child(label(status,12.5,630.,if model.valid {c.good}else{c.muted}))
                    .child(label(if model.valid {"724fb5a · 음성 10종"}else{"371 MB"},12.,530.,c.muted));
            }
            panel=panel.child(local.child(controls)
                .when(!model.message.is_empty(),|n|n.child(form::copy(interface::tr(&model.message).to_owned(),c)))
                .child(form::copy("모델  Supertonic OpenRAIL-M    ·    추론 코드  MIT",c)));
        }
        let mut cloud=self.form_group("TTS API");
        if let Some(draft)=&p.speech.editor {
            for (i,title) in ["OpenAI TTS API Key","Google TTS 인증 정보"].into_iter().enumerate() {
                let staged=draft.staged(i);
                let has=draft.original.present(i);
                let status=match staged {
                    Some(false)=>"적용 시 삭제",Some(true)=>"적용 시 교체",
                    None if has=>"등록됨",None=>"미등록",
                };
                let mut actions=row().w_full().flex_none().flex_wrap().gap(px(7.))
                    .child(row().flex_1().min_w(px(130.)).min_h(px(interface::row_height(36.))).px(px(12.))
                        .border_1().border_color(rgb(c.line)).rounded(px(9.)).bg(rgb(c.bg))
                        .child(label(status,12.,550.,c.muted).whitespace_normal()))
                    .child(self.speech_button(Action::Paste(i),"붙여넣기",false,cx));
                if i==1 {actions=actions.child(self.speech_button(Action::File,"파일 선택",false,cx));}
                if has || staged.is_some() {
                    actions=actions.child(self.speech_button(Action::Clear(i),if staged.is_some() {"되돌리기"}else{"삭제"},false,cx));
                }
                cloud=cloud.child(col().w_full().flex_none().gap(px(7.))
                    .child(label(title,12.5,620.,c.ink).whitespace_normal())
                    .child(actions.when(p.saving || p.speech.choosing,|e|e.opacity(0.55))));
            }
            cloud=cloud.child(form::copy("Google은 서비스 계정 JSON 또는 해당 파일 경로를 사용합니다. 두 항목은 AI 표지 판독 키와 별도로 저장됩니다.",c))
                .child(form::copy("클라우드 음성을 재생하면 선택한 서비스로 낭독할 문장이 전송됩니다. 이용 요금이 발생할 수 있습니다.",c));
        } else {
            cloud=cloud.child(form::copy("공유 서재를 열면 음성 인증 정보를 설정할 수 있습니다.",c));
        }
        panel.child(cloud)
    }

    fn speech_button(&self,item:Action,title:&'static str,primary:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let action=PrefAction::Speech(item);
        let node=outline(c).min_h(px(interface::row_height(36.))).h_auto().py(px(5.))
            .when(primary,|n|n.bg(rgb(c.accent)).border_color(rgb(c.accent)))
            .child(label(title,12.5,610.,if primary {0xffffff}else{c.ink}).whitespace_normal());
        let mut node=self.form_field(node,action,true);
        if primary && let Focus::Body(i)=self.prefs.focus && self.prefs.keyboard_nav && self.prefs.actions().get(i)==Some(&action) {
            node=node.border_2().border_color(rgb(c.ink));
        }
        self.form_button(node,action,cx)
    }

    pub(in crate::preferences) fn speech_question(&self,yes:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut actions=row().w_full().justify_end().flex_none().gap(px(10.)).flex_wrap();
        for (i,title) in ["취소","다운로드 시작"].into_iter().enumerate() {
            let option=outline(c).h(px(interface::row_height(36.)))
                .when(yes==(i==1),|n|n.border_2().border_color(rgb(c.accent)))
                .child(label(title,12.5,610.,c.ink));
            actions=actions.child(button(option,("speech-confirm",i),c,cx,move|s,_,cx|s.speech_confirm(i==1,cx)));
        }
        let dialog=card(c).w(px((self.width-60.).clamp(270.,520.))).max_h(px((self.height-72.).max(220.)))
            .p(px(20.)).gap(px(15.)).child(label("Supertonic 3 (로컬)",16.,690.,c.ink).whitespace_normal().flex_none())
            .child(col().id("speech-details").overflow_y_scroll()
                .child(super::super::view::help("GitHub에서 371 MB를 내려받습니다. 설치 중 약 800 MB의 디스크 여유 공간이 필요합니다. 기존 앱의 모델은 유지됩니다.",c)))
            .child(actions);
        center().absolute().inset_0().occlude().bg(rgba(0x13223a70)).child(dialog)
    }
}
