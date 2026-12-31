//! The search window edits only exclusions. Provider credentials, region and
//! tag conversions are managed in the main preferences window.
use super::*;
use crate::{controls::exclusions, style::mix};
use std::{cell::Cell, rc::Rc};

pub(super) struct Form {
    pub policy: Policy,
    pub media: Media,
    pub entries: [Entity<TextInput>; 3],
    pub choice: Option<usize>,
    pub confirm: bool,
    anchor: Rc<Cell<Option<Bounds<Pixels>>>>,
    fields: [Rc<Cell<Option<Bounds<Pixels>>>>; 3],
    focused: Option<usize>,
    within: Option<(usize, Option<usize>)>,
    reveal: bool,
    draft: SharedString,
    term_scroll: [ScrollHandle; 3],
    removed: super::super::keywords::RemovedChip,
}

impl Form {
    pub fn new(policy: Policy, media: Media, cx: &mut Context<Desk>) -> Self {
        Self {
            entries: std::array::from_fn(|i| {
                let hint = if policy.filter(media).0[i].is_empty() { "입력 후 Enter..." } else { "추가" };
                cx.new(|cx| TextInput::new(hint, cx))
            }),
            policy, media, choice: None, confirm: false, removed: Default::default(),
            anchor: Rc::default(), fields: Default::default(), focused: None, within: None, reveal: false, draft: SharedString::default(), term_scroll: Default::default(),
        }
    }

    fn terms(&mut self, group: usize) -> &mut Vec<String> {
        &mut self.policy.filters.get_mut(api::type_key(self.media)).unwrap().0[group]
    }

    fn commit(&mut self, group: usize, w: &mut Window, cx: &mut Context<Desk>) -> bool {
        let field = self.entries[group].clone();
        let input = field.read(cx);
        if input.marked_range.is_some() { return false; }
        if !input.content.is_empty() {
            let terms = self.terms(group);
            api::append_exclusions(terms, &input.content);
            field.update(cx, |input,cx| input.reset(w,cx));
            cx.notify();
        }
        true
    }

    #[cfg(feature="visual-checks")]
    pub(super) fn term_status(&self, outer: &ScrollHandle) -> serde_json::Value {
        let focused = self.within.map(|(group,_)|group);
        let bounds = focused.and_then(|i|self.fields[i].get());
        serde_json::json!({
            "group":focused,
            "remove":self.within.and_then(|(_,i)|i),
            "top":focused.map(|i|-f32::from(self.term_scroll[i].offset().y)),
            "outer":-f32::from(outer.offset().y),
            "max":f32::from(outer.max_offset().y),
            "visible":bounds.is_some_and(|r|r.top() >= outer.bounds().top() && r.bottom()<=outer.bounds().bottom())
        })
    }

    pub(super) fn reveal_term(&mut self, remove: Option<usize>, outer: &ScrollHandle, cx: &mut Context<Desk>) {
        let next = self.focused.map(|group| (group, None)).or_else(||remove.map(|index|(index%3, Some(index/3))));
        let changed = self.within != next;
        // Committing a batch leaves the chip list in place. Reveal the
        // editor on the next keystroke or when focus actually moves to it.
        let draft = self.focused.map(|i| self.entries[i].read(cx).content.clone()).unwrap_or_default();
        let typing = !draft.is_empty() && self.draft != draft;
        self.draft = draft;
        if !changed && !self.reveal && !typing { return; }
        self.within = next;
        self.reveal = changed;
        let Some((group,item)) = next else { return; };
        if let Some(i) = item { exclusions::reveal_remove(&self.term_scroll[group], i); }
        else if typing { self.term_scroll[group].scroll_to_item(self.policy.filter(self.media).0[group].len()); }
        else { self.term_scroll[group].scroll_to_bottom(); }
        if let Some(bounds) = self.fields[group].get() {
            keyboard::reveal(outer, bounds);
        }
        cx.notify();
    }

