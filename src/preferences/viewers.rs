use super::*;
use crate::launch::viewer::{self,TYPES,TITLES};
use std::path::Path;

impl Panel {
    pub(super) fn viewer_actions(&self) -> impl Iterator<Item=PrefAction> + '_ {
        TYPES.iter().enumerate().flat_map(|(index, kind)| {
            let configured = self.draft.viewer_paths.get(*kind).is_some_and(|path| !path.is_empty());
            [PrefAction::ViewerPath(index), PrefAction::Viewer(index)].into_iter()
                .chain(configured.then_some(PrefAction::ClearViewer(index)))
        })
    }

    pub(super) fn prepare_viewer_paths(&mut self, w:&mut Window, cx:&mut Context<Desk>) {
        if self.page != 3 || !self.ready { return; }
        let fields = self.viewer_fields.get_or_insert_with(|| std::array::from_fn(|_| cx.new(TextInput::read_only_path)));
        let placeholder = interface::tr("뷰어 프로그램 경로를 선택하세요");
        for (field, kind) in fields.iter().zip(TYPES) {
            let path = self.draft.viewer_paths.get(kind).map_or("", String::as_str);
            if field.read(cx).content.as_ref() != path || field.read(cx).placeholder.as_ref() != placeholder {
                field.update(cx, |input,cx| {
                    input.placeholder = placeholder.into();
                    input.set(path,w,cx);
                });
            }
        }
    }

    pub(super) fn active_viewer_path(&self, w:&Window, cx:&App) -> Option<usize> {
        if self.page != 3 { return None; }
        self.viewer_fields.as_ref()?.iter().position(|f| f.focus_handle(cx).is_focused(w))
    }
}

impl Desk {
    pub(crate) fn external_viewer(&self,book:&Path)->Option<PathBuf> {
        let kind=reader::kind(book)?;
        self.prefs.saved.viewer_paths.get(kind).filter(|path|!path.is_empty()).map(PathBuf::from)
    }

    pub(super) fn clear_viewer(&mut self,index:usize){
        let p=&mut self.prefs;
        if p.choosing_viewer {return;}
        p.draft.viewer_paths.remove(TYPES[index]);
        // The cleared field disables its own remove button. Resume the
        // dialog's Tab cycle at Close (or Apply when moving backwards).
        p.focus = Focus::Dialog;
        p.changed();
    }

    pub(super) fn set_viewer(&mut self,index:usize,result:Result<String>){
        let p=&mut self.prefs;
        p.changed();
        match result {
            Ok(path)=>{p.draft.viewer_paths.insert(TYPES[index].into(),path);}
            Err(e)=>p.status=Some(e.to_string()),
        }
    }

