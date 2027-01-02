use super::*;
use super::input::Action;
use super::controls::Button;
use crate::keyboard::Controls;
use gpui::{div,img,rgb,rgba,Div,ElementId,MouseButton,Stateful,ObjectFit,IntoElement,FontWeight};

#[path="guide.rs"]
mod guide;
#[path="panels.rs"]
mod panels;
#[path="scroll_controls.rs"]
mod scroll_controls;
#[path="interaction_view.rs"]
mod interaction_view;
#[path="sound_view.rs"]
mod sound_view;

const WHITE:u32=0xffffff;

// The reader chrome inherits -0.015em from its 13px container, including
// descriptions set at 11px and 12px. It does not affect the book itself.
fn chrome_type(size: f32, weight: f32, ink: u32) -> Lettering {
    Lettering { size, weight, ink, spacing: -0.015 * 13. / size }
}
use super::annotations::MARKS;

pub(super) fn at(x:f32,y:f32,width:f32,height:f32)->Div {
    div().absolute().left(px(x)).top(px(y)).w(px(width)).h(px(height))
}

pub(super) fn zoom_reset_label(w: &Window) -> gpui::ShapedLine {
    chrome_type(12., 400., chrome().ink).shape_weighted(crate::interface::tr("리셋"), w)
}

fn reader_range_input(body: Div, rail: Div, filled: Div, thumb: Div, pressed: bool) -> Div {
    let normal = range_colors(chrome(), false, pressed);
    let hover = range_colors(chrome(), true, pressed);
    body.group("reader-range")
        .child(rail.rounded_full().bg(rgb(normal.background)).border_1().border_color(rgb(normal.rim))
            .group_hover("reader-range", |n| n.bg(rgb(hover.background)).border_color(rgb(hover.rim))))
        .child(filled.rounded_full().bg(normal.accent).border_1().border_color(rgb(normal.filled_rim))
            .group_hover("reader-range", |n| n.bg(hover.accent).border_color(rgb(hover.filled_rim))))
        .child(thumb.rounded_full().bg(normal.accent).hover(|n| n.bg(hover.accent)))
}

fn page_shadow(r: Rect, width: f32, pdf: bool, fading: bool) -> Div {
    let inset = (r.w - width) * 0.5;
    let shadow = if pdf { shadow(0x0000006b, 2., 14.) } else { shadow(0x0000008c, 1., 10.) };
    let node = at(inset, 0., width, r.h);
    if !fading { return node.shadow(shadow); }
    node.child(gpui::canvas(|_, _, _| (), move |frame, _, w, _| {
        let page = Bounds::new(frame.origin - point(px(inset), px(0.)), size(px(r.w), frame.size.height));
        crate::style::paint_outer_shadows(w, frame, page, Default::default(), &shadow);
    }).size_full())
}

pub(super) fn page_intersection(a: Rect, b: Rect) -> Option<Rect> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let w = (a.x + a.w).min(b.x + b.w) - x;
    let h = (a.y + a.h).min(b.y + b.h) - y;
    (w > 0. && h > 0.).then_some(Rect { x, y, w, h })
}

fn tap(cx:&Context<Reader>,id:impl Into<ElementId>,a:Action,node:Div)->Stateful<Div> {
    activate(Controls::target(node, id, cx), a, cx)
}

fn activate(node: Stateful<Div>, action: Action, cx: &Context<Reader>) -> Stateful<Div> {
    if crate::keyboard::is_passive() { return node; }
    node.cursor_pointer().on_click(cx.listener(move |r, _: &gpui::ClickEvent, w, cx| {
        cx.stop_propagation();
        // Like runToolbarAction, return shortcuts to the page after activation.
        if r.panel == Panel::None
            && matches!(action, Action::Adjacent(_) | Action::Move(_) | Action::Boundary(_) | Action::Page(_)
                | Action::Mode(_) | Action::Fit(_) | Action::Cover | Action::Direction | Action::ToggleTray | Action::FullScreen) {
            w.focus(&r.focus, cx);
        }
        r.action(action, w, cx);
    }))
}

fn voice_spinner(id: &'static str, size: f32, ink: u32, reduced: bool) -> gpui::AnyElement {
    use gpui::{AnimationExt, Transformation, radians};
    let glyph = icon("ReaderSpinner", size, ink);
    if reduced { return glyph.into_any_element(); }
    glyph.with_animation(id, gpui::Animation::new(std::time::Duration::from_millis(900))
        .repeat().with_max_fps(30.), |n, t| {
            n.with_transformation(Transformation::rotate(radians(t * std::f32::consts::TAU)))
        }).into_any_element()
}

fn cluster()->Div {
    row().flex_none().gap(px(1.)).px(px(2.)).h(px(34.)).rounded(px(9.)).bg(rgb(chrome().card)).border_1().border_color(rgb(chrome().line))
}

