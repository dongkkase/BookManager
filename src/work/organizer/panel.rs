use super::*;
use crate::work::panel::{archive_caption, archive_check};
use tree::Metrics;

const CONFLICT: &str = "중복된 출력은 저장 시 자동으로 번호를 붙입니다. 눌러서 해당 항목으로 이동합니다.";

// The organizer uses the bundled semibold and medium faces for the two title levels.
fn row_weight(css: f32) -> f32 {
    if !interface::uses_bundled_face() { return css; }
    if css >= 580. { 780. } else { 600. }
}

fn original_name(name: String, c: Colors, w: &Window) -> Div {
    let font = style::Lettering::workspace(12., 400., mix(c.muted, c.ink, 0.16));
    font.breadcrumb(name, w).h(px(interface::size(16.)))
}

fn item_count(count: usize) -> String {
    interface::translated!("{}개", number(count))
}

fn group_size(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1048576.)
}

const HEADINGS: [&str; 5] = ["작업 대상 및 구조", "완료 저장 경로", "항목 수", "용량", "삭제"];
const PATH_MENUS: [(Menu, &str, &str, &str); 2] = [
    (Menu::OrgFolders, "폴더명", "org-folder", "Folder"),
    (Menu::OrgRules, "일괄", "org-batch", "FilePenLine"),
];

fn action_size() -> f32 { interface::size(24.).max(27.) }

fn menu_arrow_size() -> f32 { 9. * interface::scale() }

#[cfg(feature = "visual-checks")]
#[derive(Clone, Default, serde::Serialize)]
pub(super) struct ListProbe {
    count: String,
    fits: bool,
    separator: Option<[f32; 3]>,
    trail: Option<(bool, Vec<String>)>,
    frame: Option<[f32; 2]>,
    tail: Option<f32>,
}

#[derive(Clone, Copy)]
struct Columns {
    rows: Metrics,
    padding: f32,
    ratio: f32,
    fixed: [f32; 3],
    path_gap: f32,
    icon_menus: bool,
}

impl Columns {
    fn new(rows: Metrics, layout: &Layout, width: f32, w: &Window) -> Self {
        let padding = if rows.narrow { 7. } else { 12. };
        let ratio = if rows.narrow { 1.65 } else { 2. / 1.15 };
        // Use all groups, including folded ones, so the columns stay put when scrolling.
        let mut fixed: [f32; 3] = if rows.narrow { [65., 88., 56.] } else { [74., 100., 72.] };
        for (cell, title) in fixed.iter_mut().zip(&HEADINGS[2..]) {
            *cell = cell.max(caption_width(w, title, 13., row_weight(620.)) + 12.);
        }
        fixed[0] = fixed[0].max(plain_width(w, &item_count(layout.max_count), 13., row_weight(500.)) + 12.);
        fixed[1] = fixed[1].max(plain_width(w, &group_size(layout.max_bytes), 13., row_weight(500.)) + 12.);
        let path = (width - fixed.iter().sum::<f32>()) * ratio / (1. + ratio) - 2. * padding;
        let path_gap = if rows.narrow { 3. } else { 5. };
        // Allow for button padding, borders, gap and chevron before reserving the editable path.
        let face = Lettering::workspace(12., row_weight(580.), 0);
        let menus = PATH_MENUS.map(|(_, title, _, _)| {
            f32::from(face.shape(interface::tr(title), w).width) + 16. + 2. + 4. + menu_arrow_size()
        });
        let tools = menus.iter().sum::<f32>() + 3. * action_size() + 4. * path_gap + 4.;
        Self { rows, padding, ratio, fixed, path_gap, icon_menus: path - tools < interface::size(84.) }
    }

    fn cell(self, index: usize) -> Div {
        let node = row().h_full().when(index != 0, |n| n.overflow_hidden())
            .when(index < 2, |n| n.px(px(self.padding)));
        match index {
            0 => node.flex_basis(px(0.)).flex_grow(1.),
            // Include the insets in the column ratio, just like the legacy grid tracks.
            1 => node.flex_basis(px(2. * self.padding * self.ratio)).flex_grow(self.ratio),
            _ => node.w(px(self.fixed[index-2])).flex_none().justify_center(),
        }
    }
}

