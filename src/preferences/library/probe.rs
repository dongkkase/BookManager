use super::*;
use serde_json::{Value,json};

impl Desk {
    pub(crate) fn setup_draft(&self) -> Option<(usize, bool)> {
        let p=&self.prefs;
        let folders=p.folders.as_ref()?;
        (self.menu==Menu::Preferences && p.guiding_library())
            .then_some((folders.rows.len(), p.error.is_some() || folders.warning.is_some()))
    }

    pub(crate) fn exercise_first_library(&mut self, op:&str, books:PathBuf, w:&mut Window, cx:&mut Context<Self>) {
        assert!(self.setup_draft().is_some());
        match op {
            "attempt"=>self.preference_command("enter", false, true, w, cx),
            "cancel"=>self.preference_command("escape", false, false, w, cx),
            "add"|"duplicate"|"lost"=>{
                let paths=match op {
                    "lost"=>vec![books.join("unavailable-setup-test")],
                    "duplicate"=>vec![books.clone(),books],
                    _=>vec![books],
                };
                let state=self.prefs.folders.as_mut().unwrap();
                state.add(paths,true,w,cx);
                self.prefs.focus=Focus::Body(0);
                self.prefs.changed();
                cx.notify();
            }
            "remove"=>self.remove_preference_folder(0,w,cx),
            "cycle"=>{
                assert_eq!(self.prefs.focus,Focus::Body(0));
                for part in [Part::Group,Part::Grip,Part::Name,Part::Remove] {
                    self.preference_command("tab",false,false,w,cx);
                    assert!(self.prefs.folder_cursor());
                    assert_eq!(self.prefs.folders.as_ref().unwrap().part,part);
                }
                self.preference_command("tab",false,false,w,cx);
                assert_eq!(self.prefs.focus,Focus::Close);
                self.preference_command("tab",true,false,w,cx);
                assert_eq!(self.prefs.folders.as_ref().unwrap().part,Part::Remove);
                for _ in 0..2 {self.preference_command("tab",false,false,w,cx);}
                assert_eq!(self.prefs.focus,Focus::Apply);
            }
            "save"|"fail"=>{
                if op=="save" { assert_eq!(self.prefs.focus,Focus::Apply); }
                self.preference_command("enter",false,op=="fail",w,cx);
            }
            _=>panic!("unknown setup operation"),
        }
    }

    pub(in crate::preferences) fn folder_preference_report(&self, cx: &App)->Value {
        let Some(state)=self.prefs.folders.as_ref() else {return Value::Null;};
        let groups=order::groups(&state.rows);
        let tokens:Vec<_>=groups.iter().flat_map(|g|g.rows.iter().copied()).collect();
        let cursor_visible=state.cursor_target().is_some_and(|(list,i)|{
            let Some(bounds)=list.bounds_for_item(i).map(|b| state.part.focus_bounds(b)) else {return false;};
            let y=list.offset().y;
            let outer=self.prefs.scroll.bounds();
            bounds.top()+y>=outer.top().max(list.bounds().top()) && bounds.bottom()+y<=(outer.bottom()-self.folder_scroll_padding()).min(list.bounds().bottom())
        });
        let focus = if self.prefs.folder_cursor() {format!("{:?}", state.part)} else {format!("{:?}",self.prefs.focus)};
        json!({
            "visible":cursor_visible, "focus":focus,
            "aliasSelection":state.fields[0].read(cx).selection_offsets(),
            "editorMatches":state.active.is_some_and(|i| {
                let row = &state.rows[i];
                [row.alias.as_str(), row.group.as_str()].into_iter().zip(&state.fields)
                    .all(|(value, field)| field.read(cx).content.trim().nfc().eq(value.chars()))
            }),
            "count":state.rows.len(),"saved":state.saved.len(),"changed":state.dirty(),
            "order":tokens,"groups":groups.len(),"cursor":state.cursor,"active":state.active,
            "warning":state.warning.is_some(),"clear":self.menu==Menu::ClearDuplicates,
            "maintenanceError":self.prefs.maintenance_error.is_some(),
            "cacheCleared":self.status.as_deref().and_then(|text|text.strip_prefix(interface::tr("중복 매칭 캐시가 초기화되었습니다.")))
                .and_then(|text|text.strip_prefix(" (")?.strip_suffix(')')?.parse::<usize>().ok()),
            "indexUpdated":self.status.as_deref().is_some_and(|text|text.starts_with(
                interface::tr("대상 폴더의 변경사항을 확인하고 인덱스를 최신 상태로 갱신했습니다."))),
            "compact":self.preference_compact(),"frame":[self.width,self.height],
            "rootCount":self.lib.registrations.len(),
            "sideBySide":state.preview.bounds().left()>=state.list.bounds().right(),
            "listScroll":f32::from(state.list.max_offset().y),
            "previewScroll":f32::from(state.preview.max_offset().y),
            "previewWidth":f32::from(state.preview.bounds().size.width),
            "width":f32::from(state.list.bounds().size.width),
            "edited":state.rows.iter().position(|r|r.alias=="NAS 만화"),
            "external":state.rows.iter().any(|r|r.alias=="다른 창의 변경"),
            "shelf":self.lib.registrations.iter().position(|r|r.alias=="NAS 만화"),
        })
    }

