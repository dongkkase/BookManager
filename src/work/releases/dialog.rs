//! Keep the version and layout stable through confirmation, download and errors.
use super::*;

pub(in crate::work) struct UpdateDialog {
    pub(in crate::work) c: Colors,
    pub(in crate::work) version: Option<String>,
}

impl UpdateDialog {
    pub(in crate::work) fn header(&self, w: &Window) -> Div {
        let c = self.c;
        let title = Lettering::workspace(16., 700., c.ink);
        row().w_full().flex_none().px(px(20.)).py(px(14.)).justify_between()
            .border_b_1().border_color(rgb(c.line)).child(shaped_caption(title.shape(interface::tr("업데이트 확인"), w), (title.size * 1.44).round()))
    }

    pub(in crate::work) fn body(&self, busy: bool, error: Option<update::Issue>, w: &Window) -> Div {
        let c = self.c;
        let symbol = if error.is_some() { "AlertCircle" } else if self.version.is_some() { "Download" } else { "History" };
        let description = if busy {
            interface::tr("업데이트를 준비하고 있습니다.").to_owned()
        } else if let Some(version) = &self.version {
            interface::translated!("v{} 버전을 다운로드한 뒤 앱을 종료하고 실행 파일을 교체합니다. 계속하시겠습니까?", version)
        } else {
            interface::tr("업데이트 페이지로 이동하시겠습니까?").to_owned()
        };
        let text = Lettering::workspace(13., 400., c.muted);
        let strong = Lettering::workspace(13., 700., c.ink);
        let height = (text.size * 1.44).round();
        // The 48px icon spans two equal rows separated by 2px.
        let row_height = height.max(23.);
        let versions = row().gap(px(10.)).flex_wrap().min_h(px(row_height))
            .child(shaped_caption(text.shape(env!("CARGO_PKG_VERSION"), w), height))
            .when_some(self.version.as_ref(), |n, v| n.child(icon("ArrowRight", 14., c.muted))
                .child(shaped_caption(strong.shape(v, w), height)));
        let details = row().w_full().gap(px(14.))
            .child(center().flex_none().size(px(48.)).bg(rgb(c.tint)).rounded(px(13.)).child(icon(symbol, 22., c.accent)))
            .child(col().flex_1().min_w_0().gap(px(2.))
                .child(row().min_h(px(row_height)).child(shaped_caption(strong.shape("BookManager", w), height)))
                .child(versions));
        let prompt = Lettering::workspace(12., 400., c.muted);
        let width = (f32::from(w.viewport_size().width) - 32.).min(438.) - 42.;
        let lines = prompt.normal_lines(&description, px(width.max(1.)), None, w);
        col().w_full().flex_none().px(px(20.)).py(px(24.)).child(details)
            .child(shaped_paragraph(lines, width, prompt.size * 1.65).mt(px(18.)))
            .when_some(error, |n, issue| n.child(label(issue.message(), 12., 400., c.danger).mt(px(18.))
                .line_height(px(interface::size(12.) * 1.65)).whitespace_normal()
                .rounded(c.round(8.)).bg(rgb(mix(c.card, c.danger, 0.1))).px(px(12.)).py(px(10.))))
    }

    pub(in crate::work) fn footer(&self) -> Div {
        row().w_full().flex_none().gap(px(18.)).px(px(20.)).py(px(14.)).flex_wrap()
            .justify_end().border_t_1().border_color(rgb(self.c.line))
    }

    pub(in crate::work) fn button(&self, caption: &'static str, primary: bool, hover: f32, w: &Window) -> Div {
        let c = self.c;
        let bg = if primary { mix(c.accent, c.hover, hover) } else { mix(c.card, c.hover, hover) };
        let face = Lettering::workspace(12., 800., if primary { c.button } else { c.ink });
        center().min_h(px(interface::size(34.))).px(px(13.)).py(px(8.)).rounded(px(4.)).bg(rgb(bg))
            .child(shaped_caption(face.shape(interface::tr(caption), w), face.size * 1.25))
    }

    pub(in crate::work) fn backdrop(&self) -> Stateful<Div> {
        div().absolute().inset_0().occlude().child(style::backdrop(self.c.scrim(), 6.)).id("update-backdrop")
    }

    pub(in crate::work) fn render(&self, backdrop: Stateful<Div>, header: Div, body: Div, footer: Option<Div>) -> Div {
        let c = self.c;
        let dialog = card(c).bg(rgb(c.card)).shadow(c.floating_shadow()).w(px(438.)).max_w_full().max_h_full().occlude()
            .id("update-dialog").overflow_y_scroll().child(header).child(body).children(footer);
        center().absolute().inset_0().p(px(16.)).child(backdrop).child(dialog)
    }
}
