use super::*;
use super::input::Action;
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

fn at(x:f32,y:f32,width:f32,height:f32)->Div {
    div().absolute().left(px(x)).top(px(y)).w(px(width)).h(px(height))
}

fn tap(cx:&Context<Reader>,id:impl Into<ElementId>,a:Action,node:Div)->Stateful<Div> {
    node.id(id).cursor_pointer().on_click(cx.listener(move |r,_,w,cx|{
        cx.stop_propagation();
        r.action(a,w,cx);
    }))
}

fn tool(cx:&Context<Reader>,id:&'static str,name:&'static str,a:Action,active:bool,enabled:bool)->Div {
    let color=if active {chrome().accent}else{chrome().muted};
    let d=center().w(px(30.)).h(px(28.)).rounded(px(6.)).flex_none()
        .when(active,|n|n.bg(rgb(chrome().tint))).child(icon(name,15.,color));
    if enabled {
        div().flex_none().child(tap(cx,id,a,d).hover(|n|n.bg(rgb(if active {mix(chrome().tint,chrome().accent,0.09)}else{chrome().hover})))
            .when_some(guide::tooltip(id),|n,hint|n.tooltip(move|_,cx|cx.new(|_|guide::Hint(hint)).into())))
    } else {d.opacity(0.42)}
}

fn cluster()->Div {
    row().flex_none().gap(px(1.)).px(px(2.)).h(px(34.)).rounded(px(9.)).bg(rgb(chrome().card)).border_1().border_color(rgb(chrome().line))
}

