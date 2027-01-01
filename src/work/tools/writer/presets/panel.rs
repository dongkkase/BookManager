use super::*;
use super::super::rack::menus::PARAGRAPHS;

mod bar;
mod format;

fn field(input: &Entity<TextInput>, c: Colors, w: &Window, cx: &App) -> Div {
    let frame = row().w_full().min_w_0().flex_none().h(px(interface::row_height(38.))).px(px(11.))
        .bg(rgb(c.card)).rounded(px(7.)).border_1().border_color(rgb(c.edge))
        .when(input.focus_handle(cx).is_focused(w), |n| n.shadow(crate::style::choice_ring(c, false, true)));
    TextInput::padded(input, frame)
}

fn caption(name: &'static str, c: Colors) -> Div {
    label(name, 11., 400., c.muted).line_height(px(interface::size(17.))).w_full().whitespace_normal()
}

fn named(title: impl IntoElement, control: Div) -> Div {
    col().flex_1().min_w_0().gap(px(7.)).child(title).child(control)
}

fn named_field(name: &'static str, input: &Entity<TextInput>, c: Colors, w: &Window, cx: &App) -> Div {
    named(TextInput::label(input, caption(name, c), cx), field(input, c, w, cx))
}

pub(super) fn hint(text: impl interface::Caption, color: u32) -> Div {
    label(text, 11., 400., color).line_height(px(interface::size(18.7))).min_w_0().whitespace_normal()
}

pub(super) fn action(title: &'static str, glyph: Option<&'static str>, c: Colors, primary: bool, danger: bool) -> Div {
    let ink = if primary { c.button } else if danger { c.danger } else { c.ink };
    center().min_h(px(dialog_action_height())).px(px(13.)).py(px(6.)).gap(px(7.)).flex_none()
        .rounded(px(9.)).border_1().border_color(rgb(if primary { c.accent } else { c.line }))
        .when(primary, |n| n.bg(rgb(c.accent))).children(glyph.map(|g| icon(g, 14., ink)))
        .child(label(title, 13., if primary { 650. } else { 400. }, ink))
}

