use super::*;
use crate::writer::blank;

impl Session {
    pub(super) fn apply_rows(&mut self,revision:u64,edits:Vec<(usize,Arc<Node>)>,all:bool,
        range:Range<usize>,after:Range<usize>)->Result<()> {
        ensure!(revision==self.project().revision && !self.composing,"원고가 변경됐습니다. 변경 내용을 다시 확인하세요.");
        ensure!(!edits.is_empty() && edits.iter().all(|(i,_)|*i<self.project().chapters.len()),"적용할 장을 확인하세요.");
        if !all {
            let (i,node)=edits.into_iter().next().unwrap();
            ensure!(i==self.i,"책의 현재 장이 바뀌었습니다.");
            self.replace_body(node,range,after,false)?;
            self.reload=true;
            self.last_type=None;
            self.styles=None;
        } else {
            let scope=Scope::Book;
            let before=SavedPoint::capture(&scope,self.project(),self.i,range);
            for (i,content) in edits {
                Arc::make_mut(&mut self.work.book.project.chapters[i]).content=content;
            }
            self.bump();
            self.choose(self.i,Some(after));
            let after=SavedPoint::capture(&scope,self.project(),self.i,self.select.clone());
            self.history.push(scope,before,after,false);
        }
        Ok(())
    }
}

impl Desk {
    pub(super) fn inspect_blank(&mut self,whole:bool,w:&mut Window,cx:&mut Context<Self>) {
        let Some(s)=&self.studio().session else {return;};
        if s.composing {return;}
        let p=s.project().clone();
        let index=s.i;
        self.run_job("삭제 가능한 빈 줄을 확인하고 있습니다",w,cx,move|progress|{
            blank::inspect(&p,index,whole,&||progress.stopped())
        },|s,plan,w,cx|{
            s.studio_mut().blank=Some(plan);
            s.writer_prompt(Dialog::Blank,w,cx);
        });
    }

    pub(super) fn apply_blank(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        if !t.blank.as_ref().is_some_and(|p| p.removed > 0) { return; }
        let (Some(p),Some(s))=(t.blank.take(),&mut t.session) else {return;};
        if p.selected != s.i { self.close_writer_prompt(w, cx); return; }
        let range=t.body.read(cx).range();
        let count=p.removed;
        match s.apply_rows(p.revision,p.chapters,p.all,range.clone(),range) {
            Ok(())=>{
                t.changed();
                t.status = interface::tr("빈 줄 {count}개를 정리했습니다.").replace("{count}", &number(count));
                self.writer_sync(w,cx);
            }
            Err(e)=>self.message(e.to_string(),cx),
        }
        self.close_writer_prompt(w,cx);
    }

    pub(super) fn blank_dialog(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let Some(p) = &self.studio().blank else { return div(); };
        let summary = if p.removed == 0 { interface::tr("삭제할 빈 줄이 없습니다.").into() } else {
            interface::tr("{chapters}개 장에서 빈 줄 {count}개를 정리합니다.")
                .replace("{chapters}", &number(p.chapters.len())).replace("{count}", &number(p.removed))
        };
        let hint = |text: &'static str| label(text, 11., 400., c.muted)
            .whitespace_normal().w_full().line_height(px(interface::size(18.7)));
        col().w_full().p(px(self.writer_insets().0)).gap(px(12.))
            .child(hint("빈 문단과 공백·탭만 있는 줄을 정리합니다. 문장이 있는 줄의 줄바꿈과 글자 서식은 유지합니다."))
            .child(self.writer_select(false, true, cx).mt(px(1.)).mb(px(1.)))
            .child(label(summary, 13., 400., c.ink).w_full().whitespace_normal())
            .child(hint("표·코드 블록과 내부 링크 대상은 보존합니다. 비어 있는 장·목록·인용·단에는 편집에 필요한 문단 하나를 남깁니다."))
            .child(hint("책 전체에 적용해도 한 번의 실행 취소로 되돌릴 수 있습니다."))
    }
}
