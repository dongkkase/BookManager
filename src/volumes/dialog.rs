use crate::*;

pub(super) fn title() -> &'static str {
    // The English action in the sidebar includes “Check”, the dialog title does not.
    ["누락 권수 확인", "Missing Volumes", "抜け巻確認"][interface::current()]
}

fn marker(open: bool, line: f32, color: u32) -> impl IntoElement {
    let side = interface::size(12.) * 0.66;
    canvas(|_, _, _| (), move |bounds, _, w, _| {
        let mut shape = PathBuilder::fill();
        let vertices = if open { [(0., 0.1), (1., 0.1), (0.5, 1.)] } else { [(0., 0.), (0.87, 0.5), (0., 1.)] };
        let [a, b, d] = vertices.map(|(x, y)| bounds.origin + point(px(side * x), px(side * y)));
        shape.move_to(a);
        shape.line_to(b);
        shape.line_to(d);
        shape.close();
        if let Ok(path) = shape.build() { w.paint_path(path, rgb(color)); }
    }).absolute().left_0().top(px((line - side) * 0.5)).size(px(side))
}

impl Desk {
    pub(crate) fn missing_dialog(&self, w: &Window, cx: &Context<Self>) -> Div {
        let Some(gaps) = &self.lib.gaps else { return div(); };
        let c = self.c;
        let scroll = &self.keys.scroll;
        let metrics = |s: &ScrollHandle| (s.bounds().size.height, s.max_offset().y, s.offset().y);
        let measured = metrics(scroll);
        let gutter = if measured.1 > px(0.) { 10. } else { 0. };
        let width = 552_f32.min(self.width - 40.);
        let inner = width - 34.;
        let intro = Lettering::workspace(12., 400., c.ink);
        let text = interface::tr("다음 시리즈들에 누락된 권/화가 발견되었습니다:");
        let description = intro.normal_lines(text, px(inner), None, w);
        let step = leading(intro.size, 1.5);
        let header = 29. + leading(interface::size(17.), 1.5).max(28.);
        let available = self.height - 40. - header - 44. - step * description.len() as f32;
        let mut rows = col().w_full().py(px(3.)).flex_none();
        let mut edge = 0.;
        // The title, two gaps and the Move button occupy fixed grid tracks.
        let values_width = (inner - 2. - 16. - 150. - 32. - 44. - gutter).max(1.);
        let series = Lettering::workspace(12., 400., c.gold);
        let location = Lettering::workspace(11., 450., c.muted);
        let jump = Lettering::workspace(11., 400., c.button);
        let button_text = jump.shape(interface::tr("이동"), w);
        let button_height = interface::size(24.);
        let caption_height = step + 3. + leading(location.size, 1.5);
        for &id in &self.volumes.results {
            let Some(gap) = gaps.get(&id) else { continue; };
            let Some(path) = self.lib.path(id) else { continue; };
            let Some(folder) = path.parent().map(PathBuf::from) else { continue; };
            let path = folder.display().to_string();
            let caption = col().id(("gap-series", id)).w(px(150.)).flex_none().gap(px(3.))
                .child(series.ellipsis(gap.title.clone(), step).w_full())
                .child(location.ellipsis(path.clone(), leading(location.size, 1.5)).w_full());
            let (values, height) = self.missing_numbers(id, &gap.missing, values_width, w, cx);
            let height = snapped_height(&mut edge, 11. + height.max(caption_height).max(button_height), w.scale_factor());
            let jump_to = center().w(px(44.)).flex_none().h(px(button_height)).bg(rgb(c.accent))
                .rounded(px(4.)).child(shaped_caption(button_text.clone(), leading(jump.size, 1.25)));
            rows = rows.child(row().w_full().h(px(height)).flex_none().px(px(8.)).gap(px(16.))
                .border_b_1().border_color(rgb(c.line))
                .child(title_hint(caption, path, c)).child(values)
                .child(click(jump_to, ("gap-folder", id), cx, move |s, w, cx| {
                    s.menu = Menu::None;
                    s.browse_here(folder.clone(), w, cx);
                })));
        }
        let check = scroll.clone();
        let entity = cx.entity_id();
        let list = col().id("volume-results").w_full().max_h(px(available.clamp(60., 390.) - 2.))
            .track_scroll(scroll).overflow_y_scroll().on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
            .child(rows);
        let results = div().relative().w_full().pr(px(gutter))
            .bg(rgb(c.panel)).border_1().border_color(rgb(c.line)).rounded(px(4.))
            .on_children_prepainted(move |_, w, _| {
                if measured != metrics(&check) { w.on_next_frame(move |_, cx| cx.notify(entity)); }
            })
            .child(list).child(self.scroll_thumb(scroll, measured.0.into(), 77, cx));
        self.folder_card(title(), width, cx)
            .child(col().w_full().flex_none().p(px(16.)).gap(px(10.))
                .child(shaped_paragraph(description, inner, step)).child(results))
    }

    fn missing_numbers(&self, id: usize, missing: &[u32], width: f32, w: &Window, cx: &Context<Self>) -> (Div, f32) {
        let face = Lettering::workspace(12., 400., self.c.danger);
        let step = leading(face.size, 1.5);
        let numbers = |values: &[u32]| values.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
        let mut values = col().flex_1().min_w_0();
        if missing.len() <= 8 {
            let text = interface::translated!("누락: {}", numbers(missing));
            let lines = face.normal_lines(&text, px(width), None, w);
            let height = step * lines.len() as f32;
            return (values.child(shaped_paragraph(lines, width, step)), height);
        }
        let mut preview = numbers(&missing[..8]);
        preview.push(' ');
        preview.push_str(&interface::translated!("... (총 {}권)", number(missing.len())));
        let text = interface::translated!("누락: {}", preview);
        let expanded = self.volumes.expanded.contains(&id);
        let lines = face.path_lines(&text, px(width), px(face.size * 1.06), w);
        let mut height = step * lines.len() as f32;
        let summary = shaped_paragraph(lines, width, step).relative().child(marker(expanded, step, self.c.danger));
        values = values.child(click(summary, ("gap-expand", id), cx, move |s, _, _| {
            if !s.volumes.expanded.remove(&id) { s.volumes.expanded.insert(id); }
        }));
        if expanded {
            let lines = Lettering::workspace(12., 400., self.c.ink).normal_lines(&numbers(missing), px(width), None, w);
            height += 6. + step * lines.len() as f32;
            values = values.child(shaped_paragraph(lines, width, step).mt(px(6.)));
        }
        (values, height)
    }
}
