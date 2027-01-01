use super::*;
use super::layout::{Layout, Tone, action_at, check};
use crate::style::{mix, outline_ring};
use crate::shell::BarButton::Metadata;
use tree::Row;
use crate::shell::Strip;

fn series_hint(text: &'static str) -> String {
    format!("{} {}", interface::tr(text), interface::tr("그룹과 유형이 같으면 체크하지 않은 책도 포함됩니다."))
}

fn save_key(all: bool) -> &'static str {
    match (cfg!(target_os = "macos"), all) {
        (true, false) => "⌘S",
        (true, true) => "⌘⇧S",
        (false, false) => "Ctrl+S",
        (false, true) => "Ctrl+Shift+S",
    }
}

pub(super) fn search_heading() -> &'static str {
    ["메타데이터 검색", "Metadata search", "メタデータ検索"][interface::current()]
}

impl Desk {
    pub(crate) fn metadata_strip(&self, strip: Strip) -> ScrollHandle {
        let state = &self.work.metadata;
        match strip {
            Strip::MetadataTabs => state.tab_scroll.clone(),
            Strip::MetadataActions => state.action_scroll.clone(),
            Strip::MetadataFooter => state.bottom_scroll.clone(),
            _ => unreachable!(),
        }
    }

    pub(super) fn exact_title_control(&self, dialog: bool, enabled: bool, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let checked = self.work.metadata.explorer.exact;
        let (id, target) = if dialog {
            ("meta-result-exact", shell::BarButton::Context(Menu::MetaSearch, "meta-result-exact", 0))
        } else { ("meta-exact", Metadata("exact", 0)) };
        let over = if enabled { self.bar_hover.amount(target) } else { 0. };
        let color = if checked { c.accent } else { mix(c.muted, c.ink, over) };
        let face = row().flex_none().h(px(layout::Layout::new(self).action())).rounded(px(8.))
            .px(px(5.)).gap(px(6.)).bg(rgb(mix(c.card, c.hover, over)))
            .child(check(checked, c)).child(label("정확하게 일치", 12., 560., color));
        if !enabled { return face.opacity(0.5).id(id); }
        let node = self.bar_button(click(face, id, cx, Self::toggle_exact_title), target, cx);
        explain(node, "제목 전체가 검색어와 같은 결과만 표시합니다.", c)
    }

    fn metadata_bar(&self, layout: Layout, media: Media, w: &Window, cx: &Context<Self>) -> Div {
        let state = &self.work.metadata;
        let c = self.c;
        let source = self.provider_source(media);
        let height = layout.action();
        let mut bar = row().w_full().flex_none().gap(px(10.)).px(px(layout.padding))
            .py(px(if layout.compact { 7. } else { 14. })).border_b_1().border_color(rgb(c.line));
        if !layout.narrow {
            let title = dropdown::heading(search_heading(), 12., 680., c, w);
            bar = bar.child(dropdown::Trigger::Source.label(title, "meta-source-label", cx));
        }
        let width = self.provider_width(media, w).max(if layout.narrow { 105. } else { 145. });
        let selector = row().h(px(layout.control.max(32.))).w(px(width))
            .flex_none().pl(px(14.)).pr(px(1.)).border_1().border_color(rgb(c.line)).rounded(px(8.)).bg(rgb(c.card))
            .child(line(source.display_name(), 13., 430., c.ink).flex_1()).child(dropdown::arrow(c.ink));
        bar = bar.child(dropdown::Trigger::Source.control(selector, cx));
        let mut query = row().h(px(height)).pl(px(10.)).pr(px(2.)).gap(px(7.)).flex_1().min_w_0()
            .border_1().border_color(rgb(c.line)).rounded(c.round(8.)).bg(rgb(c.card))
            .when(state.search_focus,|n| n.border_color(rgb(c.accent)).shadow(vec![outline_ring(c.tint, 2.)]))
            .child(icon("Search", 16., c.muted));
        let text = &state.query.read(cx).content;
        query = if self.discovery_present() {
            query.child(line(text.clone(), 13., 500., c.muted).flex_1())
        } else {
            query.child(div().min_w_0().flex_1().child(state.query.clone()))
        };
        let target = Metadata("settings", 0);
        let over = self.bar_hover.amount(target);
        let settings = center().w(px(30.)).h(px(interface::size(24.).max(28.))).flex_none().rounded(px(6.))
            .bg(rgb(mix(c.card, c.hover, over))).child(icon("Settings", 16., mix(c.muted, c.accent, over)));
        let settings = self.bar_button(click(settings, "meta-settings", cx, Self::metadata_preferences), target, cx);
        bar = bar.child(query.child(if self.menu == Menu::None { explain(settings, "메타데이터 검색 설정", c) } else { settings }));
        bar = bar.child(self.exact_title_control(false, !state.explorer.saving, cx));
        let target = Metadata("search", 0);
        let title = if state.lookup.pending { "검색 중" } else { "검색" };
        let search = action_at(layout, c, Tone::Primary, ("", title, "S"), self.bar_hover.amount(target), w);
        if state.lookup.pending || text.trim().is_empty() {
            bar.child(search.opacity(0.48))
        } else {
            bar.child(self.bar_button(click(search, "meta-search", cx, |s,w,cx| s.metadata_lookup(false,w,cx)), target, cx))
        }
    }

