use super::*;
use crate::style::Visibility;

/// Workspace.css uses separate durations for tabs, utility buttons and the
/// three status links. Keep only the buttons entering or leaving hover.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum BarButton {
    Tab(usize),
    Panel,
    Commands,
    Utility(usize),
    Version,
    Support,
    Manual,
    Browse(&'static str, usize),
    CleanText,
    Template(usize),
    CoverSource(usize),
    ImageTab(usize),
}

#[derive(Default)]
pub(crate) struct BarHover {
    target: Option<BarButton>,
    changes: Vec<(BarButton, Visibility, f32)>,
}

impl BarHover {
    #[cfg(feature="visual-checks")]
    pub(crate) fn running(&self) -> bool {
        self.changes.iter().any(|(_, effect, _)| effect.running())
    }

    pub(crate) fn advance(&mut self, w: &mut Window, cx: &App) {
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        self.changes.retain_mut(|(button, effect, amount)| {
            let hovered = self.target == Some(*button);
            if matches!(button, BarButton::Browse(..)) {
                *amount = effect.ease_out(hovered, 300., reduced, w);
                return hovered || effect.running();
            }
            let ms = match button {
                BarButton::Tab(_) => 120.,
                BarButton::CoverSource(_) | BarButton::ImageTab(_) => 300.,
                BarButton::Template(_) | BarButton::CleanText => 150.,
                BarButton::Version | BarButton::Support | BarButton::Manual => 200.,
                _ => 130.,
            };
            *amount = effect.frame(hovered, ms, reduced, w);
            hovered || effect.running()
        });
    }

    pub(crate) fn amount(&self, button: BarButton) -> f32 {
        self.changes.iter().find(|(id, _, _)| *id == button).map_or(0., |v| v.2)
    }
}

impl Desk {
    pub(crate) fn bar_button(&self, node: Stateful<Div>, button: BarButton, cx: &Context<Self>) -> Stateful<Div> {
        node.on_hover(cx.listener(move |s, over: &bool, _, cx| {
            let hover = &mut s.bar_hover;
            if *over {
                hover.target = Some(button);
                if !hover.changes.iter().any(|v| v.0 == button) {
                    hover.changes.push((button, Visibility::default(), 0.));
                }
            } else if hover.target == Some(button) {
                hover.target = None;
            }
            cx.notify();
        }))
    }

    pub(crate) fn bar_colors(&self, button: BarButton, highlighted: bool) -> (u32, Rgba) {
        let c = self.c;
        let t = self.bar_hover.amount(button);
        if highlighted {
            (mix(c.accent, c.ink, t), rgb(mix(c.tint, c.hover, t)))
        } else {
            (mix(c.muted, c.ink, t), rgba((c.hover << 8) | (255. * t).round() as u32))
        }
    }

    pub(super) fn bar_icon(&self, symbol: &'static str, button: BarButton, active: bool) -> Div {
        let (ink, bg) = self.bar_colors(button, active);
        center().size(px(header_hit())).flex_none().rounded(self.c.round(8.)).bg(bg)
            .child(icon(symbol, interface::size(16.).clamp(15., 22.), ink))
    }
}
