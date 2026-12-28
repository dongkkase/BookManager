use super::*;
use crate::work::panel::archive_check;
use tree::Metrics;

const CONFLICT: &str = "중복된 출력은 저장 시 자동으로 번호를 붙입니다. 눌러서 해당 항목으로 이동합니다.";

fn cell(m: Metrics, index: usize) -> Div {
    let node = row().h_full().min_w_0().overflow_hidden().px(px(if m.narrow { 7. } else { 12. }));
    let mut fixed: [f32; 3] = if m.narrow { [65.,88.,56.] } else { [74.,100.,72.] };
    if interface::current() == 1 {
        fixed[2] = fixed[2].max(interface::size(45.) + if m.narrow { 14. } else { 24. });
    }
    match index {
        0 => node.flex_basis(px(0.)).flex_grow(1.),
        1 => node.flex_basis(px(0.)).flex_grow(if m.narrow { 1.65 } else { 2. / 1.15 }),
        _ => node.w(px(fixed[index-2])).flex_none().justify_center(),
    }
}

fn action_icon(c: Colors, name: &'static str, color: u32) -> Div {
    center().size(px(interface::size(23.).max(27.))).flex_none().rounded(c.round(6.))
        .child(icon(name,15.,color))
        .on_mouse_down(MouseButton::Left,|_,_,cx|cx.stop_propagation())
}

impl Desk {
    fn organizer_path_cell(&self, g: usize, m: Metrics, cx: &Context<Self>) -> Div {
        let c = self.c;
        let state = &self.work.organizer;
        let group = &state.layout.groups[g];
        let files = &self.work.queues[0].files;
        let target = &files[group.files[0]].org.target;
        let mixed = group.files.iter().any(|&i| files[i].org.target != *target);
        let edit = state.path_edit.as_ref().is_some_and(|(group,_)| *group == g);
        let field = row().flex_1().min_w_0().h(px(interface::size(28.).max(32.))).px(px(9.)).pb(px(2.))
            .bg(rgb(c.bg)).rounded(px(7.)).border_1().border_color(rgb(if edit { c.accent } else { c.line }))
            .overflow_hidden().cursor_text().on_mouse_down(MouseButton::Left, |_,_,cx| cx.stop_propagation());
        let mut path = cell(m,1).gap(px(if m.narrow { 3. } else { 5. }));
        if edit {
            path = path.child(field.child(state.input.clone()));
        } else {
            let dest = if mixed { interface::tr("저장 경로가 서로 다릅니다").into() } else { target.to_string_lossy().into_owned() };
            let field = field.child(line(dest,12.5,490.,if mixed { c.muted } else { c.ink }));
            path = path.child(click(field, ("org-dir",g), cx, move |s,w,cx| s.edit_organizer_path(g,w,cx)).cursor_text());
        }
        for (menu,title,id) in [(Menu::OrgFolders,"폴더명","org-folder"),(Menu::OrgRules,"일괄","org-batch")] {
            let active = self.menu == menu && state.group == Some(g);
            let ink = if active { c.accent } else { c.ink };
            let node = outline(c).h(px(interface::size(23.).max(28.))).px(px(8.)).gap(px(4.))
                .when(active, |n| n.bg(rgb(c.tint))).child(label(title,12.,580.,ink)).child(icon("ChevronDown",9.,ink))
                .on_mouse_down(MouseButton::Left,|_,_,cx|cx.stop_propagation());
            path = path.child(button(node,(id,g),c,cx,move |s,w,cx| {
                s.organizer_rule_menu(menu,Some(g),w,cx);
            }));
        }
        for (search,name,tip) in [(false,"Copy","저장 경로의 폴더명 복사"),(true,"Search","Everything에서 폴더명 검색")] {
            let idx = 2 * g + usize::from(search);
            let key = shell::BarButton::Archive("org-dir-op", idx);
            let t = self.bar_hover.amount(key);
            let node = action_icon(c, name, mix(c.muted, c.accent, t))
                .bg(rgba((c.tint << 8) | (255. * t).round() as u32));
            if mixed || names::folder(target).is_empty() { path = path.child(node.opacity(0.4)); }
            else {
                let pick = click(node, ("org-dir-op", idx), cx, move |s, _, cx| s.organizer_clip(g, search, cx));
                path = path.child(explain(self.bar_button(pick, key, cx), tip, c));
            }
        }
        path
    }