fn action_icon(c: Colors, name: &'static str, color: u32) -> Div {
    center().size(px(action_size())).flex_none().rounded(c.round(8.))
        .child(icon(name,15.,color))
        .on_mouse_down(MouseButton::Left,|_,_,cx|cx.stop_propagation())
}

impl Desk {
    fn organizer_path_cell(&self, g: usize, columns: Columns, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let state = &self.work.organizer;
        let group = &state.layout.groups[g];
        let files = &self.work.queues[0].files;
        let target = &files[group.files[0]].org.target;
        let mixed = group.files.iter().any(|&i| files[i].org.target != *target);
        let edit = state.path_edit.as_ref().is_some_and(|(group,_)| *group == g);
        let mut frame = crate::controls::path_frame(c, interface::size(28.).max(32.), edit)
            .pr(px(2.)).bg(rgb(c.card)).when(!edit, |n| n.border_color(rgb(c.edge)))
            .on_mouse_down(MouseButton::Left, |_,_,cx| cx.stop_propagation());
        let field = row().h_full().flex_1().min_w_0().pl(px(9.)).pr(px(4.)).overflow_hidden().cursor_text();
        if edit {
            let field = field.pb(px(2.)).font(interface::ui_font(row_weight(490.)))
                .text_size(px(interface::size(13.))).text_color(rgb(c.ink));
            frame = frame.child(TextInput::padded(&state.input, field));
        } else {
            let dest = if mixed { interface::tr("저장 경로가 서로 다릅니다").into() } else { target.to_string_lossy().into_owned() };
            let (hidden, parts) = crate::controls::path_trail(&dest);
            #[cfg(feature = "visual-checks")]
            if g == 0 { state.list_probe.borrow_mut().trail = Some((hidden, parts.clone())); }
            let trail = if mixed || parts.is_empty() {
                Lettering::workspace(12., 500., c.muted).breadcrumb(dest.clone(), w)
            } else {
                crate::controls::breadcrumbs(hidden, parts, c, w)
            };
            let key = shell::BarButton::Archive("org-dir", g);
            let t = self.bar_hover.amount(key);
            let input = click(field.child(trail), ("org-dir", g), cx, move |s, w, cx| {
                s.edit_organizer_path(g, w, cx);
                if !w.last_input_was_keyboard() {
                    s.work.organizer.input.update(cx, |input, cx| input.activate_at(w.mouse_position(), w, cx));
                }
            }).cursor_text();
            frame = frame.bg(rgb(mix(c.card, c.hover, t))).child(title_hint(self.bar_button(input, key, cx), dest, c));
        }
        let key = shell::BarButton::Archive("org-open", g);
        let t = self.bar_hover.amount(key);
        let open = action_icon(c, "FolderOpen", mix(c.muted, c.accent, t))
            .bg(rgba((c.tint << 8) | (255. * t).round() as u32));
        if mixed || target.as_os_str().is_empty() {
            frame = frame.child(open.opacity(0.4));
        } else {
            let open = click(open, ("org-open", g), cx, move |s, w, cx| s.open_organizer_folder(g, w, cx));
            frame = frame.child(title_hint(self.bar_button(open, key, cx), "폴더 열기", c));
        }
        let mut path = columns.cell(1).gap(px(columns.path_gap)).child(frame);
        for (menu, title, id, symbol) in PATH_MENUS {
            let active = self.menu == menu && state.group == Some(g);
            let node = outline(c).h(px(interface::size(24.).max(28.))).px(px(8.)).gap(px(4.))
                .when(active, |n| n.bg(rgb(c.tint)).border_color(rgb(c.edge)))
                .when_else(columns.icon_menus, |n| n.child(icon(symbol, 15., c.ink)),
                    |n| {
                        let face = Lettering::workspace(12., row_weight(580.), c.ink);
                        n.child(shaped_caption(face.shape(interface::tr(title), w), leading(face.size, 1.4)))
                    })
                .child(icon("ToolAngleDown", menu_arrow_size(), c.ink))
                .on_mouse_down(MouseButton::Left,|_,_,cx|cx.stop_propagation());
            let action = button(node,(id,g),c,cx,move |s,w,cx| {
                s.organizer_rule_menu(menu,Some(g),w,cx);
            });
            path = path.child(if columns.icon_menus { explain(action, title, c) } else { action });
        }
        let can_use_folder = !mixed && names::action_folder_name(target).is_some();
        for (search,name,tip) in [(false,"Copy","저장 경로의 폴더명 복사"),(true,"Search","Everything에서 폴더명 검색")] {
            let idx = 2 * g + usize::from(search);
            let key = shell::BarButton::Archive("org-dir-op", idx);
            let t = self.bar_hover.amount(key);
            let node = action_icon(c, name, mix(c.muted, c.accent, t))
                .bg(rgba((c.tint << 8) | (255. * t).round() as u32));
            if !can_use_folder { path = path.child(node.opacity(0.4)); }
            else {
                let pick = click(node, ("org-dir-op", idx), cx, move |s, _, cx| s.organizer_clip(g, search, cx));
                path = path.child(title_hint(self.bar_button(pick, key, cx), tip, c));
            }
        }
        #[cfg(feature = "visual-checks")]
        let path = path.when(g == 0, |path| {
            let probe = state.list_probe.clone();
            path.on_children_prepainted(move |children, _, _| {
                probe.borrow_mut().frame = children.first().map(|r| [r.left(), r.right()].map(f32::from));
            })
        });
        path
    }