    fn metadata_tabs(&self, layout: Layout, media: Media, cx: &Context<Self>) -> Div {
        let state = &self.work.metadata;
        let c = self.c;
        let mut tabs = row().id("meta-tabs").min_w_0().w_full().px(px(layout.padding))
            .gap(px((self.width * 0.02).clamp(14., 29.)));
        for (j, &(name, keys)) in media.sections().iter().enumerate() {
            let id = fields::section_id(keys);
            let active = id == state.section;
            let target = Metadata("tab", j);
            let title = center().relative().h(px(interface::size(34.).max(43.))).flex_none()
                .text_color(rgb(if active { c.accent } else { mix(c.muted,c.accent,self.bar_hover.amount(target)) })).text_size(px(interface::size(13.)))
                .font(interface::ui_font(550.)).whitespace_nowrap().child(interface::tr(name))
                .when(active, |node| node.child(div().absolute().bottom_0().left_0().w_full().h(px(3.))
                    .rounded_t(px(3.)).bg(rgb(c.accent))));
            tabs = tabs.child(self.bar_button(click(title, ("meta-tab", j), cx, move |s,_,_| {
                s.work.metadata.section = id;
                s.work.metadata.travel = Some((Instant::now(), -f32::from(s.work.metadata.scroll.offset().y), j));
            }),target,cx));
        }
        let active = self.work.queues[2].active;
        let group = active.map(|i| state.tree.group(i)).unwrap_or_default();
        let index = active.map_or(0, |i| state.tree.group_position(i) + 1);
        let tabs = self.horizontal_strip(Strip::MetadataTabs, tabs, cx);
        let mut bar = row().w_full().flex_none().pr(px(8.)).track_focus(&state.volume_anchor)
            .child(div().min_w_0().flex_1().child(tabs));
        for d in [-1, 1] {
            if d == 1 {
                bar = bar.child(label(format!("{index} / {}", group.len()), 11., 500., c.muted).px(px(7.)));
            }
            let slot = usize::from(d == 1);
            let target = Metadata("volume", slot);
            let sibling = active.and_then(|i| state.tree.sibling(i, d));
            let over = if sibling.is_some() { self.bar_hover.amount(target) } else { 0. };
            let node = center().w(px(30.)).h(px(interface::size(24.).max(28.))).rounded(px(6.)).flex_none()
                .bg(rgb(mix(c.card, c.hover, over)))
                .child(icon(if d < 0 { "ChevronLeft" } else { "ChevronRight" }, 15., mix(c.muted, c.accent, over)));
            if let Some(i) = sibling {
                let node = click(node, ("meta-prev", slot), cx, move |s,w,cx| {
                    s.metadata_select(Row::File(i), false, w, cx);
                });
                bar = bar.child(title_hint(self.bar_button(node, target, cx), if d < 0 { "이전 권" } else { "다음 권" }, c));
            } else { bar = bar.child(node.opacity(0.48)); }
        }
        bar
    }