    pub fn finish_entries(&mut self, all: bool, w: &mut Window, cx: &mut Context<Desk>) -> bool {
        self.removed.clear_unfocused(w);
        let focused = self.entries.iter().position(|entry| entry.focus_handle(cx).is_focused(w));
        if self.focused != focused {
            self.focused = focused;
            cx.notify();
        }
        let mut ready = true;
        for i in 0..3 {
            if all || focused != Some(i) { ready &= self.commit(i,w,cx); }
            let hint = if self.policy.filter(self.media).0[i].is_empty() { "입력 후 Enter..." } else { "추가" };
            if self.entries[i].read(cx).placeholder.as_ref() != hint {
                self.entries[i].update(cx, |f,cx| { f.placeholder = hint.into(); cx.notify(); });
            }
        }
        ready
    }
}

impl Desk {
    pub(crate) fn metadata_term_scroll(&self, group: usize) -> ScrollHandle {
        self.work.metadata.explorer.form.as_ref().map(|form| form.term_scroll[group].clone()).unwrap_or_default()
    }

    pub(super) fn select_filter_type(&mut self, media: Media, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &mut self.work.metadata.explorer.form else { return; };
        if !form.finish_entries(true, w, cx) { return; }
        if form.media != media { form.term_scroll = Default::default(); }
        form.media = media;
        form.choice = None;
        // Each type has its own draft. An undo in a new type must not bring
        // back a title term from the previous type.
        for entry in &form.entries { entry.update(cx, |f,cx| f.reset(w,cx)); }
        cx.notify();
    }

    pub(crate) fn metadata_type_input(&mut self, key: &str, on_type: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(form) = &mut self.work.metadata.explorer.form else { return false; };
        let types = api::TYPES;
        if let Some(index) = form.choice {
            match key {
                "up" => form.choice = Some(index.saturating_sub(1)),
                "down" => form.choice = Some((index + 1).min(types.len() - 1)),
                "home" | "pageup" => form.choice = Some(0),
                "end" | "pagedown" => form.choice = Some(types.len() - 1),
                "enter" | "space" => self.select_filter_type(types[index],w,cx),
                "tab" => { self.select_filter_type(types[index],w,cx); return false; }
                "escape" => form.choice = None,
                _ => return true,
            }
        } else if on_type && matches!(key, "up" | "down") {
            form.choice = types.iter().position(|&m| m == form.media);
        } else { return false; }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
        true
    }

    pub(super) fn metadata_filter_input(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        let cmd = mods.platform || mods.control;
        if let Some(form) = &mut self.work.metadata.explorer.form
            && let Some(i) = form.entries.iter().position(|v| v.focus_handle(cx).is_focused(w))
        {
            let input = form.entries[i].read(cx);
            if input.marked_range.is_some() { return true; }
            if !cmd && !mods.alt && matches!(key, "enter" | "," | "comma") {
                form.commit(i,w,cx);
                w.prevent_default();
                cx.stop_propagation();
                return true;
            }
            if key == "backspace" && !cmd && input.content.is_empty() {
                form.terms(i).pop();
                cx.stop_propagation();
                cx.notify();
                return true;
            }
        }
        if key == "escape" {
            if !event.is_held { self.discovery_back(false,w,cx); }
            cx.stop_propagation();
        } else if cmd && !event.is_held && matches!(key,"s" | "enter") {
            self.save_filter_form(w,cx);
            cx.stop_propagation();
        }
        true
    }

    fn clear_filter_cache(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let d = &mut self.work.metadata.explorer;
        if d.saving { return; }
        let Some(form) = &mut d.form else { return; };
        let source = form.entries[0].entity_id();
        form.confirm = false;
        d.saving = true;
        cx.notify();
        let worker = cx.background_spawn(async { api::purge() });
        cx.spawn_in(w, async move |weak,cx| {
            let result = worker.await;
            let _ = weak.update_in(cx, |s,w,cx| {
                let d = &mut s.work.metadata.explorer;
                d.saving = false;
                cx.notify();
                if result.is_err() {
                    s.message("검색 캐시를 비우지 못했습니다.",cx);
                } else if s.menu == Menu::MetaFilters && d.session.is_some()
                    && d.form.as_ref().is_some_and(|form| form.entries[0].entity_id() == source) {
                    d.form = None;
                    s.discover(1,false,w,cx);
                } else {
                    s.search_cache_notice(cx);
                }
            });
        }).detach();
    }

