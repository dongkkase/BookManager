use super::*;
use crate::popup::item;

fn description(text:impl crate::interface::Caption,c:Colors)->Div {
    div().text_size(px(12.)).line_height(px(19.)).text_color(rgb(c.muted)).child(text.caption())
}

impl Desk {
    pub fn root_options(&self,id:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let path=self.lib.folders[id].path.clone();
        let mut body=col().gap(px(2.)).w_full()
            .child(line(self.lib.folders[id].name.clone(),13.,650.,c.ink).mx(px(9.)).my(px(5.)));
        if let Some(state)=self.lib.roots.iter().position(|&r|r==id).and_then(|i|self.lib.scan_states.get(i)) {
            body=body.child(line(crate::interface::translated!("{}   ·   파일 {}   ·   색인 {}",state.text(),number(state.total),number(state.indexed)),
                11.5,520.,c.muted).mx(px(9.)).mb(px(6.)));
        }
        body.child(item(0,"FolderOpen","이 폴더 열기",false,c,cx,move|s,w,cx|s.go(Route::Folder(id),w,cx)))
            .child(item(1,"RefreshCw","라이브러리 갱신",false,c,cx,move|s,w,cx|s.select_scan(id,false,w,cx)))
            .child(item(2,"Database","메타데이터 최적화",false,c,cx,move|s,w,cx|s.select_scan(id,true,w,cx)))
            .child(hairline(c.line).my(px(4.)))
            .child(item(3,"FolderPlus","라이브러리 추가",false,c,cx,|s,w,cx|{
                s.edit_libraries(None,false,w,cx);
                s.choose_library(w,cx);
            }))
            .child(item(4,"Pencil","이름과 그룹 편집",false,c,cx,move|s,w,cx|s.edit_libraries(Some(id),false,w,cx)))
            .child(item(8,"Layers","목록에 추가·제외  ›",false,c,cx,move|s,w,cx|s.pop(Menu::RootLists(id),w,cx)))
            .child(item(9,"Wrench","파일 도구  ›",false,c,cx,move|s,w,cx|s.pop(Menu::RootTools(id),w,cx)))
            .child(item(5,"Tags","메타데이터 관리에 추가",false,c,cx,move|s,w,cx|s.receive_work(work::Tab::Metadata,vec![path.clone()],false,w,cx)))
            .child(item(6,"Monitor","파일 위치 보기",false,c,cx,move|s,_,cx|cx.reveal_path(&s.lib.folders[id].path)))
            .child(hairline(c.line).my(px(4.)))
            .child(item(7,"FolderX","라이브러리에서 등록 해제…",false,c,cx,move|s,w,cx|s.edit_libraries(Some(id),true,w,cx)))
    }

    pub fn scan_options(&self,id:usize,metadata:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut body=col().p(px(10.)).gap(px(12.))
            .child(line(self.lib.folders[id].name.clone(),15.,690.,c.ink))
            .child(description(if metadata {"기존 색인의 도서에서 메타데이터와 표지를 다시 읽습니다. 직접 편집한 값은 유지합니다."}
                else {"하위 폴더까지 도서 목록과 중복 검사 색인을 갱신합니다. 미연결 도서는 목록에서 숨기고 기존 정보와 독서 기록은 보존합니다."},c));
        for (force,name,detail) in [(false,"스마트 갱신",if metadata {"정보나 표지가 없거나 변경된 책을 확인합니다."} else {"새로 추가되거나 변경된 책의 정보를 읽습니다."}),
            (true,"전체 다시 스캔",if metadata {"색인에 있는 모든 책의 정보를 다시 읽습니다."} else {"색인과 폴더 목록을 다시 만들고 모든 책을 읽습니다."})] {
            body=body.child(button(row().border_1().border_color(rgb(if force {c.line} else {c.accent}))
                .rounded(px(9.)).p(px(13.)).gap(px(13.)).h(px(71.)).w_full().flex_none()
                .child(icon(if force {"RotateCcw"} else {"RefreshCw"},18.,c.accent))
                .child(col().gap(px(3.)).flex_1().child(label(name,13.,660.,c.ink)).child(description(detail,c)))
                .child(icon("ChevronRight",14.,c.muted)),("choose-index",force as usize),c,cx,
                move|s,w,cx|s.scan_root(id,metadata,force,w,cx)));
        }
        body.child(row().justify_end().child(button(outline(c).child(label("취소",12.,580.,c.muted)),"cancel-scan",c,cx,
            |s,w,cx|{s.menu=Menu::None;s.focus.focus(w,cx);})))
    }

