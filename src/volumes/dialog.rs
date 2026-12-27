use crate::*;

impl Desk {
    pub(crate) fn missing_dialog(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let intro = label("다음 시리즈들에 누락된 권/화가 발견되었습니다:", 12., 400., c.ink).line_height(px(interface::size(18.)));
        let Some(gaps) = &self.lib.gaps else { return div(); };
        let max_height = (self.height - 159.).clamp(60., 363.);
        let mut list = col().id("volume-results").w_full().py(px(3.)).max_h(px(max_height))
            .track_scroll(&self.keys.scroll).overflow_y_scroll().bg(rgb(c.panel)).border_1()
            .border_color(rgb(c.line)).rounded(px(4.));
        for &id in &self.volumes.results {
            let Some(gap) = gaps.get(&id) else { continue; };
            let Some(path) = self.lib.path(id) else { continue; };
            let Some(folder) = path.parent().map(PathBuf::from) else { continue; };
            let path = folder.display().to_string();
            let count = gap.missing.len();
            let mut preview = gap.missing.iter().take(8).map(u32::to_string).collect::<Vec<_>>().join(", ");
            if count > 8 {
                preview.push(' ');
                preview.push_str(&interface::translated!("... (총 {}권)", number(count)));
            }
            let expanded = self.volumes.expanded.contains(&id);
            let summary = row().w_full().h(px(interface::size(18.))).gap(px(5.))
                .when(count > 8, |n| n.child(label(if expanded { "▼" } else { "▶" }, 9., 500., c.danger)))
                .child(line(interface::translated!("누락: {}", preview), 12., 500., c.danger).flex_1());
            let values = if count > 8 {
                col().flex_1().min_w_0().child(click(summary, ("gap-expand", id), cx, move |s, _, _| {
                    if !s.volumes.expanded.remove(&id) { s.volumes.expanded.insert(id); }
                })).when(expanded, |n| n.child(text_style(12., 400., c.ink).line_height(px(interface::size(18.))).w_full().mt(px(6.)).whitespace_normal()
                    .child(gap.missing.iter().map(u32::to_string).collect::<Vec<_>>().join(", "))))
            } else { col().flex_1().min_w_0().child(summary) };
            list = list.child(row().w_full().flex_none().py(px(5.)).px(px(8.)).gap(px(16.)).border_b_1().border_color(rgb(c.line))
                .child(col().w(px(150.)).flex_none().gap(px(3.))
                    .child(line(gap.title.clone(), 12., 500., c.gold).line_height(px(interface::size(18.))))
                    .child(line(path, 11., 450., c.muted).line_height(px(interface::size(16.5)))))
                .child(values)
                .child(click(center().min_w(px(44.)).h(px(interface::row_height(24.))).px(px(6.)).bg(rgb(c.accent)).rounded(px(4.))
                    .child(label("이동", 11., 600., c.button)), ("gap-folder", id), cx, move |s, w, cx| {
                        s.menu = Menu::None;
                        s.browse_here(folder.clone(), w, cx);
                    })));
        }
        self.folder_card("누락 권수 확인", 552., cx)
            .child(col().w_full().flex_none().p(px(16.)).gap(px(10.)).child(intro).child(list))
    }
}
