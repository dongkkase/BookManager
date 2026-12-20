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
        let (Some(p),Some(s))=(t.blank.take(),&mut t.session) else {return;};
        if p.removed==0 || p.selected!=s.i {self.close_writer_prompt(w,cx);return;}
        let range=t.body.read(cx).range();
        let count=p.removed;
        match s.apply_rows(p.revision,p.chapters,p.all,range.clone(),range) {
            Ok(())=>{
                t.changed();
                t.status=crate::interface::translated!("빈 줄 {}개를 삭제했습니다.",number(count));
                self.writer_sync(w,cx);
            }
            Err(e)=>self.message(e.to_string(),cx),
        }
        self.close_writer_prompt(w,cx);
    }

    pub(super) fn blank_dialog(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=self.studio();
        let Some(p)=&t.blank else {return div();};
        let summary=if p.removed==0 {crate::interface::tr("삭제할 빈 줄이 없습니다.").into()} else {
            crate::interface::translated!("{}개 장에서 빈 줄 {}개를 삭제합니다.",number(p.chapters.len()),number(p.removed))
        };
        col().w_full().gap(px(13.)).child(row().gap(px(7.))
            .child(button(toggle(!p.all,"현재 장",c),"writer-blank-one",c,cx,|s,w,cx|s.inspect_blank(false,w,cx)))
            .child(button(toggle(p.all,"책 전체",c),"writer-blank-book",c,cx,|s,w,cx|s.inspect_blank(true,w,cx))))
            .child(label(summary,15.,650.,c.ink))
            .child(muted("표·코드·제목·내부 링크 대상과 낭독 표시를 유지합니다. 빈 장과 목록에는 편집할 문단을 남깁니다.",c))
            .child(muted("전체 변경도 실행 취소 한 번으로 되돌릴 수 있습니다.",c))
    }
}
