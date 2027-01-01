use super::*;
use gpui::Bounds;
use crate::shell::BarButton;

struct State<'a> {
    s: &'a Session,
    tools: &'a Tools,
    kind: Kind,
    indent_open: bool,
    marks: Vec<Mark>,
}

impl State<'_> {
    fn active(&self, action: Action) -> bool {
        let at = self.tools.selection.start;
        match action {
            Action::Place(i) => {
                let node = &self.s.flow.row(at).node;
                let wrap = node.attr("textWrap");
                let side = ["left", "center", "right", "left", "right"][i];
                if i < 3 { matches!(wrap, "" | "none") && node.attr("align") == side } else { wrap == side }
            }
            Action::Run(cmd) => self.kind == Kind::Text && self.s.command_active(cmd, at, &self.marks),
            Action::Expand(panel) => self.tools.panel == Some(panel),
            _ => false,
        }
    }

    fn enabled(&self, action: Action) -> bool {
        let r = &self.tools.selection;
        let row = self.s.flow.row(r.start);
        match action {
            Action::Run(Command::MergeCells) => !r.is_empty(),
            Action::Run(Command::SplitCell) => {
                let root = &self.s.current().content;
                let Some(depth) = crate::writer::table::parent(root, &row.path) else { return false; };
                row.path.get(..depth + 2).and_then(|p| root.at(p)).is_some_and(|cell|
                    ["rowspan", "colspan"].iter().any(|&key| cell.attrs[key].as_u64().unwrap_or(1) > 1))
            }
            Action::Run(cmd) => self.s.command_enabled(cmd, r, &self.marks),
            Action::Indent => matches!(row.node.kind.as_str(), "paragraph" | "heading"),
            _ => true,
        }
    }
}

fn width(action: Action) -> f32 {
    match action {
        Action::Rule => 9.,
        Action::Indent => interface::size(165.).min(210.),
        _ => 32.,
    }
}

fn dimensions(widths: &[f32], max: f32, menu: bool, indent: bool) -> (f32, f32) {
    let mut used = 0.;
    let mut rows = 1;
    let mut longest: f32 = 0.;
    for &w in widths {
        let next = if used == 0. { w } else { used + 2. + w };
        if used > 0. && next > max - 16. {
            used = w;
            rows += 1;
        } else { used = next; }
        longest = longest.max(used);
    }
    let extra = if menu { 18. + interface::row_height(32.) * 4. } else { 0. };
    let field = if indent { 2. } else { 0. };
    (if rows > 1 { max } else { (longest + 16.).min(max) }, 14. + rows as f32 * 34. + extra + field)
}

