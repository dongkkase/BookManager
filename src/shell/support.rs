//! Shared footer and help links, including the timing in AppSupportActions.css.
use super::*;

pub(crate) struct Action {
    icon: &'static str,
    title: &'static str,
    tip: &'static str,
    pub(crate) url: &'static str,
    accent: u32,
    tint: f32,
}

pub(crate) const ACTIONS: [Action; 4] = [
    Action {
        icon: "SupportStar", title: "스타로 응원하기",
        tip: "책 정리가 편해졌다면 GitHub에 스타를 남겨 주세요. 여러분의 응원이 새 기능을 만드는 힘이 돼요.",
        url: "https://github.com/dongkkase/BookManager", accent: 0xf2cf64, tint: 0.12,
    },
    Action {
        icon: "MugHeart", title: "개발자 후원하기",
        tip: "BookManager가 마음에 드셨나요? 커피 한 잔으로 개발을 응원해 주세요.",
        url: "https://buymeacoffee.com/dongkkase", accent: 0xef9a94, tint: 0.11,
    },
    Action {
        icon: "Apple", title: "App Store에서 Readive 다운로드",
        tip: "좋아하는 책, 어디서든 읽어 볼까요? App Store에서 Readive를 만나 보세요.",
        url: "https://apps.apple.com/app/apple-store/id6796676237?pt=822806&ct=bookmanager_app&mt=8",
        accent: 0xeef1f4, tint: 0.08,
    },
    Action {
        icon: "Android", title: "Google Play에서 Readive 다운로드",
        tip: "좋아하는 책, 어디서든 읽어 볼까요? Google Play에서 Readive를 만나 보세요.",
        url: "https://play.google.com/store/apps/details?id=com.devmore.readive&referrer=utm_source%3Dbookmanager%26utm_medium%3Dreferral%26utm_campaign%3Dbookmanager_app",
        accent: 0x3ddc84, tint: 0.12,
    },
];

#[derive(Default)]
pub(crate) struct Support {
    timer: Option<Task<()>>,
    hover: Option<usize>,
    next: usize,
    pulse: Option<(usize, Instant)>,
    burst: Option<(usize, Instant)>,
    active: Option<usize>,
    colors: [style::Visibility; 4],
    amounts: [f32; 4],
    guide: bool,
}

impl Desk {
    #[cfg(feature = "visual-checks")]
    pub(crate) fn support_probe(&self) -> (Option<usize>, bool) {
        (self.support.active, self.support.burst.is_some())
    }

    fn support_target(&self, w: &Window) -> Option<usize> {
        if self.support_in_guide() {
            self.support.hover.or_else(|| self.guide_support_focus())
        } else if self.menu == Menu::None {
            self.support.hover.or_else(|| self.keys.support_focus(w).filter(|_| w.last_input_was_keyboard()))
        } else { None }
    }

    pub(crate) fn advance_support(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        let guide = self.support_in_guide();
        if guide != self.support.guide {
            self.support = Support { guide, ..Support::default() };
        }
        if reduced {
            self.support.timer = None;
            self.support.next = 0;
        } else if !guide && !self.automated && self.support.timer.is_none() {
            self.support.timer = Some(cx.spawn_in(w, async move |desk, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(10)).await;
                    if desk.update_in(cx, |s, w, cx| {
                        if !w.is_window_active() || s.menu != Menu::None || s.support_in_guide()
                            || s.exit.active() || s.drag.is_some() || s.popup_transition.running()
                            || s.support_target(w).is_some() || cx.global::<settings::Motion>().reduced(cx) {
                            return;
                        }
                        s.support.pulse = Some((s.support.next, Instant::now()));
                        s.support.next ^= 1;
                        cx.notify();
                    }).is_err() { break; }
                }
            }));
        }
        let target = self.support_target(w);
        let state = &mut self.support;
        let now = Instant::now();
        if reduced || self.menu != Menu::None || target.is_some()
            || state.pulse.is_some_and(|(_, start)| now.duration_since(start) >= Duration::from_secs(1)) {
            state.pulse = None;
        }
        let active = target.or(state.pulse.map(|(i, _)| i));
        if active != state.active {
            state.burst = active.filter(|&i| i < 2).map(|i| (i, now));
            state.active = active;
        }
        if reduced || state.burst.is_some_and(|(_, start)| now.duration_since(start) >= Duration::from_millis(900)) {
            state.burst = None;
        }
        for (i, color) in state.colors.iter_mut().enumerate() {
            state.amounts[i] = color.frame(Some(i) == active, 150., reduced, w);
        }
        if state.burst.is_some() || state.pulse.is_some() { w.request_animation_frame(); }
    }

    pub(crate) fn support_actions(&self, named: bool, guide: Option<bool>, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut bar = row().flex_none().gap(px(2.));
        for (i, action) in ACTIONS.iter().enumerate() {
            if i == 2 { bar = bar.child(rule(c.line, 14.).mx(px(3.))); }
            let progress = self.support.burst.filter(|&(id, _)| id == i)
                .map(|(_, start)| (start.elapsed().as_secs_f32() / 0.9).min(1.));
            let amount = self.support.amounts[i];
            let color = mix(c.muted, action.accent, amount);
            let mut visual = center().relative().size(px(20.)).flex_none();
            if let Some(t) = progress {
                let accent = action.accent;
                visual = visual.child(canvas(|_, _, _| (), move |bounds, _, w, _| {
                    burst(bounds.center(), t, accent, w);
                }).absolute().size_full().left_0().top_0());
            }
            let size = [13.44, 18.48, 18., 18.][i];
            let scale = progress.map_or(1., icon_scale);
            let item = center().h(px(24.)).min_w(px(24.)).flex_none().gap(px(3.)).rounded(px(5.))
                .bg(rgba((action.accent << 8) | (amount * action.tint * 255.) as u32))
                .child(visual.when(scale > 0., |n| n.child(icon(action.icon, size, color)
                    .with_transformation(Transformation::scale(gpui::size(scale, scale))))))
                .when(named && i < 2, |n| n.pl(px(3.)).pr(px(8.))
                    .child(label(action.title, 11., 550., mix(c.muted, c.ink, amount))));
            let button = if let Some(dialog) = guide {
                self.guide_support_button(dialog, i, item, cx)
            } else {
                let url = action.url;
                click(item, ("support", i), cx, move |s, _, cx| s.open_help_link(url, cx))
            };
            bar = bar.child(explain(button.on_hover(cx.listener(move |s, on: &bool, _, cx| {
                if *on { s.support.hover = Some(i); }
                else if s.support.hover == Some(i) { s.support.hover = None; }
                cx.notify();
            })), action.tip, c));
        }
        bar
    }
}

