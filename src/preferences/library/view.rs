use super::*;
use super::super::view::help;
use order::{Group,Slot};

#[derive(Clone)]
struct FolderDrag {
    revision:u64,
    path:PathBuf,
    whole:bool,
    title:String,
    colors:Colors,
}

impl Render for FolderDrag {
    fn render(&mut self,_:&mut Window,_:&mut Context<Self>)->impl IntoElement {
        let c=self.colors;
        outline(c).shadow_sm().max_w(px(300.)).child(icon("GripVertical",15.,c.muted))
            .child(line(self.title.clone(),12.,640.,c.ink))
    }
}

fn fieldset(c:Colors,inset:f32)->Div {
    col().w_full().flex_none().border_1().border_color(rgb(c.line)).bg(rgb(c.card))
        .p(px(inset)).rounded(px(13.)).gap(px(16.)).shadow_sm()
}

fn after(list:&ScrollHandle,index:usize,w:&Window)->bool{
    list.bounds_for_item(index).is_some_and(|bounds|{
        let middle=bounds.top()+list.offset().y+bounds.size.height/2.;
        w.mouse_position().y>=middle
    })
}

impl Desk {
    fn folder_handle(&self,index:usize,whole:bool)->Stateful<Div> {
        let c=self.c;
        let item=&self.prefs.folders.as_ref().unwrap().rows[index];
        let name=if !whole {item.title()}else if item.group.is_empty() {interface::tr("그룹 없음").into()}
            else {item.group.clone()};
        let drag=FolderDrag{revision:self.prefs.revision,path:item.path.clone(),whole,title:name,colors:c};
        let id=if whole {"prefs-group-grip"}else{"prefs-entry-grip"};
        let handle=center().w(px(24.)).h(px(29.)).flex_none().rounded(px(4.)).cursor_grab()
            .child(icon("GripVertical",14.,c.muted)).id((id,index)).hover(move|s|s.bg(rgb(c.hover)))
            .on_drag(drag,|info,_,_,cx|cx.new(|_|info.clone()));
        explain(handle,"드래그하거나 Alt + ↑/↓로 이동",c)
    }

    fn folder_target(&self,node:Div,slot:Slot,index:usize,cx:&Context<Self>)->Stateful<Div> {
        let c=self.c;
        let view=self.prefs.folders.as_ref().unwrap().list.clone();
        node.id(("prefs-folder-position",index))
            .drag_over::<FolderDrag>(move|node,drag,w,_|{
                let node=node.bg(rgb(c.tint)).border_color(rgb(c.accent));
                if !drag.whole && !matches!(slot,Slot::Entry(_)) {node}
                else if after(&view,index,w) {node.border_b_2()}else{node.border_t_2()}
            })
            .on_drop(cx.listener(move|s,drag:&FolderDrag,w,cx|{
                cx.stop_propagation();
                if s.menu!=Menu::Preferences || drag.revision!=s.prefs.revision {return;}
                let Some(state)=s.prefs.folders.as_ref() else {return;};
                let Some(from)=state.rows.iter().position(|r|r.path==drag.path) else {return;};
                let below=after(&state.list,index,w);
                s.move_preference_folder(from,drag.whole,slot,below,w,cx);
            }))
    }