    fn organizer_group(&self, g: usize, columns: Columns, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let tree = &self.work.organizer.layout;
        let group = &tree.groups[g];
        let q = &self.work.queues[0];
        let checked = group.files.iter().filter(|&&i|q.files[i].checked).count();
        let collapsed = tree.collapsed.contains(&group.id);
        let i = group.start;
        let selected = tree.is_selected(i);
        let first = &q.files[group.files[0]].path;
        let title = if group.title.is_empty() { filename(first) } else { group.title.clone() };
        let source = row().gap(px(5.)).w_full()
            .child(div().flex_none().w(px(8.)).h(px(8.)).mb(px(4.)).border_l_1().border_b_1()
                .rounded_bl(px(3.)).border_color(rgb(c.edge)))
            .child(original_name(group.originals.clone(), c, w));
        let font = style::Lettering::workspace(14., row_weight(690.), c.ink);
        let toggle = row().gap(px(11.)).ml(px(6.)).flex_1().min_w_0().h_full().child(icon("Folder",17.,c.gold))
            .child(col().gap(px(2.)).flex_1().min_w_0()
                .child(font.ellipsis(title, interface::size(19.)).w_full())
                .child(source));
        let check = center().flex_none().group("checkbox-label")
            .child(style::group_checkbox(interface::size(15.), checked, group.files.len(), c));
        let name = columns.cell(0).gap(px(5.)).cursor_pointer()
            .child(row().w(px(18.)).flex_none().child(icon(if collapsed { "ChevronRight" } else { "ChevronDown" },14.,c.muted)))
            .child(click(check
                .on_mouse_down(MouseButton::Left,|_,_,cx|cx.stop_propagation()),("org-group",g),cx,move|s,_,_|s.organizer_select_group(g)))
            .child(toggle);
        let count = item_count(group.count);
        #[cfg(feature = "visual-checks")]
        if g == 0 {
            let mut probe = self.work.organizer.list_probe.borrow_mut();
            probe.count = count.clone();
            probe.fits = plain_width(w, &count, 13., row_weight(500.)) <= columns.fixed[0];
        }
        let hover = shell::BarButton::Archive("root-row", g);
        let bg = if selected { c.tint } else { mix(c.card, c.hover, self.bar_hover.amount(hover)) };
        let row = row().w_full().h(px(columns.rows.root)).flex_none().relative().bg(rgb(bg))
            .shadow(shadow(0x10223203, 2., 4.))
            .on_mouse_down(MouseButton::Left,cx.listener(move|s,e:&MouseDownEvent,w,cx| {
                let mods = e.modifiers;
                s.organizer_highlight(i,mods.shift,mods.platform || mods.control,w,cx);
            }))
            .child(keyboard::focusable(name, ("org-expand", g), cx)
                .on_key_down(cx.listener(move |s, e: &KeyDownEvent, w, cx| {
                    if s.keys.organizer_heading_focused(w) && matches!(e.keystroke.key.as_str(), "enter" | "space") {
                        w.prevent_default();
                        cx.stop_propagation();
                        if !e.is_held {
                            s.organizer_expand(Some(g), false, collapsed);
                            cx.notify();
                        }
                    }
                }))
                .on_click(cx.listener(move|s,e:&ClickEvent,_,cx| {
                    if !e.modifiers().platform && !e.modifiers().control {
                        s.organizer_expand(Some(g), false, collapsed);
                        cx.notify();
                    }
                })))
            .child(self.organizer_path_cell(g, columns, w, cx))
            .child(columns.cell(2).child(label(count,13.,row_weight(500.),c.ink)))
            .child(columns.cell(3).child(line(group_size(group.bytes),13.,row_weight(500.),c.ink)))
            .child(columns.cell(4).child({
                let key = shell::BarButton::Archive("org-remove", g);
                let icon = action_icon(c, "Trash2", c.danger)
                    .bg(rgba((c.danger << 8) | (26. * self.bar_hover.amount(key)).round() as u32));
                let remove = click(icon, ("org-remove", g), cx, move |s, _, cx| s.organizer_remove(Some(g), cx));
                title_hint(self.bar_button(remove, key, cx), "삭제", c)
            }))
            .child(hairline(c.line).absolute().left_0().bottom_0())
            .when(selected && tree.active() == i, |n| n.child(div().absolute().left_0().top_0().h_full().w(px(3.)).bg(rgb(c.accent))));
        self.bar_button(row.id(("org-root", g)), hover, cx)
    }

