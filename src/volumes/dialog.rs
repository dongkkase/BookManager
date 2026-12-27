use crate::*;

impl Desk {
    pub(crate) fn missing_dialog(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let intro = label("다음 시리즈들에 누락된 권/화가 발견되었습니다:", 13., 500., c.ink);
        let Some(gaps) = &self.lib.gaps else { return div(); };
        let mut list = col().w_full().flex_none().bg(rgb(c.panel)).border_1()
            .border_color(rgb(c.line)).rounded(c.round(4.));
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
            let mut summary = row().w_full().gap(px(5.))
                .when(count > 8, |n| n.child(icon(if expanded { "ChevronDown" } else { "ChevronRight" }, 12., c.danger)))
                .child(line(interface::translated!("누락: {}", preview), 12., 500., c.danger).flex_1());
            let values = if count > 8 {
                summary = summary.min_h(px(24.));
                col().flex_1().min_w_0().child(click(summary, ("gap-expand", id), cx, move |s, _, _| {
                    if !s.volumes.expanded.remove(&id) { s.volumes.expanded.insert(id); }
                })).when(expanded, |n| n.child(div().w_full().text_size(px(interface::size(12.))).text_color(rgb(c.ink))
                    .child(gap.missing.iter().map(u32::to_string).collect::<Vec<_>>().join(", "))))
            } else { col().flex_1().min_w_0().child(summary) };
            list = list.child(row().w_full().flex_none().py(px(6.)).px(px(8.)).gap(px(16.)).border_b_1().border_color(rgb(c.line))
                .child(col().w(px(150.)).flex_none().child(line(gap.title.clone(), 13., 600., c.gold))
                    .child(line(path, 11., 450., c.muted)))
                .child(values)
                .child(click(center().min_w(px(44.)).h(px(28.)).px(px(6.)).bg(rgb(c.accent)).rounded(c.round(4.))
                    .child(label("이동", 12., 600., c.button)), ("gap-folder", id), cx, move |s, w, cx| {
                        s.menu = Menu::None;
                        s.browse_here(folder.clone(), w, cx);
                    })));
        }
        col().w_full().flex_none().px(px(8.)).py(px(8.)).gap(px(10.)).child(intro).child(list)
    }
}
