use super::*;
use serde_json::{json,Value};

impl Desk{
    pub(crate) fn log_button_point(&self, clear: bool, cx: &App) -> Point<Pixels> {
        let panel = &self.work.results;
        assert!(self.result_open());
        assert_eq!(!panel.query.is_empty(), clear);
        let input = panel.input.read(cx);
        if clear { return crate::controls::cancel_point(input, 12.); }
        let field = input.rendered_bounds().unwrap();
        point(field.right() + px(39.), field.center().y)
    }

    pub(in crate::work) fn log_probe(&self)->Value{
        let p=&self.work.results;
        let Some(report)=&p.report else{return Value::Null;};
        let scroll=self.result_scroll();
        json!({
            "plain":p.plain,"allSelected":p.all_selected && p.focus == Control::Rows,"counts":report.counts(),"entries":report.entries.len(),
            "rows":p.filtered.rows.len(),"lines":p.filtered.lines.len(),"copies":p.copies,
            "next":report.next.as_ref().map(|(_,items)|items.len()),"error":p.missing_output,"copied":p.copied,"keyboard":p.keyboard,
            "focus":format!("{:?}",p.focus),"bottom":scroll.max_offset().y>px(0.) && scroll.offset().y+scroll.max_offset().y<=px(1.),
            "scroll": [-scroll.offset().x, -scroll.offset().y], "height": scroll.bounds().size.height,
            "pending":self.result_waiting(),
            "cancelled":report.cancelled,"completionCues":self.work.completion_cues.get(),
            "firstError":report.entries.first().filter(|e| e.kind == Outcome::Error).map(|e| &e.detail),
            "firstRow":report.entries.first().map(|e|e.display_lines(self.menu == Menu::EpubLog)),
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
                let mut report=if op=="large" {Report::new("메타데이터 저장 결과",items)}
                    else {Report::archive("압축 파일 구조 정리 결과",items)};
                if op!="large"{
                    report.cancelled=op=="cancel";
                    report.forward(Tab::Renamer,vec![profile::root().join("missing.cbz")]);
                }
                self.menu=if op=="large"{Menu::MetaDone}else{Menu::OrgDone};
                self.install_result(report,w,cx);
            }
            target if target.starts_with("pointer-") => {
                let (phase, button) = target["pointer-".len()..].split_once('-').unwrap();
                let results = &self.work.results;
                assert!(self.result_open());
                let point = |kind| results.targets.borrow()[&kind];
                let position = match button {
                    "view" => point(Control::Format),
                    "copy" => point(Control::Copy),
                    "close" => point(Control::Close),
                    "next" => point(Control::Continue),
                    "dismiss" => point(Control::Dismiss),
                    "search" => results.input.read(cx).rendered_bounds().unwrap().center(),
                    "summary" => point(Control::Format) - gpui::point(px(0.), px(60.)),
                    "header" => point(Control::Dismiss) - gpui::point(px(450.), px(0.)),
                    _ => panic!("invalid result target"),
                };
                let press = matches!(phase, "down" | "click");
                let release = matches!(phase, "up" | "click");
                w.on_next_frame(move |w, cx| {
                    w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx);
                    if press {
                        w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                            position, button: MouseButton::Left, click_count: 1, ..Default::default()
                        }), cx);
                    }
                    if release {
                        w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                            position, button: MouseButton::Left, click_count: 1, ..Default::default()
                        }), cx);
                    }
                });
            }
            "plain"=>self.activate_result(Control::Format,w,cx),
            "copy"=>self.activate_result(Control::Copy,w,cx),
            "next"=>self.activate_result(Control::Continue,w,cx),
            "last"|"none"|"empty"|"reason"|"error-line"=>{
                let value=match op{
                    "last"=>"마지막","none"=>"ZZZZZZZ","reason"=>"두 번째",
                    "error-line"=>"실패.epub - 처리할 수 없음",_=>"",
                };
                self.focus_result(Control::Search,w,cx);
                self.work.results.input.update(cx,|q,cx|q.set(value,w,cx));
            }
            "end"=>self.work.results.scroll.scroll_to_bottom(),
            _=>panic!("invalid result action")
        }
        cx.notify();
    }
}
