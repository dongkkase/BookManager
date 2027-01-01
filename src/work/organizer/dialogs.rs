use super::*;

const FOLDER_RULES: [(&str, &str); 3] = [
    ("RotateCcw", "기본값"),
    ("BookOpenText", "책제목"),
    ("FileText", "파일명"),
];
const FILE_RULES: [(&str, &str); 9] = [
    ("BookOpen", "일괄: 권"),
    ("Layers3", "일괄: 화"),
    ("History", "일괄: 기존파일명"),
    ("FolderInput", "일괄: 폴더명 추출"),
    ("Type", "일괄: 제목추출"),
    ("List", "일괄: 폴더명 + 자동순번"),
    ("Rows3", "일괄: 폴더명 + 자동순번 + 화"),
    ("Library", "일괄: 폴더명 + 자동순번 + 권"),
    ("BookOpenText", "이전 책 제목 적용"),
];
pub(super) const PREVIOUS_TITLE: usize = FOLDER_RULES.len() + FILE_RULES.len() - 1;

fn choices(menu: Menu) -> &'static [(&'static str, &'static str)] {
    if menu == Menu::OrgFolders { &FOLDER_RULES } else { &FILE_RULES }
}

fn row_height() -> f32 {
    interface::size(28.).max(35.)
}

fn menu_height(menu: Menu) -> Pixels {
    px(10. + row_height() * choices(menu).len() as f32)
}

pub(super) fn report(result: anyhow::Result<engine::Completion>, sources: &[PathBuf], cancelled: bool)
    -> crate::work::results::Report {
    use crate::work::results::{LogEntry, Outcome, Report};
    let r = match result {
        Ok(saved) => saved,
        Err(error) => return Report::archive_failure("압축 파일 구조 정리 결과", sources, error, cancelled),
    };
    // Log one outcome per checked source. A single source can hand off several volumes.
    let entries = sources.iter().map(|path| {
        if let Some(detail) = r.failed.get(path) { LogEntry::new(path, Outcome::Error, detail) }
        else if r.unchanged.contains(path) { LogEntry::new(path, Outcome::Skipped, interface::tr("원본 유지")) }
        else { LogEntry::new(path, Outcome::Saved, "") }
    }).collect();
    let title = if r.failed.is_empty() { "압축 평탄화 완료" } else { "압축 파일 구조 정리 결과" };
    let mut report = Report::archive(title, entries);
    if r.preserved > 0 {
        report.summary = interface::format("부록이 든 원본 {}개를 추가 보관했습니다.", &[&number(r.preserved)]);
    }
    report.warn(r.log_warning, "정리는 끝났지만 작업 로그를 남기지 못했습니다.");
    report.warn(r.title_changes.is_none() && r.outputs.len() > r.unchanged.len(), "정리는 끝났지만 이전 책 제목을 저장하지 못했습니다.");
    report.warn(r.warning, "서재를 새로 고쳐 표지와 메타데이터를 확인하세요.");
    report.warn(r.map.cleanup_warning, "임시 파일과 outputs.pending.json을 확인하세요.");
    report.forward(Tab::Renamer, r.outputs);
    report
}

impl Desk {
    pub(in crate::work) fn organizer_report(&self) -> Option<crate::work::results::Report> {
        self.work.organizer.result.clone()
    }

    pub(in crate::work) fn retire_organizer_result(&mut self){self.work.organizer.result=None;}

    pub(crate) fn organizer_menu_position(&self, menu: Menu) -> (bool, Pixels) {
        if self.keys.organizer_group_menu() && let Some(button) = self.keys.anchor() {
            // The native tree scrolls below its fixed header. Keep the action panel clear.
            let body = self.archive_scroll(19).bounds();
            let above = button.top() - body.top();
            let below = body.bottom() - button.bottom();
            let up = below < menu_height(menu) + px(4.) && above > below;
            let available = if up { above } else { below };
            (up, (available - px(4.)).max(px(36.)))
        } else {
            (false, px(self.height * 0.55))
        }
    }

    pub(crate) fn organizer_menu_width(&self, menu: Menu, w: &Window) -> f32 {
        let label = choices(menu).iter().map(|(_, title)| caption_width(w, title, 13., 450.)).fold(0., f32::max);
        let gutter = if menu_height(menu) + px(2.) > self.organizer_menu_position(menu).1 { 10. } else { 0. };
        // Frame, pane padding, row padding, icon and gap.
        (2. + 10. + 20. + 16. + 8. + label + gutter).max(interface::size(150.))
    }

    pub(crate) fn organizer_dialog(&self, menu: Menu, cx: &Context<Self>) -> Div {
        let c = self.c;
        let offset = if menu == Menu::OrgFolders { 0 } else { FOLDER_RULES.len() };
        let mut body = col().w_full();
        for (i, &(symbol, title)) in choices(menu).iter().enumerate() {
            let key = shell::BarButton::Context(menu, "org-choice", i);
            let t = self.bar_hover.amount(key);
            let option = row().w_full().h(px(row_height())).flex_none()
                .bg(rgb(mix(c.card, c.hover, t)))
                .px(px(10.)).gap(px(8.)).rounded(px(6.))
                .child(icon(symbol, 16., mix(c.muted, c.accent, t)))
                .child(line(title, 13., 450., mix(c.ink, c.accent, t)));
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

#[cfg(test)]
mod tests {
    use super::{Menu, choices};

    #[test]
    fn organizer_dropdown_choices_have_bundled_icons() {
        let icons = crate::art::Icons::load();
        for menu in [Menu::OrgFolders, Menu::OrgRules] {
            for &(symbol, title) in choices(menu) {
                let svg = gpui::AssetSource::load(&icons, symbol).unwrap();
                assert!(svg.is_some_and(|data| !data.is_empty()), "{title} ({symbol})");
            }
        }
    }
}
