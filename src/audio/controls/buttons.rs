use super::*;
use crate::style::Visibility;

/// Toolbar, playback and sheet buttons share the viewer's 300ms ease-out.
/// Queue rows are list items and change color immediately.
#[derive(Default)]
pub(in crate::audio) struct Buttons {
    over: Option<ElementId>,
    changes: Vec<(ElementId, Visibility, f32)>,
}

impl Buttons {
    pub(in crate::audio) fn advance(&mut self, w: &mut Window, cx: &App) {
        let reduced = cx.global::<crate::settings::Motion>().reduced(cx);
        self.changes.retain_mut(|(id, effect, amount)| {
            let over = self.over.as_ref() == Some(id);
            *amount = effect.ease_out(over, 300., reduced, w);
            over || effect.running()
        });
    }

    #[cfg(feature = "visual-checks")]
    pub(in crate::audio) fn running(&self) -> bool {
        self.changes.iter().any(|(_, effect, _)| effect.running())
    }
}

impl Panel {
    pub(super) fn hover_button(&self, node: Stateful<Div>, id: ElementId, base: Option<u32>, cx: &Context<Self>) -> Stateful<Div> {
        if is_passive() { return node; }
        let c = self.c;
        let mut node = node;
        if let Some((_, _, amount)) = self.buttons.changes.iter().find(|item| item.0 == id) {
            node = match base {
                Some(color) if color == c.accent => node.bg(rgb(mix(color, c.ink, 0.14 * amount))),
                Some(color) => node.bg(rgb(mix(color, c.hover, *amount))),
                None => node.bg(rgba((c.hover << 8) | (amount * 255.).round() as u32)),
            };
        }
        node.on_hover(cx.listener(move |s, over: &bool, _, cx| {
            let state = &mut s.buttons;
            if *over {
                state.over = Some(id.clone());
                if !state.changes.iter().any(|item| item.0 == id) {
                    state.changes.push((id.clone(), Visibility::default(), 0.));
                }
            } else if state.over.as_ref() == Some(&id) {
                state.over = None;
            } else {
                return;
            }
            cx.notify();
        }))
    }

    pub(super) fn button(&self, cx: &Context<Self>, id: impl Into<ElementId>, action: Action, node: Div) -> Stateful<Div> {
        let id = id.into();
        let target = tap(self.c, cx, id.clone(), action, node);
        let base = match action {
            Action::Send(Command::Toggle | Command::Mark) => Some(self.c.accent),
            Action::Send(Command::Sleep(mode)) if self.now.status.sleep == mode => Some(self.c.tint),
            Action::Timer(n) if matches!(self.now.status.sleep, Sleep::Timer(m, _) if n == m) => Some(self.c.tint),
            _ => None,
        };
        self.hover_button(target, id, base, cx)
    }
}
