use super::*;

impl Desk {
    pub(in crate::work) fn organizer_report(&self)->Option<crate::work::results::Report>{
        use crate::work::results::{LogEntry,Outcome,Report};
        // Log one outcome per checked source. A single source can hand off several volumes.
        let (r, sources) = self.work.organizer.result.as_ref()?;
        let entries = sources.iter().map(|path| {
            if r.unchanged.contains(path){LogEntry::new(path,Outcome::Skipped,interface::tr("원본 유지"))}
            else{LogEntry::new(path,Outcome::Saved,"")}
        }).collect();
        let mut report=Report::new("압축 평탄화 완료",entries);
        if r.preserved>0{
            report.summary=interface::format("부록이 든 원본 {}개를 추가 보관했습니다.",&[&number(r.preserved)]);
        }
        report.warn(r.log_warning,"정리는 끝났지만 작업 로그를 남기지 못했습니다.");
        report.warn(r.warning,"서재를 새로 고쳐 표지와 메타데이터를 확인하세요.");
        report.warn(r.map.cleanup_warning,"임시 파일과 outputs.pending.json을 확인하세요.");
        report.forward(Tab::Renamer,r.outputs.clone());
        Some(report)
    }

    pub(in crate::work) fn retire_organizer_result(&mut self){self.work.organizer.result=None;}

    pub(crate) fn organizer_dialog(&self, menu: Menu, cx: &Context<Self>) -> Div {
        let c = self.c;
        let (titles, offset): (&[&'static str], _) = if menu == Menu::OrgFolders {
            (&["기본값", "책제목", "파일명"], 0)
        } else { (&names::ACTIONS, 3) };
        let mut body = col().w_full();
        for (i, &title) in titles.iter().enumerate() {
            let key = shell::BarButton::Context(menu, "org-choice", i);
            let t = self.bar_hover.amount(key);
            let option = row().w_full().h(px(interface::row_height(35.))).flex_none()
                .bg(rgb(mix(c.card, c.hover, t)))
                .px(px(10.)).rounded(px(6.)).text_color(rgb(mix(c.ink, c.accent, t))).font(interface::ui_font(450.))
                .text_size(px(interface::size(13.))).whitespace_nowrap().child(interface::tr(title));
            let action = click(option, ("option",i),cx,move |s,w,cx| {
                s.menu = Menu::None;
                s.focus.focus(w,cx);
                s.organizer_rule(i+offset,cx);
            }).active(move |n| n.bg(rgb(c.tint)));
            body = body.child(self.bar_button(action, key, cx));
        }
        body
    }
}
