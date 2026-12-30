use super::*;
use std::{cell::Cell,rc::Rc};

fn audio_slider(gain:bool,value:f32,c:Colors,cx:&Context<Desk>)->Stateful<Div> {
    let anchor=Rc::new(Cell::new(None::<Bounds<Pixels>>));
    let cell=anchor.clone();
    let portion=value.clamp(0.,1.);
    div().id(if gain {"asset-gain"}else{"asset-time"}).flex_1().min_w_0().h(px(26.)).relative().cursor_pointer()
        .child(canvas(move|bounds,_,_|cell.set(Some(bounds)),|_,_,_,_|{}).absolute().size_full())
        .child(div().absolute().top(px(11.)).w_full().h(px(4.)).rounded_full().bg(rgb(c.edge)))
        .child(div().absolute().top(px(11.)).w(relative(portion)).h(px(4.)).rounded_full().bg(rgb(c.accent)))
        .child(div().absolute().top(px(7.)).left(relative(portion)).ml(px(-6.)).size(px(12.)).rounded_full().bg(rgb(c.accent)))
        .on_mouse_down(MouseButton::Left,cx.listener(move|d,e:&MouseDownEvent,_,cx|{
            let Some(bounds)=anchor.get() else {return;};
            let fraction=(f32::from(e.position.x-bounds.left())/f32::from(bounds.size.width).max(1.)).clamp(0.,1.);
            d.control_asset(if gain {Action::Volume(fraction)}else{Action::Seek(fraction.into())},cx);
            cx.stop_propagation();
        }))
}

fn sound(p:&preview::Preview,c:Colors,cx:&Context<Desk>)->Div {
    let s=&p.sample;
    let (pos,len)=(s.position.as_secs_f64(),s.length.as_secs_f64());
    let clock=|value:f64|if len<10. {format!("0:{value:05.2}")} else {crate::audio::clock(value)};
    let mut body=col().w_full().gap(px(16.)).px(px(28.)).items_center()
        .child(icon("Music",36.,c.good));
    if len>0. {
        body=body.child(row().gap(px(13.)).w_full()
            .child(muted(clock(pos),c))
            .child(audio_slider(false,(pos/len) as f32,c,cx))
            .child(muted(clock(len),c)));
    }
    body.child(row().gap(px(12.)).w_full()
        .child(button(toggle(s.playing,if s.playing {"일시 정지"}else{"재생"},c),"asset-play",c,cx,
            |d,_,cx|d.control_asset(Action::Toggle,cx)))
        .child(grow()).child(muted("음량",c)).child(audio_slider(true,p.gain,c,cx))
        .child(muted(format!("{:.0}%",p.gain*100.),c).w(px(38.)).text_right()))
}

impl Desk {
    pub(in crate::work::tools::writer) fn preview_is_font(&self) -> bool {
        let t = self.studio();
        t.resources.preview.as_ref().and_then(|p| t.session.as_ref()?.project().asset(&p.id))
            .is_some_and(|a| a.kind == "font")
    }

    pub(in crate::work::tools::writer) fn writer_asset_preview(&self,cx:&Context<Self>)->Div {
        let t=self.studio();
        let c=self.c;
        let Some(s)=&t.session else {return div();};
        let Some(p)=&t.resources.preview else {return div();};
        let Some(a)=s.project().asset(&p.id) else {return div();};
        let pad = self.writer_insets().0;
        let mut content = center().w_full().flex_none().min_h(px(180.)).p(px(18.))
            .bg(rgb(c.panel)).overflow_hidden().mb(px(16.));
        if p.loading {
            content=content.child(muted("불러오는 중",c));
        } else if let Some(pic)=&p.picture {
            let (width, height) = p.size.unwrap_or((1, 1));
            let width = width.max(1) as f32;
            let height = height.max(1) as f32;
            let available = (620_f32.min(self.width - 32.) - 38. - 2. * pad).max(1.);
            let scale = (self.height * 0.52 / height).min(available / width).min(1.);
            content = content.child(img(pic.clone()).object_fit(ObjectFit::Contain)
                .w(px(width * scale)).h(px(height * scale)));
        } else if let Some(font)=&p.font {
            let size = interface::size(20.);
            let title = s.project().meta("title");
            let title = if title.is_empty() { interface::tr("새 책") } else { title };
            content = content.child(div().font_family(font.clone()).w_full().text_center()
                .text_size(px(size)).line_height(px((size * 1.44).round())).text_color(rgb(c.ink))
                .whitespace_normal().child(div().child(title.to_string()))
                .child(div().child("Aa · 가나다 · 123")));
        } else if p.sample.ready {
            content=content.child(sound(p,c,cx));
        } else {content=content.child(icon("File",27.,c.muted));}
        let detail = format!("{} · {} B", a.mime, number(a.size));
        let mut form = col().w_full().p(px(pad)).child(content)
            .child(label(a.name.clone(), 13., 700., c.ink).w_full().whitespace_normal())
            .child(label(detail, 11., 400., c.muted).mt(px(12.)).w_full().whitespace_normal()
                .line_height(px(interface::size(11.) * 1.7)));
        if !p.warning.is_empty() {
            form = form.child(label(interface::tr(&p.warning).to_string(), 12., 400., c.danger).w_full().whitespace_normal());
        }
        form
    }

