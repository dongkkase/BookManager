use super::*;
use crate::work::tools::covers::panel::description;

impl Desk {
    pub(in crate::work) fn cover_report(&self)->Option<crate::work::results::Report>{
        use crate::work::results::{LogEntry,Outcome,Report};
        let r=self.work.tools.covers.report.as_ref()?;
        let entries=r.logs.iter().map(|(path,reason,saved)|{
            let status=if *saved{Outcome::Saved}else if reason=="작업 중단 · 원본 유지"{Outcome::Skipped}else{Outcome::Error};
            LogEntry::new(path,status,reason.clone())
        }).collect();
        let mut report=Report::new("표지 저장 결과",entries);
        report.summary=interface::translated!("저장 {}권 · 실패 {}권 · 취소 {}권",number(r.saved),number(r.failed),number(r.skipped));
        report.cancelled=r.skipped>0;
        Some(report)
    }

    pub(in crate::work::tools) fn cover_tool_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        let state=&self.work.tools.covers;
        let q=&self.work.queues[SLOT];
        let c=self.c;
        let mut body=col().w_full().gap(px(10.)).p(px(10.));
        let cancel=button(outline(c).child(label("취소",13.,570.,c.muted)),"tool-art-cancel",c,cx,Self::dismiss_tool_menu);
        match menu {
            Menu::ArtSources=>return self.art_source_list(cx),
            Menu::ArtRemote=>{
                if let Some(origin)=state.transfer.origin() {
                    body=body.child(label("이 사이트에서 표지 이미지를 가져올까요?",14.,620.,c.ink))
                        .child(line(origin,13.,610.,c.accent).w_full().rounded(px(7.)).p(px(10.)).bg(rgb(c.tint)))
                        .child(label("저장을 누르기 전까지는 원본이 바뀌지 않습니다.",12.,530.,c.muted))
                        .child(row().w_full().gap(px(8.)).mt(px(8.)).child(grow()).child(cancel)
                            .child(button(chip("Download","가져오기",c),"art-remote-ok",c,cx,Self::accept_remote_cover)));
                }
            }
            Menu::ArtGallery=>return self.image_grid(&state.gallery,state.cursor,state.fetching,Self::tool_gallery,Self::gallery_choice,cx),
            Menu::ArtImage(new)=>{
                if let Some((_,img_data))=&state.preview(new).content {
                    body=body.child(img(img_data.clone()).w_full().h(px((self.height-205.).clamp(184.,609.))).object_fit(ObjectFit::Contain))
                        .child(row().child(grow()).child(button(chip("Download","표지 이미지 저장",c),"art-zoom-export",c,cx,
                            move |s,w,cx|s.export_tool_image(new,w,cx))));
                }
            }
            Menu::ArtGroup(g)=>{
                if let Some(group)=state.groups.items.get(g) {
                    body=body.child(line(crate::interface::translated!("{} · {}권을 목록에서 제외할까요?",filename(&group.path),group.indexes.len()),14.,640.,c.ink))
                        .child(line("하위 폴더와 원본 파일은 유지됩니다.",12.,530.,c.muted))
                        .child(row().gap(px(8.)).child(grow()).child(cancel)
                            .child(button(chip("Check","제외",c),"art-group-ok",c,cx,move |s,w,cx|s.remove_tool_group(g,w,cx))));
                }
            }
            Menu::ArtSave=>{
                let mut counts=[0usize;5];
                let methods=[Method::Append,Method::Replace,Method::Text,Method::Linked,Method::Convert];
                for file in q.files.iter().filter(|v|v.checked) {
                    let method=state.options.method(&file.path);
                    if let Some(i)=methods.iter().position(|&m|m==method) {counts[i]+=1;}
                }
                body=body.child(label(crate::interface::translated!("체크한 {}권의 표지를 저장할까요?",q.checked),15.,680.,c.ink));
                for (method,count) in methods.into_iter().zip(counts) {
                    if count==0 {continue;}
                    body=body.child(row().w_full().child(label(description(method),12.5,620.,c.muted))
                        .child(grow()).child(label(crate::interface::translated!("{}권", count),13.,640.,c.ink)));
                }
                if counts[0]+counts[1]>0 {
                    body=body.child(line(if state.options.backup {"원본을 bak 폴더에 백업한 뒤 파일을 변경합니다."}
                        else {"백업이 꺼져 있습니다. 원본 파일이 변경됩니다."},12.5,600.,c.gold));
                }
                if counts[2]+counts[3]+counts[4]>0 {
                    body=body.child(line("DB 표지와 CBZ 변환은 기존 책 파일을 유지합니다.",12.,540.,c.muted));
                }
                body=body.child(row().w_full().gap(px(8.)).mt(px(8.)).child(grow()).child(cancel)
                    .child(button(chip("Save","저장",c),"art-save-ok",c,cx,Self::save_tool_art)));
            }
            _=>{}
        }
        body
    }
}
