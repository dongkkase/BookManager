use super::*;

impl Desk {
    pub(in crate::work::metadata) fn artwork_row(&self,file:&Source,cx:&Context<Self>)->Div {
        let c=self.c;
        let state=&self.work.metadata.covers;
        let draft=file.meta.as_ref().unwrap();
        let writable=editable(file);
        let mut artwork=center().w(px(82.)).h(px(108.)).rounded(px(6.)).border_1().border_color(rgb(c.line))
            .bg(rgb(c.soft)).flex_none().overflow_hidden();
        let has=state.current.is_some();
        let mut dims=String::new();
        if let Some((asset,preview))=&state.current {
            artwork=artwork.child(img(preview.clone()).size_full().object_fit(ObjectFit::Contain));
            let (x,y)=asset.dimensions();
            dims=format!("   ·   {x} × {y}   ·   {} KB",number((asset.size() as usize).div_ceil(1024)));
        } else {artwork=artwork.child(icon("Image",24.,c.muted));}
        let row_start=row().w_full().gap(px(8.)).flex_none()
            .child(label("표지",12.5,if draft.change.changed() {690.} else {590.},if draft.change.changed() {c.accent} else {c.muted})
                .w(px(fields::label_width(self.width))).flex_none().text_right().pr(px(4.)));
        let row_start=if has {
            row_start.child(button(artwork,"meta-art-zoom",c,cx,|s,w,cx|s.pop(Menu::MetaArtwork,w,cx)))
        } else {row_start.child(artwork)};
        let mut actions=row().w_full().gap(px(6.)).flex_wrap();
        if writable {
            actions=actions.child(button(chip("FolderOpen","표지 이미지 선택",c),"meta-art-select",c,cx,Self::choose_artwork))
                .child(button(outline(c).child(icon("ClipboardList",14.,c.muted)).child(label("붙여넣기",12.,580.,c.ink)),
                    "meta-art-paste",c,cx,Self::paste_artwork));
            if file.media()==Media::Book {
                actions=actions.child(button(chip("ImageOutline","내부 이미지 선택",c),"meta-art-images",c,cx,|s,w,cx|s.picture_page(0,w,cx)));
            }
            if file.media()==Media::Text && (has || draft.cover.is_some()) && !matches!(draft.change,Change::Remove) {
                actions=actions.child(button(outline(c).child(icon("Trash2",13.,c.muted)).child(label("표지 삭제",12.,580.,c.muted)),
                    "meta-art-remove",c,cx,|s,w,cx|s.change_artwork(Change::Remove,w,cx)));
            }
            if file.media()==Media::Audio && draft.cover.is_some() {
                actions=actions.child(button(chip("RotateCcw","내장 원본 복귀",c),"meta-art-embedded",c,cx,
                    |s,w,cx|s.change_artwork(Change::Remove,w,cx)));
            }
            if draft.change.changed() || state.choosing {
                actions=actions.child(button(chip("RotateCcw","변경 취소",c),"meta-art-cancel",c,cx,
                    |s,w,cx|s.change_artwork(Change::Keep,w,cx)));
            }
        }
        if has {
            actions=actions.child(button(outline(c).child(icon("Download",13.,c.muted)).child(label("이미지 저장",12.,580.,c.muted)),
                "meta-art-save",c,cx,Self::export_current));
        }
        let status=if state.loading {"이미지를 불러오는 중입니다…"} else if !state.notice.is_empty() {&state.notice}
            else if !writable {"읽기 전용 표지"} else {
                match draft.change {
                    Change::Remove if file.media()==Media::Audio=>"저장하면 내장된 앞표지로 돌아갑니다.",
                    Change::Remove=>"저장하면 TXT 표지가 삭제됩니다.",
                    Change::Set(_)=>"저장하면 표지가 교체됩니다.",
                    Change::Keep if has=>"저장된 표지를 사용합니다.",
                    _=>"등록된 표지가 없습니다.",
                }
            };
        row_start.child(col().flex_1().min_w_0().gap(px(8.)).child(actions)
            .child(line(format!("{status}{dims}"),12.,550.,if draft.change.changed() {c.accent} else {c.muted})))
    }

