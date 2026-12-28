//! The dashboard measures the space beside the sidebar in logical pixels.

pub(super) struct Lead {
    pub width: f32,
    pub gap: f32,
    pub stacked: bool,
    pub journey_width: f32,
    pub journey_height: f32,
    pub journey_padding: f32,
    pub recommendation: Recommendation,
    pub totals: Totals,
}

pub(super) struct Recommendation {
    pub width: f32,
    pub height: f32,
    pub pad: f32,
    pub top: f32,
    pub artwork: f32,
    pub gap: f32,
}

pub(super) struct Totals {
    pub inset: f32,
    pub gap: f32,
    pub icon: f32,
    pub value: f32,
    pub row_height: f32,
    pub row_gap: f32,
}

impl Totals {
    fn measure(available: f32, scale: f32) -> Self {
        let narrow = available <= 960.;
        let value = if narrow { 18. } else { 22. };
        let text = (12. * 1.45 + value * 1.3) * scale;
        let row_gap = if narrow { 3. } else { 0. };
        Self {
            inset: if narrow { 12. } else { (available * 0.0225).clamp(12., 32.) },
            gap: if narrow { 8. } else { (available * 0.0125).clamp(8., 18.) },
            icon: if available <= 420. { 0. } else { (available * 0.0365).clamp(34., 50.) },
            value,
            row_height: (text + row_gap + 14.).ceil().max(64.),
            row_gap,
        }
    }
}

pub(super) fn stacked(available: f32, scale: f32) -> bool {
    available <= 790_f32.max(54. * (13. * scale).round())
}

impl Lead {
    pub fn measure(available: f32, scale: f32) -> Self {
        let viewport = available - 10.;
        let inset = (0.03 * available).clamp(16., 50.);
        let width = (viewport.min(1600.) - 2. * inset).max(1.);
        let gap = (0.0185 * available).clamp(14., 26.);
        let em = (13. * scale).round();
        let stacked = stacked(available, scale);
        let card = if stacked {
            width
        } else if available <= 960. {
            ((width - gap) / 2.4).max(325.)
        } else {
            ((width - gap) / 2.95).max(335.).max(28. * em)
        };

        let pad = (0.0195 * available).clamp(16., 26.);
        let top = (0.0155 * available).clamp(14., 22.);
        let inner = (card - 2. * (pad + 1.)).max(1.);
        let artwork = inner * 0.35;
        let poster = artwork.min(150.) * 1.5;
        // The two rows of controls share the scaled minimum height.
        let control = (28. * scale).round().max(30.);
        let recommendation_height = top + (32. + control * 2.) + poster;
        let hero = (available * 0.235).clamp(260., 360.);
        let shared = hero.max(recommendation_height);
        Self {
            width,
            gap,
            stacked,
            journey_width: if stacked { width } else { width - gap - card },
            journey_height: if stacked { hero } else { shared },
            journey_padding: (available * 0.031).clamp(22., 46.),
            totals: Totals::measure(available, scale),
            recommendation: Recommendation {
                width: card,
                height: if stacked { recommendation_height } else { shared },
                pad,
                top,
                artwork,
                gap: (inner * 0.05).clamp(12., 24.),
            },
        }
    }
}

pub(super) fn columns(width: f32, em: f32) -> usize {
    ((width + 24.) / ((em * 12.).max(145.) + 24.)).round().clamp(1., 8.) as usize
}