    fn organizer_group(&self, g: usize, m: Metrics, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let tree = &self.work.organizer.layout;
        let group = &tree.groups[g];
        let q = &self.work.queues[0];
        let checked = group.files.iter().filter(|&&i|q.files[i].checked).count();
        let size = group.bytes as f64 / 1048576.;
        let collapsed = tree.collapsed.contains(&group.id);
        let i = group.start;
        let selected = tree.selected.contains(&i);
        let title = if group.title.is_empty() { filename(&q.files[group.files[0]].path) } else { group.title.clone() };
        let toggle = row().gap(px(11.)).ml(px(6.)).flex_1().min_w_0().h_full().child(icon("Folder",17.,c.gold))
            .child(col().gap(px(3.)).flex_1().min_w_0()
                .child(line(title,13.,690.,c.ink).line_height(px(interface::size(15.))))
                .child(line(group.originals.clone(),11.,500.,c.muted).line_height(px(interface::size(15.)))));
        let name = cell(m,0).gap(px(5.)).cursor_pointer()
            .child(center().w(px(18.)).flex_none().child(icon(if collapsed { "ChevronRight" } else { "ChevronDown" },14.,c.muted)))
            .child(click(archive_check(checked,group.files.len(),c)
                .on_mouse_down(MouseButton::Left,|_,_,cx|cx.stop_propagation()),("org-group",g),cx,move|s,_,_|s.organizer_select_group(g)))
            .child(toggle);
        let hover = shell::BarButton::Archive("root-row", g);
        let bg = if selected { c.tint } else { mix(c.card, c.hover, self.bar_hover.amount(hover)) };
        let row = row().w_full().h(px(m.root)).flex_none().relative().bg(rgb(bg))
            .border_b_1().border_color(rgb(c.line))
            .on_mouse_down(MouseButton::Left,cx.listener(move|s,e:&MouseDownEvent,w,cx| {
                let mods = e.modifiers;
                s.organizer_highlight(i,mods.shift,mods.platform || mods.control,w,cx);
            }))
            .child(name.id(("org-expand",g)).on_click(cx.listener(move|s,e:&ClickEvent,_,cx| {
                if !e.modifiers().platform && !e.modifiers().control {
                    s.work.organizer.layout.expand(Some(g),collapsed);
                    cx.notify();
                }
            })))
            .child(self.organizer_path_cell(g,m,cx))
            .child(cell(m,2).child(label(number(group.count),13.,500.,c.ink)))
            .child(cell(m,3).child(line(format!("{size:.1} MB"),13.,500.,c.ink)))
            .child(cell(m,4).child({
                let key = shell::BarButton::Archive("org-remove", g);
                let icon = action_icon(c, "Trash2", c.danger)
                    .bg(rgba((c.danger << 8) | (26. * self.bar_hover.amount(key)).round() as u32));
                self.bar_button(click(icon, ("org-remove", g), cx, move |s, _, cx| s.organizer_remove(Some(g), cx)), key, cx)
            }))
            .when(selected && tree.active == i, |n| n.child(div().absolute().left_0().top_0().h_full().w(px(3.)).bg(rgb(c.accent))));
        self.bar_button(row.id(("org-root", g)), hover, cx)
    }

