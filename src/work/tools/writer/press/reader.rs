use super::*;
use crate::reader::preview;

impl Desk {
    pub(in crate::work::tools::writer) fn proof_reader(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio();
        let Some(s)=&t.session else {return;};
        if s.composing || !t.inspector.valid() {
            self.message("본문 입력을 마치고 책 정보와 스타일을 확인하세요.",cx);
            return;
        }
        let owner=(s.work.id.clone(),s.project().revision);
        let title=persistence::safe_name(s.project().meta("title"));
        let book=s.work.book.clone();
        self.run_job("최신 원고를 뷰어로 열기",w,cx,move|p|{
            let copy=book.proof(&p)?;
            ensure!(p.finish(),"중단");
            Ok(copy)
        },move|d,result,w,cx|{
            let t=d.studio_mut();
            if t.session.as_ref().is_none_or(|s|s.work.id!=owner.0 || s.project().revision!=owner.1) {return;}
            let bytes=match result {
                Ok(data)=>data,
                Err(report)=>{
                    t.press.report=report;
                    t.press.checked=Some(owner);
                    d.writer_prompt(Dialog::Export(false),w,cx);
                    return;
                }
            };
            d.restore_writer_focus(w,cx);
            match preview::show(bytes,&title,"full".into(),d.automated,cx) {
                Ok(())=>d.studio_mut().status="교정 미리보기 창의 읽기 기록과 주석은 저장하지 않습니다.".into(),
                Err(error)=>d.message(error.to_string(),cx),
            }
        });
    }
}
