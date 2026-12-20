//! Attach keyboard activation to the same closure that serves the mouse.
//! Collect only while the owning Desk is building the toolbar or popup.
use super::*;
use std::cell::RefCell;
use std::collections::{HashMap,VecDeque};

pub(super) type Action = dyn Fn(&mut Desk, &mut Window, &mut Context<Desk>);

#[derive(Clone)]
pub(super) struct Button {
    pub id: ElementId,
    pub focus: FocusHandle,
    pub bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub hint: Option<SharedString>,
    pub checked: bool,
}

impl Button {
    pub fn name(&self) -> &str {
        match &self.id {
            ElementId::Name(id) | ElementId::NamedInteger(id, _) => id,
            _ => "",
        }
    }

    pub fn explanation(&self) -> Option<SharedString> {
        if let Some(text)=&self.hint {return Some(text.clone());}
        let index=match &self.id { ElementId::NamedInteger(_,i)=>*i, _=>0 };
        let name=match self.name() {
            "nav"=>["뒤로","앞으로","상위 폴더"].get(index as usize).copied()?,
            "choose-path"=>"경로 이동",
            "path-folders"=>"폴더 탐색",
            "fav"=>"즐겨찾기",
            "rescan"|"refresh-recent"=>"새로고침",
            "search-go"|"shortcut-f"=>"검색",
            "search-clear"=>"검색어 지우기",
            "search-history"=>"최근 검색어",
            "remove-search"=>"검색어 삭제",
            "clear-searches"=>"기록 지우기",
            "search-db"=>"내용 검색 인덱스",
            "search-scope" if index==0=>"검색 범위",
            "search-scope"=>"검색 대상",
            "genres"=>"태그 검색",
            "filters"=>"도서 필터",
            "groups"=>"그룹화",
            "sort"=>"정렬",
            "initial"=>"초성 필터",
            "view-options"=>"컬럼과 레이아웃",
            "view"=>["표 보기","격자 보기","타일 보기"].get(index as usize).copied()?,
            "more"=>"보기 설정",
            "actions"|"detail-more"|"info-context"=>"도서 작업",
            "detail"=>"상세 패널",
            "detail-info"=>"도서 정보",
            "close"=>"닫기",
            "column-step" if index%2==0=>"너비 줄이기",
            "column-step"=>"너비 늘리기",
            "column-move" if index%2==0=>"위로 이동",
            "column-move"=>"아래로 이동",
            _=>return None,
        };
        Some(interface::tr(name).to_owned().into())
    }

    pub fn opens_list(&self) -> bool {
        matches!(self.name(), "filters"|"groups"|"sort"|"more"|"actions"|"search-scope"|
            "path-folders"|"info-context"|"detail-more"|"root-actions")
    }

    pub fn present(&self) -> bool {
        self.bounds.get().is_some_and(|r| r.size.width>px(0.) && r.size.height>px(0.))
    }
}

#[derive(Default)]
pub(super) struct Group {
    pub entries: Vec<Button>,
}

struct Drawing {
    buttons: Group,
    previous: HashMap<ElementId,VecDeque<Button>>,
    accent: u32,
}

thread_local! {
    static DRAWING: RefCell<Option<Drawing>> = const { RefCell::new(None) };
}

// Restore the parent scope on unwind as well as on normal return. GPUI
// renders the main window and document windows on the same UI thread.
struct Restore(Option<Drawing>);
impl Drop for Restore {
    fn drop(&mut self) { DRAWING.replace(self.0.take()); }
}

impl Group {
    pub fn render<T>(&mut self, accent:u32, draw:impl FnOnce()->T) -> T {
        let mut previous=HashMap::<_,VecDeque<Button>>::new();
        for button in self.entries.drain(..) {
            previous.entry(button.id.clone()).or_default().push_back(button);
        }
        let _restore=Restore(DRAWING.replace(Some(Drawing {buttons:Group::default(),previous,accent})));
        let content=draw();
        *self=DRAWING.take().expect("keyboard scope").buttons;
        content
    }

