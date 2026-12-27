use super::*;
use super::input::Action;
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
use super::annotations::MARKS;

pub(super) fn at(x:f32,y:f32,width:f32,height:f32)->Div {
    div().absolute().left(px(x)).top(px(y)).w(px(width)).h(px(height))
}

fn tap(cx:&Context<Reader>,id:impl Into<ElementId>,a:Action,node:Div)->Stateful<Div> {
    if crate::keyboard::is_passive() { return node.id(id); }
    Controls::target(node, id, cx).cursor_pointer().on_click(cx.listener(move |r,_,w,cx|{
        cx.stop_propagation();
        r.action(a,w,cx);
    }))
}

fn tool(cx:&Context<Reader>,id:&'static str,name:&'static str,a:Action,active:bool,enabled:bool)->Div {
    tool_button(cx, id, name, a, active, enabled, 30.)
}

fn tool_button(cx: &Context<Reader>, id: &'static str, name: &'static str, a: Action, active: bool, enabled: bool, width: f32) -> Div {
    let color=if active {chrome().accent}else{chrome().muted};
    let d=center().w(px(width)).h(px(28.)).rounded(px(6.)).flex_none()
        .when(active,|n|n.bg(rgb(chrome().tint))).child(icon(name,14.,color));
    if enabled {
        div().flex_none().child(tap(cx,id,a,d).hover(|n|n.bg(rgb(if active {mix(chrome().tint,chrome().accent,0.09)}else{chrome().hover})))
            .when_some(guide::tooltip(id, a, active), |n, hint| explain(n, hint, chrome())))
    } else {d.opacity(0.42)}
}

fn cluster()->Div {
    row().flex_none().gap(px(1.)).px(px(2.)).h(px(34.)).rounded(px(9.)).bg(rgb(chrome().card)).border_1().border_color(rgb(chrome().line))
}

