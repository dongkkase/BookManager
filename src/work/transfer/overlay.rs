use super::*;

pub(super) const REPLACE_RATIO: f32 = 0.3;

enum Preview { Viewer, Text, Image, Queue }

impl Desk {
    fn drop_preview(&self, y: f32) -> Option<Preview> {
        if self.menu != Menu::None || self.transfer_locked() || y < workspace_header_height() { return None; }
        match self.work.tab {
            Tab::Folder => Some(Preview::Viewer),
            Tab::Tools => match self.work.tools.current {
                tools::Tool::Home | tools::Tool::Writer => None,
                tools::Tool::Cleaner => Some(Preview::Text),
                tools::Tool::Cover if self.work.transfer.cover_images == Some(true) =>
                    self.accepts_cover_drop().then_some(Preview::Image),
                _ => Some(Preview::Queue),
            },
            Tab::Organizer | Tab::Renamer | Tab::Metadata => Some(Preview::Queue),
            _ => None,
        }
    }

    #[cfg(feature="visual-checks")]
    pub(in crate::work) fn drop_overlay_probe(&self) -> Option<(f32, f32, &'static str)> {
        if !self.work.transfer.external { return None; }
        let (top, height) = self.drop_area();
        let y = f32::from(self.work.transfer.point.y - self.titlebar);
        let mode = match self.drop_preview(y)? {
            Preview::Viewer => "viewer", Preview::Text => "text", Preview::Image => "image",
            Preview::Queue if replace(self.work.tab, y, top, height) => "replace",
            Preview::Queue => "append",
        };
        Some((top, height, mode))
    }

    pub(super) fn external_overlay(&self, y: f32, cx: &Context<Self>) -> Option<Div> {
        let tab = self.work.tab;
        let single = match self.drop_preview(y)? {
            Preview::Viewer => Some(("ReaderBookOpen", "지원 파일은 뷰어로 열고, 폴더는 해당 위치로 이동합니다", self.c.good)),
            Preview::Text => Some(("ContextFileLines", "TXT 파일을 놓으면 텍본 정리기로 엽니다", self.c.accent)),
            Preview::Image => Some(("ContextImage", "이미지를 놓으면 새 표지로 불러옵니다.", self.c.accent)),
            Preview::Queue => None,
        };
        let (top, height) = self.drop_area();
        let layer = div().absolute().left_0().top(px(top)).w_full().h(px(height)).overflow_hidden();
        let c = self.c;
        if let Some((symbol, message, ink)) = single {
            let guide = col().absolute().items_center().justify_center().gap(px(12.))
                .rounded(c.card_radius()).border_dashed().border_2().border_color(rgb(ink))
                .bg(rgba((c.panel << 8) | 240)).child(icon(symbol, 32., ink))
                .child(label(message, 16., 650., c.ink).line_height(px(interface::size(16.) * 1.45))
                    .max_w(px((self.width * 0.9).min(520.))).whitespace_normal().text_center());
            let width = self.width;
            let frame = move |node: Div, t: f32| {
                let progress = bezier(t, [0., 0., 0.58, 1.]);
                let x = px(13. + (1. - progress) * width * 0.004);
                let y = px(10. + (1. - progress) * height * 0.004);
                node.left(x).right(x).top(y).bottom(y).opacity(progress)
            };
            return Some(if cx.global::<settings::Motion>().reduced(cx) {
                layer.child(frame(guide, 1.))
            } else {
                layer.child(guide.with_animation("open-file-drop", Animation::new(Duration::from_millis(140)), frame))
            });
        }
        let active = replace(tab, y, top, height);
        let cut = height * REPLACE_RATIO;
        let inset = if matches!(tab, Tab::Organizer | Tab::Renamer) {
            if self.archive_compact() { 12. } else { 20. }
        } else { (self.width * 0.015).clamp(12., 24.) };
        Some(layer.bg(rgb(c.panel))
            .child(self.drop_zone(0., cut, inset, true, active))
            .child(self.drop_zone(cut, height - cut, inset, false, !active)))
    }

    fn drop_zone(&self, top: f32, height: f32, inset: f32, replace: bool, active: bool) -> Div {
        let c = self.c;
        let (symbol, title, hint, tone) = if replace {
            ("FolderSync", "목록 교체", "기존 목록을 비우고 새 항목만 담습니다.", mix(c.gold, c.danger, 0.38))
        } else {
            ("FilePlus2", "목록에 추가", "기존 항목은 그대로 두고 새 항목을 추가합니다.", c.accent)
        };
        let compact = height <= 190.;
        let outline = div().absolute().left(px(inset)).right(px(inset)).rounded(c.card_radius())
            .top(px(if replace { 12. } else { 5. })).bottom(px(if replace { 5. } else { 12. }))
            .when_else(active, |n| n.border_2().border_color(rgb(mix(c.card, tone, 0.78))).bg(rgb(mix(c.card, tone, 0.07))),
                |n| n.border_1().border_dashed().border_color(rgb(c.edge)).bg(rgb(c.card)));
        let mark = center().flex_none().size(px(if compact { 44. } else { 52. }))
            .rounded(px(if compact { 13. } else { 16. })).border_1().shadow(c.card_shadow())
            .border_color(rgb(if active { tone } else { c.line })).bg(rgb(if active { tone } else { c.card }))
            .child(icon(symbol, 26., if active { c.button } else { tone }));
        let text = col().gap(px(if compact { 2. } else { 5. })).when(!compact, |n| n.text_center())
            .child(label(title, if compact { 16. } else { 20. }, 750., c.ink).whitespace_normal())
            .child(label(hint, if compact { 13. } else { 14. }, 450., c.muted).whitespace_normal());
        let content = row().relative().gap(px(14.)).when(!compact, |n| n.flex_col())
            .max_w(px((self.width * 0.9).min(560.))).child(mark).child(text);
        center().absolute().left_0().top(px(top)).w_full().h(px(height)).child(outline).child(content)
            .when(active && self.width > 720., |n| n.child(row().absolute().top(px(if replace { 28. } else { 21. }))
                .right(px(inset + 16.)).gap(px(5.)).py(px(6.)).px(px(11.)).rounded_full().bg(rgb(tone))
                .child(icon("ArrowDown", 15., c.button)).child(label("여기에 놓기", 12., 650., c.button))))
    }
}