    pub(super) fn pick_viewer(&mut self,index:usize,w:&mut Window,cx:&mut Context<Self>){
        if self.prefs.choosing_viewer || self.automated {return;}
        self.prefs.choosing_viewer=true;
        let revision=self.prefs.revision;
        let choice=cx.prompt_for_paths(PathPromptOptions{
            files:true,directories:false,multiple:false,prompt:Some(interface::tr("뷰어 선택").to_owned().into()),
        });
        cx.spawn_in(w,async move|s,cx|{
            let result=match choice.await {
                Ok(Ok(Some(paths))) if !paths.is_empty()=>{
                    let path=paths[0].clone();
                    Some(cx.background_spawn(async move{viewer::validate(&path)}).await)
                }
                Ok(Err(e))=>Some(Err(e)),
                _=>None,
            };
            let _=s.update_in(cx,|s,w,cx|{
                if !s.prefs.opened || s.prefs.revision!=revision {return;}
                s.prefs.choosing_viewer=false;
                if let Some(result)=result {s.set_viewer(index,result);}
                if s.menu==Menu::Preferences {s.focus.focus(w,cx);}
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn preference_viewers(&self,w:&Window,cx:&Context<Self>)->Div {
        let c = self.c;
        let mut viewers = self.form_group("외부 뷰어")
            .child(form::copy("경로를 비워 두면 BookManager 내장 뷰어로 엽니다.",c));
        for (index, title) in TITLES.into_iter().enumerate() {
            viewers = viewers.child(self.viewer_field(index,title,w,cx).mt(px(2.)));
        }
        viewers
    }

    fn viewer_field(&self,index:usize,title:&'static str,w:&Window,cx:&Context<Self>)->Div {
        let c = self.c;
        let current = self.prefs.draft.viewer_paths.get(TYPES[index]);
        let action = PrefAction::Viewer(index);
        let scale = interface::scale().max(1.);
        let control_height = interface::size(28.).max(38.);
        let narrow = self.width.min(1240.)-self.preference_sidebar()-2.*self.preference_inset() < 410.*scale;
        let title = match index {0=>interface::tr("코믹:").to_owned(), 3=>"TXT:".into(), _=>format!("{title}:")};
        let p=&self.prefs;
        let slot = |target| p.viewer_actions().position(|a|a==target);
        let selected = |at| p.keyboard_nav && p.focus==Focus::Body(at);
        let path_index=slot(PrefAction::ViewerPath(index)).unwrap();
        let find_index=slot(action).unwrap();
        let clear_index=slot(PrefAction::ClearViewer(index));
        let face = Lettering::workspace(12.,500.,c.ink);
        let focus_path = || cx.listener(move |s, _: &MouseDownEvent, w, cx| {
            if let Some(fields) = &s.prefs.viewer_fields {
                fields[index].focus_handle(cx).focus(w,cx);
                s.prefs.keyboard_nav = false;
                s.prefs.focus = Focus::Body(path_index);
                cx.notify();
            }
        });
        let name = row().pl(px(12.)).flex_none().min_h(px(30.))
            .child(shaped_caption(face.shape(&title,w), face.size * 1.25))
            .on_mouse_down(MouseButton::Left, focus_path());
        let action_button = |text: &'static str, id: &'static str, at: Option<usize>, command: PrefAction| {
            let key = shell::BarButton::Preference(id,index);
            let body = center().flex_none().min_h(px(control_height)).px(px(8.))
                .border_l_1().border_color(rgb(c.edge))
                .child(shaped_caption(face.shape(interface::tr(text),w), face.size * 1.25));
            let Some(at) = at else { return body.opacity(0.55).into_any_element(); };
            let body = body.bg(rgb(mix(c.card,c.hover,self.bar_hover.amount(key))))
                .when(selected(at), |n| n.relative().child(canvas(|_,_,_| (), move |bounds,_,w,_| {
                    paint_focus(w,bounds,c.accent,2.,0.);
                }).absolute().inset(px(1.))));
            let button = click(p.form.mark(body,at),(id,index),cx,move |s,w,cx| {
                s.preference_action(command,1,w,cx);
            }).on_mouse_down(MouseButton::Left,cx.listener(move |s,_,w,cx| {
                s.focus.focus(w,cx);
                if s.prefs.focus != Focus::Body(at) { s.prefs.keyboard_nav = false; }
                s.prefs.focus = Focus::Body(at);
                cx.notify();
            }));
            self.bar_button(button,key,cx).into_any_element()
        };
        let tools = row().flex_none()
            .child(action_button("찾기","choose-viewer",Some(find_index),action))
            .child(action_button("삭제","clear-viewer",clear_index,PrefAction::ClearViewer(index)));
        let path = row().min_w_0().flex_1().ml(px(8.)).px(px(10.)).h(px(control_height)).line_height(px(control_height)).cursor_text()
            .font(interface::ui_font(400.)).text_size(px(interface::size(12.))).text_color(rgb(c.ink))
            .when_some(p.viewer_fields.as_ref(), |node, fields| TextInput::padded(&fields[index], node));
        let path = p.form.mark(path,path_index).id(("viewer-path",index))
            // Leave selection and copying to the read-only field. Plain
            // navigation keys scroll the settings pane without editing it.
            .capture_action(cx.listener(|s, _: &crate::input::Home, w, cx| {
                s.prefs.page_scroll("home", false, w, cx);
                cx.stop_propagation();
                cx.notify();
            }))
            .capture_action(cx.listener(|s, _: &crate::input::End, w, cx| {
                s.prefs.page_scroll("end", false, w, cx);
                cx.stop_propagation();
                cx.notify();
            }))
            .capture_action(|_: &crate::input::Left, _, cx| cx.stop_propagation())
            .capture_action(|_: &crate::input::Right, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left,focus_path());
        let path = if let Some(value)=current {
            let full=value.clone();
            path.tooltip(move |_,cx|crate::style::explanation(full.clone(),c,cx))
        }else{path};
        let field = if narrow {
            col().w_full().child(row().w_full().child(name).child(grow()).child(tools))
                .child(row().w_full().border_t_1().border_color(rgb(c.line)).child(path))
        } else {
            row().w_full().child(name).child(path).child(tools)
        };
        let focused = p.focus == Focus::Body(path_index) || p.focus == Focus::Body(find_index)
            || clear_index.is_some_and(|i| p.focus == Focus::Body(i));
        let mut item = col().flex_none().w_full().gap(px(6.)).when(index == TYPES.len()-1, |n| n.mb(px(6.)))
            .child(field.overflow_hidden().rounded(px(8.)).border_1().bg(rgb(c.card))
                .border_color(rgb(if focused {c.accent}else{c.line}))
                .when(focused,|n|n.shadow(vec![outline_ring(c.tint,2.)])));
        if index==0 {item=item.child(form::copy("연결 파일: ZIP, CBZ, CBR, RAR, 7Z, CB7",c).mt(px(6.)));}
        item
    }
}