    pub fn registry_screen(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let reg=&self.registry;
        let data=reg.current(cx);
        let active=reg.selected;
        let wide=self.width>680.;
        let initial=reg.guided && data.is_empty();
        let choose=if initial{"책 폴더 선택"}else if reg.guided{"폴더 더 추가"}else{"폴더 추가"};
        let guide=col().flex_none().w_full().p(px(14.)).gap(px(4.)).rounded(px(10.)).bg(rgb(c.tint))
            .child(label(if initial{"1 / 2 · 폴더 선택"}else{"2 / 2 · 저장하고 시작"},11.,650.,c.accent))
            .child(label(if initial{"책이 있는 폴더를 알려 주세요"}else{"라이브러리를 저장할 준비가 되었습니다"},16.,700.,c.ink).whitespace_normal())
            .child(description(if initial{"아래에서 책 폴더를 선택하세요. 하위 폴더에 있는 책도 함께 찾습니다."}
                else{"선택한 폴더를 확인한 뒤 저장하고 시작을 눌러 주세요. 책 목록과 표지는 자동으로 준비합니다."},c));
        let height=if reg.guided{if initial{142.}else{187.}}else{296.};
        let mut list=col().w_full().h(px(height)).id("registry-list").track_scroll(&reg.offset).overflow_y_scroll();
        let mut preview=col().w_full().id("registry-preview").max_h(px(116.)).overflow_y_scroll();
        let mut prior=None;
        for (i,v) in data.iter().enumerate() {
            let drag=|group:bool|center().w(px(if group {62.} else {21.})).h_full().rounded(px(5.)).cursor_move()
                .id(("reg-handle",2*i+group as usize)).hover(move|n|n.bg(rgb(c.hover)))
                .when(group,|n|n.child(line(if v.group.is_empty() {"그룹 없음".into()} else {v.group.clone()},10.5,580.,c.accent)))
                .when(!group,|n|n.child(icon("GripVertical",13.,c.muted)))
                .on_mouse_down(MouseButton::Left,cx.listener(move|s,e:&MouseDownEvent,w,cx|{
                    s.registry.draft=s.registry.current(cx);
                    s.registry.select(i,w,cx);
                    s.drag=Some(Drag::Registration(i,e.position.y.into(),i,group));
                    cx.stop_propagation();
                }));
            list=list.child(row().flex_none().h(px(46.)).rounded(px(6.)).w_full().px(px(4.))
                .when(active==i,|n|n.bg(rgb(c.tint)))
                .when(matches!(self.drag,Some(Drag::Registration(from,_,to,_)) if to==i && from!=to),
                    |n|n.border_1().border_color(rgb(c.accent)))
                .child(drag(false)).child(button(col().flex_1().justify_center().min_w_0().h_full().px(px(6.))
                    .child(line(v.title(),12.5,640.,if active==i {c.accent} else {c.ink}))
                    .child(line(v.path.to_string_lossy().nfc().collect::<String>(),10.5,500.,c.muted)),
                    ("reg-item",i),c,cx,move|s,w,cx|s.select_registration(i,w,cx))).child(drag(true)));
            if prior!=Some(&v.group) && !v.group.is_empty() {
                preview=preview.child(line(v.group.clone(),10.5,650.,c.muted).h(px(20.)).flex_none());
            }
            prior=Some(&v.group);
            preview=preview.child(button(row().w_full().flex_none().h(px(24.)).gap(px(8.)).pl(px(5.)).rounded(px(5.))
                .child(dot(5.,if i==active {c.accent} else {c.line})).child(line(v.title(),12.,600.,if i==active {c.accent} else {c.ink})),
                ("reg-jump",i),c,cx,move|s,w,cx|s.select_registration(i,w,cx)));
        }
        if data.is_empty() {
            list=list.child(center().size_full().child(col().items_center().gap(px(8.))
                .child(icon("FolderPlus",26.,c.muted)).child(label("추가할 폴더를 선택하세요.",13.,590.,c.muted))));
        }
        let mut editor=col().gap(px(7.)).min_w_0().flex_1();
        if !data.is_empty() {
            for (i,title) in ["표시 이름","그룹"].iter().enumerate() {
                editor=editor.child(label(*title,11.5,600.,c.muted)).child(row().px(px(9.)).h(px(33.)).w_full()
                    .rounded(px(7.)).border_1().border_color(rgb(c.edge)).bg(rgb(c.card)).child(reg.fields[i].clone()));
            }
            if !reg.guided {
                editor=editor.child(hairline(c.line).my(px(5.))).child(label("탐색 패널 미리보기",11.5,650.,c.muted)).child(preview);
            }
        } else {editor=editor.child(description("등록한 폴더가 여기에 표시됩니다. 도서 원본은 옮기지 않습니다.",c));}
        let body=if wide {row().items_start()} else {col()};
        let focus=move|s:StyleRefinement|s.border_1().border_color(rgb(c.accent)).bg(rgb(c.tint));
        let add=chip("FolderPlus",choose,c).when(reg.guided,|n|n.px(px(14.)).h(px(35.)).border_1().border_color(rgb(c.accent)));
        let mut actions=row().flex_wrap().gap(px(6.)).child(button(add,"reg-add",c,cx,Self::choose_library)
            .track_focus(&reg.add).focus(focus));
        if !data.is_empty() {
            actions=actions.child(button(outline(c).child(label("등록 해제",12.,580.,c.ink)),"reg-delete",c,cx,Self::unregister));
            for (down,name) in [(false,"ChevronUp"),(true,"ChevronDown")] {
                actions=actions.child(button(square(name,c),("reg-shift",down as usize),c,cx,
                    move|s,w,cx|s.step_registration(down,false,w,cx)));
            }
        }
        let removed=self.lib.registrations.iter().filter(|v|!data.iter().any(|r|r.path==v.path)).count();
        let save=chip("Check",if reg.guided{"저장하고 시작"}else{"적용"},c).h(px(33.)).px(px(14.));
        let active_save=data!=self.lib.registrations && !initial;
        let submit=if active_save{
            button(save,"reg-save",c,cx,Self::apply_registration).track_focus(&reg.save).focus(focus).into_any_element()
        }else{save.opacity(0.48).into_any_element()};
        col().w_full().flex_none().p(px(10.)).gap(px(12.))
            .when(reg.guided,|n|n.child(guide))
            .child(row().flex_wrap().gap(px(8.)).child(icon("LibraryBig",15.,c.accent)).child(label(interface::format("라이브러리 {}개",&[&data.len().to_string()]),13.,670.,c.ink))
                .child(grow()).child(actions))
            .child(body.w_full().gap(px(18.))
                .child(col().border_1().border_color(rgb(c.edge)).rounded(px(8.)).p(px(4.))
                    .when(wide && !initial,|n|n.w(px(341.))).when(!wide || initial,|n|n.w_full()).child(list))
                .when(!initial,|n|n.child(editor)))
            .when(!reg.guided,|n|n.child(description("왼쪽 손잡이는 폴더, 오른쪽 이름은 그룹 이동입니다. Alt + ↑↓에 Shift를 더하면 그룹을 옮깁니다.",c)))
            .child(hairline(c.line))
            .child(description(if reg.guided {interface::tr("저장하면 대시보드로 돌아가 책을 찾기 시작합니다.").to_owned()}
                else if removed==0 {interface::tr("원본은 현재 위치에 유지됩니다. 폴더를 추가하면 책과 표지를 자동으로 찾습니다.").into()}
                else {interface::format("폴더 {}개의 등록을 해제합니다. 원본 파일과 독서 기록은 유지됩니다.",&[&removed.to_string()])},c))
            .when_some(reg.error.clone(),|n,text|n.child(line(text,12.,600.,c.accent)))
            .child(row().w_full().justify_end().gap(px(8.))
                .child(button(outline(c).child(label("취소",12.,610.,c.ink)),"reg-cancel",c,cx,
                    |s,w,cx|{s.menu=Menu::None;s.focus.focus(w,cx);}).track_focus(&reg.cancel).focus(focus))
                .child(submit))
    }

    fn select_registration(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        self.registry.draft=self.registry.current(cx);
        self.registry.select(i,w,cx);
        self.focus.focus(w,cx);
    }
}