    fn metadata_actions(&self, layout: Layout, enabled: bool, w: &Window, cx: &Context<Self>) -> Div {
        use Tone::*;
        let c = self.c;
        let mut actions = row().id("meta-actions").w_full().gap(px(if layout.compact { 5. } else { 7. }));
        for (j, (name, title, shortcut, tone, command, hint)) in [
            ("RotateCcw", "시리즈 리셋", "", Neutral, None,
                "편집한 메타데이터를 원래 값으로 되돌립니다."),
            ("CloudDownload", "로컬에서 정보 불러오기", "D", Neutral, None,
                "현재 제목에서 권·화 번호를 빼고 서재 인덱스를 검색해 최신권의 공통 정보를 일괄 편집 칸에 채웁니다."),
            ("CopyOutline", "편집창에 원본 복사", "", Neutral, Some(Action::CopyToBatch),
                "현재 책의 정보를 일괄 편집 칸에 복사합니다. 아직 저장하지 않은 수정 내용도 포함됩니다."),
            ("ArrowLeft", "현재 책 적용", "X", Tonal, Some(Action::ApplyCurrent),
                "일괄 편집 내용을 현재 책에만 적용합니다. ‘빈 값도 덮어쓰기’를 켜면 빈칸도 반영합니다."),
            ("Layers", "시리즈 일괄 적용", "C", Primary, Some(Action::ApplySeries),
                "일괄 편집 내용을 적용하고 각 파일에서 확인한 제목·번호·페이지 수를 채웁니다."),
        ].into_iter().enumerate() {
            let target = Metadata("action",j);
            let node = action_at(layout, c, tone, (name, title, shortcut), if enabled { self.bar_hover.amount(target) } else { 0. }, w)
                .when(j == 3, |n| n.ml_auto());
            if !enabled { actions = actions.child(node.opacity(0.48)); continue; }
            let node = click(node, ("meta-action", j), cx, move |s,w,cx| {
                if let Some(command) = command { s.metadata_action(command, w, cx); }
                else if j == 0 { s.ask_metadata(Menu::MetaReset, w, cx); }
                else { s.metadata_lookup(true, w, cx); }
            });
            let text = if j == 0 || j == 4 { series_hint(hint) } else { interface::tr(hint).to_owned() };
            actions = actions.child(explain(self.bar_button(node,target,cx), text, c));
        }
        let actions = if self.width <= 940. {
            self.horizontal_strip(Strip::MetadataActions, actions, cx)
        } else {
            div().w_full().child(actions.flex_wrap())
        };
        col().flex_none().border_t_1().border_color(rgb(c.line)).px(px(layout.padding))
            .py(px(if layout.compact { 7. } else { 11. })).child(actions)
    }

