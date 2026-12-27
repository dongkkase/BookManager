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

    pub fn journey(&self) -> bool {
        match &self.id {
            ElementId::NamedInteger(name, index) => match name.as_ref() {
                "prev" | "next" => *index == 0,
                "page-dot" => *index < 100,
                _ => false,
            },
            _ => matches!(self.name(), "reading" | "continue-info" | "resume"),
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
            "filters"=>"필터",
            "groups"=>"그룹화",
            "sort"=>"정렬",
            "initial"=>"초성 필터",
            "view-options"=>"레이아웃 관리",
            "view"=>["표 보기","격자 보기","타일 보기"].get(index as usize).copied()?,
            "more"=>"더보기",
            "actions"|"detail-more"|"info-context"=>"도서 작업",
            "detail"=>"상세 패널",
            "detail-info"=>"도서 정보",
            "close"=>"닫기",
            "column-move"=>"끌어서 순서 변경",
            _=>return None,
        };
        Some(interface::tr(name).to_owned().into())
    }

    pub fn opens_list(&self) -> bool {
        matches!(&self.id,ElementId::NamedInteger(name,4) if name=="toolbar") ||
            matches!(&self.id,ElementId::NamedInteger(name,1 | 2) if name=="org-action") ||
            matches!(self.name(), "txt-choice"|"tool-choice"|"rename-pattern"|"org-folder"|"org-batch"|"meta-art-images"|"meta-pick"|"meta-sources"|"api-source"|"filters"|"groups"|"sort"|"more"|"initial"|"view-options"|"actions"|"search-scope"|
            "path-folders"|"info-context"|"detail-more"|"root-actions"|"root-menu"|"section-more"|"author-sort"|"recent-filter"|"layout-target"|"layout-group"|"layout-sort"|"layout-order")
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
    static PASSIVE: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn is_passive() -> bool { PASSIVE.get() }

pub(crate) fn passive<T>(draw: impl FnOnce() -> T) -> T {
    struct RestoreFlag(bool);
    impl Drop for RestoreFlag {
        fn drop(&mut self) { PASSIVE.set(self.0); }
    }
    let _restore = RestoreFlag(PASSIVE.replace(true));
    draw()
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

pub(crate) fn describe(id:&ElementId,text:&SharedString)->Option<Rc<Cell<Option<Bounds<Pixels>>>>> {
    DRAWING.with_borrow_mut(|current| {
        let entries=&mut current.as_mut()?.buttons.entries;
        let button=entries.iter_mut().rev().find(|b|b.id==*id)?;
        button.hint=Some(text.clone());
        Some(button.bounds.clone())
    })
}

fn focus_target(node: Div, id: ElementId, handle: Option<&FocusHandle>, cx: &Context<Desk>) -> (Stateful<Div>, Option<Button>) {
    let button=DRAWING.with_borrow_mut(|current| {
        let drawing=current.as_mut()?;
        let old=drawing.previous.get_mut(&id).and_then(VecDeque::pop_front);
        let mut button=old.unwrap_or_else(|| Button {
            id:id.clone(),focus:handle.cloned().unwrap_or_else(||cx.focus_handle().tab_stop(true)),
            bounds:Rc::default(),hint:None,checked:false,
        });
        if let Some(handle) = handle { button.focus = handle.clone(); }
        button.checked=false;
        button.hint=None;
        drawing.buttons.entries.push(button.clone());
        Some((button,drawing.accent))
    });
    let node = node.id(id);
    let Some((button, accent)) = button else { return (node, None); };
    let bounds=button.bounds.clone();
    let target=button.focus.clone();
    let library_option = button.name() == "library-option";
    let tab = button.name() == "tabs";
    let profile_tab = button.name() == "author-tab";
    let journal_outline = matches!(button.name(), "today" | "prev-month" | "next-month" | "goal" | "goal-cancel"
        | "goal-save" | "tracking" | "retry-activity");
    let catalog = button.name() == "tool-entry";
    let node = node.track_focus(&button.focus)
        .child(canvas(move |r,_,_|bounds.set(Some(r)),move |r,_,w,_|{
            if !catalog && target.is_focused(w) && w.last_input_was_keyboard() {
                let frame=if journal_outline { r.inset(px(-5.)) } else if tab {r.inset(px(1.))} else if profile_tab {r.inset(px(-4.))} else {r};
                w.paint_quad(gpui::outline(frame,rgb(accent),BorderStyle::default())
                    .border_widths(px(2.)).corner_radii(px(if library_option || tab || profile_tab { 0. } else { 6. })));
            }
        }).absolute().size_full().left_0().top_0());
    (node, Some(button))
}

pub(crate) fn focusable_with_handle(node: Div, id: impl Into<ElementId>, handle: &FocusHandle, cx: &Context<Desk>) -> Stateful<Div> {
    focus_target(node, id.into(), Some(handle), cx).0
}

pub(crate) fn focusable(node: Div, id: impl Into<ElementId>, cx: &Context<Desk>) -> Stateful<Div> {
    if is_passive() { return node.id(id); }
    focus_target(node, id.into(), None, cx).0
}

pub(crate) fn click(
    node:Div,
    id:ElementId,
    cx:&Context<Desk>,
    action:impl Fn(&mut Desk,&mut Window,&mut Context<Desk>)+'static,
) -> Stateful<Div> {
    click_with_focus(node, id, None, cx, action)
}

pub(crate) fn click_with_focus(
    node: Div,
    id: ElementId,
    handle: Option<&FocusHandle>,
    cx: &Context<Desk>,
    action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static,
) -> Stateful<Div> {
    if is_passive() { return node.id(id); }
    let (node, button) = focus_target(node, id, handle, cx);
    let node = node.cursor_pointer();
    let Some(button) = button else {
        return node.on_click(cx.listener(move |desk,_,w,cx| {
            cx.stop_propagation();
            action(desk,w,cx);
            cx.notify();
        }));
    };
    let action:Rc<Action>=Rc::new(action);
    let invoke=action.clone();
    let keyboard=button.clone();
    let node = if button.branch() {
        let hovered = button.clone();
        let action = action.clone();
        node.on_mouse_move(cx.listener(move |desk, _, w, cx| {
            if !w.last_input_was_keyboard() && desk.open_on_hover(&hovered) {
                desk.invoke_control(&hovered, None, &*action, w, cx);
            }
        }))
    } else { node };
    node.on_key_down(cx.listener(move |desk,e:&KeyDownEvent,w,cx| {
            if !keyboard.focus.is_focused(w) || e.prefer_character_input || e.keystroke.modifiers.modified() {return;}
            let edge=match e.keystroke.key.as_str() {
                "up" if keyboard.opens_list()=>Edge::Last,
                "down" if keyboard.opens_list()=>Edge::First,
                "right" if keyboard.branch() && desk.menu.context_parent() => Edge::First,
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
