//! Measure the recommendation copy before sizing the two dashboard cards.
//! Cover art still reserves its column while the thumbnail is being loaded.
use super::*;

pub(super) struct Pick {
    pub id: usize,
    pub title: Div,
    pub description: Div,
}

impl Desk {
    pub(super) fn measure_pick(&self, cards: &mut layout::Lead, w: &Window) -> Option<Pick> {
        let card = &cards.recommendation;
        let inner = (card.width - 2. * (card.pad + 1.)).max(1.);
        let mut height = card.height;
        let pick = if let Some(&id) = self.lib.suggestions.get(self.suggestion) {
            let width = (inner - card.gap - card.artwork).max(1.);
            let heading = Lettering { size: interface::size(18.), weight: 720., spacing: -0.035, ink: self.c.ink };
            let copy = Lettering { size: interface::size(12.), weight: 450., spacing: -0.02, ink: self.c.muted };
            let summary = self.lib.summary(id).filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| interface::tr("매일, 읽지 않은 첫 권이나 단독권을 최대 8권 추천합니다.").to_owned());
            let title = heading.normal_lines(&self.lib.books[id].title, px(width), Some(2), w);
            let description = copy.normal_lines(&summary, px(width), Some(2), w);
            let content = heading.size * 1.4 * title.len() as f32 + 6. + copy.size * 1.5
                + 9. + copy.size * 1.7 * description.len() as f32 + 6. + header_hit();
            // CSS wraps the buttons together with the label. Retain their captions
            // at large font sizes and reserve a row when they no longer fit.
            let caption = caption_width(w, "오늘의 추천", 17., 720.) + 24.;
            let shuffle = caption_width(w, "새로운 추천", 12., 620.) + 37.;
            let gap = if inner <= 285. { 3. } else { 4. };
            let wrap = caption + header_hit() + shuffle + 2. * gap > inner;
            let extra = if wrap { header_hit() + if inner <= 285. { 6. } else { 4. } } else { 0. };
            height = height.max(card.top + (32. + header_hit() * 2.) + content) + extra;
            Some(Pick {
                id,
                title: lettering::paragraph(title, width, heading.size * 1.4),
                description: lettering::paragraph(description, width, copy.size * 1.7),
            })
        } else {
            height = self.empty_picks_height(card, w);
            None
        };
        if !cards.stacked {
            let minimum = ((self.width - self.left()) * 0.235).clamp(260., 360.);
            height = height.max(minimum);
            cards.journey_height = height;
        }
        cards.recommendation.height = height;
        pick
    }
}