    fn organizer_row(&self, index: usize, columns: Columns, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let state = &self.work.organizer;
        let tree = &state.layout;
        let info = tree.rows[index];
        let Some((i,j)) = info.at else { return self.organizer_group(info.group,columns,w,cx); };
        let m = columns.rows;
        let file = &self.work.queues[0].files[i];
        let volume = &file.org.volumes[j];
        let warning = state.outputs.get(&(i,j)).is_some_and(|v|v.conflict);
        let proposed = volume.proposed(&self.work.rename.opts.format);
        let original = volume.source_label(&file.path);
        let last = tree.rows.get(index+1).is_none_or(|r| r.group != info.group);
        let selected = state.area.as_ref().and_then(|area| area.preview.as_ref())
            .map_or_else(|| tree.is_selected(index), |rows| rows.contains(&index));
        let indent = div().absolute().left(px(54.)).top_0().w(px(10.)).h_full().border_l_1().border_color(rgb(c.line))
            .when(last,|n|n.h(px(m.child / 2. + 1.)).border_b_1().rounded_bl(px(4.)))
            .when(!last,|n|n.child(div().absolute().top(relative(0.5)).w_full().h(px(1.)).bg(rgb(c.line))));
        let title = style::Lettering::workspace(13., row_weight(500.), c.ink).breadcrumb(proposed, w)
            .max_w(relative(0.7)).ml(px(6.));
        let separator = rule(c.edge, interface::size(13.)).mx(px(10.));
        let source = original_name(original, c, w).mr(px(8.));
        let hover = shell::BarButton::Archive("volume-row", index);
        let bg = if selected { c.tint } else { mix(c.panel, c.hover, self.bar_hover.amount(hover)) };
        let padding = if last { Metrics::TAIL_PADDING } else { 0. };
        let row = row().relative().w_full().h(px(m.child + padding)).pb(px(padding))
            .flex_none().pl(px(71.)).pr(px(if m.narrow { 7. } else { 12. })).bg(rgb(bg))
            .on_mouse_down(MouseButton::Left,cx.listener(move|s,e:&MouseDownEvent,w,cx|s.organizer_start(Some(index),e,w,cx)))
            .child(indent).child(icon("FileArchive",14.,c.muted))
            .child(title).child(separator).child(source)
            .when(warning, |n| n.child(title_hint(center().size(px(14.)).flex_none().id(("org-warning",index))
                .child(icon("AlertTriangle",14.,c.gold)),CONFLICT,c)))
            .when(volume.spinoff, |n| n.child(label("SPINOFF",9.,row_weight(500.),c.gold).flex_none()
                .ml(px(8.)).px(px(5.)).py(px(1.)).rounded(px(3.)).bg(rgb(mix(c.card,c.gold,0.1)))))
            .when(volume.naming == plan::Naming::Previous, |n| n.child(label("이전 제목", 9., row_weight(500.), c.accent)
                .flex_none().ml(px(8.)).px(px(5.)).py(px(1.)).rounded(px(3.)).bg(rgb(mix(c.card, c.accent, 0.1)))))
            .when(last, |n| n.child(hairline(c.line).absolute().left_0().bottom_0()));
        #[cfg(feature = "visual-checks")]
        let row = row.when(index == 1 || (info.group == 0 && last), |row| {
            let probe = state.list_probe.clone();
            row.on_children_prepainted(move |children, _, _| {
                if index == 1 && let [_, _, title, divider, source, ..] = children.as_slice() {
                    probe.borrow_mut().separator = Some([divider.left() - title.right(), divider.size.width,
                        source.left() - divider.right()].map(f32::from));
                }
                if last && let [_, icon, .., border] = children.as_slice() {
                    probe.borrow_mut().tail = Some(f32::from(border.bottom() - icon.center().y) - m.child / 2.);
                }
            })
        });
        self.bar_button(row.id(("org-volume", index)), hover, cx)
    }

