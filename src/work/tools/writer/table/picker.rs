use super::*;
use crate::work::panel::archive_check;

const LIMITS: [usize; 2] = [30, 20];

impl Matrix {
    fn size(&self, cx: &App) -> [usize; 2] {
        std::array::from_fn(|i| self.num(i, cx).unwrap_or_default())
    }

    fn tile(&self, cx: &App) -> [usize; 2] { self.size(cx).map(|n| n.clamp(1, 8)) }

    fn valid(&self, cx: &App) -> bool {
        self.size(cx).into_iter().zip(LIMITS).all(|(n, limit)| (1..=limit).contains(&n))
    }

    pub(super) fn step(&self, i: usize, up: bool, w: &mut Window, cx: &mut Context<Desk>) {
        let limit = self.layout.as_ref().map_or(LIMITS[i % 2], |table| [table.grid.rows, table.grid.columns][i % 2]);
        let n = self.num(i, cx).unwrap_or_default().saturating_add_signed(if up { 1 } else { -1 }).clamp(1, limit);
        let input = &self.fields[i];
        input.update(cx, |f, cx| f.set_step(&n.to_string(), w, cx));
        input.focus_handle(cx).focus(w, cx);
    }
}

impl Desk {
    pub(in crate::work::tools::writer) fn focus_table_grid(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let m = &mut self.studio_mut().matrix;
        if !m.grid.is_focused(w) { return; }
        m.hover = None;
        let [rows, cols] = m.tile(cx);
        m.fill(&[rows.to_string(), cols.to_string()], w, cx);
    }

    pub(super) fn table_picker_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let k = &e.keystroke;
        let m = &mut self.studio_mut().matrix;
        let index = m.fields[..2].iter().position(|f| f.focus_handle(cx).is_focused(w));
        if m.grid.is_focused(w) && matches!(k.key.as_str(), "up" | "down" | "left" | "right") {
            let [r, c] = m.tile(cx);
            let (rows, cols) = match k.key.as_str() {
                "up" => ((r - 1).max(1), c), "down" => ((r + 1).min(8), c),
                "left" => (r, (c - 1).max(1)), _ => (r, (c + 1).min(8)),
            };
            m.hover = None;
            m.fill(&[rows.to_string(), cols.to_string()], w, cx);
            cx.on_next_frame(w, move |s, w, cx| {
                if s.menu == Menu::Writer && s.studio().dialog == Dialog::Table(false) && s.studio().matrix.grid.is_focused(w) {
                    s.focus_popup_option(("table-grid", rows * 10 + cols), w, cx);
                }
            });
        } else if let Some(i) = index && matches!(k.key.as_str(), "up" | "down") {
            m.step(i, k.key == "up", w, cx);
        } else if k.key == "enter" && !e.is_held {
            if m.valid(cx) { self.add_table(None, w, cx); }
        } else { return false; }
        cx.stop_propagation();
        cx.notify();
        true
    }

    pub(in crate::work::tools::writer) fn table_picker(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let m = &self.studio().matrix;
        let active = m.tile(cx);
        let highlight = m.hover.map(|(r, c)| [r, c]).unwrap_or_else(|| m.size(cx));
        let mut grid = col().flex_none().gap(px(4.));
        for r in 1..=8 {
            let mut cells = row().flex_none().gap(px(4.));
            for col in 1..=8 {
                let on = r <= highlight[0] && col <= highlight[1];
                let tile = div().w(px(27.)).h(px(interface::size(24.).max(27.))).flex_none().rounded(px(3.)).border_1()
                    .border_color(rgb(if on { c.tint } else { c.edge })).bg(rgb(if on { c.accent } else { c.panel }));
                let id: ElementId = ("table-grid", r * 10 + col).into();
                let tile = if active == [r, col] {
                    keyboard::click_with_focus(tile, id, Some(&m.grid), cx, move |d, w, cx| d.add_table(Some((r, col)), w, cx))
                } else {
                    tile.id(id).cursor_pointer().on_click(cx.listener(move |d, _, w, cx| {
                        d.add_table(Some((r, col)), w, cx);
                        cx.stop_propagation();
                    }))
                };
                cells = cells.child(tile.on_hover(cx.listener(move |s, hover, _, cx| {
                    let m = &mut s.studio_mut().matrix;
                    if *hover { m.hover = Some((r, col)); } else if m.hover == Some((r, col)) { m.hover = None; }
                    cx.notify();
                })));
            }
            grid = grid.child(cells);
        }
        col().w_full().p(px(self.writer_insets().0)).gap(px(20.))
            .child(label("격자에서 크기를 고르거나 아래에 행·열 수를 입력하세요. 방향키로 이동하고 Enter로 삽입합니다.", 11., 460., c.muted)
                .w_full().whitespace_normal().text_size(px(interface::size(11.) - interface::size(13.) * 0.018))
                .line_height(px(interface::size(11.) * 1.7)))
            .child(center().w_full().flex_none().child(grid))
    }
}