    pub(in crate::preferences) fn exercise_folder_preferences(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>){
        assert!(self.automated && runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false));
        if op=="confirm-clear" {
            assert!(self.menu==Menu::ClearDuplicates && self.prefs.confirming_library_cache());
            self.clear_matches(w,cx);
            return;
        }
        if op=="cancel-clear" {
            assert!(self.menu==Menu::ClearDuplicates);
            self.menu=Menu::None;
            self.focus.focus(w,cx);
            cx.notify();
            return;
        }
        assert!(self.menu==Menu::Preferences && self.prefs.editing_folders());
        if let Some(key)=op.strip_prefix("press-") {
            let key=["enter","escape","space","tab","shift-tab","up","down","alt-up","alt-shift-up",
                "alt-down","alt-shift-down","ctrl-s","f5","backspace","end","home"]
                .into_iter().find(|&name|name==key).expect("allowed preference shortcut");
            let stroke=Keystroke::parse(key).unwrap();
            w.on_next_frame(move|w,cx|{w.dispatch_keystroke(stroke,cx);});
            cx.notify();
            return;
        }
        let state=self.prefs.folders.as_mut().unwrap();
        let last=state.rows.len().saturating_sub(1);
        let books=profile::root().parent().unwrap().join("books");
        let position=|list:&ScrollHandle,index,x,y:f32|{
            let item=list.bounds_for_item(index).expect("visible library entry");
            item.origin+list.offset()+point(px(x),item.size.height*y)
        };
        match op {
            "add-child"=>{
                assert!(state.rows.len()==1 && state.rows[0].path==books);
                state.add(vec![books.join("onboard-test")],false,w,cx);
                self.prefs.changed();
            }
            "relabel-parent"=>{
                assert!(state.rows.len()==2 && state.rows[0].path==books);
                state.select(0,w,cx);
                for (field,value) in state.fields.iter().zip(["별칭","그룹"]) {
                    field.update(cx,|v,cx|v.set(value,w,cx));
                }
                state.sync(cx);
                self.prefs.changed();
            }
            "add"=>{
                assert!(state.rows.len()==1 && state.rows[0].path==books);
                let mut paths=vec![books.clone()];
                paths.extend(["NAS","Study","Essay"].map(|name|books.join(name)));
                state.add(paths,false,w,cx);
            }
            "edit"=>{
                assert_eq!(state.rows.len(),4);
                for (i,alias,group) in [(0,"소설","문학·만화"),(2,"인문·교양","교양·에세이"),(3,"에세이","교양·에세이"),(1,"NAS 만화","NAS")] {
                    state.select(i,w,cx);
                    for (field,value) in state.fields.iter().zip([alias,group]) {
                        field.update(cx,|v,cx|v.set(value,w,cx));
                    }
                }
                self.prefs.focus=Focus::Body(1);
                self.focus.focus(w,cx);
            }
            "replace"=>{
                assert!(state.active.is_some());
                state.fields[0].update(cx,|v,cx|v.set("다른 별칭",w,cx));
            }
            "minimum"=>{
                let [width, height] = crate::placement::MAIN_MINIMUM.map(|v| v as f32);
                crate::runcheck::resize_workspace(w, width, height);
            }
            "wide"=>crate::runcheck::resize_workspace(w, 1440., 960.),
            "narrow"=>crate::runcheck::resize_workspace(w, 802., 580.),
            "narrow-entry"=>self.select_preference_folder(0,w,cx),
            "first"|"second"=>self.select_preference_folder(usize::from(op=="second"),w,cx),
            "refresh"=>self.library_action(Action::Refresh,w,cx),
            "clear"=>self.library_action(Action::Clear,w,cx),
            "remove"=>self.remove_preference_folder(last,w,cx),
            "preview"|"preview-heading"|"row"|"row-padding"|"handle"|"label-alias"|"label-group"|"grip"|"release"|"group-grip"|"group-release"
            |"alias-start"|"alias-end"
            |"group-span"|"group-span-release"|"folder-inside"|"folder-inside-release"|"preview-first"|"row-hover"|"close-hover"|"close-drawer"=>{
                let down=|position|PlatformInput::MouseDown(MouseDownEvent{
                    position,button:MouseButton::Left,click_count:1,..Default::default()});
                let up=|position|PlatformInput::MouseUp(MouseUpEvent{
                    position,button:MouseButton::Left,click_count:1,..Default::default()});
                let moved=|position|PlatformInput::MouseMove(MouseMoveEvent{
                    position,pressed_button:Some(MouseButton::Left),modifiers:Default::default()});
                let events=match op {
                    "preview-heading"=>{
                        let pt=state.preview.bounds().origin+point(px(34.),px(-14.));
                        vec![down(pt),up(pt)]
                    }
                    "label-alias" | "label-group" | "alias-start" | "alias-end" => {
                        let field = &state.fields[usize::from(op == "label-group")];
                        let bounds = field.read(cx).rendered_bounds().expect("library editor");
                        let x = match op {
                            "alias-start" => bounds.left() - px(5.),
                            "alias-end" => bounds.right() + px(5.),
                            _ => bounds.left() - px(24.),
                        };
                        let pt = point(x, bounds.center().y);
                        vec![down(pt), up(pt)]
                    }
                    "row-padding" | "handle" => {
                        let pt = position(&state.list, 1, if op == "handle" { 36. } else { 10. }, 0.5);
                        vec![down(pt), up(pt)]
                    }
                    "row-hover" | "close-hover" | "close-drawer" | "preview-first" => {
                        let pt = match op {
                            "row-hover" => position(&state.list,1,88.,0.5),
                            "preview-first" => position(&state.preview,1,42.,0.5),
                            _ => {
                                let edge = state.fields[1].read(cx).rendered_bounds().expect("library editor");
                                point(edge.right() - px(3.),edge.top() - px(25.))
                            }
                        };
                        if op.ends_with("hover") {
                            vec![PlatformInput::MouseMove(MouseMoveEvent { position: pt, pressed_button: None, modifiers: Default::default() })]
                        } else { vec![down(pt), up(pt)] }
                    }
                    "preview"|"row"=>{
                        let pt=if op=="preview"{position(&state.preview,3,42.,0.5)}
                            else{position(&state.list,1,88.,0.5)};
                        vec![down(pt),up(pt)]
                    }
                    _=>{
                        let whole=op.starts_with("group-");
                        let (a,b) = if op.starts_with("group-span") {
                            // Below the heading's center, but above the center of the two-folder group.
                            (position(&state.list,0,18.,0.5), position(&state.list,4,90.,0.8))
                        } else if whole {
                            (position(&state.list,2,18.,0.5), position(&state.list,0,90.,0.25))
                        } else {
                            let target = if op.starts_with("folder-inside") { 0 } else { 5 };
                            (position(&state.list,3,35.,0.5), position(&state.list,target,90.,0.8))
                        };
                        if op.ends_with("release"){vec![up(b)]}
                        else {vec![down(a),moved(a+point(px(10.),px(2.))),moved(b)]}
                    }
                };
                w.on_next_frame(move|w,cx|{for e in events {w.dispatch_event(e,cx);}});
            }
            "focus-alias"|"focus-group"=>{
                let field=usize::from(op=="focus-group");
                assert!(state.fields[field].focus_handle(cx).is_focused(w));
            }
            "inspect"=>{},
            _=>panic!("unknown library preference test"),
        }
        cx.notify();
    }
}
