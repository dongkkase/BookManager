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
        self.image_grid(&state.gallery,state.cursor,state.fetching,Self::picture_page,Self::choose_picture,cx)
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
