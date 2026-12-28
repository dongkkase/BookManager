//! Native drag destinations follow the visible GPUI box, never a whole window.
use super::*;
use crate::image_drop::Zone;

#[derive(Default)]
pub(super) struct Transfer {
    pub(super) zone:Option<Zone>,
    address:Option<url::Url>,
}

impl Transfer {
    pub(super) fn origin(&self)->Option<String> {
        self.address.as_ref().map(|url|url.origin().ascii_serialization())
    }
}

impl Desk {
    fn cover_target(&self)->bool {
        let tool=&self.work.tools;
        self.work.tab==Tab::Tools && tool.current==Tool::Cover && !self.work_busy()
            && tool.covers.report.is_none() && tool.covers.current.is_some() && tool.covers.scope.is_some()
    }

    pub(in crate::work) fn accepts_cover_drop(&self)->bool {
        self.cover_target() && self.menu==Menu::None && !self.work.tools.covers.search.catalog && !self.work.tools.covers.archive
    }

    pub(in crate::work::tools) fn cover_drop_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let enabled=self.accepts_cover_drop();
        let waiting=self.menu==Menu::ArtRemote && self.cover_target();
        let transfer=&mut self.work.tools.covers.transfer;
        if !waiting {transfer.address=None;}
        if self.menu==Menu::ArtRemote && transfer.address.is_none() {
            self.dismiss_tool_menu(w,cx);
            return;
        }
        if !enabled {
            transfer.zone=None;
        } else if transfer.zone.is_none() {
            transfer.zone=Zone::attach(w,cx,Self::receive_cover_drop);
        }
    }

    fn receive_cover_drop(&mut self,input:Option<Input>,w:&mut Window,cx:&mut Context<Self>) {
        if !self.accepts_cover_drop() {return;}
        if let Some(input)=input {
            self.import_tool_image(input,w,cx);
        } else {
            self.message("이미지 파일이나 웹 이미지 주소 한 개를 끌어 놓으세요.",cx);
        }
    }

    pub(super) fn offer_remote_cover(&mut self,raw:&str,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu!=Menu::None || !self.cover_target() {return;}
        let Some(address)=images::web::parse(raw) else {
            self.message("공개 웹 이미지 주소를 사용하세요.",cx);
            return;
        };
        self.pop(Menu::ArtRemote,w,cx);
        if self.menu==Menu::ArtRemote {
            // Detach the native destination with the dialog, before the next paint.
            self.work.tools.covers.transfer=Transfer{zone:None,address:Some(address)};
        }
    }

    pub(super) fn accept_remote_cover(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu!=Menu::ArtRemote {return;}
        // A selection or scope change invalidates the retained URL in cover_tool_tick.
        self.cover_tool_tick(w,cx);
        let address=self.work.tools.covers.transfer.address.take();
        self.dismiss_tool_menu(w,cx);
        if self.automated || !self.cover_target() {return;}
        if let Some(url)=address {
            self.art_tab(0, w, cx);
            self.load_tool_image(true,Some(Origin::Local),move |_|Input::Address(url.into()).load().map(Some),w,cx);
        }
    }
}