    pub(in crate::work::tools::writer) fn asset_import_result(&self, cx: &Context<Self>) -> Option<Div> {
        let lib = &self.studio().resources;
        let count = lib.imported?;
        let c = self.c;
        let title = format!("{count} {}", editor_label("개 자료를 등록했습니다."));
        let close = center().flex_none().w(px(29.)).h(px(interface::size(24.).max(29.)))
            .rounded(px(6.)).child(icon("X", interface::size(14.), c.ink));
        let close = button(close, "asset-import-close", c, cx, |d, w, cx| {
            let lib = &mut d.studio_mut().resources;
            lib.imported = None;
            lib.rejected.clear();
            d.restore_writer_focus(w, cx);
            cx.notify();
        });
        let head = row().w_full().flex_none().gap(px(8.)).mb(px(10.))
            .child(label(title, 12., 400., c.ink).flex_1().whitespace_normal())
            .child(explain(close, "닫기", c));
        let mut body = col().w_full().flex_none().px(px(18.)).py(px(8.)).child(head);
        if !lib.rejected.is_empty() {
            body = body.child(label(editor_label("추가하지 못한 파일"), 12., 400., c.ink));
            for (name, detail) in &lib.rejected {
                let message = format!("•  {name} — {}", interface::tr(detail));
                body = body.child(label(message, 12., 400., c.danger).pl(px(12.)).py(px(3.))
                    .w_full().flex_none().whitespace_normal());
            }
        }
        Some(div().w_full().flex_none().max_h(px(150.)).bg(rgb(c.tint)).border_b_1().border_color(rgb(c.line))
            .child(div().id("asset-import-result").w_full().max_h(px(149.)).overflow_y_scroll().child(body)))
    }

    fn writer_file(&self, i: usize, a: &Asset, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = self.studio();
        let thumb = t.resources.thumbs.iter().find(|(id, _)| *id == a.id).and_then(|(_, p)| p.as_ref());
        let mut stamp = center().w_full().h(px(70.)).flex_none().bg(rgba(0xffffff99)).overflow_hidden();
        if let Some(pic) = thumb {
            stamp = stamp.child(img(pic.clone()).size_full().object_fit(ObjectFit::Contain));
        } else if a.kind == "font" {
            stamp = stamp.child(label("Aa", 28., 620., 0x26372d));
        } else {
            stamp = stamp.child(icon(if a.kind == "image" { "ToolImage" } else { "ToolMusic" }, 16., 0x26372d));
        }
        let node = col().size_full().gap(px(7.)).p(px(5.)).rounded(px(5.)).border_1().border_color(rgb(c.line))
            .child(stamp).child(line(a.name.clone(), 9., 460., c.ink).w_full().text_center());
        let insert = a.id.clone();
        let mut tile = click(node, ("asset-title", i), cx, move |d, w, cx| d.use_writer_asset(&insert, w, cx))
            .hover(move |n| n.border_color(rgb(c.accent))).active(move |n| n.bg(rgb(c.tint)));
        let mut title = a.name.clone();
        if a.kind != "font" {
            let drag = Item { owner: t.session.as_ref().map(|s| s.work.id.clone()).unwrap_or_default(), id: a.id.clone(), name: a.name.clone(), c };
            title.push_str(&format!(" · {}", interface::tr("본문으로 드래그하여 삽입")));
            tile = tile.cursor_grab().on_drag(drag, |info, _, _, cx| cx.new(|_| info.clone()));
        }
        let id = a.id.clone();
        let eye = center().absolute().right(px(5.)).top(px(5.)).size(px(26.)).rounded(px(5.))
            .bg(rgb(c.card)).border_1().border_color(rgb(c.line)).shadow(shadow(0x08152c14, 2., 7.))
            .child(icon("ToolEye", 12., c.ink));
        let preview = click(eye, ("asset-preview", i), cx, move |d, w, cx| d.show_writer_asset(&id, w, cx))
            .hover(move |n| n.border_color(rgb(c.accent))).active(move |n| n.bg(rgb(c.tint)));
        div().flex_1().min_w_0().relative().h_full()
            .child(style::title_hint(tile, title, c)).child(style::title_hint(preview, "자료 미리보기", c))
    }