impl Reader {
    fn tool_button(&self, cx: &Context<Self>, id: &'static str, action: Action, active: bool,
        size: (f32, f32), content: impl FnOnce(u32) -> Div) -> Stateful<Div> {
        let c = chrome();
        let button = Button::Tool(id);
        let amount = button.amount(self);
        let ink = if active { c.accent } else { mix(c.muted, c.ink, amount) };
        let node = content(ink).w(px(size.0)).h(px(size.1)).flex_none()
            .rounded(px(if id == "pin" { 9. } else { 6. }))
            .bg(rgb(if active { c.tint } else { mix(c.bg, c.hover, amount) }));
        let node = node.when(self.scroller.auto && matches!(action, Action::Mode(Flow::Scroll)), |n| {
            let mut outline = shadow(0x00000066, 0., 0.);
            outline[0].spread_radius = px(1.);
            n.relative().child(div().absolute().top(px(3.)).right(px(3.)).size(px(5.))
                .rounded_full().bg(rgb(0xa2ecb6)).shadow(outline))
        });
        // ToolbarButton keeps the previous tab stop on a pointer press.
        // Keyboard activation still returns to its triggering button.
        let target = tap(cx, id, action, node)
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default());
        button.watch(target, cx)
    }

    fn toolbar_view(&self, layers: voice::Layers, w: &Window, cx: &Context<Self>)->Div {
        let title=self.session.name();
        let count=self.count();
        let layout = self.tool_layout();
        let c = chrome();
        let title_end = if self.voice.open { self.voice_title_end() } else { layout.title_end };
        let summary = if self.session.kind == "pdf" {
            format!("{} / {} · PDF", self.page + 1, count)
        } else if self.scrolling() {
            format!("{}%", self.percent())
        } else {
            format!("{} / {} · {}%", self.page + 1, count, self.percent())
        };
        let mut bar = div().relative().w_full().flex_none().h(px(layout.height)).bg(rgb(c.bg))
            .border_b_1().border_color(rgb(c.line))
            .child(at(15., 8., 34., 34.).child(self.tool_button(cx, "pin", Action::Toolbar,
                self.toolbar || self.peek, (34., 34.), |ink| center().child(icon("toolbar", 16., ink)))
                .map(|n| explain(n, if self.toolbar { "툴바 숨기기 (Tab)" } else { "툴바 표시 (Tab)" }, c))))
            .child(at(layout.title_start, 7., (title_end - layout.title_start).max(0.), 36.)
                .flex().items_center().overflow_hidden().gap(px(if self.viewport.w <= 900. { 6. } else { 12. }))
                .child(line(title, 14., 800., c.ink).min_w_0())
                .when(count > 0, |n| n.child(label(summary, 11., 400., c.muted).flex_none()))
                .map(|n| explain(n.id("reader-title"), self.session.path().to_string_lossy().into_owned(), c)));
        // Only the two control groups move. Keep the title and pin stationary.
        let layer = |x, alpha| at(x, 0., self.viewport.w, layout.height).opacity(alpha);
        let book = || self.book_controls(layer(-6. * (1. - layers.tools), layers.tools), cx);
        let speech = || self.voice_toolbar(layer(6. * (1. - layers.speech), layers.speech), w, cx);
        if self.voice.open {
            if layers.tools > 0. { bar = bar.child(crate::keyboard::passive(book)); }
            bar.child(speech())
        } else {
            if layers.speech > 0. { bar = bar.child(crate::keyboard::passive(speech)); }
            bar.child(book())
        }
    }

    fn book_controls(&self, mut bar: Div, cx: &Context<Self>) -> Div {
        let epub=self.session.reflowable();
        let count=self.count();
        let prev=self.can_step(-1);
        let next=self.can_step(1);
        let layout=self.tool_layout();
        let c=chrome();
        let rtl = self.reversed_arrows();
        let dir = if rtl { -1 } else { 1 };
        let button = |id, name, action, active, enabled: bool| {
            let content = |ink| center().child(icon(name, 14., ink));
            if !enabled {
                return content(c.muted).w(px(layout.button)).h(px(28.)).flex_none().opacity(0.45);
            }
            div().flex_none().child(self.tool_button(cx, id, action, active, (layout.button, 28.), content)
                .when_some(guide::tooltip(id, action, active), |n, hint| explain(n, hint, c)))
        };
        let group = || cluster().gap(px(layout.gap)).bg(rgb(c.bg));
        let place = |i: usize, child: Div| {
            let slot = layout.slots[i];
            at(slot.x, slot.y, slot.w, 34.).flex().items_center().justify_center().child(child)
        };
        let on_last = count == 0 || self.at_end();
        bar = bar.child(place(0, group()
            .child(button("file-prev", "ReaderAnglesLeft", Action::Adjacent(-1), false, self.session.index > 0 && !self.adjacent.loading))
            .child(button("file-next", "ReaderAnglesRight", Action::Adjacent(1), false, self.has_next_file() && !self.adjacent.loading))))
            .child(place(1, group()
                .child(button("first", "ReaderBackwardStep", Action::Boundary(rtl), false, if rtl { !on_last } else { prev }))
                .child(button("prev", "ReaderAngleLeft", Action::Move(-dir), false, if rtl { next } else { prev }))
                .child(button("next", "ReaderAngleRight", Action::Move(dir), false, if rtl { prev } else { next }))
                .child(button("last", "ReaderForwardStep", Action::Boundary(!rtl), false, if rtl { prev } else { !on_last }))));
        if self.has_fit_choices() {
            let mut fit = group();
            for (name, f) in [("fit_width_or_height", Fit::Width), ("fit_height", Fit::Height),
                ("show_full_size", Fit::Full), ("fit_to_page", Fit::Actual)] {
                fit = fit.child(button(name, name, Action::Fit(f), self.prefs.fit == f, true));
            }
            bar = bar.child(place(2, fit));
        }
        let mut mode = group();
        for (name, m) in [("read_mode_auto_page", Flow::Auto), ("read_mode_one_page", Flow::Single),
            ("read_mode_double_page", Flow::Spread), ("read_mode_scroll", Flow::Scroll)] {
            mode = mode.child(button(name, name, Action::Mode(m), self.prefs.mode == m, true));
        }
        let zoom = self.tool_button(cx, "zoom-menu", Action::Panel(Panel::Zoom), self.panel == Panel::Zoom, (89., 28.),
            |ink| center().gap(px(12.)).child(icon("ReaderMagnifyingGlassPlus", 14., ink))
                .child(label(self.zoom_label(), 12., 600., ink)));
        bar = bar.child(place(toolbar::ZOOM, group().w(px(95.)).when(!crate::keyboard::is_passive(), |n| n.on_scroll(cx.listener(Self::zoom_wheel)))
            .child(explain(zoom, "확대/축소 (+ / -)", c))))
            .child(place(4, mode));
        if epub {
            bar = bar.child(place(5, div().child(self.tool_button(cx, "speech", Action::Voice(voice::Cmd::Open),
                false, (48., 28.), |ink| center().child(label("TTS", 12., 600., ink)))
                .map(|n| explain(n, "TTS 메뉴", c)))));
        }
        if self.session.kind == "comic" {
            let reverse = self.tray_rtl();
            bar = bar.child(place(6, button(if reverse { "rtl" } else { "ltr" }, "left_read", Action::Direction, reverse, true)))
                .child(place(8, div().child(self.tool_button(cx, "cover-first", Action::Cover,
                    self.prefs.cover_alone, (layout.slots[8].w - 2., 28.),
                    |ink| center().child(label("Cover", 12., 600., ink)))
                    .map(|n| explain(n, "첫 장 단독 표시", c)))));
        }
        bar.child(place(7, button("tray-toggle", "slide_navigation", Action::ToggleTray, self.prefs.tray, true)))
            .when(self.session.kind != "comic", |n| n.child(place(9,
                button("find", "list_search", Action::Navigation, self.sides.navigation != Panel::None, true))))
            .child(place(toolbar::MARKS, button("bookmark", "ReaderBookmark", Action::Panel(Panel::BookmarkMenu), self.panel == Panel::BookmarkMenu, count > 0)))
            .child(place(11, button("fullscreen", "full_screen", Action::FullScreen, false, true)))
            .child(place(12, button("help", "help", Action::Panel(Panel::Help), self.panel == Panel::Help, true)))
            .child(place(13, button("settings", "ReaderGear", Action::Panel(Panel::Settings), self.sides.settings, true)))
    }

    fn percent(&self)->usize {
        if self.scrolling() {return (self.scroll_percent()*100.).round() as usize;}
        ((self.page+1) as f32*100./self.count().max(1) as f32).round().min(100.) as usize
    }

    fn tray_outline() -> Vec<gpui::BoxShadow> {
        let mut edge = shadow((chrome().accent << 8) | 255, 0., 0.);
        edge[0].spread_radius = px(1.);
        edge
    }

    fn tray_shadow(t: f32) -> Vec<gpui::BoxShadow> {
        if t >= 1. { return Self::tray_outline(); }
        let mut shadows = chrome().card_shadow();
        if t > 0. {
            for layer in &mut shadows { layer.color = layer.color.opacity(1. - t); }
            let mut ring = Self::tray_outline();
            ring[0].color = ring[0].color.opacity(t);
            shadows.extend(ring);
        }
        shadows
    }

    fn tray_cell(&self,i:usize,cx:&Context<Self>)->Div {
        let last=self.end_of(i);
        let wide=last!=i;
        let width=if wide {110.}else{68.};
        let c = chrome();
        let mut pages = row().w_full().h(px(70.)).flex_none().justify_center().overflow_hidden()
            .when(self.session.reflowable(), |n| n.bg(rgb(0x191919)).gap(px(1.)))
            .when(!self.session.reflowable() && wide, |n| n.bg(rgb(0x101010)).gap(px(1.)).px(px(3.)));
        for n in i..=last {
            let j=if self.tray_rtl() {last-(n-i)}else{n};
            if self.session.reflowable() {
                let number = if wide { 11. } else { 13. };
                let preview = crate::interface::size(if wide { 9. } else { 10. });
                pages = pages.child(col().flex_1().min_w_0().h(px(70.)).overflow_hidden()
                    .px(px(if wide { 4. } else { 6. })).py(px(if wide { 6. } else { 7. })).gap(px(if wide { 3. } else { 4. }))
                    .child(label(format!("{}", j + 1), number, 700., 0xf2f2f2).flex_none()
                        .line_height(px(crate::interface::size(number))))
                    .child(div().w_full().min_h_0().max_h(px(42.)).overflow_hidden().text_size(px(preview))
                        .line_height(px(preview * 1.2)).text_color(rgb(0xaaaaaa))
                        .child(self.tray_caption(j))));
            } else {
                let key=self.thumbnail(j);
                pages=pages.child(center().flex_1().min_w_0().h(px(70.)).bg(rgb(0xffffff))
                    .when_some(self.cache.get(&key),|d,t|d.child(img(t.image.clone()).size_full().object_fit(ObjectFit::Contain))));
            }
        }
        let caption=if wide {format!("{}–{}",i+1,last+1)}else{format!("{}",i+1)};
        let button = Button::Tray("tray", i);
        let t = button.amount(self);
        let cell = col().w(px(width)).h(px(86.)).flex_none().rounded(px(6.)).overflow_hidden()
            .border_1().border_color(rgb(mix(c.line, c.accent, t)))
            .bg(rgb(mix(c.bg, c.tint, t))).shadow(Self::tray_shadow(t)).child(pages)
            .child(center().h(px(16.)).flex_none().w_full()
                .child(label(caption, 10., 400., mix(c.ink, c.accent, t))));
        // Clip the image at the card corners, but leave room for the keyboard outline.
        let target = tap(cx, ("tray", i), Action::Page(i), div().size_full().child(cell));
        div().w(px(width)).h(px(86.)).flex_none().child(button.watch(target, cx))
    }

    fn tray(&self, cx: &Context<Self>) -> Div {
        let c = chrome();
        let btn = |id, name, action, width: f32, enabled| {
            let key = Button::Tray(id, 0);
            let t = if enabled { key.amount(self) } else { 0. };
            let node = center().w(px(width)).h(px(44.)).rounded(px(12.))
                .bg(rgb(mix(c.bg, c.tint, t))).shadow(Self::tray_shadow(t))
                .border_1().border_color(rgb(mix(c.line, c.accent, t)))
                .child(icon(name, if width > 40. { 18. } else { 12. }, mix(c.ink, c.accent, t)));
            if enabled {
                div().flex_none().child(key.watch(tap(cx, id, action, node), cx)
                    .when_some(guide::page_hint(action, self.reversed_arrows()), |n, hint| explain(n, hint, c)))
            } else { node.opacity(0.3) }
        };
        let rtl=self.tray_rtl();
        let cells = self.strip_cells(4).take_while(|_| self.initial_render.is_none()).map(|(i, offset)| {
            let width = self.tray_step(i) - 10.;
            let x = if rtl { self.tray_width() - offset - width } else { offset };
            // Center the strip on the inner 89px, then round half pixels
            // down the screen as Chromium does for thumbnail borders.
            at(x + 24., 3., width, 86.).child(self.tray_cell(i, cx))
        });
        let dir=if rtl {-1}else{1};
        let left=self.can_step(-dir);
        let right=self.can_step(dir);
        let on_last = self.count() == 0 || self.at_end();
        let (l, r) = self.tray_inset();
        let fade = |angle| gpui::linear_gradient(angle, gpui::linear_color_stop(rgb(c.panel), 0.),
            gpui::linear_color_stop(rgba(c.panel << 8), 1.));
        let strip = div().relative().flex_1().min_w_0().h(px(90.)).overflow_hidden()
            .on_scroll(cx.listener(|s, e: &gpui::ScrollEvent, _, cx| {
                let delta = e.delta.pixel_delta(px(42.));
                s.move_strip(delta.x.into(), delta.y.into());
                cx.notify();
                cx.stop_propagation();
            }))
            .children(cells)
            .child(div().absolute().top_0().bottom_0().left_0().w(px(24.)).bg(fade(90.)))
            .child(div().absolute().top_0().bottom_0().right_0().w(px(24.)).bg(fade(270.)));
        row().tab_group().tab_index(3).tab_stop(false).w_full().h(px(116.)).flex_none()
            .pl(px(l)).pr(px(r)).pt(px(14.)).pb(px(12.)).gap(px(4.)).bg(rgb(c.panel))
            .border_t_1().border_color(rgb(c.line)).shadow(c.card_shadow())
            .child(row().flex_none().gap(px(6.))
                .child(btn("tray-first","ReaderBackwardStep",Action::Boundary(rtl),32.,if rtl { !on_last } else { left }))
                .child(btn("tray-prev","ReaderAngleLeft",Action::Move(-dir),44.,left)))
            .child(strip)
            .child(row().flex_none().gap(px(6.))
                .child(btn("tray-next","ReaderAngleRight",Action::Move(dir),44.,right))
                .child(btn("tray-last","ReaderForwardStep",Action::Boundary(!rtl),32.,if rtl { right } else { !on_last })))
    }

    fn footer(&self,cx:&Context<Self>)->Div {
        let button = Button::Tray("collapse", 0);
        let t = if self.prefs.tray { 1. } else { button.amount(self) };
        let position_bar::Bar { start: x, width, field, total, gap } = self.position_bar();
        let page=self.indicated_page(cx);
        let progress=self.progress_x(page);
        let radius = position_bar::KNOB_RADIUS;
        let (offset,fill)=if self.tray_rtl() {(progress,width-progress)} else {(0.,progress)};
        let slider = reader_range_input(div().relative().flex_none().w(px(width)).h(px(24.)),
            at(1., 8., width - 2., 8.), at(offset.max(1.), 8., (fill - 1.).max(0.), 8.),
            at(progress - radius, 12. - radius, radius * 2., radius * 2.),
            matches!(self.drag, Some(Drag::Slider(..))));
        let percent=if self.can_seek() {
            format!("{}%",((page+1) as f32*100./self.count() as f32).round() as usize)
        }else{"–".to_owned()};
        let input=if !self.can_seek() {div().into_any_element()}
            else if matches!(self.drag,Some(Drag::Slider(..))) {
                label((page+1).to_string(),12.,600.,chrome().ink).into_any_element()
            } else { TextInput::padded(&self.page_input, center().size_full()).into_any_element() };
        row().tab_group().tab_index(2).tab_stop(false).w_full().h(px(42.)).flex_none().bg(rgb(chrome().bg)).border_t_1().border_color(rgb(chrome().line))
            .pl(px(x-field-total))
            .child(center().relative().flex_none().w(px(field)).h(px(28.)).rounded(px(6.)).bg(rgb(chrome().soft)).border_1().border_color(rgb(chrome().line))
                .when(self.position_focused, |n| n.child(at(-3., -3., field + 6., 34.).rounded(px(8.))
                    .border_2().border_color(rgb(chrome().accent))))
                .px(px(5.)).text_size(px(crate::interface::size(12.))).text_color(rgb(chrome().ink)).font_weight(FontWeight(600.))
                .child(input))
            .child(row().flex_none().w(px(total)).pl(px(gap)).child(label(if self.can_seek(){format!("/ {}",self.count())}else{"/ –".into()},12.,500.,chrome().muted)))
            .child(if self.can_seek() && self.count() > 1 {
                Controls::target(slider, "scrubber", cx)
            } else {
                slider.id("scrubber")
            }
                .when(self.can_seek() && self.count()>1,|node|node.cursor_pointer())
                .on_mouse_down(MouseButton::Left,cx.listener(|s,e:&gpui::MouseDownEvent,w,cx|{
                    s.start_seek(e.position.x.into(),w,cx);
                    cx.stop_propagation();
                })))
            .child(label(percent, 12., 700., chrome().accent).ml(px(gap + 10.)).flex_none())
            .child(grow())
            .child(button.watch(tap(cx, "collapse", Action::ToggleTray, center().flex_none().w(px(38.)).h(px(32.))
                .bg(rgb(mix(chrome().soft, chrome().tint, t))).rounded(px(8.))
                .child(icon(if self.prefs.tray { "ReaderAngleDown" } else { "ReaderAngleUp" }, 14.,
                    mix(chrome().muted, chrome().accent, t)))), cx)
                .focus_visible(|n| n.bg(rgb(chrome().tint)))
                .map(|n| explain(n, if self.prefs.tray { "페이지 네비게이션 닫기" } else { "페이지 네비게이션 열기" }, chrome())))
            .child(div().w(px(14.+self.inset().1)))
    }


    fn overlays(&self,mut node:Div,place:Place,text:&Text)->Div {
        let page=place.index;
        let logical=self.meta.sizes[page];
        let dx=place.rect.w/logical.w;
        let dy=place.rect.h/logical.h;
        for rect in text.links.iter().map(|(r,_)|r).chain(text.sites.iter().map(|(r,_)|r))
            .chain(text.illustrations.iter().map(|(r,_)|r)).take(512) {
            node=node.child(at(rect.x*dx,rect.y*dy,rect.w*dx,rect.h*dy).cursor_pointer());
        }
        for (rect,t) in text.toggles.iter().take(64) {
            node=node.child(at(rect.x*dx,rect.y*dy,rect.w*dx,rect.h*dy).flex().items_center().justify_center()
                .rounded(px(5.*dx)).bg(rgba(0x30608022)).border_1().border_color(rgb(0x6c8fa4)).gap(px(6.*dx))
                .cursor_pointer().overflow_hidden()
                .child(icon(if t.checked {"ChevronDown"}else{"ChevronRight"},14.*dx,self.layout.ink))
                .child(label(if t.checked {"접기"}else{"펼치기"},12.*dy,600.,self.layout.ink)));
        }
        for cue in text.cues.iter().filter(|c|c.button).take(64) {
            node=node.child(self.sound_inline(cue,dx,dy));
        }
        if let Some(key) = self.selection_key(place)
            && let Some(range) = self.selection_range(page, text) {
            let image = self.cache.get(&key).map(|tile| tile.image.clone());
            let clips = text.oriented_boxes(range.start, range.end).into_iter()
                .map(|(r, direction)| self.selection_box(r, direction)).collect::<Vec<_>>();
            let tint = rgba(key.selection.map_or(chrome().accent, |(paper, _)| paper) << 8 | 0x70);
            // One raster per page and theme. Dragging only moves the clips.
            node = node.child(gpui::canvas(|_, _, _| (), move |bounds, _, w, _| {
                for r in clips {
                    let clip = Bounds::new(bounds.origin + point(px(r.x * dx), px(r.y * dy)), size(px(r.w * dx), px(r.h * dy)));
                    if let Some(layer) = &image {
                        let _ = w.paint_image(clip, bounds, Default::default(), layer.clone(), 0, false);
                    } else {
                        w.paint_quad(gpui::fill(clip, tint));
                    }
                }
            }).absolute().inset_0().size_full());
        }
        for (rect, color) in self.annotations(page, text) {
            node = node.child(at(rect.x*dx, rect.y*dy, rect.w*dx, rect.h*dy)
                .bg(rgba(color)).rounded(px(1.5)));
        }
        node
    }

    fn sheet(&self,p:Place)->Div {
        let r=p.rect;
        let tile=self.cache.get(&p.key).or_else(||self.cache.iter()
            .filter(|(k,_)|k.index==p.index && k.band==p.key.band && !k.small && k.selection.is_none()).max_by_key(|(_,v)|v.used).map(|(_,t)|t));
        let mut sheet=at(r.x,r.y,r.w,r.h);
        if self.invalid.contains(&p.key) {
            sheet=sheet.child(center().size_full().bg(rgb(0x202020))
                .child(label("이 그림을 읽지 못했습니다. 다음 쪽으로 이동할 수 있습니다.",13.,500.,0xdddddd)));
        } else if let Some(t)=tile {
            if !self.scrolling() && !self.pdf_flipbook() && self.first_of(p.index) == self.end_of(p.index)
                && matches!(self.session.kind, "comic" | "pdf") {
                let fading = self.animation.as_ref().is_some_and(|a| a.effect == Effect::Fade);
                sheet = sheet.child(page_shadow(r, self.light_frame(p).w, self.session.kind == "pdf", fading));
            }
            let surface=div().relative().size_full().overflow_hidden()
                .child(img(t.image.clone()).size_full().object_fit(ObjectFit::Fill));
            sheet=sheet.child(self.overlays(surface,p,&t.text));
        } else {
            sheet=sheet.child(center().size_full().bg(rgb(0x202020))
                .child(label("쪽을 불러오는 중",13.,500.,0xcccccc)));
        }
        if self.page_number_visible() {
            sheet=sheet.child(at(0.,r.h+6.,r.w,16.).flex().justify_center()
                .child(label((p.index+1).to_string(),11.,400.,0xbdbdbd)));
        }
        sheet
    }

    // The turning canvas and the stationary pages share the same book edges.
    fn book_layer(&self, x: f32, y: f32, layer: Div) -> Div {
        let layer = layer.absolute();
        if !self.pdf_flipbook() { return layer.left(px(x)).top(px(y)); }
        let frame = self.flipbook_bounds();
        at(frame.x, frame.y, frame.w, frame.h).overflow_hidden()
            .child(layer.left(px(x - frame.x)).top(px(y - frame.y)))
    }

    fn spread_layer(&self,i:usize,offset:f32,alpha:f32)->Div {
        let area = self.stage();
        let layer = div().w(px(area.w)).h(px(area.h)).opacity(alpha)
            .children(self.places(i).into_iter().map(|p| self.sheet(p)));
        self.book_layer(offset, 0., layer)
    }

    fn fading_spread(&self, target: usize, progress: f32) -> Div {
        let area = self.stage();
        let mut layer = at(0., 0., area.w, area.h);
        let next = self.places(target);
        for page in self.places(self.page) {
            let rect = page.rect;
            let mut opacity = 1. - progress;
            // CSS plus-lighter keeps the overlap at full brightness. With
            // source-over, paint the cached image under just that area so
            // uncovered page edges still fade into the ambient light.
            if let Some(tile) = self.cache.get(&page.key) {
                for clip in next.iter().filter_map(|p| page_intersection(rect, p.rect)) {
                    if clip.w == rect.w && clip.h == rect.h && !self.page_number_visible() {
                        opacity = 1.;
                        break;
                    }
                    layer = layer.child(at(clip.x, clip.y, clip.w, clip.h).overflow_hidden()
                        .child(at(rect.x - clip.x, rect.y - clip.y, rect.w, rect.h)
                            .child(img(tile.image.clone()).size_full().object_fit(ObjectFit::Fill))));
                }
            }
            layer = layer.child(self.sheet(page).opacity(opacity));
        }
        layer.child(at(0., 0., area.w, area.h).opacity(progress)
            .children(next.into_iter().map(|p| self.sheet(p))))
    }

    // Embedded links and controls are outside the page's middle-click action.
    // Cancel a press that started on the page but ended on a control, too.
    fn body_control<T: gpui::InteractiveElement>(node: T, cx: &Context<Self>) -> T {
        node.on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Middle, cx.listener(|s, _, _, cx| {
                s.wheel_buttons.release(MouseButton::Middle);
                cx.stop_propagation();
            }))
    }

    fn book(&mut self,w:&mut Window,cx:&mut Context<Self>)->Div {
        let area=self.stage();
        if self.initial_render.is_some() && (self.count() == 0 || self.session.kind == "epub") {
            return div().w_full().h(px(area.h)).flex_none().bg(rgb(self.prefs.backdrop()));
        }
        let mut book=div().relative().w_full().h(px(area.h)).flex_none().overflow_hidden()
            .bg(rgb(self.prefs.backdrop()))
            .on_mouse_down(MouseButton::Left,cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(|s, _, w, _| {
                w.prevent_default();
                s.wheel_buttons.press(MouseButton::Middle);
            }))
            .on_mouse_up_out(MouseButton::Middle, cx.listener(|s, _, _, _| { s.wheel_buttons.release(MouseButton::Middle); }))
            .on_mouse_up(MouseButton::Middle, cx.listener(|s, _, w, cx| {
                if s.wheel_buttons.release(MouseButton::Middle) {
                    w.prevent_default();
                    s.action(Action::FullScreen, w, cx);
                }
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(|s, _, _, _| s.wheel_buttons.press(MouseButton::Right)))
            .on_mouse_up(MouseButton::Left, cx.listener(|s, _, _, _| { s.wheel_buttons.release(MouseButton::Left); }))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|s, _, _, _| { s.wheel_buttons.release(MouseButton::Left); }))
            .on_mouse_up_out(MouseButton::Right, cx.listener(|s, _, _, _| { s.wheel_buttons.release(MouseButton::Right); }))
            .on_mouse_up(MouseButton::Right, cx.listener(|s, e: &gpui::MouseUpEvent, w, cx| {
                if !s.wheel_buttons.release(MouseButton::Right) { return; }
                let point = (e.position.x.into(), f32::from(e.position.y) - s.titlebar);
                if s.comic_menu(point.0, point.1, w, cx) {
                    cx.notify();
                } else if s.selection.is_some() && s.selected().is_some_and(|(_, _, _, text)| !text.trim().is_empty()) {
                    s.selection_point = point;
                    if s.panel != Panel::Selection(Lookup::Menu) {
                        s.action(Action::Panel(Panel::Selection(Lookup::Menu)), w, cx);
                    }
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(Self::wheel));
        book = self.ambient_layers(book, w, cx);
        if self.fatal {
            let reason=if self.empty_epub {"이 EPUB에는 표시할 본문이나 그림이 없습니다."}
                else {"이 책을 표시할 수 없습니다. 파일 손상, 암호화와 지원 형식을 확인해 주세요."};
            book=book.child(center().size_full().child(label(reason,15.,500.,WHITE)));
        } else if self.count()==0 {
            book=book.child(center().size_full().child(label("책을 불러오는 중…",14.,500.,WHITE)));
        } else if let Some((image,r))=self.curl_picture(w,cx) {
            let layer = div().w(px(r.w)).h(px(r.h)).child(img(image).size_full().object_fit(ObjectFit::Fill));
            #[cfg(feature = "visual-checks")]
            let layer = layer.when_some(self.check.as_ref(), |layer, check| {
                let clip = check.turn_clip.clone();
                layer.child(gpui::canvas(|_, _, _| (), move |_, _, w, _| {
                    let area = w.content_mask().bounds.size;
                    clip.set([f32::from(area.width), f32::from(area.height)]);
                }).absolute().size_full())
            });
            book = book.child(self.book_layer(r.x, r.y, layer));
            if self.page_number_visible() {
                for p in self.places(self.page) {
                    book=book.child(at(p.rect.x,p.rect.y+p.rect.h+6.,p.rect.w,16.).flex().justify_center()
                        .child(label((p.index+1).to_string(),11.,400.,0xbdbdbd)));
                }
            }
        } else if let Some(a)=&self.animation && self.ready(a.target) && a.effect!=Effect::None {
            let pos=a.progress;
            if a.effect == Effect::Fade && self.prefs.immersive {
                book = book.child(self.fading_spread(a.target, pos));
            } else if a.effect==Effect::Fade {
                book=book.child(self.spread_layer(self.page,0.,1.)).child(self.spread_layer(a.target,0.,pos));
            } else {
                let distance=area.w*if a.left {-1.}else{1.};
                book=book.child(self.spread_layer(self.page,-pos*distance,1.))
                    .child(self.spread_layer(a.target,(1.-pos)*distance,1.));
            }
        } else {
            book=book.child(self.spread_layer(self.page,0.,1.));
            book = self.body_targets(book, w, cx);
        }
        if self.scrolling() && self.scroll_limit()>0. {
            let (top,height)=self.thumb();
            let button = Button::ScrollThumb;
            let t = button.amount(self);
            let inset = if button.hovered(self) { 0. } else { 2. };
            let thumb = at(area.w - 10., top, 10., height).id("reader-scroll-thumb")
                .child(at(inset, inset, 10. - 2. * inset, height - 2. * inset)
                    .rounded_full().bg(rgb(mix(chrome().edge, chrome().disabled, t))));
            book = book.child(Self::body_control(button.watch(thumb, cx), cx));
        }
        book
    }
}

impl Render for Reader {
    fn render(&mut self,w:&mut Window,cx:&mut Context<Self>)->impl IntoElement {
        use crate::{recovery,telemetry::{Area,Format}};
        let _fonts = crate::interface::window_fonts();
        self.sync_lookup();
        if !self.recovery.failed{
            if let Some(view)=recovery::attempt(||{
                #[cfg(feature="visual-checks")]
                self.recovery.check();
                let mut controls = std::mem::take(&mut self.controls);
                let keyboard = controls.remember_focus(w, cx);
                let active = controls.current(w);
                let focused = active.is_some();
                let speech_hint = keyboard && self.voice.open
                    && active.is_some_and(|(id, _)| id.starts_with("tts-") || id == "voice-preview");
                self.typefaces.focused = match active {
                    Some(("typeface", _)) if self.typefaces.open => controls.index(w),
                    _ => None,
                };
                self.sides.focused_chapter = match active {
                    Some(("nav-entry", _)) if self.sides.navigation == Panel::Contents => controls.index(w),
                    _ => None,
                };
                let focused_thumb = match active {
                    Some(("tray", _)) if keyboard => controls.index(w),
                    _ => None,
                };
                self.chrome_motion.buttons.selection_focus = match active {
                    Some(("mark", _)) if keyboard => controls.index(w).map(|i| Button::Panel("mark", i)),
                    Some(("selection-action", _)) if keyboard => controls.index(w).map(|i| Button::Panel("selection-action", i)),
                    Some(("lookup-choice", _)) if keyboard => controls.index(w).map(|i| Button::Panel("lookup-choice", i)),
                    _ => None,
                };
                let audio_focus = keyboard && active.is_some_and(|(name, _)| name == "epub-audio");
                let mut content = controls.render(chrome().accent, || self.render_body(focused_thumb, audio_focus, w, cx));
                if let Some(menu) = self.style_popup(&controls, w, cx) {
                    content = content.child(menu);
                }
                if let Some(menu) = self.scroll_popup(&controls, w, cx) {
                    content = content.child(menu);
                }
                if let Some(menu) = self.track_popup(&controls, w, cx) {
                    content = content.child(menu);
                }
                if (w.last_input_was_keyboard() || speech_hint) && let Some((bounds, text)) = controls.hint(w) {
                    content = content.child(gpui::deferred(placed_tooltip(bounds, text, chrome(), w)));
                }
                let content = content.into_any_element();
                self.controls = controls;
                if self.site_needs_focus(w) {
                    // The control can receive focus only after the first layout.
                    cx.on_next_frame(w, |r, w, cx| {
                        if r.site_needs_focus(w) { r.controls.focus("site-cancel", w, cx); }
                    });
                }
                if self.voice.focus_selected && self.panel == Panel::Speech && self.voice.sheet == voice::Sheet::Voices {
                    cx.on_next_frame(w, |s, w, cx| {
                        s.voice.focus_selected = false;
                        if s.panel == Panel::Speech && s.voice.sheet == voice::Sheet::Voices {
                            let row = s.voice.settings.engine as usize * 10000 + s.voice.voice_index();
                            s.controls.focus_index("voice-select", row, w, cx);
                            if let Some(bounds) = s.controls.indexed_bounds("voice-select", row) {
                                crate::keyboard::reveal_nearest(&s.panel_scroll, bounds, px(0.));
                            }
                            cx.notify();
                        }
                    });
                }
                // A reset or a mode switch can remove the control that received
                // the key. Keep the next Escape on the viewer's dispatch path.
                if focused && self.controls.current(w).is_none() {
                    self.focus.focus(w, cx);
                }
                if self.automated { self.probe_render(w,cx); }
                content
            }){return crate::titlebar::frame(w, view);}
            self.recovery.fail(Area::Viewer,Some(Format::book(self.session.path())));
            self.focus.focus(w,cx);
        }
        let view = recovery::panel(Area::Viewer,chrome(),cx,Self::handle_failure)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|s,e:&gpui::KeyDownEvent,w,cx|{
                if !e.is_held && matches!(e.keystroke.key.as_str(),"enter"|"escape"){
                    s.handle_failure(e.keystroke.key=="enter",w,cx);
                }
            }));
        crate::titlebar::frame(w, view)
    }
}