    fn show_organizer_conflict(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.work.organizer;
        let layout = &mut state.layout;
        let current = layout.selected_volumes().next();
        let next = current.and_then(|id| state.conflicts.iter().position(|v| v.index == id))
            .map_or(0, |i| i + 1);
        let Some(&target) = state.conflicts.get(next).or_else(|| state.conflicts.first()) else { return; };
        let g = target.group;
        state.folded_scroll = None;
        let collapsed = layout.collapsed.contains(&layout.groups[g].id);
        if collapsed { layout.expand(Some(g),true); }
        let row = layout.groups[g].start + target.offset;
        if layout.rows.get(row).is_some_and(|r| r.at == Some(target.index)) {
            layout.select(row, false, false);
            state.tree_focus.focus(w, cx);
            if collapsed {
                // The old scroll range excludes the newly expanded group.
                cx.on_next_frame(w, move |s, w, cx| {
                    let tree = &s.work.organizer.layout;
                    if s.work.tab == Tab::Organizer && s.work.organizer.tree_focused(w)
                        && tree.rows.get(tree.active()).is_some_and(|r| r.at == Some(target.index)) {
                        s.organizer_scroll(w, cx);
                        cx.notify();
                    }
                });
            } else {
                self.organizer_scroll(w, cx);
            }
            cx.notify();
        }
    }

