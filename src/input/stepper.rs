use crate::*;

pub(crate) type NumberRepeat = Option<(EntityId, bool, Task<()>)>;

impl NumberStepper for Desk {
    fn repeat(&self) -> &NumberRepeat { &self.number_repeat }
    fn repeat_mut(&mut self) -> &mut NumberRepeat { &mut self.number_repeat }
    fn dark_stepper(&self) -> bool { self.c.dark }
}

pub(crate) trait NumberStepper: Sized + 'static {
    fn repeat(&self) -> &NumberRepeat;
    fn repeat_mut(&mut self) -> &mut NumberRepeat;
    fn dark_stepper(&self) -> bool;

    fn stop_number_repeat(&mut self, cx: &mut Context<Self>) {
        if self.repeat_mut().take().is_some() { cx.notify(); }
    }

    fn press_number_step(&mut self, id: EntityId, focus: FocusHandle, up: bool,
        change: impl Fn(&mut Self, bool, &mut Window, &mut Context<Self>) -> bool + 'static,
        w: &mut Window, cx: &mut Context<Self>) {
        focus.focus(w, cx);
        if !change(self, up, w, cx) { return; }
        let task = cx.spawn_in(w, async move |view, cx| {
            cx.background_executor().timer(Duration::from_millis(500)).await;
            loop {
                let keep = view.update_in(cx, |s, w, cx| {
                    let Some((slot, up, _)) = *s.repeat() else { return false; };
                    // A new press, release or deactivation cancels the task at the window root.
                    if slot != id { return false; }
                    if !focus.is_focused(w) || !change(s, up, w, cx) {
                        s.stop_number_repeat(cx);
                        return false;
                    }
                    true
                });
                if !matches!(keep, Ok(true)) { break; }
                cx.background_executor().timer(Duration::from_millis(50)).await;
            }
        });
        *self.repeat_mut() = Some((id, up, task));
        cx.notify();
    }

    fn number_stepper(&self, field: &Entity<TextInput>, line: f32, focused: bool,
        cx: &Context<Self>,
        change: impl Fn(&mut Self, bool, &mut Window, &mut Context<Self>) -> bool + Copy + 'static) -> Div {
        let id = field.entity_id();
        let focus = field.focus_handle(cx);
        let (idle, hover, active, ink, pressed_ink) = if self.dark_stepper() {
            (0x424242, 0x4f4f4f, 0xb1b1b1, 0xffffff, 0x000000)
        } else {
            (0xf1f1f1, 0xd2d2d2, 0x787878, 0x505050, 0xffffff)
        };
        let step = |up: bool| {
            let pressed = matches!(*self.repeat(), Some((slot, direction, _)) if slot == id && direction == up);
            let focus = focus.clone();
            center().id((if up { "step-up" } else { "step-down" }, id))
                .w_full().flex_1().cursor_default()
                .bg(rgb(if pressed { active } else { idle }))
                .when(!pressed, |n| n.hover(move |s| s.bg(rgb(hover))))
                .child(canvas(|_, _, _| (), move |bounds, _, w, _| {
                    let inset = (bounds.size.height * 0.2).round();
                    let base = if up { bounds.bottom() - inset } else { bounds.top() + inset };
                    let color = rgb(if pressed { pressed_ink } else { ink });
                    for i in 0..4 {
                        let y = if up { base - px(4. - i as f32) } else { base + px(3. - i as f32) };
                        let width = px(1. + 2. * i as f32);
                        let origin = point((bounds.center().x - width * 0.5).round(), y);
                        w.paint_quad(fill(Bounds::new(origin, size(width, px(1.))), color));
                    }
                }).size_full())
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                    s.press_number_step(id, focus.clone(), up, change, w, cx);
                    cx.stop_propagation();
                }))
                .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                    if e.pressed_button == Some(MouseButton::Left)
                        && let Some((slot, direction, _)) = s.repeat_mut()
                        && *slot == id && *direction != up {
                        *direction = up;
                        cx.notify();
                    }
                }))
                .on_mouse_up_out(MouseButton::Left, cx.listener(|s, _, _, cx| s.stop_number_repeat(cx)))
        };
        col().flex_none().w(px(15.)).h(px(line))
            .when(!focused, |n| n.opacity(0.).group_hover("number-input", |n| n.opacity(1.)))
            .child(step(true)).child(step(false))
    }
}
