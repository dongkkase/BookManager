use super::*;
use crate::settings::Motion;

pub(super) const MODES:[Motion;3]=[Motion::System,Motion::Full,Motion::Reduced];

impl Panel {
    pub(crate) fn saved_motion(&self)->Motion {self.saved.motion()}
}

impl Desk {
    #[cfg(feature="visual-checks")]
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
        let size=13.*v.font_scale as f32/100.;
        let name=&v.font_family;
        let sample=div().font(interface::preview(name,cx)).text_size(px(size))
            .line_height(px(size*1.65)).text_color(rgb(c.ink))
            .child(interface::tr("가나다 ABC 123 · 편안한 책 관리"));
        let missing=!interface::fonts(cx).iter().any(|f|f.eq_ignore_ascii_case(name));
        col().flex_none().gap(px(8.)).p(px(16.)).my(px(6.)).rounded(px(6.)).border_1()
            .border_color(rgb(c.line)).child(sample).child(form::copy("선택한 글꼴과 크기의 미리보기",c).line_height(px(interface::size(16.5))))
            .when(missing,|n|n.child(form::copy("설치되지 않은 글꼴입니다. 기본 글꼴로 표시합니다.",c)
                .text_color(rgb(c.gold))))
    }

    fn data_location(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let p=&self.prefs;
        let path=p.data.to_string_lossy().into_owned();
        let mut hint=format!("{}\n{path}",interface::tr("폴더 열기"));
        if p.data!=profile::root() {
            hint.push_str(&format!("\nShift · {}\n{}",interface::tr("Rust 앱 데이터"),profile::root().display()));
        }
        let text=div().flex_1().min_w_0().whitespace_normal().text_color(rgb(c.ink))
            .font(interface::ui_font(400.)).text_size(px(interface::size(12.))).line_height(px(interface::size(19.2)));
        let text=self.selectable(text,Passage::DataPath,0,path,cx);
        let open=center().flex_none().size(px(interface::size(28.).max(36.))).child(icon("FolderOpen",16.,c.ink));
        let open=self.form_field(open,PrefAction::Data,true);
        let line=row().flex_none().gap(px(12.)).child(text);
        if p.opening_folder.is_some() {return line.child(open.opacity(0.55));}
        line.child(explain(button(open,"pref-data",c,cx,|s,w,cx|{
            s.prefs.keyboard_nav=false;
            s.preference_action(if w.modifiers().shift {PrefAction::Native}else{PrefAction::Data},1,w,cx);
        }),hint,c))
    }

    pub(super) fn preference_general(&self,cx:&Context<Self>)->Div {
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
        let sound=self.form_group("작업 완료 알림")
            .child(self.form_switch(Play,a.play_sound,"작업 완료 알림음 재생","",cx))
            .child(self.form_select(List::Sound,"완료 알림 소리",cx).mt(px(6.)));
        let data=self.form_group("데이터 폴더")
            .child(form::copy(if self.lib.shared.is_some() {
                "설정, 라이브러리 정보, 썸네일과 캐시 등이 저장되는 BookManagerData 폴더입니다."
            }else{"Rust에서 사용하는 창 위치, 화면 배치와 문서 주석을 보관합니다."},c).mt(px(12.)))
            .child(label("현재 저장 경로",12.,500.,c.ink).line_height(px(interface::size(18.))))
            .child(self.data_location(cx));
        self.form_page().child(display).child(sound).child(data)
    }
}