    fn organizer_row(&self, index: usize, m: Metrics, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let state = &self.work.organizer;
        let tree = &state.layout;
        let info = tree.rows[index];
        let Some((i,j)) = info.at else { return self.organizer_group(info.group,m,cx); };
        let file = &self.work.queues[0].files[i];
        let volume = &file.org.volumes[j];
        let warning = state.outputs.get(&(i,j)).is_some_and(|v|v.conflict);
        let proposed = format!("{}.{}",names::safe(&volume.name),volume.extension(&self.work.rename.opts.format));
        let original = if volume.original == "Root_Files" { filename(&file.path) } else { filename(Path::new(&volume.original)) };
        let last = tree.rows.get(index+1).is_none_or(|r| r.group != info.group);
        let selected = tree.selected.contains(&index);
        let indent = div().absolute().left(px(54.)).top_0().w(px(10.)).h_full().border_l_1().border_color(rgb(c.line))
            .when(last,|n|n.h(px(m.child / 2.)).border_b_1().rounded_bl(px(4.)))
            .when(!last,|n|n.child(div().absolute().top(relative(0.5)).w_full().h(px(1.)).bg(rgb(c.line))));
        let title = line(proposed.clone(),12.,590.,c.ink).max_w(relative(0.7)).ml(px(6.));
        let mut tooltip = state.outputs.get(&(i,j)).map_or_else(|| file.org.target.join(&proposed),
            |output| output.path.clone()).display().to_string();
        if volume.nested.is_none() {
            tooltip.push('\n');
            tooltip.push_str(&interface::translated!("내부 이미지 {}개", number(volume.pages)));
            if let Some(front) = volume.slots.first().filter(|s| s.name.starts_with('!')) {
                tooltip.push_str(&format!(" · {}", front.name));
            }
        }
        let hover = shell::BarButton::Archive("volume-row", index);
        let bg = if selected { c.tint } else { mix(c.panel, c.hover, self.bar_hover.amount(hover)) };
        let row = row().relative().w_full().h(px(m.child)).flex_none().pl(px(71.)).pr(px(12.)).cursor_pointer().bg(rgb(bg))
            .on_mouse_down(MouseButton::Left,cx.listener(move|s,e:&MouseDownEvent,w,cx|s.organizer_start(index,e,w,cx)))
            .child(indent).child(icon("FileArchive",14.,c.muted))
            .child(explain(title.id(("org-output",index)),tooltip,c))
            .child(explain(line(original,11.,500.,c.muted).mx(px(12.)).id(("org-source",index)),file.path.display().to_string(),c))
            .when(warning, |n| n.child(explain(center().size(px(14.)).flex_none().id(("org-warning",index))
                .child(icon("AlertTriangle",14.,c.gold)),CONFLICT,c)))
            .when(selected && tree.active == index, |n| n.border_b_1().border_color(rgb(c.line))
                .child(div().absolute().left_0().top_0().h_full().w(px(3.)).bg(rgb(c.accent))));
        self.bar_button(row.id(("org-volume", index)), hover, cx)
    }

    fn show_organizer_conflict(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.work.organizer;
        let layout = &mut state.layout;
        let current = layout.selected.iter().min().and_then(|&i|layout.rows.get(i)).and_then(|r|r.at);
        let mut first = None;
        let mut advance = current.is_none_or(|id| !state.outputs.get(&id).is_some_and(|v| v.conflict));
        let mut next = None;
        'groups: for (g,group) in layout.groups.iter().enumerate() {
            for &i in &group.files {
                for j in 0..self.work.queues[0].files[i].org.volumes.len() {
                    if state.outputs.get(&(i,j)).is_some_and(|v|v.conflict) {
                        first.get_or_insert((g,(i,j)));
                        if advance { next = Some((g,(i,j))); break 'groups; }
                    }
                    if current == Some((i,j)) { advance = true; }
                }
            }
        }
        if let Some((g, target)) = next.or(first) {
            if layout.collapsed.contains(&layout.groups[g].id) { layout.expand(Some(g),true); }
            let start = layout.groups[g].start;
            if let Some(offset) = layout.rows[start..].iter().position(|r| r.at == Some(target)) {
                layout.select(start + offset,false,false);
                state.tree_focus.focus(w,cx);
                self.organizer_scroll();
                cx.notify();
            }
        }
    }