impl Desk {
    fn chapter_action(&self, state: &State, item: Item, i: usize, submenu: bool, cx: &Context<Self>) -> Div {
        let Item(action, glyph, caption) = item;
        let caption = editor_label(caption);
        let c = self.c;
        if action == Action::Rule { return rule(c.line, 20.).mx(px(4.)); }
        let active = state.active(action);
        let hover = self.bar_hover.amount(BarButton::ToolAction("chapter-context", i));
        let ink = if active { c.accent } else { mix(c.ink, c.accent, hover) };
        let kind = state.kind;
        let mut node = row().rounded(px(4.)).flex_none().justify_center().gap(px(6.))
            .when(submenu, |n| n.w_full().justify_start().px(px(8.)).h(px(interface::row_height(32.))))
            .when(!submenu, |n| n.h(px(32.)).w(px(width(action))))
            .when(active || hover > 0., |n| n.bg(rgb(if active { c.tint } else { mix(c.card, c.tint, hover) })));
        if action == Action::Indent {
            let name = self.writer_selected(Choice::First, cx).map(|i| self.writer_label(Choice::First, i))
                .unwrap_or_else(|| interface::tr("첫 줄: 여러 설정").to_owned());
            node = node.h(px(34.)).pl(px(11.)).pr(px(11.)).gap(px(6.)).rounded(px(7.)).border_1().border_color(rgb(c.edge)).bg(rgb(c.card))
                .when(state.indent_open, |n| n.shadow(style::choice_ring(c, false, true)))
                .child(Lettering::workspace(13., 400., ink).ellipsis(name, 32.).flex_1()).child(icon("ChevronDown", 12., c.muted));
        } else if glyph == "ToolAlt" {
            node = node.child(center().border_1().border_color(rgb(ink)).rounded(px(2.)).w(px(20.)).h(px(14.))
                .child(label("ALT", 9., 680., ink)));
        } else {
            node = node.relative().child(icon(glyph, 14., ink));
            if matches!(action, Action::Run(Command::ImageEdit | Command::DeleteColumn | Command::DeleteRow)) {
                let badge = if action == Action::Run(Command::ImageEdit) { "ToolPen" } else { "ToolMinus" };
                node = node.child(center().absolute().left(px(16.)).top(px(16.)).size(px(10.))
                    .rounded(px(3.)).bg(rgb(c.card)).child(icon(badge, 8., ink)));
            }
            if let Action::Run(cmd @ (Command::Color | Command::TextBackground)) = action {
                let key = if cmd == Command::Color { "color" } else { "backgroundColor" };
                let value = typography::attr(&state.marks, key);
                let base = if state.s.flow.row(state.tools.selection.start).node.kind == "heading" { "accent" } else { "color" };
                let swatch = if cmd == Command::Color && value.is_empty() {
                    state.s.project().style[base].as_str().unwrap_or("")
                } else { &value };
                if let Ok(color) = u32::from_str_radix(swatch.trim_start_matches('#'), 16) {
                    node = node.child(div().absolute().bottom(px(3.)).left(px(8.)).w(px(16.)).h(px(3.)).bg(rgb(color)));
                }
            }
        }
        if submenu { node = node.child(line(caption, 12., 470., ink).flex_1().min_w_0()); }
        if !state.enabled(action) { return node.opacity(0.38); }
        let handle = state.tools.add();
        let id = if action == Action::Indent { "chapter-indent".into() } else { ("chapter-context", i).into() };
        let control = keyboard::click_with_focus(node, id, Some(handle), cx, move |s, w, cx|
            s.context_action(kind, action, w, cx));
        let control = self.bar_button(control, BarButton::ToolAction("chapter-context", i), cx);
        let control = if action == Action::Indent {
            self.tool_select_input(control, Menu::ToolChoice(ToolChoice::Writer(Choice::First)), cx)
        } else { control };
        keyboard::checked(active);
        let title = match action {
            Action::Indent => interface::tr(rack::INDENT_HINT).to_owned(),
            Action::Run(cmd) => shortcuts::hint(cmd, caption),
            _ => interface::tr(caption).to_owned(),
        };
        div().flex_none().when(submenu, |n| n.w_full()).child(style::explain(control, title, c))
    }

    fn chapter_trigger(&self, editor: &Manuscript, tools: &Tools, anchor: Bounds<Pixels>, cx: &Context<Self>) -> Div {
        let c = self.c;
        let stage = editor.tool_stage();
        let top = (anchor.top() - stage.top()).min(stage.size.height - px(38.)).max(px(8.));
        let open = tools.panel.is_some();
        let size = 22. * interface::scale();
        let node = center().items_start().w(px(28.)).h(px(interface::size(24.).max(28.)))
            .bg(rgb(if open { 0x3a5745 } else { c.card }))
            .text_color(rgb(if open { 0xedf6f0 } else { c.ink })).text_size(px(size))
            .border_1().border_color(rgb(c.edge)).rounded(px(5.)).shadow(shadow(0x00000022, 2., 8.))
            .child(div().flex_none().line_height(px((size * 1.45).round())).child("+")).occlude();
        let control = keyboard::click_with_focus(node, "chapter-quick-insert".into(), Some(tools.add()), cx, |d, w, cx|
            d.open_chapter_panel(Panel::Block, w, cx))
            .hover(|n| n.bg(rgb(0x3a5745)).text_color(rgb(0xedf6f0)));
        div().absolute().top(top).left(editor.tool_gutter().max(px(8.)))
            .child(style::title_hint(control, "문단 도구·빠른 삽입", c))
    }