    fn organizer_actions(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let state = &self.work.organizer;
        let tree = &state.layout;
        let q = &self.work.queues[0];
        let expand = tree.groups.is_empty() || !tree.collapsed.is_empty();
        let selected = tree.volumes_selected() && tree.selected_count() > 0;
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
                .child(archive_caption(title, ink).font(interface::ui_font(row_weight(600.))))
                .when(matches!(i, 1 | 2), |n| n.child(icon("ToolAngleDown", menu_arrow_size(), ink)))
                .when(i == 3 && selected, |n| n.child(label(number(tree.selected_count()), 11., 670., c.accent)
                    .bg(rgb(c.tint)).rounded(px(6.)).px(px(7.)).py(px(2.))));
            if !enabled { bar = bar.child(node.opacity(0.4)); continue; }
            let action = click(node, ("org-action", i), cx, move |s, w, cx| match i {
                0 => s.organizer_expand(None, false, expand),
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
        else if !state.conflicts.is_empty() {
            let key = shell::BarButton::Archive("org-conflicts", 0);
            let warning = row().min_h(px(interface::size(28.))).gap(px(6.)).px(px(8.)).rounded(px(6.))
                .bg(rgb(mix(c.card, c.gold, 0.1 * self.bar_hover.amount(key))))
                .child(icon("AlertTriangle", 14., c.gold))
                .child(line(interface::translated!("경로 중복 {}", number(state.conflicts.len())), 13., interface::list_weight(630.), c.gold)
                    .text_size(px(13.333)).line_height(px(16.667)));
            let action = click(warning, "org-conflicts", cx, Self::show_organizer_conflict);
            bar = bar.child(explain(self.bar_button(action, key, cx), CONFLICT, c));
        }
        let total = interface::translated!("총 {}개 그룹 / {}개 파일", number(tree.groups.len()), number(q.files.len()));
        self.organizer_skipped_button(bar, cx).child(line(total, 12., row_weight(550.), c.muted))
    }

    pub(crate) fn organizer_header_height(&self) -> f32 {
        Metrics::new(self.width, self.height).header
    }

    fn organizer_list(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let tree = &self.work.organizer.layout;
        let m = Metrics::new(self.width,self.height);
        let inset = if self.archive_compact() { 12. } else { 20. };
        let width = self.width - 2. * (inset + 1.) - 10.;
        let columns = Columns::new(m, tree, width, w);
        #[cfg(feature = "visual-checks")]
        self.work.organizer.list_probe.replace(ListProbe::default());
        let scroll = self.archive_scroll(19);
        let mut head = row().w_full().h(px(m.header)).flex_none()
            .bg(rgb(c.soft)).border_b_1().border_color(rgb(c.line));
        for (i,name) in HEADINGS.into_iter().enumerate() {
            head = head.child(columns.cell(i).child(label(name, 13., row_weight(620.), c.muted)
                .min_w_0().whitespace_normal().line_height(px(interface::size(16.)))
                .when(i >= 2, |n| n.text_center()))
                .when(i == 1, |n| n.gap(px(4.)).child(
                    label(format!("({})", interface::tr("직접 수정 가능")), 12., 400., c.muted))));
        }
        let h = m.top(tree,tree.rows.len());
        let view = f32::from(scroll.bounds().size.height);
        let offset = (-f32::from(scroll.offset().y)).clamp(0.,(h-view).max(0.));
        let first = m.at(tree,offset);
        let end = m.at(tree,offset+if view > 0. { view } else { self.height });
        let mut rows = div().relative().w_full().flex_none().h(px(h));
        for i in first..=end {
            if tree.rows[i].at.is_some() {
                rows = rows.child(self.organizer_row(i,columns,w,cx).absolute().left_0().top(px(m.top(tree,i))));
            }
        }
        // Draw headings above the children in document order, including the
        // Tab stops at either end of the legacy virtual window.
        let first_group = tree.rows[first].group;
        let last_group = tree.rows[end].group;
        let count = tree.groups.len();
        let (start, stop) = if count <= 64 { (0, count - 1) } else {
            let start = tree.groups.partition_point(|g| m.top(tree, g.start) < offset - m.root * 3.).saturating_sub(1);
            let stop = tree.groups.partition_point(|g| m.top(tree, g.start) <= offset + view + m.header + m.root * 3.).saturating_sub(1);
            (start, stop)
        };
        let from = first_group.saturating_sub(1).max(start);
        let to = (last_group + 1).min(stop);
        let headings = (start < from).then_some(start).into_iter().chain(from..=to).chain((to < stop).then_some(stop));
        for g in headings {
            let top = m.top(tree, tree.groups[g].start);
            let next = tree.groups.get(g + 1).map_or(h, |group| m.top(tree, group.start));
            let y = top.max(offset.min(next - m.root));
            rows = rows.child(self.organizer_group(g, columns, w, cx).absolute().left_0().top(px(y)).block_mouse_except_scroll());
        }
        let list = col().size_full().pr(px(10.)).id("organizer-tree").overflow_y_scroll().child(rows)
            .on_mouse_down(MouseButton::Left, cx.listener(|s, e, w, cx| s.organizer_start(None, e, w, cx)));
        let view = div().relative().w_full().flex_1().min_h_0().overflow_hidden()
            .child(list.smooth_scroll(&scroll))
            .when_some(self.organizer_area(), |v, area| v.child(area));
        let target = scroll.clone();
        let header = div().w_full().pr(px(10.)).flex_none().child(head)
            .on_scroll(move |e, w, cx| crate::style::scroll::wheel_over_header(&target, e, w, cx));
        let table = col().size_full().track_focus(&self.work.organizer.tree_focus)
            .child(header).child(view).on_scroll(cx.listener(|_, _, _, cx| cx.notify()));
        div().w_full().relative().flex_grow(1.).min_h(px(m.root + 2. * m.child + m.header))
            .child(self.scroll_layer(table, &scroll, 19, cx).absolute().inset_0().size_full())
    }

    pub(crate) fn organizer_screen(&mut self, body: Div, w: &Window, cx: &Context<Self>) -> (Div, Div) {
        let c = self.c;
        let m = Metrics::new(self.width, self.height);
        self.sync_organizer_area();
        let tools = self.organizer_actions(cx);
        let state = &self.work.organizer;
        let tree = &state.layout;
        let main = if tree.groups.is_empty() { self.archive_empty(w, cx) } else { self.organizer_list(w, cx) };
        let count = number(tree.selected_count());
        let selected = if tree.volumes_selected() && tree.selected_count() > 0 {
            interface::translated!("하위 항목 {}개 선택", count)
        } else { interface::translated!("{}개 그룹 선택", count) };
        let face = style::Lettering::workspace(12., row_weight(570.), c.muted);
        let height = style::shaped_height(&face.shape(&selected, w), w);
        let status = row().w_full().flex_none().flex_wrap().gap(px(16.)).px(px(16.)).py(px(8.)).bg(c.surface(c.soft))
            .border_t_1().border_color(rgb(c.line)).child(line(selected, 12., row_weight(570.), c.muted).line_height(px(height)))
            .child(line("← → 접기·펼치기", 12., row_weight(500.), c.muted)).child(grow())
            .when(self.work.rename.opts.format == "cbr", |bar| {
                let selected = state.legacy_cbr;
                let toggle = row().gap(px(4.)).child(archive_check(usize::from(selected), 1, c))
                    .child(line("이번에만 CBR에 ZIP 사용 (기존 앱)", 12., 550., if selected { c.gold } else { c.muted }));
                bar.child(explain(button(toggle, "org-legacy-cbr", c, cx, |s, _, _| {
                    s.work.organizer.legacy_cbr = !s.work.organizer.legacy_cbr;
                }), interface::tr(if selected { "확장자는 .cbr, 내부 형식은 ZIP입니다." } else { "CBR은 RAR로 저장합니다." }).to_owned(), c))
            })
            .when(!m.narrow || self.work.rename.opts.format != "cbr", |bar| bar.child(row().min_w_0().gap(px(6.)).child(icon("Keyboard", 14., c.muted))
                .child(line("Shift 범위 선택 · Shift+R 이름 변경", 12., row_weight(500.), c.muted))));
        let body = body.child(col().flex_grow(1.).flex_shrink_0().min_h(px(196.)).w_full()
            .rounded(c.card_radius()).overflow_hidden().border_1()
            .border_color(rgb(c.line)).bg(c.surface(c.card)).child(tools).child(main).child(status));
        (self.organizer_skipped(body, cx), self.archive_run_bar(state.ready(), w, cx, Self::run_organizer))
    }
}

#[cfg(test)]
mod tests {
    use super::{HEADINGS, interface, item_count};

    #[test]
    fn organizer_table_headings_and_counts_keep_the_output_units() {
        for (lang, name, count, value) in [
            (0, "작업 대상 및 구조", "항목 수", "1,001개"),
            (1, "Task and structure", "Items", "1,001 items"),
            (2, "作業対象と構成", "項目数", "1,001 件"),
        ] {
            interface::with_language(lang, || {
                assert_eq!(interface::tr(HEADINGS[0]), name);
                assert_eq!(interface::tr(HEADINGS[2]), count);
                assert_eq!(item_count(1001), value);
            });
        }
        interface::with_language(0, || assert_eq!(item_count(1), "1개"));
    }
}