    fn preference_folder_list(&self,groups:&[Group],cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let state=p.folders.as_ref().unwrap();
        let c=self.c;
        let add=outline(c).h(px(36.)).min_w(px(70.)).bg(rgb(c.accent))
            .border_color(rgb(if p.focus==Focus::Body(0) {c.ink}else{c.accent}))
            .child(icon("FolderPlus",16.,0xffffff)).child(label("추가",12.5,640.,0xffffff));
        let enabled=p.editing_folders();
        let top=row().w_full().justify_between().gap(px(8.)).flex_none().child(line("등록 폴더",13.,650.,c.ink));
        let top=if enabled {
            top.child(click(add,"prefs-folder-add",cx,
                |s,w,cx|s.preference_action(PrefAction::Folder(Action::Add),1,w,cx)).hover(|n|n.opacity(0.86)))
        }else{top.child(add.opacity(0.5))};
        let mut list=col().w_full().flex_none().min_h(px(240.)).max_h(px((self.height*0.52).max(255.)))
            .border_1().border_color(rgb(c.line)).rounded(px(5.)).id("prefs-folders")
            .track_scroll(&state.list).overflow_y_scroll();
        let mut index=0;
        for group in groups {
            let root=group.rows[0];
            let name=if group.name.is_empty(){interface::tr("그룹 없음").to_string()}else{group.name.clone()};
            let heading=row().w_full().min_h(px(35.)).flex_none().px(px(6.)).gap(px(6.)).bg(rgb(c.panel))
                .border_b_1().border_color(rgb(c.line)).child(self.folder_handle(root,true))
                .child(line(name,11.5,620.,c.muted));
            list=list.child(self.folder_target(heading,Slot::Heading(root),index,cx));
            index+=1;
            for &i in &group.rows {
                let item=&state.rows[i];
                let selected=state.active==Some(i);
                let focus=p.folder_cursor() && state.cursor==i;
                let path=item.path.to_string_lossy().into_owned();
                let content=row().flex_1().h_full().gap(px(8.)).child(icon("Folder",16.,c.ink))
                    .child(col().flex_1().child(line(item.title(),12.5,640.,c.ink))
                        .child(line(path.clone(),11.5,500.,c.muted).text_ellipsis_middle()));
                let remove=center().size(px(28.)).rounded(px(5.)).flex_none().border_1()
                    .border_color(rgb(c.line)).bg(rgb(c.card)).child(icon("Trash2",14.,c.danger));
                let entry=row().flex_none().h(px((43.*interface::scale()).max(40.)+6.)).w_full().gap(px(6.))
                    .border_b_1().border_color(rgb(if focus {c.accent}else{c.line})).pr(px(6.))
                    .when(selected,|n|n.bg(rgb(c.tint)))
                    .child(div().w(px(2.)).flex_none().h_full().when(selected || focus,|n|n.bg(rgb(c.accent))))
                    .child(div().pl(px(15.)).child(self.folder_handle(i,false)))
                    .child(explain(button(content,("prefs-folder-row",i),c,cx,
                        move|s,w,cx|s.select_preference_folder(i,w,cx)),path,c))
                    .child(explain(button(remove,("prefs-folder-remove",i),c,cx,
                        move|s,w,cx|s.remove_preference_folder(i,w,cx)),"등록 해제",c));
                list=list.child(self.folder_target(entry,Slot::Entry(i),index,cx));
                index+=1;
            }
        }
        if groups.is_empty(){
            list=list.child(center().w_full().h(px(230.)).gap(px(8.)).child(icon("FolderPlus",20.,c.muted))
                .child(help("추가할 폴더를 선택하세요.",c)));
        }else if cx.has_active_drag() && !groups.iter().any(|g|g.name.is_empty()) {
            let target=center().w_full().min_h(px(39.)).flex_none().bg(rgb(c.soft))
                .child(help("여기에 놓으면 그룹에서 제외됩니다.",c));
            list=list.child(self.folder_target(target,Slot::Ungrouped,index,cx));
        }
        col().w_full().gap(px(8.)).flex_none().child(top).child(list)
    }

    fn preference_folder_preview(&self,groups:&[Group],cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let c=self.c;
        let state=p.folders.as_ref().unwrap();
        let header=row().w_full().flex_none().justify_between().px(px(6.)).h(px(28.))
            .child(line("라이브러리",13.,630.,c.ink)).child(icon("ChevronDown",14.,c.ink));
        let mut list=col().w_full().flex_none().max_h(px((self.height*0.48).max(235.)))
            .id("prefs-folder-preview").track_scroll(&state.preview).overflow_y_scroll();
        for group in groups {
            if !group.name.is_empty() {
                list=list.child(line(group.name.clone(),11.,540.,c.muted).mx(px(8.)).mt(px(8.)).mb(px(2.)).flex_none());
            }
            for &i in &group.rows {
                let item=&state.rows[i];
                let selected=state.active==Some(i);
                let node=row().w_full().flex_none().min_h(px(32.)).gap(px(8.))
                    .pl(px(if group.name.is_empty(){8.}else{21.})).pr(px(8.))
                    .border_l_2().border_color(if selected{rgb(c.accent)}else{rgba(0)})
                    .when(selected,|n|n.bg(rgb(c.tint)))
                    .child(icon("FolderOpen",16.,c.ink)).child(line(item.title(),12.,510.,c.ink));
                list=list.child(button(node,("prefs-folder-example",i),c,cx,
                    move|s,w,cx|s.select_preference_folder(i,w,cx)));
            }
        }
        if groups.is_empty(){list=list.child(help("라이브러리가 없습니다",c).p(px(12.)));}
        let canvas=col().w_full().flex_none().px(px(8.)).py(px(12.)).border_1().rounded(px(6.))
            .border_color(rgb(c.line)).gap(px(5.)).child(header).child(list);
        col().w_full().flex_none().gap(px(9.)).child(line("라이브러리 미리보기",13.,650.,c.ink))
            .child(help("폴더 탭에 표시될 이름과 그룹, 순서입니다. 변경사항은 ‘적용’을 누르면 반영됩니다.",c))
            .child(canvas).child(help("항목을 누르면 해당 라이브러리를 수정할 수 있습니다.",c))
    }

