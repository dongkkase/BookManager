use super::*;
use crate::work::transfer::DraftDrop;

impl Desk {
    pub(in crate::work) fn draft_drop_kind(paths:&[PathBuf])->DraftDrop {
        let mut result=DraftDrop::Register;
        for path in paths.iter().take(101) {
            match intake::ext(path).as_str() {
                "bmepub"|"epub"=>return DraftDrop::Open,
                "png"|"jpg"|"jpeg"|"webp"|"mp3"|"m4a"=>result=DraftDrop::Insert,
                "txt" if result!=DraftDrop::Insert=>result=DraftDrop::Text,
                _=>{}
            }
        }
        result
    }

    fn draft_editable(&self)->bool {
        let t=self.studio();
        t.session.as_ref().is_some_and(|s|!s.reload && !s.composing) && !t.device.open && t.press.source.is_none()
            && self.menu==Menu::None && !self.work_busy() && !self.pending && !self.saving_catalog
    }

    pub(in crate::work::tools::writer) fn draft_insertion(&self,pos:Point<Pixels>,cx:&App)->Option<Insertion> {
        if !self.draft_editable() {return None;}
        self.studio().body.read(cx).drop_at(pos)
    }

    pub(in crate::work) fn draft_drop_guide(&self,kind:DraftDrop,pos:Point<Pixels>,cx:&App)->Option<Div> {
        if self.menu!=Menu::None || pos.y-self.titlebar<px(crate::style::workspace_header_height()) {return None;}
        let t=self.studio();
        let c=self.c;
        let overlay=div().absolute().size_full().left_0().top_0();
        if matches!(kind,DraftDrop::Insert|DraftDrop::Registered) && self.draft_editable()
            && let Some(target)=t.body.read(cx).asset_guide(pos) {
            return Some(overlay.child(canvas(|_,_,_|{},move|_,_,w,cx|target.paint(c,w,cx)).absolute().size_full()));
        }
        let text=match kind {
            DraftDrop::Registered=>return None,
            DraftDrop::Text=>"TXT 불러오기",
            DraftDrop::Open=>"프로젝트 열기",
            _ if t.session.is_none()=>return None,
            _=>"자료에 등록",
        };
        Some(overlay.child(center().absolute().left(px(14.)).top(px(120.)).px(px(15.)).h(px(36.))
            .rounded(px(8.)).bg(rgb(c.good)).child(label(text,13.,620.,c.button))))
    }
}
