use super::*;
use serde_json::{json,Value};

impl Desk{
    pub(crate) fn log_button_point(&self, clear: bool, cx: &App) -> Point<Pixels> {
        let panel = &self.work.results;
        assert!(self.result_open());
        assert_eq!(!panel.query.is_empty(), clear);
        let field = panel.input.read(cx).rendered_bounds().unwrap();
        let x = if clear { (interface::size(12.) + 3.) * 0.5 } else { 39. };
        point(field.right() + px(x), field.center().y)
    }

    pub(in crate::work) fn log_probe(&self)->Value{
        let p=&self.work.results;
        let Some(report)=&p.report else{return Value::Null;};
        let scroll=self.result_scroll();
        json!({
            "plain":p.plain,"allSelected":p.all_selected && p.focus == Control::Rows,"counts":report.counts(),"entries":report.entries.len(),
            "rows":p.filtered.rows.len(),"lines":p.filtered.lines.len(),"copies":p.copies,
            "next":report.next.as_ref().map(|(_,items)|items.len()),"error":p.notice==Some("이어갈 파일이 없습니다. 저장 위치를 확인하세요."),
            "focus":format!("{:?}",p.focus),"bottom":scroll.max_offset().y>px(0.) && scroll.offset().y+scroll.max_offset().y<=px(1.),
            "scroll": [-scroll.offset().x, -scroll.offset().y], "height": scroll.bounds().size.height,
            "pending":self.result_waiting(),
        })
    }

    pub(in crate::work) fn exercise_log(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>){
        assert!(self.automated);
        match op{
            "large"|"gone"|"cancel"=>{
                let mut items=(0..12_000).map(|i|LogEntry::new(
                    &PathBuf::from(format!("/Example/{i:05}.epub")),Outcome::Saved,"")).collect::<Vec<_>>();
                items.push(LogEntry::new(Path::new("/Example/마지막 책.epub"),Outcome::Skipped,"원본 유지"));
                items.push(LogEntry::new(Path::new("/Example/실패.epub"),Outcome::Error,"처리할 수 없음\n두 번째 문장"));
                let mut report=Report::new("메타데이터 저장 결과",items);
                if op!="large"{
                    report.cancelled=op=="cancel";
                    report.forward(Tab::Renamer,vec![profile::root().join("missing.cbz")]);
                }
                self.menu=if op=="large"{Menu::MetaDone}else{Menu::OrgDone};
                self.install_result(report,w,cx);
            }
            "plain"=>self.activate_result(Control::Format,w,cx),
            "copy"=>self.activate_result(Control::Copy,w,cx),
            "next"=>self.activate_result(Control::Continue,w,cx),
            "last"|"none"|"empty"|"reason"=>{
                let value=match op{"last"=>"마지막","none"=>"ZZZZZZZ","reason"=>"두 번째",_=>""};
                self.focus_result(Control::Search,w,cx);
                self.work.results.input.update(cx,|q,cx|q.set(value,w,cx));
            }
            "end"=>self.work.results.scroll.scroll_to_bottom(),
            _=>panic!("invalid result action")
        }
        cx.notify();
    }
}