fn value(t: f32, keys: &[(f32, f32)]) -> f32 {
    for pair in keys.windows(2) {
        let [(start, a), (end, b)] = pair else { unreachable!() };
        if t <= *end {
            let fraction = bezier((t - start) / (end - start), [0., 0., 0.58, 1.]);
            return a + (b - a) * fraction;
        }
    }
    keys.last().unwrap().1
}

fn icon_scale(t: f32) -> f32 {
    value(t, &[(0., 1.), (0.12, 0.), (0.22, 0.), (0.4, 1.25), (0.58, 1.)])
}

fn burst(center: Point<Pixels>, t: f32, accent: u32, w: &mut Window) {
    let unit = 0.84 * interface::scale();
    let circle = |x: f32, y: f32, diameter: f32| {
        let extent = px(diameter * unit);
        Bounds::new(center + point(px(x * unit) - extent / 2., px(y * unit) - extent / 2.), size(extent, extent))
    };
    if t < 0.45 {
        let scale = value(t, &[(0., 0.15), (0.28, 1.), (0.45, 1.2)]);
        let alpha = value(t, &[(0., 0.), (0.12, 0.9), (0.28, 0.85), (0.45, 0.)]);
        let color = mix(accent, 0xc7a2ef, value(t, &[(0.12, 0.), (0.28, 1.)]));
        let width = value(t, &[(0., 15.), (0.28, 4.), (0.45, 0.)]);
        w.paint_quad(gpui::outline(circle(0., 0., 30. * scale),
            rgba((color << 8) | (255. * alpha) as u32), BorderStyle::default())
            .corner_radii(px(15. * scale * unit)).border_widths(px(width * scale * unit)));
    }
    if t <= 0.2 { return; }
    let alpha = value(t, &[(0.2, 0.), (0.32, 1.), (0.65, 0.65), (1., 0.)]);
    let scale = value(t, &[(0.2, 0.35), (0.32, 0.9), (1., 1.35)]);
    for (size, dots) in [
        (2.5, [(0., -18., accent), (14., -11., 0xa7d8f5), (18., 4., 0xf7a8c3), (8., 17., 0xa4dfc4),
            (-9., 17., 0xd5b2f5), (-18., 3., accent), (-14., -12., 0xc7b4f5)]),
        (1.5, [(4., -17., 0xf7a8c3), (16., -7., accent), (16., 8., 0xa4dfc4), (5., 18., 0xa7d8f5),
            (-12., 14., accent), (-18., -1., 0xa7d8f5), (-10., -15., 0xf7a8c3)]),
    ] {
        for (x, y, color) in dots {
            w.paint_quad(fill(circle(x * scale, y * scale, size * scale),
                rgba((color << 8) | (255. * alpha) as u32)).corner_radii(px(size * scale * unit / 2.)));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn support_icons_settle_before_the_particles_disappear() {
        for (t, expected) in [(0., 1.), (0.15, 0.), (0.4, 1.25), (0.58, 1.), (1., 1.)] {
            assert!((super::icon_scale(t) - expected).abs() < 0.001);
        }
    }
}
