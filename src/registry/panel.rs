use super::*;

const BUTTONS: [&str; 3] = ["취소", "스마트 갱신", "전체 재스캔"];

fn prompt(path: &std::path::Path) -> String {
    let folder = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
    let title = interface::format("'{}' 폴더의 메타데이터를 최적화하시겠습니까?", &[&folder]);
    let smart = interface::tr("• 스마트 갱신: 추가/변경된 파일만 빠르게 처리");
    let force = interface::tr("• 전체 재스캔: 모든 파일 강제 재처리 (오래 걸림)");
    format!("{title}\n\n{smart}\n{force}")
}

impl Desk {
    pub fn select_scan(&mut self, id: usize, metadata: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.registry.choosing_scan || self.lib.shared.is_none() || !self.lib.roots.contains(&id)
            || self.pending || self.work_busy() || self.find.index.busy() || self.saving_catalog { return; }
        let title = interface::tr(if metadata { "메타데이터 최적화" } else { "인덱스 색인 갱신" });
        let message = prompt(&self.lib.folders[id].path);
        if !self.automated && let Some(reply) = popup::primary_choice(w, title, &message, &BUTTONS, cx) {
            self.registry.choosing_scan = true;
            let generation = self.generation;
            cx.spawn_in(w, async move |view, cx| {
                let choice = reply.await;
                let _ = view.update_in(cx, |s, w, cx| {
                    s.registry.choosing_scan = false;
                    if matches!(choice, 1 | 2) && generation == s.generation && !s.exit.active()
                        && s.work.folder() && s.menu == Menu::None {
                        s.scan_root(id, metadata, choice == 2, w, cx);
                    }
                    cx.notify();
                });
            }).detach();
        } else {
            self.pop(Menu::Scan(id, metadata), w, cx);
        }
    }

    pub fn scan_options(&self, id: usize, metadata: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let text = label(prompt(&self.lib.folders[id].path), 13., 450., c.ink)
            .whitespace_normal().line_height(px(interface::size(20.)));
        let mut actions = row().justify_end().gap(px(8.)).flex_wrap();
        for (index, name) in BUTTONS.into_iter().enumerate().skip(1) {
            let item = outline(c).h(px(36.)).when(index == 1, |n| n.bg(rgb(c.accent)).border_color(rgb(c.accent)))
                .child(label(name, 12., 600., if index == 1 { c.button } else { c.ink }));
            let scan = move |s: &mut Desk, w: &mut Window, cx: &mut Context<Desk>| s.scan_root(id, metadata, index == 2, w, cx);
            let key = ("choose-index", index);
            actions = actions.child(if index == 1 {
                crate::style::primary_button(item, key, c, cx, scan)
            } else {
                button(item, key, c, cx, scan)
            });
        }
        let cancel = button(outline(c).h(px(36.)).child(label(BUTTONS[0], 12., 600., c.ink)),
            "cancel-scan", c, cx, |s, w, cx| {
                s.menu = Menu::None;
                s.restore_control(false, w, cx);
            });
        col().gap(px(20.)).p(px(10.)).child(text).child(actions.child(cancel))
    }
}