    fn writer_imports(&self, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut actions = col().w_full().gap(px(7.)).flex_none();
        for (i, (glyph, title)) in [("ToolImage", "이미지 가져오기"), ("ToolFile", "폰트 가져오기"), ("ToolMusic", "오디오 삽입")].into_iter().enumerate() {
            let key = crate::shell::BarButton::ToolAction("writer-import-assets", i);
            let height = (interface::size(12.) * 1.43).round().max(18.) + 14.;
            let node = center().w_full().h(px(height)).flex_none().gap(px(7.))
                .rounded(px(7.)).border_1().border_color(rgb(c.line))
                .bg(rgb(mix(c.card, c.tint, self.bar_hover.amount(key))))
                .child(icon(glyph, if i == 2 { 14. } else { interface::size(12.) }, c.ink))
                .child(line(title, 12., 400., c.ink));
            let trigger = click(node, ("writer-import-assets", i), cx, move |s, w, cx| match i {
                0 => s.pick_writer_asset(AssetUse::Images, w, cx),
                1 => s.pick_writer_asset(AssetUse::Font, w, cx),
                _ => s.insert_writer_audio(w, cx),
            });
            actions = actions.child(self.bar_button(trigger, key, cx));
        }
        let centered = |text: &str, size: f32, step: f32| {
            let face = Lettering::workspace(size, 400., c.muted);
            let lines = face.normal_lines(text, px((width - 18.).max(1.)), None, w);
            let height = leading(face.size, step);
            let mut y = 0.;
            col().w_full().flex_none().items_center().children(lines.into_iter().map(|line| {
                shaped_caption(line, snapped_height(&mut y, height, w.scale_factor()))
            }))
        };
        let drop_zone = col().w_full().flex_none().items_center().gap(px(7.)).py(px(16.)).px(px(8.))
            .border_1().border_dashed().border_color(rgb(c.accent)).rounded(px(6.))
            .child(center().size(px(interface::size(12.) + 2.)).child(icon("ToolDownload", interface::size(12.), c.muted)))
            .child(centered(interface::tr("파일을 놓아 자료에 등록"), 12., 1.45))
            .child(centered("PNG · JPEG · WebP · MP3 · M4A · TTF · OTF · WOFF · WOFF2", 9., 1.6));
        col().w_full().flex_none().gap(px(12.)).child(label(editor_label("자료"), 11., interface::list_weight(600.), c.ink).mb(px(3.))).child(actions).child(drop_zone)
    }