    fn organizer_actions(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let state = &self.work.organizer;
        let tree = &state.layout;
        let q = &self.work.queues[0];
        let expand = tree.groups.is_empty() || !tree.collapsed.is_empty();
        let selected = tree.rows.get(tree.active).is_some_and(|r| r.at.is_some()) && !tree.selected.is_empty();
        let compact = self.width <= 1200. || self.height <= 800.;
        let mut bar = row().w_full().flex_none().flex_wrap().px(px(14.)).py(px(if compact { 8. } else { 11. }))
            .gap(px(if self.width <= 1100. { 4. } else { 8. })).border_b_1().border_color(rgb(c.line));
        for (i, (symbol, title, enabled)) in [
            ("ListTree", if expand { "전체 펼치기" } else { "전체 접기" }, !q.files.is_empty()),
            ("Folder", "일괄 폴더명", !q.files.is_empty()),
            ("FilePenLine", "일괄 파일명", !q.files.is_empty()),
            ("FilePenLine", "이름 바꾸기", selected),
        ].into_iter().enumerate() {
            let current = (i == 1 && self.menu == Menu::OrgFolders && state.group.is_none())
                || (i == 2 && self.menu == Menu::OrgRules && state.group.is_none());
            let key = shell::BarButton::Archive("org-action", i);
            let t = if enabled { self.bar_hover.amount(key) } else { 0. };
            let ink = if current { c.accent } else { c.ink };
            let node = outline(c).h(px(interface::size(28.).max(if compact { 30. } else { 34. })))
                .px(px(11.)).gap(px(6.)).bg(rgb(if current { c.tint } else { mix(c.card, c.hover, t) }))
                .child(icon(symbol, 15., ink))
                .child(label(title, 12.5, 600., ink))
                .when(matches!(i, 1 | 2), |n| n.child(icon("ChevronDown", 9., ink)))
                .when(i == 3 && selected, |n| n.child(label(number(tree.selected.len()), 11., 670., c.accent)
                    .bg(rgb(c.tint)).rounded(px(6.)).px(px(7.)).py(px(2.))));
            if !enabled { bar = bar.child(node.opacity(0.4)); continue; }
            let action = click(node, ("org-action", i), cx, move |s, w, cx| match i {
                0 => s.work.organizer.layout.expand(None, expand),
                1 => s.organizer_rule_menu(Menu::OrgFolders,None,w,cx),
                2 => s.organizer_rule_menu(Menu::OrgRules,None,w,cx),
                _ => s.organizer_names(w, cx),
            });
            let action = self.bar_button(action, key, cx);
            bar = bar.child(if i == 0 { explain(action, "전체 펼치기 / 접기", c) } else { action });
        }
        bar = bar.child(grow());
        if let Some(error) = &state.error {
            let warning = line("일부 경로를 확인하지 못했습니다", 12., 620., c.gold);
            bar = bar.child(explain(warning.id("org-path-error"), interface::tr(error).to_owned(), c));
        }
        else if state.conflicts > 0 {
            let key = shell::BarButton::Archive("org-conflicts", 0);
            let warning = row().min_h(px(interface::size(28.))).gap(px(6.)).px(px(8.)).rounded(px(6.))
                .bg(rgb(mix(c.card, c.gold, 0.1 * self.bar_hover.amount(key))))
                .child(icon("AlertTriangle", 14., c.gold))
                .child(line(interface::translated!("경로 중복 {}", number(state.conflicts)), 13., 630., c.gold));
            let action = click(warning, "org-conflicts", cx, Self::show_organizer_conflict);
            bar = bar.child(explain(self.bar_button(action, key, cx), CONFLICT, c));
        }
        let total = if interface::current() == 1 {
            format!("{} / {}", interface::translated!("{}개 그룹", number(tree.groups.len())),
                interface::translated!("{}개 파일", number(q.files.len())))
        } else {
            interface::translated!("총 {}개 그룹 / {}개 파일", number(tree.groups.len()), number(q.files.len()))
        };
        self.organizer_skipped_button(bar, cx).child(line(total, 12., 550., c.muted))
    }