    fn ask_filter_cache(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &mut self.work.metadata.explorer.form else { return; };
        if !self.automated && let Some(reply) = crate::popup::yes_no(w, interface::tr("검색 캐시 비우기"),
            interface::tr("검색 결과와 표지 이미지 캐시를 모두 삭제하시겠습니까?"), cx) {
            let source = form.entries[0].entity_id();
            cx.spawn_in(w, async move |weak,cx| {
                if !reply.await { return; }
                let _ = weak.update_in(cx, |s,w,cx| {
                    let d = &s.work.metadata.explorer;
                    if s.menu == Menu::MetaFilters && !d.saving && d.form.as_ref().is_some_and(|form| form.entries[0].entity_id() == source) {
                        s.clear_filter_cache(w,cx);
                    }
                });
            }).detach();
        } else {
            form.confirm = true;
            self.focus.focus(w,cx);
            cx.notify();
        }
    }

    fn metadata_rule(&self, form: &Form, group: usize, cx: &Context<Self>) -> Div {
        let c = self.c;
        let field = form.entries[group].clone();
        let focused = form.within.is_some_and(|(g,_)| g == group);
        let bounds = form.fields[group].clone();
        let scroll = &form.term_scroll[group];
        let mut chips = exclusions::field(focused,scroll,c).id(("meta-rule",group));
        let values = &form.policy.filter(form.media).0[group];
        for (i, value) in values.iter().enumerate() {
            chips = form.removed.insert(chips, i * 3 + group);
            let hover = shell::BarButton::Context(Menu::MetaFilters, "remove-term", i*3+group);
            let ink = mix(c.accent,c.danger,self.bar_hover.amount(hover));
            let remove = center().size(px(interface::size(11.).max(16.))).flex_none().rounded_full().child(icon("X",12.,ink));
            let remove = click(remove, ("meta-unset-term", i*3+group), cx,move |s,w,cx| {
                let focused = s.result_option_index("meta-unset-term", w) == Some(i * 3 + group);
                if let Some(form) = &mut s.work.metadata.explorer.form
                    && i < form.terms(group).len() {
                    form.terms(group).remove(i);
                    if focused { form.removed.remember(i * 3 + group, w, cx); }
                }
            }).on_mouse_down(MouseButton::Left, |_, w, cx| { w.prevent_default(); cx.stop_propagation(); });
            let remove = self.bar_button(remove,hover,cx);
            chips = chips.child(exclusions::chip(value,remove,c));
        }
        let chips = form.removed.insert(chips, values.len() * 3 + group)
            .child(exclusions::entry().child(field.clone()))
            .capture_action(cx.listener(move |s, _: &crate::input::Backspace, _, cx| {
                if let Some(form) = &mut s.work.metadata.explorer.form {
                    let input = form.entries[group].read(cx);
                    if input.content.is_empty() && input.marked_range.is_none() {
                        form.terms(group).pop();
                        cx.stop_propagation();
                        cx.notify();
                    }
                }
            }))
            .on_click(cx.listener(move |_,_,w,cx| {
                field.focus_handle(cx).focus(w,cx);
                cx.stop_propagation();
                cx.notify();
            }));
        let width = (self.width-32.).clamp(288.,680.)-46.;
        let input = self.exclusion_list(chips,scroll,group,cx)
            .child(canvas(move |r,_,_|bounds.set(Some(r)), |_,_,_,_|{}).absolute().inset_0());
        exclusions::rule(group,width,input,c)
    }

