use super::*;

impl Desk {
    pub(super) fn preference_privacy(&self,cx:&Context<Self>)->Div {
        let c = self.c;
        let draft = &self.prefs.draft;
        let [reports,usage] = crate::telemetry::connected();
        let mut panel = self.form_group("오류 보고 및 사용 통계")
            .child(row().min_h(px(20.)).items_start().gap(px(6.)).child(icon("ShieldCheck",18.,c.muted))
                .child(form::copy("두 앱은 설정을 공유합니다. 앱 버전·운영체제·기능 식별자가 포함될 수 있습니다. 책 제목·본문·파일 경로·검색어·API 키와 오류 원문은 보내지 않습니다.",c).flex_1()));
        for (action,active,title,summary,connected) in [
            (PrefAction::Errors,draft.telemetry_error_reports,"오류 보고 보내기",
                "문제 해결을 위해 오류 유형과 발생한 기능을 보냅니다.",reports),
            (PrefAction::Usage,draft.telemetry_usage_stats,"기능 사용 빈도 보내기",
                "앱의 사용성 개선을 위해 메뉴와 기능의 사용 빈도수, 앱 설정 언어를 보냅니다.",usage),
        ] {
            let mut words = col().flex_1().gap(px(4.))
                .child(label(title,12.,500.,c.ink).line_height(px(interface::size(12.)*1.5)).whitespace_normal())
                .child(form::copy(summary,c).line_height(px(interface::size(11.)*1.6)));
            if !connected {
                words = words.child(form::copy("현재 연결되어 있지 않아 전송되지 않습니다.",c).line_height(px(interface::size(11.)*1.6)));
            }
            let toggle = self.preference_toggle(action,active);
            if let Some(index)=self.prefs.form.slot(action) {
                let field = row().gap(px(10.)).mt(px(6.)).child(words).child(self.prefs.form.mark(toggle,index));
                panel = panel.child(self.form_button(field,action,cx));
            }
        }
        let page = self.form_page().child(panel
            .child(col().mt(px(6.)).child(form::copy("두 항목은 기본으로 켜져 있습니다. 원하지 않는 항목의 스위치를 끈 뒤 ‘적용’을 누르세요. 언제든지 변경할 수 있습니다.",c))
                .child(form::copy("사용 통계에는 무작위 설치 ID가 포함됩니다. 끄고 적용하면 Rust의 ID를 삭제하고 전송 대기열을 비웁니다.",c))));
        if !self.prefs.author_lookup_available { return page; }

        let action = PrefAction::AuthorLookup;
        let title = if self.automatic_authors() { "자동 조회 끄기" } else { "자동 조회 켜기" };
        let entry = row().w_full().px(px(12.)).py(px(9.)).gap(px(8.))
            .child(label(title,12.,550.,c.ink).flex_1().whitespace_normal())
            .child(icon("ChevronRight",14.,c.muted));
        page.child(self.form_group("저자 자동 조회")
            .child(form::copy("Wikidata, Wikipedia, Open Library에 저자명을 보내고 일치한 소개와 사진을 저장합니다. 책 제목은 이 기기에서만 대조합니다.",c))
            .child(self.form_button(self.form_field(entry,action,true),action,cx)))
    }
}
