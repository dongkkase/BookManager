use super::*;
use crate::settings::Motion;

pub(super) const MODES:[Motion;3]=[Motion::System,Motion::Full,Motion::Reduced];

impl Panel {
    pub(crate) fn saved_motion(&self)->Motion {self.saved.motion()}
}

impl Desk {
    pub(crate) fn menu_motion(&self,cx:&App)->Motion {
        if self.prefs.opened {self.prefs.draft.motion()}else{*cx.global::<Motion>()}
    }

    pub(crate) fn set_motion(&mut self,mode:Motion,w:&mut Window,cx:&mut Context<Self>){
        let p=&mut self.prefs;
        if p.saving || p.loading {return;}
        if p.opened {
            p.draft.choose_motion(mode);
            p.changed();
            cx.notify();
            return;
        }
        if !self.lib.local {
            self.publish_motion(mode,cx);
            return;
        }
        p.draft=p.saved.clone();
        p.draft.choose_motion(mode);
        p.ready=true;
        self.save_preferences(w,cx);
    }

    fn font_sample(&self,cx:&Context<Self>)->Div {
        let v=&self.prefs.draft;
        let c=self.c;
        let size=14.*v.font_scale as f32/100.;
        let name=&v.font_family;
        let sample=div().font(interface::preview(name,cx)).text_size(px(size.round()))
            .line_height(px((size*1.6).round())).text_color(rgb(c.ink))
            .child(interface::tr("가나다 ABC 123 · 편안한 책 관리"));
        let missing=!interface::fonts(cx).iter().any(|f|f.eq_ignore_ascii_case(name));
        col().flex_none().gap(px(8.)).p(px(16.)).my(px(6.)).rounded(px(6.)).border_1()
            .border_color(rgb(c.line)).child(sample).child(form::copy("선택한 글꼴과 크기의 미리보기",c))
            .when(missing,|n|n.child(form::copy("설치되지 않은 글꼴입니다. 기본 글꼴로 표시합니다.",c)
                .text_color(rgb(c.gold))))
    }

    fn data_location(&self,action:PrefAction,path:&std::path::Path,cx:&Context<Self>)->Div {
        let c=self.c;
        let p=&self.prefs;
        let title=if action==PrefAction::Native {"Rust 앱 데이터"}else{"현재 저장 경로"};
        let text=if p.opening_folder==Some(action) {interface::tr("폴더를 여는 중…").to_owned()}
            else {path.to_string_lossy().into_owned()};
        let field=row().gap(px(12.)).min_h(px(interface::row_height(42.))).pl(px(12.)).pr(px(6.))
            .child(line(text,12.5,500.,c.ink).flex_1().text_ellipsis_middle())
            .child(square("FolderOpen",c).bg(rgb(c.soft)));
        let field=self.form_field(field,action,true);
        let index=p.actions().iter().position(|&a|a==action).unwrap();
        let body=col().gap(px(7.)).flex_none().child(label(title,12.5,570.,c.ink));
        if p.opening_folder.is_some() {return body.child(field.opacity(0.65));}
        body.child(explain(button(field,("prefs-row",index),c,cx,move|s,w,cx|{
            s.prefs.keyboard_nav=false;
            s.preference_action(action,1,w,cx);
        }),format!("{}\n{}",interface::tr("폴더 열기"),path.display()),c))
    }

    pub(super) fn preference_general(&self,cx:&Context<Self>)->Stateful<Div> {
        use PrefAction::*;
        let c=self.c;
        let p=&self.prefs;
        let a=&p.draft.archive;
        let display=self.form_group("언어 및 화면 표시")
            .child(self.form_select(List::Language,"언어 (Language)",cx))
            .child(self.form_select(List::Font,"글꼴 (Font)",cx))
            .child(self.form_select(List::Scale,"글꼴 크기 (Size)",cx))
            .child(self.font_sample(cx))
            .child(self.form_select(List::Motion,"애니메이션",cx))
            .when(p.draft.local_motion.is_some(),|n|n.child(form::copy(
                if self.lib.shared.is_some() {"이전 Rust 버전에서 고른 화면 효과입니다. 여기서 선택해 적용하면 두 앱이 같은 설정을 사용합니다."}else{"이전 Rust 버전의 화면 효과를 사용 중입니다."},c)));
        let listen=center().h(px(interface::row_height(40.))).w(px(40.)).child(icon("Play",16.,c.ink));
        let listen=self.form_button(self.form_field(listen,Listen,true),Listen,cx);
        let sound=self.form_group("작업 완료 알림")
            .child(self.form_switch(Play,a.play_sound,"작업 완료 알림음 재생","",cx))
            .child(row().gap(px(8.)).child(col().flex_1()
                .child(self.form_select(List::Sound,"완료 알림 소리",cx))).child(listen));
        let separate=p.data!=profile::root();
        let data=self.form_group("데이터 폴더")
            .child(form::copy(if self.lib.shared.is_some() {"두 앱이 같은 서재와 설정을 저장하는 폴더입니다."}else{"Rust에서 사용하는 창 위치, 화면 배치와 문서 주석을 보관합니다."},c))
            .child(self.data_location(Data,&p.data,cx))
            .when(separate,|n|n.child(self.data_location(Native,&profile::root(),cx))
                .child(form::copy("Rust에서 사용하는 창 위치, 화면 배치와 문서 주석을 보관합니다.",c)));
        let screen=row().min_h(px(interface::row_height(44.))).gap(px(10.)).px(px(12.)).bg(rgb(c.card))
            .child(icon("Palette",16.,c.accent)).child(label("화면 설정",12.5,600.,c.ink))
            .child(line("테마, 사이드바, 추천 도서 자동 넘김",12.,500.,c.muted).flex_1()).child(icon("ChevronRight",15.,c.muted));
        self.form_page().child(display).child(sound).child(data)
            .child(self.form_button(self.form_field(screen,Screen,true),Screen,cx))
    }
}