    fn metadata_head(&self, layout: Layout, file: Option<&Source>, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let original = if file.is_some_and(|f| f.media() == Media::Text) { "DB 메타데이터" } else { "원본" };
        let right = caption_width(w, "일괄 편집", 11., interface::list_weight(680.))
            + caption_width(w, "빈 값도 덮어쓰기", 11., 450.) + interface::size(15.) + 16.;
        let checkbox = row().gap(px(7.)).min_w_0().child(check(self.work.metadata.apply_empty, c))
            .child(line("빈 값도 덮어쓰기", 11., 450., c.muted));
        let checkbox = click(checkbox, "meta-empty", cx, |s,_,_| {
            s.work.metadata.apply_empty = !s.work.metadata.apply_empty;
        });
        row().w_full().h(px(interface::row_height(38.))).px(px(layout.padding)).flex_none().gap(px(6.))
            .bg(rgb(c.panel)).border_y_1().border_color(rgb(c.line))
            .child(label("항목", 11., 500., c.muted).w(px(Layout::label_width(self.width, interface::size(11.)))).flex_none())
            .child(row().min_w_0().flex_1().gap(px(9.)).child(label(original, 11., interface::list_weight(680.), c.ink).flex_none())
                .when_some(file, |n,f| n.child(line(filename(&f.path), 11., 480., c.muted))))
            .child(center().w(px(54.)).flex_none().child(icon("ArrowLeftRight", 16., c.muted)))
            .child(row().min_w(px(right.min(layout.form * 0.52))).flex_1().gap(px(9.)).child(label("일괄 편집", 11., interface::list_weight(680.), c.accent).flex_none())
                .child(checkbox.ml_auto()))
    }

    fn metadata_status(&self, layout: Layout, file: Option<&Source>, w: &Window) -> Div {
        let c = self.c;
        let queue = &self.work.queues[2];
        let tree = &self.work.metadata.tree;
        let mut bar = row().flex_none().w_full().h(px(interface::row_height(33.))).gap(px(10.)).px(px(layout.padding))
            .border_t_1().border_color(rgb(c.line)).bg(rgb(c.panel));
        if let (Some(i), Some(file)) = (queue.active, file) {
            let group = &tree.groups[tree.parent(i)];
            let count = group.targets(file.media());
            let text = interface::translated!("시리즈 일괄 대상 {}개", number(count));
            let count = style::Lettering::workspace(11., 700., c.accent).shape(&text, w);
            let height = style::shaped_height(&count, w);
            bar = bar.min_h(px(height + 17.));
            let status = row().min_w_0().gap(px(7.)).child(icon("Layers3", 14., c.accent))
                .child(line(group.name.clone(), 11., 500., c.muted)).child(label("·", 11., 500., c.muted))
                .child(style::shaped_caption(count, height));
            bar = bar.child(status);
            if let Some(reason) = tags::supported(&file.path, file.stamp.size) {
                return bar.child(grow()).child(line(reason, 11., 650., c.gold));
            }
            bar = bar.child(grow());
        }
        bar.when(!layout.short, |n| n.child(line("모두 저장은 체크한 파일만 저장합니다.", 11., 500., c.muted)))
    }

