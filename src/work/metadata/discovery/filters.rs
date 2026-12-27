//! The search window edits only exclusions. Provider credentials, region and
//! tag conversions are managed in the main preferences window.
use super::*;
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
}

impl Form {
    pub fn new(policy: Policy, media: Media, cx: &mut Context<Desk>) -> Self {
        Self {
            entries: std::array::from_fn(|i| {
                let hint = if policy.filter(media).0[i].is_empty() { "입력 후 Enter..." } else { "추가" };
                cx.new(|cx| TextInput::new(hint, cx))
            }),
            policy, media, choice: None, confirm: false,
            anchor: Rc::default(), fields: Default::default(), focused: None,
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
            *terms = api::split_tags(&format!("{},{}", terms.join(","), input.content));
            field.update(cx, |input,cx| input.reset(w,cx));
            cx.notify();
        }
        true
    }

    pub fn finish_entries(&mut self, all: bool, w: &mut Window, cx: &mut Context<Desk>) -> bool {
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
    pub(super) fn select_filter_type(&mut self, media: Media, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &mut self.work.metadata.explorer.form else { return; };
        if !form.finish_entries(true, w, cx) { return; }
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
        api::clear();
        if let Some(form) = &mut self.work.metadata.explorer.form { form.confirm = false; }
        if self.work.metadata.explorer.session.is_some() {
            self.work.metadata.explorer.form = None;
            self.discover(1,false,w,cx);
        } else {
            self.message("검색 캐시를 비웠습니다.",cx);
        }
        cx.notify();
    }

    fn ask_filter_cache(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &mut self.work.metadata.explorer.form else { return; };
        if !self.automated && let Some(reply) = crate::popup::yes_no(w, interface::tr("검색 캐시 비우기"),
            interface::tr("검색 결과 캐시를 모두 삭제하시겠습니까?"), cx) {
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
        let focused = form.focused == Some(group);
        let (title, hint) = api::FILTER_LABELS[group];
        let title = explain(label(title, 12., 580., c.ink).pr(px(10.)).whitespace_normal()
            .w(relative(0.25)).line_height(px(interface::size(17.))).id(("meta-label",group)), hint,c);
        let bounds = form.fields[group].clone();
        let mut chips = row().id(("meta-rule",group)).min_h(px(39.)).flex_wrap().gap(px(6.))
            .px(px(7.)).py(px(6.)).rounded(px(8.)).border_1().cursor_text()
            .border_color(rgb(if focused { c.accent } else { c.edge })).bg(rgb(c.card))
            .when(focused, |n| n.shadow(vec![BoxShadow {
                color: rgb(c.tint).into(), offset: point(px(0.),px(0.)), blur_radius: px(0.),
                spread_radius: px(2.), inset: false,
            }]))
            .child(canvas(move |r,_,_|bounds.set(Some(r)), |_,_,_,_|{}).absolute().size_full());
        for (i, value) in form.policy.filter(form.media).0[group].iter().enumerate() {
            let remove = center().size(px(16.)).flex_none().rounded_full().child(icon("X",12.,c.accent));
            let remove = button(remove, ("meta-unset-term", i*3+group), c,cx,move |s,w,cx| {
                if let Some(form) = &mut s.work.metadata.explorer.form {
                    let terms = form.terms(group);
                    if i < terms.len() { terms.remove(i); }
                    form.entries[group].focus_handle(cx).focus(w,cx);
                }
            });
            let remove = explain(remove, interface::translated!("{} 삭제",value),c);
            chips = chips.child(row().max_w_full().gap(px(5.)).px(px(6.)).min_h(px(24.)).rounded(px(5.)).bg(rgb(c.tint))
                .child(line(value.clone(),12.,560.,c.accent).min_w_0()).child(remove));
        }
        let chips = chips.child(row().min_h(px(24.)).flex_1().min_w(px(96.)).child(field.clone()))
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
        row().flex_none().w_full().child(title).child(div().min_w_0().flex_1().child(chips))
    }

    fn filter_body(&self, form: &Form, cx: &Context<Self>) -> Div {
        let c = self.c;
        let anchor = form.anchor.clone();
        let mut select = row().relative().min_w(px(122.)).px(px(10.)).h(px(interface::row_height(32.)))
            .border_1().border_color(rgb(c.edge)).rounded(px(8.)).gap(px(10.))
            .child(label(api::type_name(form.media),13.,450.,c.ink)).child(grow())
            .child(icon("ChevronDown",14.,c.ink));
        select = select.child(canvas(move |r,_,_|anchor.set(Some(r)), |_,_,_,_|{}).absolute().size_full());
        let select = button(select, "meta-filter-type",c,cx,|s,w,cx| {
            if let Some(f) = &mut s.work.metadata.explorer.form {
                if let Some(i) = f.choice { s.select_filter_type(api::TYPES[i], w, cx); }
                else { f.choice = api::TYPES.iter().position(|&media| media == f.media); }
            }
        });
        let hint = |msg| label(msg,12.,450.,c.muted).whitespace_normal().line_height(px(interface::size(18.)));
        let mut rows = col().flex_none().w_full().p(px(22.))
            .child(row().w_full().flex_wrap().gap(px(13.)).mb(px(16.))
                .child(label("책 유형",13.,600.,c.ink)).child(select).child(hint("책 유형별로 따로 적용합니다.")));
        for (icon_name,title,caption,range) in [
            ("SearchX","검색 결과 제외","제목에 단어가 포함되거나 장르·태그가 일치하는 책은 목록과 자동 매칭에서 숨깁니다.",0..2),
            ("Tags","메타데이터 적용 시 태그 제외","검색 결과는 유지하고, 선택하거나 자동 매칭할 때 해당 장르·태그만 뺍니다.",2..3),
        ] {
            let mut section = col().flex_none().py(px(18.)).w_full().border_t_1().border_color(rgb(c.line))
                .child(row().gap(px(8.)).child(icon(icon_name,17.,c.accent))
                    .child(label(title,15.,650.,c.ink).line_height(px(interface::size(21.)))))
                .child(hint(caption).mt(px(6.)).mb(px(14.)));
            for i in range {
                section = section.child(self.metadata_rule(form,i,cx).when(i==1,|n| n.mt(px(7.))));
            }
            rows = rows.child(section);
        }
        rows.child(hint("Enter 또는 쉼표로 항목을 추가합니다."))
    }

    fn filter_dialog(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.metadata.explorer;
        let action_height = interface::row_height(34.);
        let width = (self.width-32.).clamp(288.,680.);
        let height = (self.height-32.).max(240.);
        let close = button(center().size(px(action_height)).rounded(px(8.)).child(icon("X",17.,c.muted)),
            "close",c,cx,|s,w,cx|s.discovery_back(false,w,cx));
        let header = row().flex_none().w_full().px(px(22.)).py(px(14.)).min_h(px(65.)).border_b_1()
            .border_color(rgb(c.line)).child(label("메타데이터 검색 설정",17.,680.,c.ink)).child(grow()).child(close);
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
                .child(label(title,12.5,560.,color))
        };
        let mut footer = row().flex_none().w_full().flex_wrap().gap(px(8.)).px(px(22.)).py(px(14.))
            .border_t_1().border_color(rgb(c.line));
        if form.confirm {
            let cancel = button(action("아니오","",c.ink,c.card),"meta-cache-no",c,cx,|s,w,cx|s.discovery_back(false,w,cx));
            let yes = button(action("예","Trash2",c.danger,c.card),"meta-cache-yes",c,cx,Self::clear_filter_cache);
            return panel.child(label("검색 결과 캐시를 모두 삭제하시겠습니까?",13.,540.,c.ink).p(px(22.)))
                .child(footer.child(grow()).child(cancel).child(yes));
        }
        let purge = action("검색 캐시 비우기","Trash2",c.danger,c.card);
        let tip = if d.session.is_some() { "모든 책 종류의 검색 캐시를 비우고 현재 검색을 다시 실행합니다. 제외 설정은 유지됩니다." }
            else { "모든 책 종류의 검색 캐시를 비웁니다. 제외 설정은 유지됩니다." };
        if d.saving || self.work.metadata.lookup.pending {
            footer = footer.child(purge.opacity(0.5));
        } else {
            footer = footer.child(explain(button(purge,"meta-purge",c,cx,Self::ask_filter_cache),tip,c));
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
        let scroll = col().w_full().min_h_0().id("metadata-filter-scroll").overflow_y_scroll()
            .track_scroll(&self.keys.scroll).child(self.filter_body(form,cx));
        panel = panel.child(scroll).child(footer);
        panel
    }


    pub(crate) fn metadata_filter_window(&mut self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let panel = self.controls(keyboard::Area::Options, |s| s.filter_dialog(cx));
        let mut window = center().absolute().inset_0().size_full().occlude()
            .child(div().absolute().inset_0().size_full().child(crate::style::backdrop(rgba(0),6.)))
            .child(self.keys.wrap_dialog(panel));
        let Some(form) = &self.work.metadata.explorer.form else { return window; };
        if let Some(i) = form.focused && form.entries[i].focus_handle(cx).is_focused(w)
            && let Some(bounds) = form.fields[i].get() {
            keyboard::reveal(&self.keys.scroll, bounds);
        }
        if let Some(index) = form.choice && let Some(anchor) = form.anchor.get() {
            let mut menu = card(c).w(anchor.size.width.max(px(146.))).bg(rgb(c.card)).rounded(c.round(8.).min(px(16.)))
                .p(px(5.)).shadow(c.floating_shadow()).occlude();
            for (i, media) in api::TYPES.into_iter().enumerate() {
                let selected = media == form.media;
                let title = api::type_name(media);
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
                    .snap_to_window_with_margin(px(9.)).child(menu));
        }
        window
    }
}