    pub(in crate::work::tools::writer) fn chapter_tools(&self, s: &Session, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let t = self.studio();
        let tools = &t.inline.tools;
        tools.count.set(0);
        tools.submenu.set(0);
        if !tools.visible { return None; }
        let kind = tools.kind?;
        let editor = t.body.read(cx);
        let stage = editor.tool_stage();
        let object = matches!(kind, Kind::Image | Kind::Media | Kind::Audio | Kind::Table | Kind::Divider);
        let anchor = editor.tool_anchor(object)?;
        let max = f32::from(stage.size.width) - 16.;
        if max < 48. || surface::place(stage, anchor, 1., 1.).is_none() { return None; }
        let mut layer = div().absolute().top_0().left_0().size_full();
        if kind == Kind::Block {
            layer = layer.child(self.chapter_trigger(editor, tools, anchor, cx));
            if tools.panel != Some(Panel::Block) { return Some(layer); }
        }
        let items = match kind {
            Kind::Block => actions::BLOCK, Kind::Text => actions::TEXT, Kind::Note => actions::FOOTNOTE,
            Kind::Link => actions::LINK, Kind::Range => actions::RANGE, Kind::Image => actions::IMAGE,
            Kind::Audio => actions::AUDIO, Kind::Media => actions::MEDIA, Kind::Table => actions::TABLE,
            Kind::Divider => actions::DIVIDER,
        };
        let sub = match tools.panel { Some(Panel::Rows) => actions::ROWS, Some(Panel::Cols) => actions::COLS, _ => &[] };
        let c = self.c;
        let at = tools.selection.start;
        let indent_open = self.menu.tool_select() && self.keys.chapter_indent_open() && w.last_input_was_keyboard();
        let state = State { s, tools, kind, indent_open, marks: s.marks(at) };
        let mut bar = row().w_full().flex_none().flex_wrap().gap(px(2.));
        let mut widths = Vec::with_capacity(items.len() + 1);
        if matches!(kind, Kind::Link | Kind::Note) {
            let w = tools.width.min((max - 102.).max(24.));
            widths.push(w + 16.);
            let text = line(tools.preview.clone(), 11., 450., c.ink).w(px(w)).mx(px(8.)).flex_none();
            if kind == Kind::Link && s.flow.marked(at, "link").is_some_and(|(m, _)|
                m.attrs["href"].as_str().is_some_and(|url| url.starts_with("epub:"))) {
                bar = bar.child(text.id("chapter-jump").cursor_pointer().hover(move |n| n.text_color(rgb(c.accent)))
                    .on_click(cx.listener(|s, _, w, cx| s.follow_link(w, cx))));
            } else { bar = bar.child(text); }
        }
        for (i, &item) in items.iter().enumerate() {
            widths.push(width(item.0));
            bar = bar.child(self.chapter_action(&state, item, i, false, cx));
        }
        if kind == Kind::Block && s.flow.element(&s.current().content, at)
            .and_then(|p| s.current().content.at(&p)).is_some_and(|n| n.kind == "columns") {
            widths.push(32.);
            let unwrap = Item(Action::Unwrap, "ToolTableColumns", "단 해제");
            bar = bar.child(self.chapter_action(&state, unwrap, items.len(), false, cx));
        }
        let (width, height) = dimensions(&widths, max, !sub.is_empty(), matches!(kind, Kind::Text | Kind::Block));
        let mut rect = surface::place(stage, anchor, width, height)?;
        rect.origin -= stage.origin;
        let mut content = col().id("chapter-action-list").size_full()
            .when(rect.size.height < px(height), |n| n.overflow_y_scroll()).child(bar);
        if !sub.is_empty() {
            tools.submenu.set(tools.count.get());
            let menu = col().w_full().flex_none().mt(px(5.)).p(px(6.)).border_t_1().border_color(rgb(c.line))
                .children(sub.iter().enumerate().map(|(i, &item)| self.chapter_action(&state, item, 32 + i, true, cx)));
            content = content.child(menu);
        }
        Some(layer.child(surface::shell(c, rect).child(crate::style::scroll::Area(content))))
    }
}
