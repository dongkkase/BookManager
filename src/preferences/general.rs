use super::*;
use crate::settings::Motion;

pub(super) const MODES:[Motion;3]=[Motion::System,Motion::Full,Motion::Reduced];

impl Panel {
    pub(crate) fn saved_motion(&self)->Motion {self.saved.motion()}
    pub(crate) fn comic_button_sound(&self) -> bool { self.saved.comic_button_sound }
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
        let name=&v.font_family;
        let sample=form::preview(name,v.font_scale,c,cx);
        let missing=!interface::fonts(cx).iter().any(|f|f.eq_ignore_ascii_case(name));
        col().flex_none().gap(px(8.)).p(px(16.)).my(px(6.)).rounded(px(6.)).border_1()
            .border_color(rgb(c.line)).child(sample).child(form::copy("선택한 글꼴과 크기의 미리보기",c).line_height(px(interface::size(11.) * 1.5)))
            .when(missing,|n|n.child(form::copy("설치되지 않은 글꼴입니다. 기본 글꼴로 표시합니다.",c)
                .text_color(rgb(c.gold))))
    }

    fn data_location(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c=self.c;
        let p=&self.prefs;
        let path=p.data.to_string_lossy().into_owned();
        let profile = profile::root();
        let name = interface::tr(if self.lib.shared.is_some() { "서재 데이터" } else { "앱 데이터" });
        let mut hint = format!("{} · {name}\n{path}", interface::tr("폴더 열기"));
        if p.data != profile {
            hint.push_str(&format!("\nShift · {}\n{}", interface::tr("앱 데이터"), profile.display()));
        }
        let size = interface::size(28.).max(36.);
        let width = self.preference_fieldset_width() - size - 12.;
        let face = Lettering::listing(12., 400., c.ink);
        let path = Paragraph::file_lines(&path, face, width, leading(face.size, 1.6), w);
        let text = self.selectable_paragraph(Passage::DataPath, 0, path, cx).flex_1().min_w_0();
        let target = shell::BarButton::Preference("data", 0);
        let hover = self.bar_hover.amount(target);
        let open = center().flex_none().size(px(size))
            .bg(rgb(mix(c.card, c.hover, hover))).child(icon("FolderOpen", 17., c.ink));
        let open = self.form_field(open, PrefAction::Data, true).rounded(px(6.)).border_color(rgb(c.edge));
        let line = row().flex_none().gap(px(12.)).child(text);
        if p.opening_folder.is_some() { return line.child(open.opacity(0.55)); }
        let open = click(open, "pref-data", cx, |s, w, cx| {
            s.prefs.keyboard_nav = false;
            s.preference_action(if w.modifiers().shift { PrefAction::Native } else { PrefAction::Data }, 1, w, cx);
        });
        line.child(title_hint(self.bar_button(open, target, cx), hint, c))
    }

    pub(super) fn preference_general(&self, w: &Window, cx: &Context<Self>)->Div {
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
                if self.lib.shared.is_some() {"이전 버전에서 고른 화면 효과입니다. 여기서 선택해 적용하면 두 앱이 같은 설정을 사용합니다."}else{"이전 버전의 화면 효과를 사용 중입니다."},c)))
            .child(self.form_switch(ComicSound, p.draft.comic_button_sound, "최적화·저장 버튼 효과음", "", cx));
        let sound=self.form_group("작업 완료 알림")
            .child(self.form_switch(Play,a.play_sound,"작업 완료 알림음 재생","",cx));
        let sound = self.media_fields(sound, Kind::Sound, cx);
        let loading = self.media_fields(self.form_group("로딩 이미지 변경"), Kind::Image, cx);
        let data=self.form_group("데이터 폴더")
            .child(form::copy(if self.lib.shared.is_some() {
                "서재 설정, 도서 정보, 썸네일과 캐시를 보관합니다. Shift 키를 누른 채 폴더를 열면 앱 데이터가 표시됩니다."
            }else{"창 위치와 화면 배치, 독서 기록과 문서 주석을 보관합니다."},c).mt(px(12.)))
            .child(form::field_label(if self.lib.shared.is_some() { "서재 데이터" } else { "앱 데이터" }, c))
            .child(self.data_location(w, cx));
        self.form_page().child(display).child(sound).child(loading).child(data)
    }
}
