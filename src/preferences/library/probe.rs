use super::*;
use serde_json::{Value,json};

impl Desk {
    pub(in crate::preferences) fn folder_preference_report(&self)->Value {
        let Some(state)=self.prefs.folders.as_ref() else {return Value::Null;};
        let groups=order::groups(&state.rows);
        let tokens:Vec<_>=groups.iter().flat_map(|g|g.rows.iter().copied()).collect();
        let row=groups.iter().flat_map(|g|std::iter::once(None).chain(g.rows.iter().copied().map(Some)))
            .position(|i|i==Some(state.cursor));
        let cursor_visible=row.and_then(|i|state.list.bounds_for_item(i)).is_some_and(|bounds|{
            let y=state.list.offset().y;
            let outer=self.prefs.scroll.bounds();
            bounds.top()+y>=outer.top() && bounds.bottom()+y<=outer.bottom()
        });
        json!({
            "visible":cursor_visible,
            "count":state.rows.len(),"saved":state.saved.len(),"changed":state.dirty(),
            "order":tokens,"groups":groups.len(),"cursor":state.cursor,"active":state.active,
            "warning":state.warning.is_some(),"clear":self.menu==Menu::ClearDuplicates,
            "compact":self.preference_compact(),"frame":[self.width,self.height],
            "rootCount":self.lib.registrations.len(),
            "sideBySide":state.preview.bounds().left()>=state.list.bounds().right(),
            "previewWidth":f32::from(state.preview.bounds().size.width),
            "width":f32::from(state.list.bounds().size.width),
            "edited":state.rows.iter().position(|r|r.alias=="NAS 만화"),
            "external":state.rows.iter().any(|r|r.alias=="다른 창의 변경"),
            "shelf":self.lib.registrations.iter().position(|r|r.alias=="NAS 만화"),
        })
    }

    pub(in crate::preferences) fn exercise_folder_preferences(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>){
        assert!(self.automated && runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false));
        if op=="cancel-clear" {
            assert!(self.menu==Menu::ClearDuplicates);
            self.menu=Menu::None;
            self.focus.focus(w,cx);
            cx.notify();
            return;
        }
        assert!(self.menu==Menu::Preferences && self.prefs.editing_folders());
        if let Some(key)=op.strip_prefix("press-") {
            let key=["enter","escape","tab","shift-tab","up","down","alt-up","alt-shift-up",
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
            "add"=>{
                assert!(state.rows.len()==1 && state.rows[0].path==books);
                let mut paths=vec![books.clone()];
                paths.extend(["NAS","Study","Essay"].map(|name|books.join(name)));
                state.add(paths,w,cx);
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
            "wide"=>w.resize(size(px(1440.),px(960.))),
            "narrow"=>w.resize(size(px(802.),px(580.))),
            "narrow-entry"=>self.select_preference_folder(0,w,cx),
            "first"|"second"=>self.select_preference_folder(usize::from(op=="second"),w,cx),
            "refresh"=>self.library_action(Action::Refresh,w,cx),
            "clear"=>self.library_action(Action::Clear,w,cx),
            "remove"=>self.remove_preference_folder(last,w,cx),
            "preview"|"row"|"grip"|"release"|"group-grip"|"group-release"=>{
                let down=|position|PlatformInput::MouseDown(MouseDownEvent{
                    position,button:MouseButton::Left,click_count:1,..Default::default()});
                let up=|position|PlatformInput::MouseUp(MouseUpEvent{
                    position,button:MouseButton::Left,click_count:1,..Default::default()});
                let moved=|position|PlatformInput::MouseMove(MouseMoveEvent{
                    position,pressed_button:Some(MouseButton::Left),modifiers:Default::default()});
                let events=match op {
                    "preview"|"row"=>{
                        let pt=if op=="preview"{position(&state.preview,3,42.,0.5)}
                            else{position(&state.list,1,88.,0.5)};
                        vec![down(pt),up(pt)]
                    }
                    _=>{
                        let whole=op.starts_with("group-");
                        let a=if whole {position(&state.list,2,18.,0.5)}else{position(&state.list,3,35.,0.5)};
                        let b=if whole {position(&state.list,0,90.,0.25)}else{position(&state.list,5,90.,0.8)};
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