    fn filter_body(&self, form: &Form, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let anchor = form.anchor.clone();
        // The native select reserves space for its widest localized option.
        let mut face = Lettering::workspace(13., 450., c.ink);
        face.spacing = 0.;
        let width = api::TYPES.iter().map(|&media| {
            let label = exclusions::type_label(api::type_name(media));
            f32::from(face.shape_weighted(label, w).width).ceil() + 42.
        }).fold(122., f32::max);
        let mut select = row().relative().flex_none().w(px(width)).pl(px(10.)).pr(px(2.)).h(px(interface::size(28.).max(32.)))
            .border_1().border_color(rgb(c.edge)).rounded(px(8.)).gap(px(10.))
            .child(label(exclusions::type_label(api::type_name(form.media)),13.,450.,c.ink)).child(grow())
            .child(icon("ChevronDown",14.,c.ink));
        select = select.child(canvas(move |r,_,_|anchor.set(Some(r)), |_,_,_,_|{}).absolute().inset_0());
        let select = button(select, "meta-filter-type",c,cx,|s,w,cx| {
            if let Some(f) = &mut s.work.metadata.explorer.form {
                if let Some(i) = f.choice { s.select_filter_type(api::TYPES[i], w, cx); }
                else { f.choice = api::TYPES.iter().position(|&media| media == f.media); }
            }
        });
        let gutter = if self.keys.scroll.max_offset().y > px(0.) { 10. } else { 0. };
        col().flex_none().w_full().py(px(22.)).pl(px(22.)).pr(px(22. + gutter))
            .child(row().w_full().flex_wrap().gap_x(px(13.)).gap_y(px(8.)).mb(px(if self.height<=740. {10.} else {16.}))
                .child(label("책 유형",13.,interface::list_weight(600.),c.ink)).child(select)
                .child(exclusions::hint("책 유형별로 따로 적용합니다.",c)))
            .child(self.search_exclusions(|i|self.metadata_rule(form,i,cx)))
    }

    fn filter_dialog(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.metadata.explorer;
        let action_height = interface::size(28.).max(34.);
        let width = (self.width-32.).clamp(288.,680.);
        let height = (self.height-32.).max(240.);
        let close = button(center().size(px(action_height)).rounded(px(8.)).child(icon("X",17.,c.muted)),
            "close",c,cx,|s,w,cx|s.discovery_back(false,w,cx));
        let header = row().flex_none().w_full().px(px(22.)).py(px(14.)).min_h(px(65.)).border_b_1()
            .border_color(rgb(c.line)).child(label("메타데이터 검색 설정",17.,interface::list_weight(680.),c.ink)).child(grow()).child(close);
        let mut panel = card(c).w(px(width)).max_h(px(height)).rounded(px(16.)).shadow(c.floating_shadow())
            .bg(rgb(c.card)).overflow_hidden().occlude().child(header);
        let Some(form) = &d.form else {
            let status = if d.error.is_empty() { "설정을 읽는 중입니다…" } else { &d.error };
            return panel.child(label(status.to_owned(),13.,500.,c.muted).p(px(22.)).whitespace_normal());
        };
        let action = |title: &'static str, glyph: &'static str, color, fill: u32| {
            center().h(px(action_height)).rounded(px(8.)).px(px(11.)).gap(px(6.))
                .border_1().border_color(rgb(if fill == c.card {c.line} else {fill})).bg(rgb(fill))
                .when(!glyph.is_empty(), |n| n.child(icon(glyph,15.,color)))
                .child(super::super::layout::dialog_caption(title,560.,color))
        };
        let mut footer = row().flex_none().w_full().flex_wrap().gap(px(8.)).px(px(22.)).py(px(14.))
            .border_t_1().border_color(rgb(c.line));
        if form.confirm {
            let cancel = button(action("아니오","",c.ink,c.card),"meta-cache-no",c,cx,|s,w,cx|s.discovery_back(false,w,cx));
            let yes = button(action("예","Trash2",c.danger,c.card),"meta-cache-yes",c,cx,Self::clear_filter_cache);
            return panel.child(label("검색 결과와 표지 이미지 캐시를 모두 삭제하시겠습니까?",13.,540.,c.ink).p(px(22.)))
                .child(footer.child(grow()).child(cancel).child(yes));
        }
        let hover = shell::BarButton::Context(Menu::MetaFilters, "purge", 0);
        let over = self.bar_hover.amount(hover);
        let purge = action("검색 캐시 비우기","Trash2",c.danger,c.card)
            .bg(rgb(mix(c.card,c.danger,over*0.09)));
        let tip = if d.session.is_some() { "모든 책 종류의 검색 캐시를 비우고 현재 검색을 다시 실행합니다. 제외 설정은 유지됩니다." }
            else { "모든 책 종류의 검색 캐시를 비웁니다. 제외 설정은 유지됩니다." };
        if d.saving || self.work.metadata.lookup.pending {
            footer = footer.child(purge.opacity(0.5));
        } else {
            let purge = self.bar_button(click(purge,"meta-purge",cx,Self::ask_filter_cache),hover,cx);
            footer = footer.child(explain(purge,tip,c));
        }
        let cancel = action("취소","",c.ink,c.card);
        let apply = action(if d.saving { "저장 중..." } else { "적용" },"Check",c.button,c.accent).min_w(px(102.));
        footer = footer.child(grow());
        if d.saving { footer = footer.child(cancel.opacity(0.5)).child(apply.opacity(0.5)); }
        else {
            footer = footer.child(button(cancel,"meta-filter-cancel",c,cx,|s,w,cx|s.discovery_back(false,w,cx)))
                .child(click(apply,"meta-filter-apply",cx,Self::save_filter_form)
                    .hover(move |n| n.bg(rgb(crate::style::mix(c.accent,c.ink,0.13)))));
        }
        let body = col().w_full().min_h_0().flex_initial().id("metadata-filter-scroll").overflow_y_scroll()
            .child(self.filter_body(form, w, cx));
        let content = self.scroll_region(body,&self.keys.scroll,77,cx).flex().flex_col().flex_initial();
        panel = panel.child(content).child(footer);
        panel
    }