    pub fn active(&self, w:&Window) -> Option<&Button> {
        self.entries.iter().find(|b| b.focus.is_focused(w))
    }

    pub fn focus(&self, edge:Edge, w:&mut Window, cx:&mut App) {
        let buttons=self.entries.iter().filter(|b|b.present()).collect::<Vec<_>>();
        let Some(current)=buttons.iter().position(|b| b.focus.is_focused(w)).or_else(|| {
            buttons.iter().position(|b|b.checked).or_else(||(!buttons.is_empty()).then_some(0))
        }) else {return;};
        let index=edge.index(current,buttons.len());
        buttons[index].focus.focus(w,cx);
    }
}

pub(crate) fn checked(yes:bool) {
    if yes {
        DRAWING.with_borrow_mut(|current| {
            if let Some(button)=current.as_mut().and_then(|d|d.buttons.entries.last_mut()) {
                button.checked=true;
            }
        });
    }
}

pub(crate) fn describe(text:&SharedString) {
    DRAWING.with_borrow_mut(|current| {
        if let Some(button)=current.as_mut().and_then(|d|d.buttons.entries.last_mut()) {
            button.hint=Some(text.clone());
        }
    });
}

pub(crate) fn click(
    node:Div,
    id:ElementId,
    cx:&Context<Desk>,
    action:impl Fn(&mut Desk,&mut Window,&mut Context<Desk>)+'static,
) -> Stateful<Div> {
    let button=DRAWING.with_borrow_mut(|current| {
        let drawing=current.as_mut()?;
        let old=drawing.previous.get_mut(&id).and_then(VecDeque::pop_front);
        let mut button=old.unwrap_or_else(|| Button {
            id:id.clone(),focus:cx.focus_handle().tab_stop(true),
            bounds:Rc::default(),hint:None,checked:false,
        });
        button.checked=false;
        button.hint=None;
        drawing.buttons.entries.push(button.clone());
        Some((button,drawing.accent))
    });
    let node=node.id(id).cursor_pointer();
    let Some((button,accent))=button else {
        return node.on_click(cx.listener(move |desk,_,w,cx| {
            cx.stop_propagation();
            action(desk,w,cx);
            cx.notify();
        }));
    };
    let action:Rc<Action>=Rc::new(action);
    let invoke=action.clone();
    let keyboard=button.clone();
    let bounds=button.bounds.clone();
    let target=button.focus.clone();
    node.track_focus(&button.focus)
        .child(canvas(move |r,_,_|bounds.set(Some(r)),move |r,_,w,_|{
            if target.is_focused(w) && w.last_input_was_keyboard() {
                w.paint_quad(gpui::outline(r,rgb(accent),BorderStyle::default())
                    .border_widths(px(2.)).corner_radii(px(6.)));
            }
        }).absolute().size_full().left_0().top_0())
        .on_key_down(cx.listener(move |desk,e:&KeyDownEvent,w,cx| {
            if !keyboard.focus.is_focused(w) || e.prefer_character_input || e.keystroke.modifiers.modified() {return;}
            let edge=match e.keystroke.key.as_str() {
                "up" if keyboard.opens_list()=>Edge::Last,
                "down" if keyboard.opens_list()=>Edge::First,
                "enter"|"space"=>Edge::Selected,
                _=>return,
            };
            w.prevent_default();
            cx.stop_propagation();
            if !e.is_held {desk.invoke_control(&keyboard,Some(edge),&*invoke,w,cx);}
        }))
        .on_click(cx.listener(move |desk,e:&ClickEvent,w,cx| {
            cx.stop_propagation();
            if !matches!(e,ClickEvent::Keyboard(_)) {
                desk.invoke_control(&button,None,&*action,w,cx);
            }
        }))
}