impl Desk {
    fn preset_sidebar(&self, w: &Window, cx: &Context<Self>) -> Div {
        let t = self.studio();
        let m = &t.presets;
        let c = self.c;
        let template = m.body_mode();
        let mut side = col().w(px(210.)).h_full().flex_none().pr(px(16.)).py(px(7.)).gap(px(8.))
            .border_r_1().border_color(rgb(c.line));
        let control = |name: &'static str, glyph: Option<&'static str>, id: &'static str, action, enabled| {
            let item = row().gap(px(7.)).w_full().min_h(px(interface::row_height(32.))).px(px(11.)).py(px(4.))
                .when(!template, |n| n.justify_center()).border_1().border_color(rgb(c.line)).rounded(px(7.))
                .children(glyph.map(|g| icon(g, 13., c.ink)))
                .child(label(name, 12., 400., c.ink).min_w_0().whitespace_normal());
            let block = div().w_full().flex_none();
            if enabled && m.confirm.is_none() {
                block.child(button(item, id, c, cx, move |s, w, cx| s.preset_request(action, w, cx)))
            } else { block.child(item.opacity(0.42)) }
        };
        if template {
            side = side.child(control("새 사용자 템플릿", Some("ToolObjectGroup"), "preset-new", Action::Show(Choice::Fresh), true))
                .child(control("선택한 본문으로 등록", None, "preset-capture", Action::Capture(true), !t.body.read(cx).range().is_empty()))
                .child(control("현재 장으로 등록", None, "preset-chapter", Action::Capture(false), true));
        }
        side = side.child(field(&m.query, c, w, cx));
        side = if template { side.child(self.writer_option(0, true, cx)) }
            else { side.child(control("새 문단 형식", Some("Plus"), "preset-new", Action::Show(Choice::Fresh), true)) };
        let mut list = col().id("preset-list").size_full().gap(px(5.)).pr(px(10.)).overflow_y_scroll();
        let mut found = false;
        let term = m.query.read(cx).content.trim().to_lowercase();
        let mut i = 0usize;
        let mut add = |pick: Choice, title: &str, detail: &str, kind: &'static str| {
            let key = i;
            i += 1;
            if !term.is_empty() && !format!("{title} {detail}").to_lowercase().contains(&term) { return None; }
            found = true;
            let active = pick == m.pick;
            let tile = col().w_full().flex_none().p(px(10.)).gap(px(5.)).rounded(px(5.)).border_1()
                .border_color(if active { rgb(c.edge) } else { rgba(0) }).when(active, |n| n.bg(rgb(c.tint)))
                .child(label(title.to_owned(), 13., 400., c.ink).w_full().whitespace_normal())
                .child(label(editor_label(kind), 10., 400., c.muted).line_height(px(interface::size(15.))));
            Some(click(tile, ("preset-pick", key), cx, move |s, w, cx| s.preset_request(Action::Show(pick), w, cx))
                .hover(move |n| n.border_color(rgb(c.edge)).bg(rgb(c.tint))).active(move |n| n.bg(rgb(c.hover))))
        };
        if template {
            if m.filter != 2 {
                for (i, item) in m.builtins.iter().enumerate() {
                    list = list.children(add(Choice::BuiltIn(i), item.name(), item.description(), "기본 제공"));
                }
            }
            if m.filter != 1 && let Some(lib) = &m.templates {
                for (i, item) in lib.records.iter().enumerate() {
                    list = list.children(add(Choice::User(i), item.name(), item.description(), "내 템플릿"));
                }
            }
        } else if let Some(lib) = &m.formats {
            for (i, item) in lib.records.iter().enumerate() {
                let base = item.0["base"].as_str().unwrap_or("").strip_prefix("heading").and_then(|s| s.parse::<usize>().ok())
                    .filter(|&n| n <= 6).unwrap_or_default();
                list = list.children(add(Choice::User(i), item.name(), item.description(), PARAGRAPHS[base].1));
            }
        }
        if !found && (template || m.formats.as_ref().is_none_or(|l| l.records.is_empty())) {
            let text = if template { "해당하는 템플릿이 없습니다." } else { "저장한 문단 형식이 없습니다." };
            list = list.child(hint(text, c.muted).w_full().pt(px(12.)));
        }
        side.child(self.scroll_region(list, &self.keys.inner, 57, cx).max_h(px(if template { 360. } else { 325. })))
            .child(control(editor_label("목록 새로고침"), None, "preset-reload", Action::Reload, true))
    }

    fn template_detail(&self, w: &Window, cx: &Context<Self>) -> Div {
        let m = &self.studio().presets;
        let c = self.c;
        let fields = row().w_full().items_start().gap(px(10.)).flex_none()
            .child(named_field("템플릿 이름", &m.name, c, w, cx))
            .child(named_field("설명", &m.description, c, w, cx));
        let active = m.body.focus_handle(cx).is_focused(w);
        let pane = col().w_full().flex_1().min_h(px(160.)).overflow_hidden()
            .bg(rgb(c.card)).border_1().border_color(rgb(if active { c.accent } else { c.line })).rounded(px(5.))
            .when(!m.locked(), |n| n.child(self.template_controls(cx)))
            .child(div().w_full().flex_1().min_h_0().bg(rgb(0xffffff)).text_color(rgb(0x282923)).child(m.body.clone()));
        let note = if m.locked() { "기본 템플릿은 복제하여 수정할 수 있습니다. 안내 문구는 삽입 후 책에 맞게 바꾸세요." }
            else { "이름·설명·본문을 편집한 뒤 저장하세요. 수정한 템플릿은 다음 삽입부터 적용됩니다." };
        let mut message = interface::tr(note).to_owned();
        if m.dirty(cx) { message.push_str(" · "); message.push_str(interface::tr("저장되지 않은 변경")); }
        col().w_full().h_full().gap(px(10.)).child(fields).child(pane).child(hint(message, c.muted).w_full().flex_none())
    }

    pub(in crate::work::tools::writer) fn preset_panel(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let m = &self.studio().presets;
        let template = m.body_mode();
        let text = if template { "자주 쓰는 전자책 구성을 커서 위치에 삽입하세요. 내 템플릿은 이 컴퓨터에 저장되어 다른 책에서도 사용할 수 있습니다." }
            else { "이 컴퓨터에 문단 형식을 저장해 다른 책에서도 사용합니다. 수정한 형식을 본문에 반영하려면 다시 적용하세요." };
        let pad = self.writer_insets().0;
        let inner = if template { self.template_detail(w, cx) } else { self.format_options(w, cx) };
        let detail = col().id("preset-details").size_full().py(px(7.)).px(px(7.)).pr(px(17.)).overflow_y_scroll()
            .child(inner.flex_none());
        col().w_full().py(px(pad)).pl(px(pad)).pr(px((pad - 10.).max(6.))).gap(px(12.))
            .min_h(px(if template { 411. } else { 238. }))
            .child(hint(text, c.muted).flex_none().w_full())
            .child(row().w_full().flex_1().min_h_0().gap(px(11.)).items_start()
                .child(self.preset_sidebar(w, cx)).child(self.scroll_region(detail, &m.details, 86, cx).h_full()))
    }
}