    pub(in crate::work::metadata) fn artwork_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        let c=self.c;
        let state=&self.work.metadata.covers;
        let mut body=col().w_full().gap(px(9.)).p(px(9.));
        if menu==Menu::MetaArtwork {
            if let Some((_,preview))=&state.current {
                body=body.child(img(preview.clone()).w_full().h(px((self.height-200.).clamp(200.,614.))).object_fit(ObjectFit::Contain))
                    .child(row().child(grow()).child(button(chip("Download","표지 이미지 저장",c),"meta-art-export",c,cx,Self::export_current)));
            }
            return body;
        }
        let grid=&state.gallery;
        let cell=((self.height-286.)/3.).clamp(94.,154.);
        let mut title=row().gap(px(6.)).child(label(format!("내부 이미지 {}개",number(grid.total)),13.,650.,c.ink)).child(grow());
        for i in 0..2usize {
            if i==1 {title=title.child(label(format!("{} / {}",grid.page+1,grid.pages()),12.5,590.,c.muted));}
            let button_node=square(if i==0 {"ChevronLeft"} else {"ChevronRight"},c);
            if i==0 && grid.page>0 || i==1 && grid.page+1<grid.pages() {
                let page=if i==0 {grid.page-1} else {grid.page+1};
                title=title.child(button(button_node,("meta-art-page",i),c,cx,move|s,w,cx|s.picture_page(page,w,cx)));
            } else {title=title.child(button_node.opacity(0.38));}
        }
        body=body.child(title);
        if state.fetching || grid.items.is_empty() {
            return body.child(center().h(px(180.)).child(label(if state.fetching {"이미지를 확인하고 있습니다…"} else {"선택할 수 있는 이미지가 없습니다."},13.,570.,c.muted)));
        }
        for (r,items) in grid.items.chunks(4).enumerate() {
            let mut cells=row().w_full().gap(px(8.)).h(px(cell)).flex_none();
            for (col,e) in items.iter().enumerate() {
                let i=r*4+col;
                let active=i==state.cursor;
                let node=div().flex().flex_col().items_center().gap(px(4.)).rounded(px(8.)).h(px(cell)).min_w_0().flex_1()
                    .border_1().border_color(rgb(if active {c.accent} else {c.line})).p(px(7.)).bg(rgb(if active {c.tint} else {c.card}));
                if let Some((preview,x,y))=&e.preview {
                    let node=node.child(img(preview.clone()).h(px(cell-56.)).w_full().object_fit(ObjectFit::Contain))
                        .child(line(e.name.clone(),12.,600.,c.ink).w_full().text_center())
                        .child(line(format!("{}{x} × {y}",if e.current {"현재 표지   ·   "} else {""}),11.,560.,if e.current {c.accent} else {c.muted}));
                    cells=cells.child(button(node,("meta-picture",i),c,cx,move |s,w,cx|s.choose_picture(i,w,cx)));
                } else {
                    cells=cells.child(node.justify_center().child(icon("FileImage",22.,c.muted))
                        .child(line("이미지를 읽지 못했습니다.",11.,560.,c.muted)));
                }
            }
            for _ in items.len()..4 {cells=cells.child(div().flex_1());}
            body=body.child(cells);
        }
        body.child(row().gap(px(7.)).child(line("방향키로 이동하고 Enter로 선택하세요.",12.,530.,c.muted)).child(grow())
            .child(button(chip("Check","표지 선택",c),"meta-art-accept",c,cx,|s,w,cx|s.choose_picture(s.work.metadata.covers.cursor,w,cx))))
    }

    pub(in crate::work::metadata) fn artwork_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        if !matches!(self.menu,Menu::MetaPictures|Menu::MetaArtwork) {return false;}
        let key=event.keystroke.key.as_str();
        let state=&mut self.work.metadata.covers;
        if key=="escape" || key=="enter" && self.menu==Menu::MetaArtwork {
            self.menu=Menu::None;
            self.focus.focus(w,cx);
        } else if self.menu==Menu::MetaPictures && !state.fetching {
            match key {
                "pageup"|"pagedown"=>{
                    let page=state.gallery.page.saturating_add_signed(if key=="pageup" {-1} else {1});
                    if page<state.gallery.pages() && page!=state.gallery.page {self.picture_page(page,w,cx);}
                }
                "enter" if !event.is_held=>{let i=state.cursor;self.choose_picture(i,w,cx);}
                "up"|"down"|"left"|"right"|"home"|"end"=>{
                    let step=match key {"up"=>-4,"down"=>4,"left"=>-1,"right"=>1,"home"=>isize::MIN,_=>isize::MAX};
                    state.cursor=state.cursor.saturating_add_signed(step).min(state.gallery.items.len().saturating_sub(1));
                }
                _=>()
            }
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}