impl Reader {
    fn toolbar_view(&self,cx:&Context<Self>)->Div {
        let epub=self.session.reflowable();
        let title=self.session.name();
        let count=self.count();
        let prev=self.can_step(-1);
        let next=self.can_step(1);
        let layout = self.tool_layout();
        let c = chrome();
        let title_end = if self.voice.open { self.voice_title_end() } else { layout.title_end };
        let percent=self.percent();
        let summary=if epub && self.scrolling() {format!("{}%",percent)}else if epub {format!("{} / {} · {}%",self.page+1,count,percent)}else{
            let format = self.session.path().extension().unwrap_or_default().to_string_lossy().to_ascii_uppercase();
            format!("{} / {} · {format}",self.page+1,count)
        };
        let rtl = self.reversed_arrows();
        let dir = if rtl { -1 } else { 1 };
        let button = |id, icon, action, active, enabled| tool_button(cx, id, icon, action, active, enabled, layout.button);
        let group = || cluster().gap(px(layout.gap)).bg(rgb(c.bg));
        let mut bar = div().relative().w_full().flex_none().h(px(layout.height)).bg(rgb(c.bg))
            .border_b_1().border_color(rgb(c.line))
            .child(at(15., 8., 34., 34.).child(tap(cx, "pin", Action::Toolbar, center().size_full().rounded(px(9.))
                .when(self.toolbar || self.peek, |n| n.bg(rgb(c.tint)))
                .child(icon("toolbar", 16., if self.toolbar || self.peek { c.accent } else { c.muted })))
                .map(|n| explain(n, if self.toolbar { "툴바 숨기기 (Tab)" } else { "툴바 표시 (Tab)" }, c))
                .hover(move |n| n.bg(rgb(c.hover)))))
            .child(at(layout.title_start, 7., (title_end - layout.title_start).max(0.), 36.)
                .flex().items_center().overflow_hidden().gap(px(if self.viewport.w <= 900. { 6. } else { 12. }))
                .child(line(title, 14., 800., c.ink).min_w_0())
                .when(count > 0, |n| n.child(label(summary, 11., 400., c.muted).flex_none()))
                .map(|n| explain(n.id("reader-title"), self.session.path().to_string_lossy().into_owned(), c)));
        if self.voice.open { return self.voice_toolbar(bar, cx); }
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
        let active = self.panel == Panel::Zoom;
        let ink = if active { c.accent } else { c.muted };
        bar = bar.child(place(toolbar::ZOOM, div().child(tap(cx, "zoom-menu", Action::Panel(Panel::Zoom),
            group().w(px(95.)).justify_center().gap(px(12.)).when(active, |n| n.bg(rgb(c.tint)))
                .child(icon("ReaderMagnifyingGlassPlus", 14., ink)).child(label(self.zoom_label(), 12., 600., ink)))
                .on_scroll(cx.listener(Self::zoom_wheel))
                .map(|n| explain(n, "확대/축소 (+ / -)", c))
                .hover(move |n| n.bg(rgb(c.hover))))))
            .child(place(4, mode));
        if epub {
            bar = bar.child(place(5, div().child(tap(cx, "speech", Action::Voice(voice::Cmd::Open),
                center().w(px(48.)).h(px(28.)).rounded(px(6.)).child(label("TTS", 12., 600., c.muted)))
                .map(|n| explain(n, "TTS 메뉴", c))
                .hover(move |n| n.bg(rgb(c.hover))))));
        }
        if self.session.kind == "comic" {
            let reverse = self.tray_rtl();
            bar = bar.child(place(6, button(if reverse { "rtl" } else { "ltr" }, "left_read", Action::Direction, reverse, true)))
                .child(place(8, div().child(tap(cx, "cover-first", Action::Cover,
                    center().w(px(layout.slots[8].w - 2.)).h(px(28.)).rounded(px(6.))
                        .when(self.prefs.cover_alone, |n| n.bg(rgb(c.tint)))
                        .child(label("Cover", 12., 600., if self.prefs.cover_alone { c.accent } else { c.muted })))
                    .map(|n| explain(n, "첫 장 단독 표시", c))
                    .hover(move |n| n.bg(rgb(c.hover))))));
        }
        bar.child(place(7, button("tray-toggle", "slide_navigation", Action::ToggleTray, self.prefs.tray, true)))
            .child(place(9, button("find", "list_search", Action::Navigation, self.panel.navigation(), true)))
            .child(place(toolbar::MARKS, button("bookmark", "ReaderBookmark", Action::Panel(Panel::BookmarkMenu), self.panel == Panel::BookmarkMenu, count > 0)))
            .child(place(11, button("fullscreen", "full_screen", Action::FullScreen, false, true)))
            .child(place(12, button("help", "help", Action::Panel(Panel::Help), self.panel == Panel::Help, true)))
            .child(place(13, button("settings", "ReaderGear", Action::Panel(Panel::Settings), self.panel == Panel::Settings, true)))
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

    fn tray_cell(&self,i:usize,cx:&Context<Self>)->Div {
        let last=self.end_of(i);
        let selected=i==self.first_of(self.page);
        let wide=last!=i;
        let width=if wide {110.}else{68.};
        let c = chrome();
        let mut pages = row().w_full().h(px(70.)).flex_none().justify_center().overflow_hidden()
            .when(self.session.reflowable(), |n| n.gap(px(2.)))
            .when(!self.session.reflowable() && wide, |n| n.bg(rgb(0x101010)).gap(px(1.)).px(px(3.)));
        for n in i..=last {
            let j=if self.tray_rtl() {last-(n-i)}else{n};
            if self.session.reflowable() {
                pages=pages.child(col().w(px(if wide {52.}else{66.})).h(px(70.)).bg(rgb(0x191919))
                    .px(px(if wide {4.}else{6.})).pt(px(6.)).gap(px(3.)).overflow_hidden()
                    .child(label(format!("{}",j+1),if wide {11.}else{13.},700.,0xf2f2f2))
                    .child(div().w_full().h(px(42.)).overflow_hidden().text_size(px(if wide {9.}else{10.}))
                        .line_height(px(if wide {10.5}else{12.})).text_color(rgb(0xaaaaaa))
                        .child(self.tray_caption(j))));
            } else {
                let key=self.thumbnail(j);
                pages=pages.child(center().flex_1().min_w_0().h(px(70.)).bg(rgb(0xffffff))
                    .when_some(self.cache.get(&key),|d,t|d.child(img(t.image.clone()).size_full().object_fit(ObjectFit::Contain))));
            }
        }
        let caption=if wide {format!("{}–{}",i+1,last+1)}else{format!("{}",i+1)};
        let cell = col().w(px(width)).h(px(86.)).flex_none().rounded(px(6.)).overflow_hidden()
            .group("tray-cell").border_1().border_color(rgb(if selected { c.accent } else { c.line }))
            .bg(rgb(if selected { c.tint } else { c.bg }))
            .shadow(if selected { Self::tray_outline() } else { c.card_shadow() }).child(pages)
            .child(center().h(px(16.)).flex_none().w_full()
                .child(label(caption, 10., 400., if selected { c.accent } else { c.ink })
                    .group_hover("tray-cell", move |n| n.text_color(rgb(c.accent)))));
        div().flex_none().child(tap(cx, ("tray", i), Action::Page(i), cell)
            .hover(move |n| n.bg(rgb(c.tint)).border_color(rgb(c.accent)).shadow(Self::tray_outline()))
            .focus_visible(move |n| n.bg(rgb(c.tint)).border_color(rgb(c.accent)).shadow(Self::tray_outline())))
    }

    fn tray(&self, cx: &Context<Self>) -> Div {
        let c = chrome();
        let btn = |id, name, action, width: f32, enabled| {
            let node = center().w(px(width)).h(px(44.)).rounded(px(12.)).bg(rgb(c.bg)).shadow(c.card_shadow())
                .group("tray-step").border_1().border_color(rgb(c.line))
                .child(icon(name, if width>40. {18.} else {12.}, c.ink)
                    .when(enabled, |n| n.group_hover("tray-step", move |s| s.text_color(rgb(c.accent)))));
            if enabled {
                div().flex_none().child(tap(cx,id,action,node)
                    .hover(move |n| n.bg(rgb(c.tint)).border_color(rgb(c.accent)).shadow(Self::tray_outline()))
                    .when_some(guide::page_hint(action, self.reversed_arrows()), |n, hint| explain(n, hint, c)))
            } else { node.opacity(0.3) }
        };
        let rtl=self.tray_rtl();
        let (_, mut offset) = self.strip_start();
        let cells=self.strip_cells().into_iter().map(|i|{
            let width=self.tray_step(i)-10.;
            let x=if rtl {self.tray_width()-offset-width}else{offset};
            offset+=width+10.;
            at(x+24.,2.,width,86.).child(self.tray_cell(i,cx))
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
        let position_bar::Bar { start: x, width, field, total, gap } = self.position_bar();
        let page=self.indicated_page(cx);
        let progress=self.progress_x(page);
        let radius = position_bar::KNOB_RADIUS;
        let (track, border) = if chrome().dark { (chrome().line, chrome().edge) } else { (0xefefef, 0xb1b1b1) };
        let (offset,fill)=if self.tray_rtl() {(progress,width-progress)} else {(0.,progress)};
        let percent=if self.can_seek() {
            format!("{}%",((page+1) as f32*100./self.count() as f32).round() as usize)
        }else{"–".to_owned()};
        let input=if !self.can_seek() {div().into_any_element()}
            else if matches!(self.drag,Some(Drag::Slider(_))) {
                label((page+1).to_string(),12.,600.,chrome().ink).into_any_element()
            } else {self.page_input.clone().into_any_element()};
        row().tab_group().tab_index(2).tab_stop(false).w_full().h(px(42.)).flex_none().bg(rgb(chrome().bg)).border_t_1().border_color(rgb(chrome().line))
            .pl(px(x-field-total))
            .child(center().relative().flex_none().w(px(field)).h(px(28.)).rounded(px(6.)).bg(rgb(chrome().soft)).border_1().border_color(rgb(chrome().line))
                .when(self.position_focused, |n| n.child(at(-3., -3., field + 6., 34.).rounded(px(8.))
                    .border_2().border_color(rgb(chrome().accent))))
                .px(px(5.)).text_size(px(crate::interface::size(12.))).text_color(rgb(chrome().ink)).font_weight(FontWeight(600.))
                .child(input))
            .child(row().flex_none().w(px(total)).pl(px(gap)).child(label(if self.can_seek(){format!("/ {}",self.count())}else{"/ –".into()},12.,500.,chrome().muted)))
            .child(if self.can_seek() && self.count() > 1 {
                Controls::target(div().relative(), "scrubber", cx)
            } else {
                div().relative().id("scrubber")
            }.flex_none().w(px(width)).h(px(32.))
                .when(self.can_seek() && self.count()>1,|node|node.cursor_pointer())
                .on_mouse_down(MouseButton::Left,cx.listener(|s,e:&gpui::MouseDownEvent,w,cx|{
                    s.start_seek(e.position.x.into(),w,cx);
                    cx.stop_propagation();
                }))
                .child(at(0.,12.,width,8.).bg(rgb(track)).border_1().border_color(rgb(border)).rounded(px(5.)))
                .child(at(offset,12.,fill,8.).bg(rgb(chrome().accent)).rounded(px(5.)))
                .child(at(progress - radius, 16. - radius, radius * 2., radius * 2.).bg(rgb(chrome().accent)).rounded_full()))
            .child(label(percent, 12., 700., chrome().accent).ml(px(gap + 10.)).flex_none())
            .child(grow())
            .child(tap(cx, "collapse", Action::ToggleTray, center().group("tray-toggle").flex_none().w(px(38.)).h(px(32.))
                .bg(rgb(if self.prefs.tray { chrome().tint } else { chrome().soft })).rounded(px(8.))
                .child(icon(if self.prefs.tray { "ReaderAngleDown" } else { "ReaderAngleUp" }, 14.,
                    if self.prefs.tray { chrome().accent } else { chrome().muted }).group_hover("tray-toggle", |n| n.text_color(rgb(chrome().accent)))))
                .map(|n| explain(n, if self.prefs.tray { "페이지 네비게이션 닫기" } else { "페이지 네비게이션 열기" }, chrome()))
                .hover(|s| s.bg(rgb(chrome().tint))))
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
        for (rect, color) in self.annotations(page, text) {
            node = node.child(at(rect.x*dx, rect.y*dy, rect.w*dx, rect.h*dy)
                .bg(rgba(color)).rounded(px(1.5)));
        }
        node
    }

    fn sheet(&self,p:Place)->Div {
        let r=p.rect;
        let tile=self.cache.get(&p.key).or_else(||self.cache.iter()
            .filter(|(k,_)|k.index==p.index && k.band==p.key.band && !k.small).max_by_key(|(_,v)|v.used).map(|(_,t)|t));
        let mut sheet=at(r.x,r.y,r.w,r.h);
        if self.invalid.contains(&p.key) {
            sheet=sheet.child(center().size_full().bg(rgb(0x202020))
                .child(label("이 그림을 읽지 못했습니다. 다음 쪽으로 이동할 수 있습니다.",13.,500.,0xdddddd)));
        } else if let Some(t)=tile {
            let surface=div().relative().size_full().overflow_hidden()
                .child(img(t.image.clone()).size_full().object_fit(ObjectFit::Fill));
            sheet=sheet.child(self.overlays(surface,p,&t.text));
        } else {
            sheet=sheet.child(center().size_full().bg(rgb(0x202020))
                .child(label("쪽을 불러오는 중",13.,500.,0xcccccc)));
        }
        if !self.session.reflowable() && !self.pdf_flipbook() && !self.scrolling() {
            sheet=sheet.child(at(0.,r.h+5.,r.w,19.).flex().justify_center()
                .child(label((p.index+1).to_string(),11.,500.,0xcccccc)));
        }
        sheet
    }

    fn spread_layer(&self,i:usize,offset:f32,alpha:f32)->Div {
        let area=self.stage();
        at(offset,0.,area.w,area.h).opacity(alpha).children(self.places(i).into_iter().map(|p|self.sheet(p)))
    }

    fn book(&mut self,w:&mut Window,cx:&mut Context<Self>)->Div {
        let area=self.stage();
        let mut book=div().relative().w_full().h(px(area.h)).flex_none().overflow_hidden()
            .bg(rgb(self.prefs.backdrop()))
            .on_mouse_down(MouseButton::Left,cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Middle,cx.listener(|s,_,w,cx|s.action(Action::FullScreen,w,cx)))
            .on_mouse_down(MouseButton::Right, cx.listener(|s, _, _, _| s.wheel_buttons.press(MouseButton::Right)))
            .on_mouse_up(MouseButton::Left, cx.listener(|s, _, _, _| { s.wheel_buttons.release(MouseButton::Left); }))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|s, _, _, _| { s.wheel_buttons.release(MouseButton::Left); }))
            .on_mouse_up_out(MouseButton::Right, cx.listener(|s, _, _, _| { s.wheel_buttons.release(MouseButton::Right); }))
            .on_mouse_up(MouseButton::Right, cx.listener(|s, e: &gpui::MouseUpEvent, w, cx| {
                if !s.wheel_buttons.release(MouseButton::Right) { return; }
                let point = (e.position.x.into(), e.position.y.into());
                if s.comic_menu(point.0, point.1) {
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
            book=book.child(at(r.x,r.y,r.w,r.h).child(img(image).size_full().object_fit(ObjectFit::Fill)));
            if !self.session.reflowable() && !self.pdf_flipbook() {
                for p in self.places(self.page) {
                    book=book.child(at(p.rect.x,p.rect.y+p.rect.h+5.,p.rect.w,19.).flex().justify_center()
                        .child(label((p.index+1).to_string(),11.,500.,0xcccccc)));
                }
            }
        } else if let Some(a)=&self.animation && self.ready(a.target) && a.effect!=Effect::None {
            let pos=a.progress;
            if a.effect==Effect::Fade {
                book=book.child(self.spread_layer(self.page,0.,1.)).child(self.spread_layer(a.target,0.,pos));
            } else {
                let distance=area.w*if a.left {-1.}else{1.};
                book=book.child(self.spread_layer(self.page,-pos*distance,1.))
                    .child(self.spread_layer(a.target,(1.-pos)*distance,1.));
            }
        } else {
            book=book.child(self.spread_layer(self.page,0.,1.));
        }
        if self.scrolling() && self.scroll_limit()>0. {
            let (top,height)=self.thumb();
            book=book.child(at(area.w-8.,top,6.,height).rounded(px(4.)).bg(rgb(chrome().edge)));
        }
        book
    }
}

impl Render for Reader {
    fn render(&mut self,w:&mut Window,cx:&mut Context<Self>)->impl IntoElement {
        use crate::{recovery,telemetry::{Area,Format}};
        self.sync_lookup();
        if !self.recovery.failed{
            if let Some(view)=recovery::attempt(||{
                #[cfg(feature="visual-checks")]
                self.recovery.check();
                let mut controls = std::mem::take(&mut self.controls);
                let focused = controls.current(w).is_some();
                let mut content = controls.render(chrome().accent, || self.render_body(w,cx));
                if w.last_input_was_keyboard() && let Some((bounds, text)) = controls.hint(w) {
                    content = content.child(gpui::deferred(placed_tooltip(bounds, text, chrome(), w)));
                }
                let content = content.into_any_element();
                self.controls = controls;
                if self.voice.focus_selected && self.panel == Panel::Speech && self.voice.sheet == voice::Sheet::Voices {
                    self.voice.focus_selected = false;
                    cx.on_next_frame(w, |s, w, cx| {
                        if s.panel == Panel::Speech && s.voice.sheet == voice::Sheet::Voices {
                            let row = s.voice.settings.engine as usize * 10000 + s.voice.voice_index();
                            s.controls.focus_index("voice-select", row, w, cx);
                            s.reveal_control(w);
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
            }){return view;}
            self.recovery.fail(Area::Viewer,Some(Format::book(self.session.path())));
            self.focus.focus(w,cx);
        }
        recovery::panel(Area::Viewer,chrome(),cx,Self::handle_failure)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|s,e:&gpui::KeyDownEvent,w,cx|{
                if !e.is_held && matches!(e.keystroke.key.as_str(),"enter"|"escape"){
                    s.handle_failure(e.keystroke.key=="enter",w,cx);
                }
            })).into_any_element()
    }
}

impl Reader {
    fn handle_failure(&mut self,retry:bool,w:&mut Window,cx:&mut Context<Self>){
        if retry{self.recovery.failed=false;cx.notify();}
        else {self.finish();w.remove_window();}
    }

    fn render_body(&mut self,w:&mut Window,cx:&mut Context<Self>)->Div {
        let dims=w.viewport_size();
        let viewport=Size{w:dims.width.into(),h:dims.height.into()};
        if self.viewport!=viewport || self.scale!=w.scale_factor() {
            self.viewport=viewport;
            self.scale=w.scale_factor();
            self.relayout(w,cx);
        }
        self.sync_position_bar(w,cx);
        if self.strip.width != self.tray_width() { self.follow_tray(); }
        self.detect_strip(w,cx);
        self.advance_scroll(w,cx);
        self.load_visible(w,cx);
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
        let bar_slide = self.chrome_motion.slide.frame(bar_visible, 180., reduced, w);
        let bar_opacity = self.chrome_motion.opacity.frame(bar_visible, 160., reduced, w);
        let height = self.tool_layout().height;
        if self.panel.navigation() && self.panel != Panel::Bookmarks {
            if !self.art_requested && self.session.kind == "epub" {
                self.art_requested = true;
                let _ = self.sender.send(Task::NavigationArt);
            }
            self.chrome_motion.last_navigation = self.panel;
        }
        let side = self.panel.navigation() || self.panel == Panel::Settings;
        if side { self.chrome_motion.last_side = self.panel; }
        let side_slide = self.chrome_motion.side.frame(side, 160., reduced, w);
        let transition=self.voice.changed.filter(|_|!reduced)
            .map_or(1.,|t|(t.elapsed().as_secs_f32()/0.145).min(1.));
        if transition<1. {w.request_animation_frame();} else {self.voice.changed=None;}
        let mut root=col().relative().size_full().overflow_hidden().bg(rgb(chrome().card))
            .font(crate::interface::ui_font(500.)).text_size(px(crate::interface::size(13.))).text_color(rgb(chrome().ink))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            // The OS can still send hover events to a click-through probe window.
            // Only the probe's own pointer events should drive its gestures.
            .when(!self.automated,|r|r
                .on_mouse_move(cx.listener(Self::mouse_move))
                .on_mouse_up(MouseButton::Left,cx.listener(Self::mouse_up))
                .on_mouse_up_out(MouseButton::Left,cx.listener(Self::mouse_up)))
            .when(self.toolbar, |r| r.child(div().w_full().h(px(height)).flex_none()))
            .child(book)
            .when(open, |r| r.child(div().w_full().h(px(116.)).flex_none()));
        let position = !self.scrolling() && self.toolbar;
        if open || tray_alpha > 0. {
            let top = self.viewport.h - 116. - if position { 42. } else { 0. };
            let tray = if open { self.tray(cx) } else { crate::keyboard::passive(|| self.tray(cx)) };
            root = root.child(at(0., top + 18. * (1. - tray_slide), self.viewport.w, 116.).opacity(tray_alpha).child(tray));
        }
        if !self.toolbar && !self.scrolling() { root = self.tray_handle(root, cx); }
        if position { root = root.child(self.footer(cx)); }
        if self.scrolling() {root=self.scroll_controls(root,cx);}
        if bar_slide > 0. {
            let top = (height + 2.) * (bar_slide - 1.);
            root = root.child(at(0., top, self.viewport.w, height).tab_group().tab_index(1).tab_stop(false).occlude()
                .opacity(bar_opacity * (0.65 + 0.35 * transition))
                .when(!self.toolbar, |r| r.shadow(chrome().floating_shadow()))
                .child(if bar_visible { self.toolbar_view(cx) } else {
                    crate::keyboard::passive(|| self.toolbar_view(cx))
                }.relative().left(px(8. * (1. - transition).powi(2)))));
        }
        if self.interaction.back() && self.panel==Panel::None && self.animation.is_none() {
            root=root.child(self.return_link(cx));
        }
        if self.soundtrack.enabled && self.panel==Panel::None {
            root=self.sound_controls(root,cx);
        }
        if self.panel != Panel::None {
            root = root.child(self.panel_view(side_slide, cx).tab_group().tab_index(4).tab_stop(false));
        } else if side_slide > 0. || self.chrome_motion.menus.closing().is_some() {
            root = root.child(crate::keyboard::passive(|| self.panel_view(side_slide, cx)));
        }
        if let Some(((i, x, y), frame)) = self.chrome_motion.menus.comic()
            && let Some(name) = self.facing.names.get(i) {
            let text = if self.session.singles.contains(name) { "단독장 분리 해제" } else { "이 페이지를 단독장으로 분리" };
            let width = (caption_width(w, text, 13.33, 400.) + 32.).clamp(150., self.viewport.w.max(150.)) * frame.scale;
            let left = x.min(self.viewport.w - width - 4.).max(4.);
            let top = y.min(self.viewport.h - 48.).max(4.) + frame.y;
            let open = self.facing.menu.is_some();
            let dismiss = |s: &mut Self, _: &gpui::MouseDownEvent, _: &mut Window, cx: &mut Context<Self>| {
                s.facing.menu = None;
                cx.stop_propagation();
                cx.notify();
            };
            let c = chrome();
            root = root.child(at(0., 0., self.viewport.w, self.viewport.h)
                .when(open, |n| n.occlude().on_mouse_down(MouseButton::Left, cx.listener(dismiss))
                    .on_mouse_down(MouseButton::Right, cx.listener(dismiss)))
                .child(at(left, top, width, 44.).rounded(px(8.)).opacity(frame.alpha).bg(rgb(c.card))
                    .border_1().border_color(rgb(c.line)).shadow(c.floating_shadow()).p(px(6.))
                    .child(row().size_full().rounded(px(4.)).px(px(9.)).group("comic-single")
                        .child(line(text, 13.33, 400., c.ink).group_hover("comic-single", move |n| n.text_color(rgb(c.accent))))
                        .id("comic-single").when(open, |n| n.cursor_pointer().hover(|n| n.bg(rgb(c.tint)))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |s, _, w, cx| {
                                cx.stop_propagation();
                                s.action(Action::SingleSheet(i), w, cx);
                            }))))));
        }
        if let Some(text)=self.writer.notice().or_else(||self.notice.as_ref()
            .filter(|(_,until)|Instant::now()<*until).map(|(s,_)|s.as_str())) {
            root=root.child(at(0.,self.top()+self.stage().h-60.,self.viewport.w,36.).flex().justify_center()
                .child(center().bg(rgba(0x152532e8)).rounded(px(14.)).px(px(20.))
                    .child(label(crate::interface::tr(text).to_owned(),13.,600.,WHITE))));
        }
        if self.interaction.modal() {root=root.child(self.interaction_view(cx));}
        root
    }
}
