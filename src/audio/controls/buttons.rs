use super::*;

impl Panel {
    pub(super) fn hover_button(&self, node: Stateful<Div>, id: ElementId, base: Option<u32>, cx: &Context<Self>) -> Stateful<Div> {
        if is_passive() { return node; }
        let c = self.c;
        let mut node = node;
        let (_, amount) = self.buttons.hover(&id);
        if amount > 0. {
            node = match base {
                Some(color) if color == c.accent => node.bg(rgb(mix(color, c.ink, 0.14 * amount))),
                Some(color) => node.bg(rgb(mix(color, c.hover, amount))),
                None => node.bg(rgba((c.hover << 8) | (amount * 255.).round() as u32)),
            };
        }
        self.watch_hover(node, id, cx)
    }

    pub(super) fn watch_hover(&self, node: Stateful<Div>, id: ElementId, cx: &Context<Self>) -> Stateful<Div> {
        if is_passive() { return node; }
        node.on_hover(cx.listener(move |s, over: &bool, _, cx| {
            if s.buttons.update(&id, *over) { cx.notify(); }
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