impl Desk {
    pub(super) fn table_number(&self, i: usize, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let field = &self.studio().matrix.fields[i];
        let active = field.focus_handle(cx).is_focused(w);
        let spin = self.number_stepper(field, crate::style::leading(interface::size(13.), 1.4), active, cx, move |s, up, w, cx| {
            s.studio().matrix.step(i, up, w, cx);
            true
        });
        let (_, _, height) = self.writer_insets();
        let input = row().flex_1().min_w_0().h(px(height.max(interface::size(13.) * 1.4 + 2.)))
            .px(px(11.)).rounded(px(7.)).bg(rgb(c.card)).border_1().border_color(rgb(c.edge))
            .when(active, |n| n.shadow(crate::style::choice_ring(c, false, true)))
            .child(field.clone()).child(spin).id(("table-field", i)).group("number-input");
        let title = if self.studio().matrix.layout.is_some() { ["시작 행", "시작 열", "끝 행", "끝 열"][i] } else { ["행", "열"][i] };
        let caption = TextInput::label(field, label(editor_label(title), 12., 480., c.ink), cx);
        row().flex_1().min_w_0().gap(px(12.)).child(caption).child(input)
    }

    pub(in crate::work::tools::writer) fn table_picker_footer(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let m = &self.studio().matrix;
        let pad = self.writer_insets().0;
        let [r, cols] = m.size(cx);
        let check = row().gap(px(7.)).rounded(px(4.)).child(archive_check(usize::from(m.header), 1, c))
            .child(label("첫 행을 머리글로 사용", 11., 470., c.ink).text_size(px(interface::size(11.) - interface::size(13.) * 0.028)));
        let header = button(check, "table-header", c, cx, |s, _, _| s.studio_mut().matrix.header = !s.studio().matrix.header);
        keyboard::checked(m.header);
        let text = format!("{} · {r} × {cols}", interface::tr("표 삽입"));
        let submit = center().h(px(dialog_action_height())).px(px(13.)).rounded(px(9.)).bg(rgb(c.accent))
            .child(line(text, 13., interface::list_weight(650.), c.button).text_size(px(interface::size(13.) * 0.982)));
        let submit = if m.valid(cx) {
            click(submit, "insert-matrix", cx, |d, w, cx| d.add_table(None, w, cx))
                .hover(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.12)))).active(|n| n.opacity(0.83)).into_any_element()
        } else { submit.opacity(0.42).into_any_element() };
        col().w_full().flex_none().px(px(pad)).py(px(if pad == 22. { 14. } else { 10. }))
            .border_t_1().border_color(rgb(c.line)).gap(px(10.))
            .child(row().w_full().gap(px(12.)).child(self.table_number(0, w, cx)).child(self.table_number(1, w, cx)))
            .child(row().w_full().flex_wrap().justify_between().gap_x(px(5.)).gap_y(px(10.)).child(header).child(submit))
    }
}
