use super::*;
use crate::shell::BarButton::Metadata;

use super::super::layout::{self, Layout, Tone};

impl Desk {
    pub(in crate::work::metadata) fn artwork_row(&self, file: &Source, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let layout = Layout::new(self);
        let state = &self.work.metadata.covers;
        let draft = file.meta.as_ref().unwrap();
        let media = file.media();
        let audio = media == Media::Audio;
        let writable = editable(file);
        let has = state.current.is_some();
        let changed = draft.change.changed();
        let removed = matches!(draft.change, Change::Remove);
        let height = (self.height * 0.11).clamp(84., 108.);
        let width = if audio { height } else { height * 2. / 3. };
        let caption = if audio { "썸네일" } else { "표지" };
        let mut field = row().w_full().gap(px(6.)).mb(px(4.)).flex_none()
            .child(label(caption, 12., 550., c.muted).w(px(layout.label)).text_right());
        let mut shadows = shadow(0x14273922, 1., 3.);
        shadows.extend(shadow(0x122a4312, 5., 12.));
        let slot = center().w(px(width)).h(px(height)).flex_none();
        let cover = if let Some((asset, preview)) = &state.current {
            let (x, y) = asset.dimensions();
            let ratio = x as f32 / y.max(1) as f32;
            let frame = center().w(px(width.min(height * ratio))).h(px(height.min(width / ratio)))
                .rounded(px(6.)).bg(rgb(c.card)).shadow(shadows);
            frame.child(img(preview.clone()).size_full().rounded(px(6.)).object_fit(ObjectFit::Contain))
        } else {
            self.file_art(width, height, false).rounded(px(6.)).shadow(shadows)
        };
        field = field.child(slot.child(cover));
        let stacked = layout.form - layout.label - 6. < interface::size(12.) * 34.;
        let mut tools = col().flex_1().min_w_0().ml(px(8.)).gap(px(if stacked { 5. } else { 8. }));
        let mut controls = row().w_full().min_w_0().gap(px(12.));
        let reset = ["원본", if audio { "Original" } else { "Restore" }, "元に戻す"][interface::current()];
        let mut actions = row().gap(px(6.)).flex_wrap().min_w_0();
        let action = |id: &'static str, glyph: &'static str, title: &'static str, hint: &'static str, enabled: bool,
            apply: fn(&mut Desk, &mut Window, &mut Context<Desk>)| {
            let target = Metadata(id, 0);
            let over = if enabled { self.bar_hover.amount(target) } else { 0. };
            let tone = if id == "meta-art-remove" { Tone::Danger } else { Tone::Neutral };
            let node = layout::action_at(layout, c, tone, (glyph, title, ""), over, w);
            let node = if enabled {
                self.bar_button(click(node, id, cx, apply), target, cx)
            } else {
                // Undo and remove disable themselves. Tab still starts at their position.
                let anchor = matches!(id, "meta-art-cancel" | "meta-art-embedded") || id == "meta-art-remove" && removed;
                node.opacity(0.48).id(id).when(anchor, |n| n.track_focus(&self.work.metadata.cover_anchor))
            };
            if hint.is_empty() { node } else { explain(node, hint, c) }
        };
        match media {
            Media::Book => {
                let selected = match &draft.change {
                    Change::Set(asset) => asset.entry().and_then(|entry| state.images.iter().find(|image| image.name == entry)),
                    _ => None,
                };
                let title = selected.map(EpubImage::caption).unwrap_or_else(|| {
                    interface::tr(if state.loading && state.origin.is_none() { "EPUB 이미지 로드 중..." } else { "EPUB 내부 이미지 선택" }).to_owned()
                });
                let disabled = !writable || state.images.is_empty();
                let ink = if disabled { c.muted } else { c.ink };
                let focused = !disabled && keyboard::was_focused("meta-art-images", w);
                let select = row().relative().h(px(layout.action())).min_w_0().pl(px(14.)).pr(px(1.)).gap(px(22.))
                    .border_1().border_color(rgb(if focused { c.accent } else { c.line }))
                    .rounded(c.round(7.)).bg(rgb(c.card))
                    .when(focused, |n| n.child(div().absolute().inset(px(-5.))
                        .rounded(c.round(7.) + px(4.)).border_2().border_color(rgb(c.tint))))
                    .child(style::Lettering::workspace(13., 400., ink).ellipsis(title, interface::size(19.)).flex_1())
                    .child(icon("ChevronDown", 13., ink));
                let select = if disabled {
                    select.opacity(0.7).id("meta-art-images")
                } else {
                    super::super::dropdown::Trigger::Pictures.control(select, cx)
                };
                if stacked { tools = tools.child(select.w_full()); }
                else { controls = controls.child(select.flex_1().max_w(px(330.))); }
                actions = actions.flex_none()
                    .child(action("meta-art-select", "FilePlus2", "파일", "로컬 이미지 선택", writable, Self::choose_artwork))
                    .child(action("meta-art-cancel", "RotateCcw", reset, "표지 변경 취소", changed || state.origin.is_some(),
                        |s,w,cx| s.change_artwork(Change::Keep,w,cx)));
            }
            Media::Text => {
                actions = actions
                    .child(action("meta-art-select", "FilePlus2", "표지 이미지 선택", "", writable, Self::choose_artwork))
                    .child(action("meta-art-remove", "Trash2", "표지 삭제", "", writable && !removed && (has || draft.cover.is_some()),
                        |s,w,cx| s.change_artwork(Change::Remove,w,cx)))
                    .child(action("meta-art-cancel", "RotateCcw", "변경 취소", "", changed || state.origin.is_some(),
                        |s,w,cx| s.change_artwork(Change::Keep,w,cx)));
            }
            Media::Audio => {
                let hint = if has { "현재 보이는 표지를 별도 이미지 파일로 저장합니다. 오디오 파일은 변경되지 않습니다." }
                    else { "현재 표지가 없어 이미지 파일로 내보낼 수 없습니다." };
                let pick = tags::supported(&file.path, file.stamp.size)
                    .unwrap_or("컴퓨터에서 새 표지를 선택합니다. 오른쪽 아래 ‘저장’을 누르면 오디오 파일에 적용됩니다.");
                actions = actions
                    .child(action("meta-art-save", "Download", "이미지 내보내기", hint, has, Self::export_current))
                    .child(action("meta-art-select", "FilePlus2", "이미지 찾기", pick, writable, Self::choose_artwork))
                    .child(action("meta-art-embedded", "RotateCcw", reset, "원본 임베디드 표지로 복원",
                        writable && !removed && (changed || draft.cover.is_some()), |s,w,cx| {
                            let external = s.metadata_active().is_some_and(|f| f.meta.as_ref().is_some_and(|d| d.cover.is_some()));
                            s.change_artwork(if external { Change::Remove } else { Change::Keep },w,cx);
                        }));
            }
            _ => (),
        }
        let status = match (&draft.change, media) {
            (Change::Remove, Media::Audio) => "저장하면 원본 임베디드 표지로 복원됩니다.",
            (Change::Remove, _) => "저장하면 TXT 표지가 삭제됩니다.",
            (Change::Set(_), Media::Text) => "저장하면 TXT 표지가 교체됩니다.",
            (Change::Set(_), Media::Audio) => "저장 시 썸네일 교체",
            (Change::Set(_), _) => "저장 시 표지 변경",
            (_, Media::Audio) if draft.cover.is_some() => "사용자 지정 썸네일을 사용하고 있습니다.",
            (_, Media::Audio) if has => "오디오 파일의 임베디드 표지를 사용합니다.",
            (_, Media::Audio) => "오디오북 표지 없음",
            (_, Media::Book) if has => "저장된 EPUB 표지를 사용합니다.",
            (_, Media::Text) if has || draft.cover.is_some() => "저장된 TXT 표지를 사용합니다.",
            _ => "등록된 표지가 없습니다.",
        };
        let mut detail = row().w_full().min_w_0().gap(px(if stacked { 5. } else { 12. }));
        let pending = matches!(draft.change, Change::Set(_)) && !draft.cover_label.is_empty();
        let (text, ink) = if !state.notice.is_empty() {
            (state.notice.clone(), c.danger)
        } else if pending {
            let separator = if media == Media::Text { " " } else { ": " };
            (format!("{}{separator}{}", interface::tr(status), draft.cover_label), c.muted)
        } else { (interface::tr(status).to_owned(), c.muted) };
        let status_height = interface::size(11.) * 1.5;
        let caption = style::Lettering::workspace(11., 460., ink).ellipsis(text, status_height).flex_1()
            .when(media == Media::Book && !stacked, |n|n.max_w(px(330.)));
        let hint = if pending && state.notice.is_empty() { &draft.cover_label } else { &state.notice };
        detail = if hint.is_empty() { detail.child(caption) }
            else { detail.child(explain(caption.id("meta-art-name"), hint.clone(), c)) };
        if media == Media::Book && let Some((asset,_)) = &state.current {
            let (x,y) = asset.dimensions();
            let size = row().h(px(status_height)).gap(px(7.)).child(label("해상도", 11., 460., c.muted))
                .child(label(format!("{x} × {y}"), 11., 660., c.ink));
            if stacked { return field.child(tools.child(controls.child(actions)).child(detail).child(size)); }
            detail = detail.child(size);
        }
        field.child(tools.child(controls.child(actions)).child(detail))
    }
}
