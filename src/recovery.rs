//! Isolate a failed GPUI view construction from its sibling windows. Do not
//! retry each frame or replace a library, a document or unsaved editor state.
use super::*;
use crate::telemetry::{self,Area,Fault,Format};

#[derive(Default)]
pub(crate) struct Screen {
    pub failed:bool,
    #[cfg(feature="visual-checks")]
    pub inject:bool,
}

impl Screen {
    pub(crate) fn fail(&mut self,area:Area,format:Option<Format>){
        if self.failed{return;}
        self.failed=true;
        telemetry::fault(area,Fault::Render,format);
    }

    #[cfg(feature="visual-checks")]
    pub(crate) fn check(&mut self){
        assert!(!std::mem::take(&mut self.inject),"injected view failure");
    }
}

pub(crate) fn attempt(render:impl FnOnce()->AnyElement)->Option<AnyElement>{
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(render)).ok()
}

pub(crate) fn panel<T:'static>(area:Area,c:Colors,cx:&Context<T>,
    choose:fn(&mut T,bool,&mut Window,&mut Context<T>))->Div{
    let reader=area==Area::Viewer;
    let title=if reader{"뷰어 화면을 표시하지 못했습니다."}else{"BookManager 화면을 표시하지 못했습니다."};
    let help=if reader{"다시 시도해도 열리지 않으면 뷰어를 닫고 서재에서 책을 다시 열어 주세요."}
        else{"다시 시도해도 문제가 계속되면 작업을 확인한 뒤 앱을 다시 열어 주세요."};
    let button=|retry:bool|{
        let (id,text,bg,fg)=if retry{("view-retry","다시 시도",c.accent,c.button)}
            else{("view-close",if reader{"뷰어 닫기"}else{"종료"},c.soft,c.ink)};
        center().h(px(37.)).rounded(px(8.)).bg(rgb(bg)).px(px(18.))
            .child(label(text,14.,630.,fg)).id(id).cursor_pointer()
            .on_click(cx.listener(move|s,_,w,cx|{cx.stop_propagation();choose(s,retry,w,cx);}))
    };
    center().size_full().bg(rgb(c.bg)).text_color(rgb(c.ink)).font(interface::ui_font(500.))
        .child(card(c).w_full().max_w(px(446.)).p(px(22.)).gap(px(13.))
            .child(label(title,18.,660.,c.ink).whitespace_normal())
            .child(label(help,14.,510.,c.muted).whitespace_normal())
            .child(row().justify_end().gap(px(8.)).child(button(false)).child(button(true))))
}

impl Desk {
    fn handle_failure(&mut self,retry:bool,w:&mut Window,cx:&mut Context<Self>){
        if retry{
            self.recovery.failed=false;
            self.focus.focus(w,cx);
            cx.notify();
        }else{self.request_exit(w,cx);}
    }

    pub(crate) fn failure_view(&mut self,w:&mut Window,cx:&mut Context<Self>)->AnyElement{
        let mut view=panel(Area::Main,self.c,cx,Self::handle_failure).id("desk-error").track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::exit_key))
            .on_key_down(cx.listener(|s,e:&KeyDownEvent,w,cx|{
                if !e.is_held && e.keystroke.key=="enter" && !matches!(s.menu,Menu::TxtConfirm|Menu::Writer){
                    s.handle_failure(true,w,cx);
                }
            }));
        if matches!(self.menu,Menu::TxtConfirm|Menu::Writer)
            && let Some(dialog)=attempt(||self.popup(w,cx).into_any_element()){
            view=view.child(dialog);
        }
        if self.exit.active(){view=view.child(self.exit_overlay(cx));}
        view.into_any_element()
    }
}

#[cfg(test)]
#[::core::prelude::v1::test]
fn failure_stays_in_one_view_until_the_user_requests_a_retry(){
    let mut main=Screen::default();
    let reader=Screen::default();
    assert!(attempt(||panic!("synthetic failure")).is_none());
    main.fail(Area::Main,None);
    assert!(main.failed && !reader.failed);
    main.failed=false;
    assert!(!main.failed && attempt(||div().into_any_element()).is_some());
}