    fn organizer_list(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let tree = &self.work.organizer.layout;
        let m = Metrics::new(self.width,self.height);
        let scroll = self.archive_scroll(19);
        let mut head = row().w_full().pr(px(10.)).h(px(m.header)).flex_none()
            .bg(rgb(c.soft)).border_b_1().border_color(rgb(c.line));
        for (i,name) in ["작업 대상 및 구조","완료 저장 경로 (직접 수정 가능)","항목수","용량","삭제"].into_iter().enumerate() {
            head = head.child(cell(m,i).child(label(name,12.,620.,c.muted).min_w_0().whitespace_normal()
                .line_height(px(interface::size(12.) * 1.18)).when(i >= 2, |n| n.text_center())));
        }
        let h = m.top(tree,tree.rows.len());
        let view = f32::from(scroll.bounds().size.height);
        let offset = (-f32::from(scroll.offset().y)).clamp(0.,(h-view).max(0.));
        let first = m.at(tree,offset);
        let end = m.at(tree,offset+if view > 0. { view } else { self.height });
        let group = tree.rows[first].group;
        let root = tree.groups[group].start;
        let next = tree.groups.get(group+1).map_or(h,|g|m.top(tree,g.start));
        let pin = offset > m.top(tree,root) && !tree.collapsed.contains(&tree.groups[group].id);
        let mut rows = div().relative().w_full().flex_none().h(px(h));
        for i in first..=end {
            if pin && i == root { continue; }
            rows = rows.child(self.organizer_row(i,m,cx).absolute().left_0().top(px(m.top(tree,i))));
        }
        if pin {
            rows = rows.child(self.organizer_group(group,m,cx).absolute().left_0().top(px(offset.min(next-m.root))).occlude());
        }
        let list = col().size_full().pr(px(10.)).id("organizer-tree").overflow_y_scroll().child(rows);
        let view = self.scroll_region(list,&scroll,19,cx).overflow_hidden()
            .when_some(self.organizer_area(),|v,area|v.child(area));
        let table = col().absolute().inset_0().track_focus(&self.work.organizer.tree_focus).child(head).child(view);
        div().w_full().relative().flex_grow(1.).min_h(px(m.root + 2. * m.child + m.header)).child(table)
    }

    pub(crate) fn organizer_screen(&mut self, body: Div, cx: &Context<Self>) -> (Div, Div) {
        let c = self.c;
        let m = Metrics::new(self.width, self.height);
        let tools = self.organizer_actions(cx);
        let state = &self.work.organizer;
        let tree = &state.layout;
        let main = if tree.groups.is_empty() { self.archive_empty(cx) } else { self.organizer_list(cx) };
        let count = number(tree.selected.len());
        let selected = if tree.rows.get(tree.active).is_some_and(|r| r.at.is_some()) {
            interface::translated!("하위 항목 {}개 선택", count)
        } else { interface::translated!("{}개 그룹 선택", count) };
        let status = row().w_full().min_h(px(34.)).flex_none().gap(px(16.)).px(px(16.)).bg(c.surface(c.soft))
            .border_t_1().border_color(rgb(c.line)).child(line(selected, 12., 570., c.muted))
            .child(line("← → 접기·펼치기", 12., 500., c.muted)).child(grow())
            .when(self.work.rename.opts.format == "cbr", |bar| {
                let selected = state.legacy_cbr;
                let toggle = row().gap(px(4.)).child(archive_check(usize::from(selected), 1, c))
                    .child(line("이번에만 CBR에 ZIP 사용 (기존 앱)", 12., 550., if selected { c.gold } else { c.muted }));
                bar.child(explain(button(toggle, "org-legacy-cbr", c, cx, |s, _, _| {
                    s.work.organizer.legacy_cbr = !s.work.organizer.legacy_cbr;
                }), interface::tr(if selected { "확장자는 .cbr, 내부 형식은 ZIP입니다." } else { "CBR은 RAR로 저장합니다." }).to_owned(), c))
            })
            .when(!m.narrow || self.work.rename.opts.format != "cbr", |bar| bar.child(row().min_w_0().gap(px(6.)).child(icon("Keyboard", 14., c.muted))
                .child(line("Shift 범위 선택 · Shift+R 이름 변경", 12., 500., c.muted))));
        let body = body.child(col().flex_grow(1.).flex_shrink_0().min_h(px(196.)).w_full()
            .rounded(c.card_radius()).overflow_hidden().border_1()
            .border_color(rgb(c.line)).bg(c.surface(c.card)).child(tools).child(main).child(status));
        (self.organizer_skipped(body, cx), self.archive_run_bar(state.ready(), cx, Self::run_organizer))
    }
}
