use super::*;

impl Desk {
    pub(crate) fn tool_welcome_open(&self) -> bool {
        let tools = &self.work.tools;
        self.work.tab == Tab::Tools && match tools.current {
            Tool::Writer => !tools.writer.active(),
            Tool::Cleaner => !tools.cleaner.active(),
            _ => false,
        }
    }

    pub(crate) fn welcome_scroll(&self) -> &ScrollHandle {
        &self.work.tools.welcome
    }

    pub(super) fn welcome_header(&self, open: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let writer = self.work.tools.current == Tool::Writer;
        let title = if writer { "EPUB 에디터" } else { "텍본 정리기" };
        let action = if writer { "프로젝트 열기" } else { "TXT 파일 열기" };
        let header_button = |icon_name, text: &'static str, size| {
            let caption = style::Lettering::workspace(12., 400., c.ink).shape(interface::tr(text), w);
            let height = style::shaped_height(&caption, w);
            center().flex_none().gap(px(7.)).px(px(11.)).py(px(6.)).min_h(px(32.))
                .border_1().border_color(rgb(c.line)).rounded(px(if writer { 7. } else { 6. }))
                .child(icon(icon_name, size * interface::scale(), c.ink)).child(style::shaped_caption(caption, height))
        };
        row().w_full().flex_none().min_h(px(65.)).px(px(18.)).py(px(12.))
            .gap(px(12.)).justify_between().border_b_1().border_color(rgb(c.line))
            .child(div().absolute().size_0().track_focus(&self.work.from_catalog))
            .child(click(header_button("ToolChevronLeft", "도구 목록", if writer { 14. } else { 12. }), "welcome-back", cx, Self::tool_back)
                .hover(move |n| n.bg(rgb(c.tint))))
            .child(row().gap(px(10.)).child(icon(if writer { "ReaderBookOpen" } else { "ContextFileLines" }, if writer { 14. } else { 16. } * interface::scale(), c.ink))
                .child(line(title, 13., interface::list_weight(650.), c.ink)))
            .child(click(header_button("ContextFolderOpen", action, 14.), "welcome-open", cx, open)
                .hover(move |n| n.bg(rgb(c.tint))))
    }

    pub(super) fn welcome_page(&self, header: Div, content: Div, cx: &Context<Self>) -> Div {
        let c = self.c;
        let writer = self.work.tools.current == Tool::Writer;
        let narrow = self.width <= 760.;
        let (top, side, bottom, width) = if writer {
            (26., (self.width * 0.04).clamp(22., 76.), 26., 1390.)
        } else if narrow {
            (25., 20., 25., 960.)
        } else {
            (40., self.width * 0.06, 24., 960.)
        };
        let scroll = self.welcome_scroll();
        let gutter = if scroll.max_offset().y > px(0.) { 10. } else { 0. };
        let body = col().id("tool-welcome").size_full().overflow_y_scroll().items_center()
            .pl(px(side)).pr(px(side + gutter)).pt(px(top)).pb(px(bottom))
            .child(content.flex_none().w_full().max_w(px(width)));
        col().size_full().bg(c.surface(c.bg)).child(header).child(self.scroll_region(body, scroll, 23, cx))
    }
}

pub(super) fn recent_empty(text: &'static str, c: Colors) -> Div {
    label(text, 13., 400., c.muted).whitespace_normal().line_height(px(interface::size(13.) * 1.8))
        .w_full().px(px(12.)).py(px(20.))
}
