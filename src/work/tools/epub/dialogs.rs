use super::*;

impl Desk {
    pub(in crate::work) fn compact_report(&self)->Option<crate::work::results::Report>{
        use crate::work::results::{LogEntry,Outcome,Report};
        let t=&self.work.tools.epub;
        let entries=t.logs.iter().map(|item|{
            let kind=if !item.good{Outcome::Error}else if item.unchanged{Outcome::Skipped}else{Outcome::Saved};
            let mut lines = vec![item.path.display().to_string()];
            if let Some(path) = &item.backup { lines.push(format!("{}: {}", interface::tr("백업 위치"), path.display())); }
            lines.push(item.summary.clone());
            lines.extend(item.detail.iter().cloned());
            let note = lines.join("\n");
            LogEntry::new(&item.path,kind,note)
        }).collect();
        let mut report=Report::new("EPUB 최적화 결과",entries);
        report.cancelled=t.stopped;
        report.summary=t.message.clone();
        Some(report)
    }
}

impl Desk {
    pub(in crate::work) fn compact_overview_height(&self) -> f32 {
        let logs = &self.work.tools.epub.logs;
        let chart = if logs.iter().any(|log| log.sizes.is_some_and(|(before, _)| before > 0)) {
            summary::chart_height(self.height <= 760.) + 8.
        } else { 0. };
        chart + logs.len() as f32 * interface::row_height(59.) + 1.
    }

    pub(in crate::work) fn compact_overview(&self, size: f32, scroll: &UniformListScrollHandle, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.epub;
        let c = self.c;
        let (before, after) = t.logs.iter().filter_map(|log| log.sizes)
            .fold((0, 0), |(x, y), (b, a)| (x + b, y + a));
        let mut area = col().w_full().h(px(size)).flex_none().gap(px(8.)).overflow_hidden();
        if before > 0 {
            area = area.child(summary::comparison(before, after, after, false, c).px(px(16.)).flex_none()
                .h(px(summary::chart_height(self.height <= 760.))).rounded(px(8.)));
        }
        let entries = uniform_list("compact-outcomes", t.logs.len(), cx.processor(|s, range: std::ops::Range<usize>, _, cx| {
            range.filter_map(|i| s.compact_outcome(i, cx)).collect::<Vec<_>>()
        })).track_scroll(scroll).size_full().on_scroll(cx.listener(|_, _, _, cx| cx.notify()));
        let handle = scroll.0.borrow().base_handle.clone();
        let box_ = div().w_full().relative().min_h_0().flex_1().border_b_1().border_color(rgb(c.line)).child(entries)
            .child(self.scroll_thumb(&handle, f32::from(handle.bounds().size.height), 46, cx));
        area.child(box_)
    }

    fn compact_outcome(&self, i: usize, _: &Context<Self>) -> Option<Div> {
        let c = self.c;
        let t = &self.work.tools.epub;
        let log = t.logs.get(i)?;
        let (status, color) = if log.cancelled { ("중단됨", c.gold) } else if !log.good { ("실패", c.danger) }
            else if log.unchanged { ("절감 효과 없음", c.muted) } else { ("저장됨", c.good) };
        let art = center().w(px(30.)).flex_none().h(px(42.)).bg(rgb(c.panel)).rounded(px(4.)).overflow_hidden()
            .border_1().border_color(rgb(c.line));
        let art = if t.books.get(log.book).is_some_and(|b| b.path == log.path)
            && let Some(Some(pic)) = t.covers.pictures.get(&log.book) {
            art.child(img(pic.clone()).object_fit(ObjectFit::Cover).size_full())
        } else { art.child(icon("BookOpen", 15., c.muted)) };
        let title = intake::filename(&log.path);
        let path = if let Some(path) = &log.backup { format!("{} · {}", interface::tr("백업 위치"), path.display()) }
            else { log.path.display().to_string() };
        let detail = col().flex_1().min_w_0().gap(px(2.)).child(line(title, 13., interface::list_weight(630.), c.ink))
            .child(line(path.clone(), 11., 420., c.muted)).id(("compact-outcome", i));
        let mut row = row().w_full().h(px(interface::row_height(59.))).gap(px(10.)).px(px(8.)).border_t_1().border_color(rgb(c.line))
            .child(art).child(explain(detail, path, c));
        if let Some((before, after)) = log.sizes {
            row = row.child(line(bytes(before), 13., 510., c.ink)).child(icon("ArrowRight", 14., c.muted))
                .child(line(bytes(after), 13., 510., c.ink));
        }
        Some(row.child(line(epub_label(status), 11., interface::list_weight(600.), color).rounded(px(5.)).bg(rgb(mix(c.card, color, 0.11))).px(px(7.)).py(px(4.))))
    }
}