    fn preference_folder_editor(&self,state:&State,i:usize,stack:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let path=state.rows[i].path.to_string_lossy().into_owned();
        let header=row().w_full().flex_none().gap(px(12.)).child(label("경로",11.5,630.,c.ink))
            .child(line(path,12.,520.,c.ink).text_ellipsis_middle().flex_1())
            .child(button(square("X",c),"prefs-folder-editor-close",c,cx,Self::dismiss_folder_editor));
        let mut fields=if stack{col()}else{row()};
        for (title,input) in ["별칭","그룹"].into_iter().zip(state.fields.iter()) {
            let field=row().border_1().border_color(rgb(c.line)).rounded(px(8.)).bg(rgb(c.card))
                .gap(px(15.)).px(px(12.)).h(px((interface::size(20.)+12.).max(40.)))
                .child(label(title,12.,620.,c.ink).flex_none()).child(div().flex_1().child(input.clone()))
                .when(stack,|n|n.flex_none().w_full()).when(!stack,|n|n.flex_1());
            fields=fields.child(field);
        }
        col().w_full().flex_none().rounded_t(px(9.)).border_1().border_color(rgb(c.edge))
            .shadow_md().bg(rgb(c.panel)).p(px(12.)).gap(px(8.)).child(header)
            .child(fields.w_full().flex_none().gap(px(8.)))
    }

    fn preference_maintenance(&self,inset:f32,stack:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let p=&self.prefs;
        let state=p.folders.as_ref().unwrap();
        let mut card=fieldset(c,inset).child(line("인덱스 및 캐시 관리",14.,690.,c.ink))
            .child(row().gap(px(8.)).child(icon("Info",15.,c.accent))
                .child(help("이 영역의 관리 작업은 하단의 ‘적용’ 버튼과 별개로 실행됩니다.",c).flex_1()));
        for (slot,command,title,details) in [
            (2,Action::Refresh,"인덱스 색인 갱신","적용한 폴더에서 새 책과 변경된 파일을 확인합니다."),
            (3,Action::Clear,"중복 매칭 캐시 초기화","저장된 중복 파일 매칭 결과 캐시를 초기화합니다."),
        ] {
            let danger=command==Action::Clear;
            let active=p.editing_folders() && (danger || !state.saved.is_empty());
            let mut item=if stack {col().items_start()}else{row()};
            item=item.w_full().flex_none().gap(px(10.)).child(help(details,c).when(!stack,|n|n.flex_1()));
            let option=outline(c).h(px(36.)).max_w_full()
                .when(p.focus==Focus::Body(slot),|n|n.border_color(rgb(c.accent)))
                .when(danger,|n|n.child(icon("Trash2",14.,c.danger)))
                .child(line(title,12.5,610.,if danger {c.danger}else{c.ink}));
            item=if active {
                item.child(button(option,("prefs-maintenance",slot),c,cx,
                    move|s,w,cx|s.preference_action(PrefAction::Folder(command),1,w,cx)))
            }else{item.child(option.opacity(0.48))};
            card=card.child(item);
        }
        card
    }

    pub(in crate::preferences) fn preference_library(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let p=&self.prefs;
        let state=p.folders.as_ref().unwrap();
        let inset=(self.width*0.015).clamp(14.,22.);
        let width=self.width.min(1240.)-self.preference_sidebar()-2.*self.preference_inset()-2.*inset-8.;
        let stack=width<=580.*interface::scale().max(1.);
        let groups=order::groups(&state.rows);
        let list=self.preference_folder_list(&groups,cx);
        let preview=self.preference_folder_preview(&groups,cx);
        let columns=if stack {
            col().child(list).child(preview)
        }else{
            row().items_start().child(col().w(px((width-20.)*0.6)).flex_none().child(list))
                .child(col().flex_1().child(preview))
        };
        let intro=col().w_full().flex_none()
            .child(help("관리할 라이브러리 대상 폴더를 추가하세요. (등록된 폴더는 중복 검사에도 사용됩니다.)",c))
            .child(help("NAS나 대용량 드라이브의 폴더를 지정할 수 있습니다.",c));
        let mut registration=fieldset(c,inset).child(line("라이브러리 폴더 등록",14.,700.,c.ink))
            .child(intro).child(columns.w_full().gap(px(20.)).flex_none());
        if let Some(text)=state.warning.as_ref() {
            registration=registration.child(help(text.clone(),c).text_color(rgb(c.accent)));
        }
        if state.dirty() {
            let kept:HashSet<_>=state.rows.iter().map(|r|&r.path).collect();
            let removed=state.saved.iter().filter(|r|!kept.contains(&r.path)).count();
            if removed>0 {
                registration=registration.child(help(interface::format("폴더 {}개의 등록을 해제합니다. 원본 파일과 독서 기록은 유지됩니다.",
                    &[&number(removed)]),c).text_color(rgb(c.danger)));
            }
        }
        let content=col().w_full().flex_1().gap(px(18.)).pr(px(6.)).pb(px(10.))
            .id("prefs-library-content").track_scroll(&p.scroll).overflow_y_scroll()
            .child(registration).child(self.preference_maintenance(inset,stack,cx));
        let mut pane=col().w_full().flex_1().child(content);
        if let Some(i)=state.active {
            pane=pane.child(self.preference_folder_editor(state,i,width<380. && self.height>590.,cx));
        }
        pane
    }
}