// Wrap a short last group to the beginning. Keep the current first book
// on resize and restart if it disappeared on refresh.
pub(super) fn shelf(books: &[usize], start: usize, columns: usize) -> (Vec<usize>, Option<[usize; 2]>) {
    let count = books.len().min(12);
    if count <= columns {
        return (books[..count].to_vec(), None);
    }
    let offset = if start < count { start } else { 0 };
    let shown = (0..columns).map(|i| books[(offset + i) % count]).collect();
    let previous = (offset + count - columns) % count;
    let next = (offset + columns) % count;
    (shown, Some([previous, next]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measured_cards_match_the_archived_dashboard_with_the_sidebar_open() {
        for (window, hero, height, cover, count) in [
            (1440., 734.11, 285.75, 114.5, 6),
            (1280., 599.12, 276.78, 112.3, 6),
            (1200., 525.42, 277.19, 113.4, 5),
            (1120., 475.81, 265.02, 106., 5),
            (864., 591.62, 260., 150., 3),
        ] {
            let lead = Lead::measure(window - 224., 1.);
            assert!((lead.journey_width - hero).abs() < 0.1);
            assert!((lead.journey_height - height).abs() < 0.1);
            assert!((lead.recommendation.artwork.min(150.) - cover).abs() < 0.1);
            assert_eq!(columns(lead.width, 13.), count);
            assert_eq!(lead.stacked, window == 864.);
        }
    }

    #[test]
    fn summary_tiles_use_the_same_breakpoints_as_the_lead() {
        for (window, x, icon, count_size) in [
            (1440., 288.8, 44.4, 22.), (1280., 280.4, 38.5, 22.),
            (1200., 276.2, 35.6, 22.), (1120., 263.9, 34., 18.),
        ] {
            let lead = Lead::measure(window - 224., 1.);
            let stats = lead.totals;
            let left = 224. + (window - 224. - 10. - lead.width) * 0.5;
            assert!((left + 1. + stats.inset - x).abs() < 0.1);
            assert!((stats.icon - icon).abs() < 0.1);
            assert_eq!((stats.row_height, stats.value), (64., count_size));
        }
        assert!(!Lead::measure(791., 1.).stacked);
        assert!(Lead::measure(790., 1.).stacked);
        assert!(Lead::measure(860., 1.25).stacked);
        assert!(Lead::measure(860., 1.25).totals.row_height > 64.);
        assert_eq!(Lead::measure(420., 1.).totals.icon, 0.);
        assert_eq!(Lead::measure(421., 1.).totals.icon, 34.);
    }

    #[test]
    fn large_font_recommendations_use_rounded_css_pixels() {
        let wide = Lead::measure(1216., 1.55);
        assert_eq!(wide.recommendation.width, 560.);
        assert!((wide.journey_height - 361.85).abs() < 0.1);
        assert!(Lead::measure(1080., 1.55).stacked);
        assert!(!Lead::measure(1081., 1.55).stacked);
        let narrow = Lead::measure(584., 1.55);
        assert_eq!(narrow.recommendation.height, 357.);
    }

    #[test]
    fn larger_labels_keep_both_cards_inside_the_window() {
        for scale in [0.8, 1., 1.55] {
            for available in 480..=2600 {
                let lead = Lead::measure(available as f32, scale);
                let card = &lead.recommendation;
                let combined = if lead.stacked {
                    assert_eq!(lead.journey_width, card.width);
                    card.width
                } else {
                    assert_eq!(lead.journey_height, card.height);
                    lead.journey_width + lead.gap + card.width
                };
                assert!((combined - lead.width).abs() < 0.01);
                assert!(lead.journey_width - 2. * lead.journey_padding >= 200.);
                assert!(card.height >= card.top + 92. + 1.5 * card.artwork.min(150.));
            }
        }
    }

    #[test]
    fn shelves_wrap_in_both_directions_and_resize_from_the_current_book() {
        let books = (10..18).collect::<Vec<_>>();
        let (start, actions) = shelf(&books, 0, 6);
        assert_eq!(start, [10, 11, 12, 13, 14, 15]);
        let [previous, next] = actions.unwrap();
        assert_eq!(previous, 2);
        let (end, actions) = shelf(&books, next, 6);
        assert_eq!(end, [16, 17, 10, 11, 12, 13]);
        assert_eq!(actions.unwrap()[0], 0);
        assert_eq!(shelf(&books, next, 3).0, [16, 17, 10]);
        assert_eq!(shelf(&books[..5], next, 3).0, [10, 11, 12]);
        assert_eq!(shelf(&books, next, 8), (books.clone(), None));
        assert_eq!(shelf(&[], next, 6), (vec![], None));
    }
}