    fn metadata_footer(&self, layout: Layout, file: Option<&Source>, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let q = &self.work.queues[2];
        let media = file.map_or(Media::Comic, Source::media);
        let narrow = self.width <= 940.;
        let group = || row().gap(px(7.)).when(narrow, |n| n.flex_none()).when(!narrow, |n| n.flex_wrap());
        let mut auto = group();
        let mut commands = vec![
            ("시리즈 자동 매칭", None, "선택한 검색 소스에서 현재 책을 검색해 제외 조건을 통과한 첫 결과를 적용합니다."),
            ("자동 제목 입력", Some("title"), "파일명에서 제목과 권·화 번호를 찾아 함께 입력합니다."),
        ];
        if media == Media::Comic {
            commands.extend([
                ("자동 권수 입력", Some("volume"), "파일명에서 권 번호를 찾아 입력합니다."),
                ("자동 화 입력", Some("number"), "파일명에서 화 번호를 찾아 입력합니다."),
                ("자동 페이지 수 입력", Some("page_count"), "압축 파일 안의 이미지 수를 페이지 수로 입력합니다."),
            ]);
        } else if media != Media::Audio {
            commands.push(("자동 시리즈번호 입력", Some("volume"), "파일명에서 권 번호를 찾아 시리즈 번호로 입력합니다."));
        }
        for (i, (title, key, hint)) in commands.into_iter().enumerate() {
            let (tone, symbol) = if key.is_none() { (Tone::Tonal, "Sparkles") } else { (Tone::Neutral, "") };
            let target = Metadata("auto",i);
            let node = action_at(layout, c, tone, (symbol, title, ""), self.bar_hover.amount(target), w);
            if file.is_none() { auto = auto.child(node.opacity(0.48)); continue; }
            let node = click(node, ("meta-auto", i), cx, move |s,w,cx| {
                if let Some(key) = key { s.metadata_action(Action::Infer(key), w, cx); }
                else { s.discover(1, true, w, cx); }
            });
            auto = auto.child(explain(self.bar_button(node,target,cx), series_hint(hint), c));
        }
        let mut save = group().justify_end();
        let unsupported = file.and_then(|f| tags::supported(&f.path, f.stamp.size));
        for all in [false, true] {
            let enabled = if all { q.checked > 0 } else { file.is_some() && unsupported.is_none() };
            let title = if all { interface::translated!("모두 저장 · {}", number(q.checked)) } else { interface::tr("저장").to_owned() };
            let tone = if all { Tone::Primary } else { Tone::Neutral };
            let key = save_key(all);
            let target = Metadata("save",usize::from(all));
            let node = layout::save_button(layout, c, tone, title, key, self.comic_effect(target, enabled, cx), w);
            if !enabled {
                let node = node.opacity(0.48).id(("meta-save-disabled", usize::from(all)));
                save = save.child(if !all && let Some(reason) = unsupported { title_hint(node, reason, c) } else { node });
                continue;
            }
            let node = self.comic_click(node, ("meta-save", usize::from(all)), target, cx, move |s,w,cx| s.metadata_save(all, w, cx));
            let hint = if all { key.to_owned() } else { interface::translated!("현재 책 저장 · {}", key) };
            save = save.child(node.when(self.work.impact.is_none(), |node| title_hint(node, hint, c)));
        }
        let bar = row().w_full().justify_between().gap(px(10.)).child(auto).child(save);
        let footer = card(c).w_full().px(px(layout.padding));
        if narrow {
            // Keep space for the raised panels inside the scroll mask.
            footer.py(px(3.)).child(self.horizontal_strip(Strip::MetadataFooter, bar.py(px(4.)).id("meta-footer"), cx))
        } else {
            footer.py(px(if layout.compact { 7. } else { 10. })).child(bar)
        }
    }

    pub(in crate::work) fn metadata_insets(&self) -> (f32, f32) {
        let layout = Layout::new(self);
        (layout.outer, layout.bottom())
    }

    pub(crate) fn metadata_screen(&self, body: Div, w: &Window, cx: &Context<Self>) -> Div {
        let layout = Layout::new(self);
        let file = self.metadata_active();
        let media = file.map_or(Media::Comic, Source::media);
        let tree = self.metadata_tree(layout, w, cx);
        let panel = card(self.c).h_full().flex_1().min_w_0().overflow_hidden()
            .child(self.metadata_bar(layout, media, w, cx)).child(self.metadata_tabs(layout, media, cx))
            .child(self.metadata_actions(layout, file.is_some(), w, cx)).child(self.metadata_head(layout, file, w, cx));
        let fields = match file {
            Some(file) => self.metadata_fields(file, w, cx),
            None => self.metadata_no_file(layout, cx),
        };
        let panel = panel.child(fields).child(self.metadata_status(layout, file, w));
        let view = col().min_h_0().w_full().flex_1().gap(px(layout.gap)).px(px(layout.outer))
            .pb(px(layout.bottom()))
            .child(row().w_full().min_h_0().flex_1().gap(px(layout.gap)).child(tree).child(panel))
            .child(self.metadata_footer(layout, file, w, cx));
        body.child(view).when_some(self.work.metadata.picks.after_options.as_ref(), |n, (_, position)| {
            n.child(div().absolute().size(px(0.)).track_focus(position))
        })
    }
}