impl Reader {
    fn toolbar_view(&self,cx:&Context<Self>)->Div {
        if self.voice.open {return self.voice_toolbar(cx);}
        let epub=self.session.reflowable();
        let title=self.session.name();
        let count=self.count();
        let prev=self.can_step(-1);
        let next=self.can_step(1);
        let compact=self.viewport.w<1160.;
        let small=self.viewport.w<930.;
        let marked=self.session.marks.iter().any(|m|m.page_index==self.page);
        let percent=self.percent();
        let summary=if epub && self.scrolling() {format!("{}%",percent)}else if epub {format!("{} / {} · {}%",self.page+1,count,percent)}else{
            let format = self.session.path().extension().unwrap_or_default().to_string_lossy().to_ascii_uppercase();
            format!("{} / {} · {format}",self.page+1,count)
        };
        let dir=if self.prefs.rtl {-1}else{1};
        let mut bar=row().w_full().flex_none().h(px(51.)).bg(rgb(chrome().card)).px(px(if small {8.}else{15.}))
            .gap(px(6.)).border_b_1().border_color(rgb(chrome().line))
            .child(tap(cx,"pin",Action::Toolbar,center().size(px(34.)).rounded(px(9.)).bg(rgb(chrome().tint))
                .child(icon("toolbar",16.,chrome().accent))).tooltip(|_,cx|cx.new(|_|guide::Hint("툴바 표시 또는 숨기기  Tab")).into()).hover(|n|n.bg(rgb(mix(chrome().tint,chrome().accent,0.09)))))
            .child(row().flex_1().pl(px(3.)).overflow_hidden().gap(px(12.))
                .child(line(title,14.,660.,chrome().ink))
                .when(count>0 && !small,|d|d.child(label(summary,11.,500.,chrome().muted).flex_none())));
        if !compact {
            bar=bar.child(cluster()
                .child(tool(cx,"file-prev","double_left",Action::Adjacent(-1),false,self.session.index>0 && !self.adjacent.loading))
                .child(tool(cx,"file-next","double_right",Action::Adjacent(1),false,self.has_next_file() && !self.adjacent.loading)));
        }
        bar=bar.child(cluster()
            .when(!small,|n|n.child(tool(cx,"first","previous_page",Action::Page(0),false,prev)))
            .child(tool(cx,"prev","ChevronLeft",Action::Move(-dir),false,if dir>0 {prev}else{next}))
            .child(tool(cx,"next","ChevronRight",Action::Move(dir),false,if dir>0 {next}else{prev}))
            .when(!small,|n|n.child(tool(cx,"last","next_page",Action::Page(count.saturating_sub(1)),false,count>0 && !self.at_end()))));
        if self.has_fit_choices() {
            let mut fit=cluster();
            for (name,f) in [("fit_width_or_height",Fit::Width),("fit_height",Fit::Height),
                ("show_full_size",Fit::Full),("fit_to_page",Fit::Actual)] {
                if !small || f==Fit::Full || f==Fit::Width {
                    fit=fit.child(tool(cx,name,name,Action::Fit(f),self.prefs.fit==f,true));
                }
            }
            bar=bar.child(fit);
        }
        let mut mode=cluster();
        for (name,m) in [("read_mode_auto_page",Flow::Auto),("read_mode_one_page",Flow::Single),
            ("read_mode_double_page",Flow::Spread),("read_mode_scroll",Flow::Scroll)] {
            mode=mode.child(tool(cx,name,name,Action::Mode(m),self.prefs.mode==m,true));
        }
        bar=bar.child(tap(cx,"zoom-menu",Action::Panel(Panel::Zoom),cluster().w(px(if small {64.}else{95.}))
            .justify_center().gap(px(12.))
            .when(!small,|n|n.child(icon("ZoomIn",15.,chrome().muted)))
            .child(label(self.zoom_label(),12.,600.,chrome().muted))).hover(|n|n.bg(rgb(chrome().soft))))
            .child(mode);
        if epub {
            bar=bar.child(tap(cx,"speech",Action::Voice(voice::Cmd::Open),center().w(px(if small {34.}else{50.})).h(px(30.))
                .rounded(px(6.)).child(label("TTS",12.,600.,if self.panel==Panel::Speech {chrome().accent}else{chrome().muted}))).hover(|n|n.bg(rgb(chrome().tint))));
        }
        bar.child(row().flex_none().gap(px(if compact {1.}else{8.}))
            .child(tool(cx,"tray-toggle","slide_navigation",Action::ToggleTray,self.prefs.tray,true))
            .child(tool(cx,"find","list_search",Action::Panel(Panel::Find),
                matches!(self.panel,Panel::Find|Panel::Bookmarks|Panel::Contents|Panel::Highlights),true))
            .child(tool(cx,"bookmark","BookmarkFill",Action::Bookmark,marked,count>0))
            .when(!small,|n|n.child(tool(cx,"fullscreen","full_screen",Action::FullScreen,false,true))
                .child(tool(cx,"help","help",Action::Panel(Panel::Help),self.panel==Panel::Help,true)))
            .child(tool(cx,"settings","Settings",Action::Panel(Panel::Settings),self.panel==Panel::Settings,true)))
    }

    fn percent(&self)->usize {
        if self.scrolling() {return (self.scroll_percent()*100.).round() as usize;}
        ((self.page+1) as f32*100./self.count().max(1) as f32).round().min(100.) as usize
    }