impl Reader {
    fn opening_indicator(&self, refresh: bool, reduced: bool, cx: &Context<Self>) -> Div {
        let c = chrome();
        let mut card = center().relative().p(px(10.)).rounded(px(14.)).bg(rgb(c.card)).shadow(c.floating_shadow());
        if reduced {
            card = card.child(label("로딩 중...", 13., 400., c.ink).line_height(px(crate::interface::size(13.) * 1.5)));
        } else {
            card = card.child(div().size(px(112.)).child(crate::custom_media::loading::Indicator("viewer-loading")));
        }
        if refresh && !self.adjacent.loading {
            let key = Button::Panel("reader-refresh", 0);
            let alpha = (191. + 39. * key.amount(self)).round() as u32;
            let button = center().px(px(16.)).py(px(8.)).border_1().border_color(rgba(0xffffff4d))
                .rounded(px(5.)).bg(rgba(alpha)).child(label("새로고침", 13., 400., WHITE));
            let retry = tap(cx, "reader-refresh", Action::Adjacent(0), button);
            card = card.child(div().absolute().top(gpui::relative(1.)).mt(px(12.)).flex_none().child(key.watch(retry, cx)));
        }
        #[cfg(feature = "visual-checks")]
        let card = card.when_some(self.check.as_ref(), |card, check| {
            let target = check.opening.clone();
            card.on_children_prepainted(move |children, _, _| {
                if let Some(content) = children.first() {
                    let retry = children.get(1);
                    target.set(Some([content.size.width, content.size.height,
                        retry.map_or(px(0.), |b| b.top() - content.bottom()),
                        retry.map_or(px(0.), |b| b.center().x - content.center().x)].map(f32::from)));
                }
            })
        });
        center().absolute().inset_0().child(card)
    }