    pub(crate) fn metadata_filter_window(&mut self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let panel = self.controls(keyboard::Area::Options, |s| s.filter_dialog(w, cx));
        let mut window = center().absolute().inset_0().size_full().occlude()
            .on_mouse_move(cx.listener(Self::drag_in_panel))
            .on_mouse_up(MouseButton::Left,cx.listener(Self::end_drag))
            .child(div().absolute().inset_0().size_full().child(crate::style::backdrop(rgba(0),6.)))
            .child(self.keys.wrap_dialog(panel).focus_visible(move |n| n.border_color(rgba((c.danger << 8) | 0xa6))));
        let Some(form) = &self.work.metadata.explorer.form else { return window; };
        if let Some(index) = form.choice && let Some(anchor) = form.anchor.get() {
            let mut menu = card(c).w(anchor.size.width.max(px(146.))).bg(rgb(c.card)).rounded(c.round(8.).min(px(16.)))
                .p(px(5.)).shadow(c.floating_shadow()).occlude();
            for (i, media) in api::TYPES.into_iter().enumerate() {
                let selected = media == form.media;
                let title = exclusions::type_label(api::type_name(media));
                let ink = if selected { c.accent } else { c.ink };
                let node = row().h(px(interface::row_height(35.))).gap(px(8.)).w_full().rounded(px(6.)).px(px(10.))
                    .when(i == index, |n| n.bg(rgb(c.tint)))
                    .child(center().size(px(16.)).when(selected, |n| n.child(icon("Check",14.,c.accent))))
                    .child(label(title,13.,450.,ink));
                menu = menu.child(button(node,("meta-filter-option",i),c,cx,move |s,w,cx|s.select_filter_type(media,w,cx)));
            }
            window = window.child(div().absolute().inset_0().size_full().occlude()
                .on_mouse_down(MouseButton::Left,cx.listener(|s,_,_,cx| {
                    if let Some(form) = &mut s.work.metadata.explorer.form { form.choice = None; }
                    cx.stop_propagation();
                    cx.notify();
                })))
                .child(anchored().attach(anchor,Anchor::BottomLeft).offset(point(px(0.),px(4.)))
                    .snap_to_window_with_margin(self.popup_margin(9.)).child(menu));
        }
        window
    }
}