    fn tray_cell(&self,i:usize,cx:&Context<Self>)->Div {
        let last=self.end_of(i);
        let selected=i==self.first_of(self.page);
        let wide=last!=i;
        let width=if wide {110.}else{68.};
        let mut pages=row().w_full().h(px(70.)).flex_none().justify_center().gap(px(2.)).overflow_hidden();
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
                pages=pages.child(center().w(px(if wide {52.}else{66.})).h(px(70.))
                    .when_some(self.cache.get(&key),|d,t|d.child(img(t.image.clone()).size_full().object_fit(ObjectFit::Contain))));
            }
        }
        let caption=if wide {format!("{}–{}",i+1,last+1)}else{format!("{}",i+1)};
        let cell=col().w(px(width)).h(px(86.)).flex_none().rounded(px(6.)).overflow_hidden()
            .border_1().border_color(rgb(if selected {chrome().accent}else{chrome().line})).bg(rgb(chrome().card))
            .when(selected,|n|n.shadow(shadow((chrome().accent << 8) | 0xff,0.,1.4)))
            .child(pages)
            .child(center().h(px(14.)).w_full().bg(rgb(if selected {chrome().tint}else{chrome().card}))
                .child(label(caption,10.,500.,if selected {chrome().accent}else{chrome().ink})));
        div().flex_none().child(tap(cx,("tray",i),Action::Page(i),cell).hover(|n|n.border_color(rgb(chrome().accent))))
    }

    fn tray(&self,cx:&Context<Self>)->Div {
        let btn=|id,name,action,width:f32,enabled|{
            let node=center().w(px(width)).h(px(44.)).rounded(px(12.)).bg(rgb(chrome().card))
                .border_1().border_color(rgb(chrome().line)).child(icon(name,if width>40. {21.}else{15.},chrome().ink));
            if enabled {
                div().flex_none().child(tap(cx,id,action,node).hover(|n|n.bg(rgb(chrome().tint))))
            } else {node.opacity(0.52)}
        };
        let rtl=self.tray_rtl();
        let mut offset= -self.strip.offset;
        let cells=self.tray_pages().into_iter().map(|i|{
            let width=self.tray_step(i)-10.;
            let x=if rtl {self.tray_width()-offset-width}else{offset};
            offset+=width+10.;
            at(x,2.,width,86.).child(self.tray_cell(i,cx))
        });
        let dir=if rtl {-1}else{1};
        let left=self.can_step(-dir);
        let right=self.can_step(dir);
        let last=self.count().saturating_sub(1);
        let (l,r)=self.inset();
        row().w_full().h(px(116.)).flex_none().pl(px(12.+l)).pr(px(12.+r)).gap(px(6.)).bg(rgb(chrome().soft)).border_t_1().border_color(rgb(chrome().line))
            .child(btn("tray-first","previous_page",Action::Page(if rtl {last}else{0}),32.,left))
            .child(btn("tray-prev","ChevronLeft",Action::Move(-dir),44.,left))
            .child(row().flex_1().min_w_0().px(px(24.)).h_full().overflow_hidden()
                .on_scroll(cx.listener(|s,e:&gpui::ScrollEvent,_,cx|{
                    let delta=e.delta.pixel_delta(px(42.));
                    s.move_strip(delta.x.into(),delta.y.into());
                    cx.notify();
                    cx.stop_propagation();
                }))
                .child(div().relative().w_full().h(px(90.)).overflow_hidden().children(cells)))
            .child(btn("tray-next","ChevronRight",Action::Move(dir),44.,right))
            .child(btn("tray-last","next_page",Action::Page(if rtl {0}else{last}),32.,right))
    }

    fn footer(&self,cx:&Context<Self>)->Div {
        let (x,width)=self.slider_bounds();
        let (field,total)=self.position_widths();
        let page=self.indicated_page(cx);
        let progress=self.progress_x(page);
        let (offset,fill)=if self.tray_rtl() {(progress,width-progress)} else {(0.,progress)};
        let percent=if self.can_seek() {
            format!("{}%",((page+1) as f32*100./self.count() as f32).round() as usize)
        }else{"–".to_owned()};
        let input=if !self.can_seek() {div().into_any_element()}
            else if matches!(self.drag,Some(Drag::Slider(_))) {
                label((page+1).to_string(),12.,600.,chrome().ink).into_any_element()
            } else {self.page_input.clone().into_any_element()};
        row().w_full().h(px(42.)).flex_none().bg(rgb(chrome().card)).border_t_1().border_color(rgb(chrome().line))
            .pl(px(x-field-total))
            .child(center().flex_none().w(px(field)).h(px(28.)).rounded(px(6.)).bg(rgb(chrome().soft)).border_1().border_color(rgb(chrome().line))
                .pl(px(9.)).text_size(px(12.)).text_color(rgb(chrome().ink)).font_weight(FontWeight(600.))
                .child(input))
            .child(row().flex_none().w(px(total)).pl(px(6.)).child(label(if self.can_seek(){format!("/ {}",self.count())}else{"/ –".into()},11.,500.,chrome().muted)))
            .child(div().relative().id("scrubber").flex_none().w(px(width)).h(px(32.))
                .when(self.can_seek() && self.count()>1,|node|node.cursor_pointer())
                .on_mouse_down(MouseButton::Left,cx.listener(|s,e:&gpui::MouseDownEvent,w,cx|{
                    s.start_seek(e.position.x.into(),w,cx);
                    cx.stop_propagation();
                }))
                .child(at(0.,12.,width,8.).bg(rgb(chrome().line)).border_1().border_color(rgb(chrome().edge)).rounded(px(5.)))
                .child(at(offset,12.,fill,8.).bg(rgb(chrome().accent)).rounded(px(5.)))
                .child(at(progress-7.5,8.5,15.,15.).bg(rgb(chrome().accent)).rounded_full()))
            .child(center().w(px(67.)).child(label(percent,12.,700.,chrome().accent)))
            .child(grow())
            .child(tap(cx,"collapse",Action::ToggleTray,center().w(px(38.)).h(px(32.)).bg(rgb(chrome().tint)).rounded(px(7.))
                .child(icon(if self.prefs.tray {"ChevronDown"}else{"ChevronUp"},18.,chrome().accent))))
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

    fn ambient(&mut self,index:usize)->Option<Picture> {
        let place=self.places(index).first().copied()?;
        let k=place.key;
        let tile=self.cache.get_mut(&k)?;
        if tile.ambient.is_none() {
            let source=tile.image.as_bytes(0)?;
            let mut small=image::RgbaImage::new(52,52);
            for (x,y,pixel) in small.enumerate_pixels_mut() {
                let idx=((y*k.h/52)*k.w+(x*k.w/52)) as usize*4;
                pixel.0.copy_from_slice(&source[idx..idx+4]);
            }
            let blurred=image::imageops::blur(&small,5.5);
            tile.ambient=Some(Arc::new(RenderImage::new([image::Frame::new(blurred)])));
        }
        tile.ambient.clone()
    }

    fn book(&mut self,w:&mut Window,cx:&mut Context<Self>)->Div {
        let area=self.stage();
        let mut book=div().relative().w_full().h(px(area.h)).flex_none().overflow_hidden()
            .bg(rgb(self.prefs.backdrop()))
            .on_mouse_down(MouseButton::Left,cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Middle,cx.listener(|s,_,w,cx|s.action(Action::FullScreen,w,cx)))
            .on_mouse_down(MouseButton::Right,cx.listener(|s,e:&gpui::MouseDownEvent,w,cx|{
                if s.comic_menu(e.position.x.into(),e.position.y.into()) {cx.notify();}
                else {s.action(Action::Panel(Panel::Settings),w,cx);}
            }))
            .on_scroll(cx.listener(Self::wheel));
        if self.prefs.immersive {
            let backdrop=|image:Picture,alpha:f32|at(0.,0.,area.w,area.h).opacity(alpha)
                .child(img(image).size_full().object_fit(ObjectFit::Fill));
            if let Some(bg)=self.ambient(self.page) {book=book.child(backdrop(bg,1.));}
            if let Some((target,t))=self.animation.as_ref().map(|a|(a.target,a.progress))
                && let Some(bg)=self.ambient(target) {book=book.child(backdrop(bg,t));}
            book=book.child(at(0.,0.,area.w,area.h).bg(rgba(0x06080a87)));
        }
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
        if !self.toolbar {
            book=book.child(tap(cx,"restore-toolbar",Action::Toolbar,at(12.,10.,34.,34.).flex().items_center()
                .justify_center().bg(rgba((chrome().card << 8) | 0xde)).rounded(px(8.)).child(icon("toolbar",16.,chrome().accent))));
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
                self.render_body(w,cx).into_any_element()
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

    fn render_body(&mut self,w:&mut Window,cx:&mut Context<Self>)->impl IntoElement {
        let dims=w.viewport_size();
        let viewport=Size{w:dims.width.into(),h:dims.height.into()};
        if self.viewport!=viewport || self.scale!=w.scale_factor() {
            self.viewport=viewport;
            self.scale=w.scale_factor();
            self.relayout(w,cx);
        }
        self.sync_position_bar(w,cx);
        self.detect_strip(w,cx);
        self.advance_scroll(w,cx);
        self.load_visible(w,cx);
        self.advance(w,cx);
        self.update_end_hint(cx);
        self.sound_tick(w,cx);
        let book=self.book(w,cx);
        let transition=self.voice.changed.filter(|_|!self.reduce(cx))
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
            .when(self.toolbar,|r|r.child(self.toolbar_view(cx).opacity(0.65+0.35*transition)
                .relative().left(px(8.*(1.-transition).powi(2)))))
            .child(book)
            .when(self.prefs.tray,|r|r.child(self.tray(cx)))
            .when(!self.scrolling() && self.toolbar,|r|r.child(self.footer(cx)));
        if self.scrolling() {root=self.scroll_controls(root,cx);}
        if !self.toolbar && (self.voice.open || self.peek) {
            root=root.child(at(0.,0.,self.viewport.w,51.).occlude().child(self.toolbar_view(cx)));
        }
        if self.interaction.back() && self.panel==Panel::None && self.animation.is_none() {
            root=root.child(self.return_link(cx));
        }
        if self.soundtrack.enabled && self.panel==Panel::None {
            root=self.sound_controls(root,cx);
        }
        if self.panel!=Panel::None {root=root.child(self.panel_view(cx));}
        if let Some((i,x,y))=self.facing.menu && let Some(name)=self.facing.names.get(i) {
            let text=if self.session.singles.contains(name) {"단독장 분리 해제"}else{"이 페이지를 단독장으로 분리"};
            root=root.child(at(0.,0.,self.viewport.w,self.viewport.h).occlude()
                .on_mouse_down(MouseButton::Left,cx.listener(|s,_,_,cx|{s.facing.menu=None;cx.stop_propagation();cx.notify();}))
                .on_mouse_down(MouseButton::Right,cx.listener(|s,_,_,cx|{s.facing.menu=None;cx.stop_propagation();cx.notify();}))
                .child(at(x.min(self.viewport.w-225.).max(4.),y.min(self.viewport.h-52.).max(4.),220.,46.)
                    .rounded(px(8.)).bg(rgb(chrome().card)).border_1().border_color(rgb(chrome().line))
                    .shadow(shadow(0x00000033,3.,12.)).p(px(5.))
                    .child(row().size_full().rounded(px(5.)).px(px(8.)).cursor_pointer().hover(|d|d.bg(rgb(chrome().tint)))
                        .child(label(text,13.,500.,chrome().ink))
                        .on_mouse_down(MouseButton::Left,cx.listener(move |s,_,w,cx|{
                            cx.stop_propagation();
                            s.action(Action::SingleSheet(i),w,cx);
                        })))));
        }
        if let Some(text)=self.writer.notice().or_else(||self.notice.as_ref()
            .filter(|(_,until)|Instant::now()<*until).map(|(s,_)|s.as_str())) {
            root=root.child(at(0.,self.top()+self.stage().h-60.,self.viewport.w,36.).flex().justify_center()
                .child(center().bg(rgba(0x152532e8)).rounded(px(14.)).px(px(20.))
                    .child(label(crate::interface::tr(text).to_owned(),13.,600.,WHITE))));
        }
        if self.interaction.modal() {root=root.child(self.interaction_view(cx));}
        if self.automated {self.probe_render(w,cx);}
        root
    }
}