    pub(in crate::work::tools::writer) fn writer_assets(&self, s: &Session, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let files = &s.project().assets;
        let c = self.c;
        let lib = &self.studio().resources;
        let hint = if files.is_empty() { "이미지·폰트·오디오를 모아두세요." }
            else { "이미지·오디오를 본문 원하는 위치로 드래그하세요. 클릭하면 현재 커서 위치에 삽입됩니다." };
        let track = self.writer_panel_scroll(53);
        let width = (width - 26. - if track.max_offset().y > px(0.) { 10. } else { 0. }).max(1.);
        let face = Lettering::workspace(11., 400., c.muted);
        let mut body = col().flex_none().w_full().px(px(13.)).py(px(16.)).gap(px(12.))
            .child(self.writer_imports(width, w, cx))
            .child(shaped_paragraph(face.normal_lines(interface::tr(hint), px(width), None, w), width, leading(face.size, 1.7)));
        if !files.is_empty() {
            let indices = lib.results(s.project(), cx);
            let menu = Menu::ToolChoice(ToolChoice::Writer(Choice::AssetFilter));
            let height = (interface::size(13.) * 1.45).round() + 16.;
            let search = row().w_full().min_w_0().h(px(height)).border_1().border_color(rgb(c.line)).rounded(px(5.))
                .bg(rgb(c.soft)).px(px(9.)).text_size(px(interface::size(13.)))
                .child(div().min_w_0().flex_1().child(lib.query.clone()))
                .when(!lib.query.read(cx).content.is_empty(), |n| n.child(
                    center().size(px(interface::size(16.))).flex_none().cursor_pointer().child(icon("X", 13., c.accent))
                        .id("writer-clear-asset-query").hover(|n| n.bg(rgb(c.tint)))
                        .on_mouse_down(MouseButton::Left, cx.listener(|d, _, w, cx| {
                            cx.stop_propagation();
                            let query = &d.studio().resources.query;
                            query.update(cx, |f, cx| f.set("", w, cx));
                            query.focus_handle(cx).focus(w, cx);
                        }))))
                .when(lib.query.focus_handle(cx).is_focused(w), |n| n.shadow(crate::style::choice_ring(c, false, true)));
            let select = row().h_full().flex_1().min_w_0().border_1().border_color(rgb(c.line))
                .when(self.menu == menu, |v| v.shadow(crate::style::choice_ring(c, false, true)))
                .rounded(px(5.)).bg(rgb(c.soft)).px(px(9.)).gap(px(5.))
                .child(line(FILTERS[lib.filter].1, 13., 400., c.ink).flex_1())
                .child(icon("ChevronDown", 13., c.ink));
            let filter = click(select, "writer-asset-filter", cx, move |d, w, cx| d.pop(menu, w, cx));
            body = body.child(col().w_full().gap(px(8.)).flex_none().child(search)
                .child(row().w_full().h(px(height + 2.)).gap(px(8.)).flex_none()
                    .child(filter)
                    .child(label(format!("{} / {}", indices.len(), files.len()), 11., 400., c.muted).flex_none())));
            if indices.is_empty() {
                body = body.child(label("일치하는 자료가 없습니다. 검색어나 종류를 변경하세요.", 12., 460., c.muted)
                    .w_full().whitespace_normal().text_center().line_height(px(leading(interface::size(12.), 1.8))).px(px(10.)).py(px(22.))
                    .mt(px(-12.)).mb(px(14.)));
            } else {
                let height = 100. + (interface::size(9.) * 1.44).round();
                let (mut grid, rows) = self.writer_rows(indices.len().div_ceil(2), height, cx);
                let visible = indices[(rows.start * 2).min(indices.len())..(rows.end * 2).min(indices.len())].to_vec();
                for pair in visible.chunks(2) {
                    let mut tiles = row().w_full().h(px(height)).pb(px(8.)).flex_none().gap(px(8.));
                    for &i in pair { tiles = tiles.child(self.writer_file(i, &files[i], cx)); }
                    if pair.len() == 1 { tiles = tiles.child(div().flex_1()); }
                    grid = grid.child(tiles);
                }
                let load = canvas(cx.processor(move |d, _, w, cx| d.asset_thumbnails(&visible, w, cx)), |_, _, _, _| {});
                body = body.child(grid.mt(px(2.)).mb(px(-8.)).child(load.absolute().size_0()));
            }
        }
        if files.is_empty() { body = body.pb(px(30.)); }
        let scroll = div().id("writer-assets").size_full().overflow_y_scroll()
            .when(track.max_offset().y > px(0.), |n| n.pr(px(10.))).child(body);
        self.scroll_region(scroll, &track, 53, cx)
    }
}
