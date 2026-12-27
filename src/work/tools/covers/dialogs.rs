use super::*;

impl Desk {
    pub(in crate::work) fn cover_report(&self)->Option<crate::work::results::Report>{
        use crate::work::results::{LogEntry,Outcome,Report};
        let r=self.work.tools.covers.report.as_ref()?;
        let entries=r.logs.iter().enumerate().map(|(i,(path,reason,saved))|{
            let status=if *saved{Outcome::Saved}else if i>=r.saved+r.failed{Outcome::Skipped}else{Outcome::Error};
            LogEntry::new(path,status,reason.clone())
        }).collect();
        let mut report=Report::new("표지 저장 결과",entries);
        report.summary=interface::translated!("저장 {}권 · 실패 {}권 · 취소 {}권",number(r.saved),number(r.failed),number(r.skipped));
        report.cancelled=r.skipped>0;
        Some(report)
    }

    pub(in crate::work::tools) fn cover_tool_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        let state=&self.work.tools.covers;
        let c=self.c;
        let mut body=col().w_full().gap(px(10.)).p(px(10.));
        let cancel=button(outline(c).child(label("취소",13.,570.,c.muted)),"tool-art-cancel",c,cx,Self::dismiss_tool_menu);
        if menu == Menu::ArtRemote && let Some(origin) = state.transfer.origin() {
            body = body.child(label("이 사이트에서 표지 이미지를 가져올까요?", 14., 620., c.ink))
                .child(line(origin, 13., 610., c.accent).w_full().rounded(px(7.)).p(px(10.)).bg(rgb(c.tint)))
                .child(label("저장을 누르기 전까지는 원본이 바뀌지 않습니다.", 12., 530., c.muted))
                .child(row().w_full().gap(px(8.)).mt(px(8.)).child(grow()).child(cancel)
                    .child(button(chip("Download", "가져오기", c), "art-remote-ok", c, cx, Self::accept_remote_cover)));
        }
        body
    }
}
