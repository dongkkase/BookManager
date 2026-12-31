use super::*;
use std::{rc::Rc, sync::Weak};

struct Entry {
    range: Range<usize>,
    icon: &'static str,
    title: &'static str,
}

pub(super) struct Index {
    root: Weak<Node>,
    entries: Rc<Vec<Entry>>,
}

impl Index {
    fn build(root: &Arc<Node>, flow: &Flow) -> Self {
        let mut links = Vec::new();
        for (i, r) in flow.rows.iter().enumerate() {
            // A table or a column spans more than one editable row. Link its first row once.
            for depth in 1..r.path.len() {
                let path = &r.path[..depth];
                if i > 0 && flow.rows[i - 1].path.starts_with(path) { continue; }
                let Some(parent) = root.at(path) else { continue; };
                let (icon, title) = match parent.kind.as_str() {
                    "table" => ("ToolTableCells", "표"),
                    "columns" => ("ToolLayerGroup", "2단 배치"),
                    _ => continue,
                };
                let last = flow.rows[i..].iter().take_while(|row| row.path.starts_with(path)).last().unwrap_or(r);
                links.push(Entry { range: r.start..last.end, icon, title });
            }
            let entry = match r.node.kind.as_str() {
                "heading" => Some(("ToolLayerGroup", "제목")),
                "image" => Some(("ToolImage", "이미지")),
                "audio" => Some(("ToolLayerGroup", "오디오")),
                "media" => Some(("ToolLayerGroup", "미디어 삽입")),
                "footnote" => Some(("ToolLayerGroup", "각주")),
                _ => None,
            };
            if let Some((icon, title)) = entry {
                links.push(Entry { range: r.start..r.end, icon, title });
            }
            if r.node.textblock() {
                let mut at = r.start;
                for inline in &r.node.content {
                    let end = at + inline.inline_str().len();
                    if inline.kind == "footnote" {
                        links.push(Entry { range: at..end, icon: "ToolLayerGroup", title: "각주" });
                    }
                    at = end;
                }
            }
        }
        Self { root: Arc::downgrade(root), entries: Rc::new(links) }
    }
}

impl Desk {
    pub(super) fn element_list(&self, s: &Session, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let chapter = s.current();
        let entries = {
            let mut cache = self.studio().panels.outline.borrow_mut();
            if cache.as_ref().is_some_and(|v| !std::ptr::eq(v.root.as_ptr(), Arc::as_ptr(&chapter.content))) {
                cache.take();
            }
            cache.get_or_insert_with(|| Index::build(&chapter.content, &s.flow)).entries.clone()
        };
        let mut panel = col().flex_none().w_full().px(px(13.)).py(px(16.)).gap(px(15.))
            .child(line(chapter.name().to_owned(), 11., 610., c.ink).w_full());
        if entries.is_empty() {
            let face = Lettering::workspace(12., 400., c.muted);
            let text = interface::tr("제목·이미지·표 등을 추가하면 이곳에서 바로 이동할 수 있습니다.");
            let lines = face.normal_lines(text, px(width - 46.), None, w);
            let height = leading(face.size, 1.8);
            let mut y = 0.;
            panel = panel.child(col().w_full().flex_none().items_center().px(px(10.)).py(px(22.))
                .children(lines.into_iter().map(|line| {
                    shaped_caption(line, snapped_height(&mut y, height, w.scale_factor()))
                })));
        } else {
            let height = interface::row_height(35.);
            let (mut list, visible) = self.writer_rows(entries.len(), height, cx);
            for i in visible {
                let entry = &entries[i];
                let range = entry.range.clone();
                let mut text = String::new();
                if entry.title == "제목" {
                    text.extend(s.flow.text.byte_slice(range.clone()).chars().take(180));
                }
                if text.is_empty() && entry.title == "제목" {
                    text = ["제목", "Heading", "見出し"][interface::current()].to_owned();
                }
                if text.is_empty() { text = interface::tr(entry.title).to_owned(); }
                let node = row().w_full().flex_none().h(px(height)).gap(px(8.)).px(px(4.))
                    .border_b_1().border_color(rgb(c.line)).child(icon(entry.icon, 13., c.muted))
                    .child(line(text.clone(), 12., 470., c.ink).flex_1());
                let link = button(node, ("write-element", i), c, cx, move |d, w, cx| {
                    d.writer_mode(header::View::Edit, w, cx);
                    if d.studio().mode() != header::View::Edit { return; }
                    if d.studio().compact { d.studio_mut().left = None; }
                    let body = &d.studio().body;
                    body.focus_handle(cx).focus(w, cx);
                    body.update(cx, |m, cx| m.show(range.clone(), true, w, cx));
                });
                list = list.child(explain(link, text, c));
            }
            panel = panel.child(list);
        }
        let content = div().id("writer-elements").size_full().overflow_y_scroll().child(panel);
        self.scroll_region(content, &self.writer_panel_scroll(53), 53, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::{Flow, Index, Node, json};

    #[test]
    fn skips_plain_text_and_tracks_nested_blocks_and_inline_notes_by_byte() {
        let leaf = |kind| Node::leaf(kind, json!({}));
        let row = |text| Node::group("tableRow", json!({}), vec![Node::group("tableCell", json!({}), vec![Node::paragraph(text)])]);
        let chapter = Node::group("doc", json!({}), vec![
            Node::paragraph("빈 장의 일반 문단"),
            Node::group("heading", json!({}), vec![Node::run("둘째", vec![])]),
            Node::group("table", json!({}), vec![row("하나"), row("둘")]),
            Node::group("paragraph", json!({}), vec![Node::run("각주 앞", vec![]), leaf("footnote")]),
            leaf("image"), leaf("audio"), leaf("media"),
        ]);
        let flow = Flow::new(&chapter);
        let list = Index::build(&chapter, &flow);
        assert_eq!(list.entries.iter().map(|e| e.title).collect::<Vec<_>>(), ["제목", "표", "각주", "이미지", "오디오", "미디어 삽입"]);
        let selection = |i: usize| flow.text.byte_slice(list.entries[i].range.clone()).to_string();
        assert_eq!(selection(0), "둘째");
        assert_eq!(selection(1), "하나\n둘");
        assert_eq!(selection(2), "\u{fffc}");
    }
}
