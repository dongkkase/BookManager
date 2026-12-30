//! Measure the recommendation copy before sizing the two dashboard cards.
//! Cover art still reserves its column while the thumbnail is being loaded.
use super::*;

pub(super) struct Heading {
    pub caption: Div,
    pub shuffle: Div,
    extra: f32,
}

impl Heading {
    fn measure(inner: f32, c: Colors, w: &Window) -> Self {
        let face = Lettering { size: interface::size(17.), weight: lettering::heading_weight(720.), spacing: -0.035, ink: c.ink };
        let title = interface::tr("오늘의 추천");
        let caption = if c.classic { Lettering { weight: 720., ..face }.classic(title, w) } else { face.shape(title, w) };
        let button = lettering::control(12., 620., c.accent);
        let shuffle = button.shape(interface::tr("새로운 추천"), w);
        // Use the glyph advances that will actually be painted. The heading
        // and button have different tracking and a shared row of controls.
        let gap = if inner <= 285. { 3. } else { 4. };
        let width = f32::from(caption.width + shuffle.width) + 24. + header_hit() + 37. + 2. * gap;
        let extra = if width <= inner { 0. } else { header_hit() + if inner <= 285. { 6. } else { 4. } };
        let height = leading(face.size, 1.4);
        let caption = if f32::from(caption.width) + 24. > inner {
            c.heading("오늘의 추천", 17., 720.).truncate().line_height(px(height))
        } else { shaped_caption(caption, height) };
        Self { caption, shuffle: shaped_caption(shuffle, leading(button.size, 1.5)), extra }
    }
}

pub(super) struct Pick {
    pub id: usize,
    pub title: Div,
    pub description: Div,
}

impl Desk {
    pub(super) fn measure_pick(&self, cards: &mut layout::Lead, w: &Window) -> (Heading, Option<Pick>) {
        let card = &cards.recommendation;
        let inner = (card.width - 2. * (card.pad + 1.)).max(1.);
        let controls = Heading::measure(inner, self.c, w);
        let mut height = card.height;
        let pick = if let Some(&id) = self.lib.suggestions.get(self.suggestion) {
            let width = (inner - card.gap - card.artwork).max(1.);
            let heading = Lettering { size: interface::size(18.), weight: lettering::heading_weight(720.), spacing: -0.035, ink: self.c.ink };
            let copy = Lettering { size: interface::size(12.), weight: 450., spacing: -0.02, ink: self.c.muted };
            let summary = self.lib.summary(id).filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| interface::tr("매일, 읽지 않은 첫 권이나 단독권을 최대 8권 추천합니다.").to_owned());
            let title = heading.normal_lines(&self.lib.books[id].title, px(width), Some(2), w);
            let description = copy.normal_lines(&summary, px(width), Some(2), w);
            let content = heading.size * 1.4 * title.len() as f32 + 6. + copy.size * 1.5
                + 9. + copy.size * 1.7 * description.len() as f32 + 6. + header_hit();
            height = height.max(card.top + (32. + header_hit() * 2.) + content) + controls.extra;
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
        (controls, pick)
    }
}