    fn handle_failure(&mut self,retry:bool,w:&mut Window,cx:&mut Context<Self>){
        if retry{self.recovery.failed=false;cx.notify();}
        else {self.finish();w.remove_window();}
    }

    fn render_body(&mut self, focused_thumb: Option<usize>, audio_focus: bool, w: &mut Window, cx: &mut Context<Self>) -> Div {
        self.titlebar = crate::titlebar::height(w).into();
        let dims=crate::titlebar::viewport(w);
        let viewport=Size{w:dims.width.into(),h:dims.height.into()};
        if self.viewport!=viewport || self.scale!=w.scale_factor() {
            self.viewport=viewport;
            self.scale=w.scale_factor();
            self.resize_layout(w,cx);
        }
        self.restore_side();
        self.sync_position_bar(w,cx);
        if self.strip.width != self.tray_width() { self.follow_tray(); }
        self.detect_strip(w,cx);
        self.advance_scroll(w,cx);
        self.load_visible(w,cx);
        self.advance_opening(w, cx);
        self.advance(w,cx);
        self.update_end_hint(cx);
        self.sound_tick(w,cx);
        let book=self.book(w,cx);
        let reduced = self.reduce(cx);
        let dropdown = if self.paper_open { Some(menus::Dropdown::Paper) }
            else if self.typefaces.open { Some(menus::Dropdown::Typeface) } else { None };
        self.chrome_motion.menus.sync(self.panel, self.facing.menu, dropdown, reduced, w);
        let open = self.prefs.tray;
        let (slide, fade) = self.chrome_motion.tray.get_or_insert_with(|| (Visibility::new(open), Visibility::new(open)));
        let tray_slide = if open { slide.ease_out(true, 180., reduced, w) } else { slide.ease_in(false, 150., reduced, w) };
        let tray_alpha = fade.ease_out(open, if open { 140. } else { 120. }, reduced, w);
        let bar_visible = self.toolbar || self.voice.open || self.peek;
        self.advance_buttons(bar_visible, open || tray_alpha > 0., focused_thumb, reduced, w);
        let bar_slide = self.chrome_motion.slide.frame(bar_visible, 180., reduced, w);
        let bar_opacity = self.chrome_motion.opacity.frame(bar_visible, 160., reduced, w);
        let height = self.tool_layout().height;
        let navigation = self.sides.navigation;
        if navigation != Panel::None && navigation != Panel::Bookmarks {
            self.navigation_placeholder.update(chrome(), w, cx);
            if !self.art_requested && self.session.kind == "epub" {
                self.art_requested = true;
                let _ = self.sender.send(Task::NavigationArt);
            }
            self.chrome_motion.last_navigation = navigation;
        }
        let left_open = navigation != Panel::None;
        if left_open { self.chrome_motion.last_side = navigation; }
        let side_slide = self.chrome_motion.side.frame(left_open, 160., reduced, w);
        let settings_slide = self.chrome_motion.settings_slide.frame(self.sides.settings, 160., reduced, w);
        let lookup = matches!(self.panel, Panel::Selection(Lookup::Preview(_)));
        let lookup_slide = self.chrome_motion.lookup.ease_out(lookup, 180., reduced || !lookup, w);
        let layers = self.voice.layers(Instant::now(), reduced);
        if self.voice.changed.is_some() { w.request_animation_frame(); }
        let dragging_control = self.drag.as_ref().is_some_and(Drag::control);
        let drag_move = |s: &mut Self, e: &gpui::MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>| {
            if !s.automated || s.check.as_ref().is_some_and(probe::Check::pointer_drag) {
                s.mouse_move(e, w, cx);
            }
        };
        let release = |s: &mut Self, e: &gpui::MouseUpEvent, w: &mut Window, cx: &mut Context<Self>| {
            if !s.automated || s.check.as_ref().is_some_and(probe::Check::pointer_release) {
                s.mouse_up(e, w, cx);
            }
        };
        let mut root=col().relative().size_full().overflow_hidden().bg(rgb(chrome().card))
            .font(crate::interface::ui_font(500.)).text_size(px(crate::interface::size(13.))).text_color(rgb(chrome().ink))
            .track_focus(&self.focus)
            .capture_any_mouse_up(cx.listener(|s, e: &gpui::MouseUpEvent, _, cx| {
                if e.button == MouseButton::Left { s.stop_number_repeat(cx); }
            }))
            .capture_any_mouse_down(cx.listener(|s, _, _, cx| {
                s.voice.cleared_role = None;
                s.stop_number_repeat(cx);
                if s.controls.clear_keyboard_focus() { cx.notify(); }
            }))
            .capture_key_down(cx.listener(|s, _, w, cx| s.controls.hints().dismiss(w, cx)))
            .on_scroll(cx.listener(|s, _, w, cx| s.controls.hints().dismiss(w, cx)))
            .on_key_down(cx.listener(Self::key))
            // Floating panels occlude the reader hitbox. Capture an active
            // slider or scrollbar drag across panel boundaries until release.
            .when_else(dragging_control, |r| {
                let listener = cx.listener(drag_move);
                r.child(gpui::canvas(|_, _, _| (), move |_, _, w, _| {
                    w.on_mouse_event(move |e, phase, w, cx| {
                        if phase == gpui::DispatchPhase::Capture { listener(e, w, cx); }
                    });
                }).absolute().size_0())
            }, |r| r.on_mouse_move(cx.listener(drag_move)))
            .on_mouse_up(MouseButton::Left, cx.listener(release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(release))
            .when(self.toolbar, |r| r.child(div().w_full().h(px(height)).flex_none()))
            .child(book.tab_group().tab_index(1).tab_stop(false))
            .when(open, |r| r.child(div().w_full().h(px(116.)).flex_none()));
        let position = !self.scrolling() && self.toolbar;
        if open || tray_alpha > 0. {
            let top = self.viewport.h - 116. - if position { 42. } else { 0. };
            let tray = if open { self.tray(cx) } else { crate::keyboard::passive(|| self.tray(cx)) };
            root = root.child(at(0., top + 18. * (1. - tray_slide), self.viewport.w, 116.).opacity(tray_alpha).child(tray));
        }
        if !self.toolbar && !self.scrolling() { root = self.tray_handle(root, tray_slide, cx); }
        if position { root = root.child(self.footer(cx)); }
        if self.scrolling() {root=self.scroll_controls(root,tray_slide,cx);}
        // Bookmarks dim the document and position bar. The toolbar and
        // side panels sit above the editor and remain in the tab order.
        if self.editor_scroll.is_some() {
            root = root.child(self.panel_view(Panel::BookmarkEditor, 1., w, cx).tab_group().tab_index(6).tab_stop(false));
        }
        if bar_slide > 0. {
            let top = (height + 2.) * (bar_slide - 1.);
            root = root.child(at(0., top, self.viewport.w, height).tab_group().tab_index(0).tab_stop(false).occlude()
                .opacity(bar_opacity)
                .when(!self.toolbar, |r| r.shadow(chrome().floating_shadow()))
                .child(if bar_visible { self.toolbar_view(layers, w, cx) } else {
                    crate::keyboard::passive(|| self.toolbar_view(layers, w, cx))
                }));
        }
        if self.interaction.back() && self.panel==Panel::None && self.animation.is_none() {
            root=root.child(self.return_link(cx));
        }
        if self.soundtrack.enabled && self.panel==Panel::None {
            root = self.sound_controls(root, audio_focus, reduced, w, cx);
        } else if self.soundtrack.enabled {
            self.soundtrack.dismiss();
            self.soundtrack.surface = None;
            self.soundtrack.hovered = false;
            self.soundtrack.opacity = Visibility::default();
            self.soundtrack.playing_since = None;
        }
        for (side, progress, tab) in [(self.chrome_motion.last_side, side_slide, 4), (Panel::Settings, settings_slide, 5)] {
            if progress <= 0. { continue; }
            let live = self.sides.has(side) && (self.panel.side() || self.panel == Panel::BookmarkEditor);
            let side_view = if live {
                self.panel_view(side, progress, w, cx).tab_group().tab_index(tab).tab_stop(false)
                    .capture_any_mouse_down(cx.listener(move |s, _, _, _| s.focus_side(side)))
            } else {
                crate::keyboard::passive(|| self.panel_view(side, progress, w, cx))
            };
            root = root.child(side_view);
        }
        if lookup {
            root = root.child(self.panel_view(Panel::Selection(Lookup::Menu), 1., w, cx).tab_group().tab_index(4).tab_stop(false));
        }
        if !matches!(self.panel, Panel::None | Panel::BookmarkEditor) && !self.panel.side() {
            root = root.child(self.panel_view(self.panel, if lookup { lookup_slide } else { 1. }, w, cx)
                .tab_group().tab_index(4).tab_stop(false));
        } else if let Some(panel) = self.chrome_motion.menus.closing() {
            root = root.child(crate::keyboard::passive(|| self.panel_view(panel, 1., w, cx)));
        }
        if let Some(((i, x, y), frame)) = self.chrome_motion.menus.comic()
            && let Some(name) = self.facing.names.get(i) {
            let text = if self.session.singles.contains(name) { "단독장 분리 해제" } else { "이 페이지를 단독장으로 분리" };
            let width = (caption_width(w, text, 13.33, 400.) + 32.).clamp(150., self.viewport.w.max(150.)) * frame.scale;
            let left = x.min(self.viewport.w - width - 4.).max(4.);
            let top = y.min(self.viewport.h - 48.).max(4.) + frame.y;
            let open = self.facing.menu.is_some();
            let dismiss = |s: &mut Self, e: &gpui::MouseDownEvent, w: &mut Window, cx: &mut Context<Self>| {
                s.facing.menu = None;
                if e.button == MouseButton::Right {
                    let y = f32::from(e.position.y) - s.titlebar;
                    if (s.top()..s.top() + s.stage().h).contains(&y) {
                        s.comic_menu(e.position.x.into(), y, w, cx);
                    }
                }
                if s.facing.menu.is_none() { s.focus.focus(w, cx); }
                cx.stop_propagation();
                cx.notify();
            };
            let c = chrome();
            let button = row().size_full().rounded(c.round(4.)).px(px(9.)).text_color(rgb(c.ink))
                .font(crate::interface::ui_font(400.)).text_size(px(crate::interface::size(13.33))).whitespace_nowrap()
                .child(crate::interface::tr(text));
            let button = if open {
                tap(cx, "comic-single", Action::SingleSheet(i), button)
                    .hover(move |n| n.bg(rgb(c.tint)).text_color(rgb(c.accent)))
            } else { button.id("comic-single") };
            root = root.child(at(0., 0., self.viewport.w, self.viewport.h)
                .tab_group().tab_index(6).tab_stop(false)
                .when(open, |n| n.occlude().on_mouse_down(MouseButton::Left, cx.listener(dismiss))
                    .on_mouse_down(MouseButton::Right, cx.listener(dismiss)))
                .child(at(left, top, width, 44.).rounded(c.round(8.)).opacity(frame.alpha).bg(rgb(c.card))
                    .when(open, |n| n.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation()))
                    .border_1().border_color(rgb(c.line)).shadow(c.floating_shadow()).p(px(6.)).child(button)));
        }
        let storage = self.writer.notice();
        if let Some(text) = storage.or(self.notice.as_deref()) {
            let persistent = storage.map(|_| if self.writer.save_status().0 { Tone::Warning } else { Tone::Error });
            root = root.child(self.notice_state.view(ToastSurface::Viewer, text, persistent,
                (self.viewport.w, self.viewport.h), self.reduce(cx), w));
        }
        if self.interaction.modal() {root=root.child(self.interaction_view(cx));}
        if let Some(initial) = &self.initial_render {
            root = root.child(self.opening_indicator(initial.refresh, reduced, cx));
        }
        root
    }
}
