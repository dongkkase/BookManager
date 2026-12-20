use super::*;
use crate::work::tools::covers::panel::description;

impl Desk {
    pub(in crate::work::tools) fn cover_tool_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        let state=&self.work.tools.covers;
        let q=&self.work.queues[SLOT];
        let c=self.c;
        let mut body=col().w_full().gap(px(10.)).p(px(10.));
        let cancel=button(outline(c).child(label("취소",13.,570.,c.muted)),"tool-art-cancel",c,cx,Self::dismiss_tool_menu);
        match menu {
            Menu::ArtSources=>return self.art_source_list(cx),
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
                    body=body.child(line(format!("{} · {}권을 목록에서 제외할까요?",filename(&group.path),group.indexes.len()),14.,640.,c.ink))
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
                body=body.child(label(format!("체크한 {}권의 표지를 저장할까요?",q.checked),15.,680.,c.ink));
                for (method,count) in methods.into_iter().zip(counts) {
                    if count==0 {continue;}
                    body=body.child(row().w_full().child(label(description(method),12.5,620.,c.muted))
                        .child(grow()).child(label(format!("{count}권"),13.,640.,c.ink)));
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
            Menu::ArtDone=>{
                let Some(report)=&state.report else {return body;};
                let summary=format!("저장 {}권   ·   실패 {}권   ·   취소 {}권",report.saved,report.failed,report.skipped);
                let height=(report.logs.len() as f32*66.).min((self.height-260.).clamp(80.,315.));
                let rows=uniform_list("art-result-list",report.logs.len(),cx.processor(move |s,range:std::ops::Range<usize>,_,cx|{
                    let Some(report)=&s.work.tools.covers.report else {return Vec::new();};
                    range.filter_map(|i|{
                        let (path,detail,success)=report.logs.get(i)?;
                        let target=path.clone();
                        let full=format!("{}\n{}",path.display(),detail);
                        let data=col().flex_1().min_w_0().gap(px(5.))
                            .child(line(filename(path),13.,630.,if *success {c.ink} else {c.gold}))
                            .child(line(detail.clone(),12.,520.,c.muted));
                        Some(row().w_full().h(px(66.)).border_b_1().border_color(rgb(c.line)).child(data)
                            .child(button(square("Copy",c),("art-copy",i),c,cx,move |s,_,cx|{
                                cx.write_to_clipboard(ClipboardItem::new_string(full.clone()));
                                s.message("경로와 처리 기록을 복사했습니다.",cx);
                            }))
                            .child(button(square("FolderOpen",c),("art-reveal",i),c,cx,move |_,_,cx|cx.reveal_path(&target))))
                    }).collect::<Vec<_>>()
                })).h(px(height)).w_full();
                body=body.child(label(summary,14.,680.,c.ink)).child(rows)
                    .child(row().child(grow()).child(button(chip("Check","확인",c),"art-results-ok",c,cx,Self::dismiss_tool_menu)));
            }
            _=>{}
        }
        body
    }
}
