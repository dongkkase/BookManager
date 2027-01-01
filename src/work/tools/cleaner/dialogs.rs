use super::*;

impl Desk {
    pub(super) fn txt_find_dialog(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu != Menu::TxtFind {
            self.txt_mut().dialog_replace = true;
            self.txt().searches[1].reveal.set(true);
            self.pop(Menu::TxtFind, w, cx);
        }
        self.txt().searches[1].term.focus_handle(cx).focus(w,cx);
    }
    pub(super) fn close_txt_dialog(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let menu=self.menu;
        if matches!(menu, Menu::TxtSymbols(_)) { self.store_chapter_characters(); }
        if self.close_writer_window(w,cx) {return;}
        self.dismiss_tool_menu(w,cx);
        self.txt_mut().pending=None;
        if menu==Menu::TxtFind {self.focus_tool_control("txt-find".into(), w, cx);}
        else if matches!(menu, Menu::TxtSymbols(_)) {
            if let Some(previous) = self.txt_mut().symbols.return_to.take() { previous.focus(w, cx); }
            else if let Some(doc) = self.txt().doc(1) { doc.focus_handle(cx).focus(w, cx); }
        }
    }

    pub(crate) fn cleaner_window(&mut self, w: &mut Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let writer = self.work.tools.current == Tool::Writer && matches!(self.menu, Menu::TxtSymbols(_));
        let compact = self.symbol_compact();
        let padding = if compact { 14. } else { 22. };
        let (title, width) = if let Menu::TxtSymbols(emoji) = self.menu {
            (if emoji { "이모지" } else { "특수문자" }, self.symbol_dialog_width())
        } else {
            ("찾기 및 바꾸기", (self.width - 32.).clamp(1., 575.))
        };
        let shadows = crate::style::dialog_shadow();
        let card = self.controls(keyboard::Area::Options, |s| {
            let find = s.menu == Menu::TxtFind;
            let key = shell::BarButton::ToolButton("txt-close", 0);
            let over = s.bar_hover.amount(key);
            let cross = style::Lettering::workspace(20., 400., mix(c.muted, c.ink, over));
            let close = center().size(px(32.)).flex_none().rounded(px(7.)).bg(rgb(mix(c.card, c.hover, over)))
                .when_else(find, |n| n.child(icon("X", 17., cross.ink)),
                    |n| n.child(style::shaped_caption(cross.shape("×", w), cross.size)));
            let close = s.bar_button(click(close, "close", cx, Self::close_txt_dialog), key, cx)
                .when(!find, |n| explain(n, format!("{} (Esc)", interface::tr("닫기")), c));
            let heading = style::Lettering::workspace(18., 680., c.ink);
            let title = row().w_full().flex_none().px(px(padding)).py(px(if compact { if writer { 10. } else { 9. } } else { 16. }))
                .border_b_1().border_color(rgb(c.line))
                .child(style::shaped_caption(heading.shape(interface::tr(title), w), (heading.size * if writer { 1.4 } else { 1.44 }).round()))
                .child(grow()).child(close);
            let (body, height) = if s.menu == Menu::TxtFind {
                (s.txt_find_body(padding, compact, cx), s.txt_find_heights(compact).0)
            } else {
                s.symbol_body(padding, compact, w, cx)
            };
            let available = px((s.height - 32.).max(1.));
            col().flex_none().w(px(width)).max_h(available)
                .when(!writer, |n| n.h(px(height).min(available)))
                .bg(rgb(c.card)).rounded(px(16.)).border_1().border_color(rgb(c.line))
                .overflow_hidden().shadow(shadows).child(title).child(body)
        });
        center().absolute().inset_0().size_full().occlude()
            .on_mouse_move(cx.listener(Self::drag_in_panel))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::end_drag))
            .child(style::backdrop(rgba(0), 3.))
            .child(self.keys.wrap_dialog(card))
            .when(matches!(self.menu, Menu::TxtSymbols(_)), |n| n.children(self.symbol_menu(w, cx)))
    }

    pub(super) fn select_txt_preset(&mut self, index: Option<usize>, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.txt_mut();
        t.preset = index.filter(|&i| i < t.prefs.presets.len());
        let name = t.preset.map_or("", |i| t.prefs.presets[i].name.as_str());
        t.name.update(cx, |field, cx| field.set(name, w, cx));
        t.preset_status = None;
    }

    pub(super) fn txt_preset_message(&mut self, text: &'static str, error: bool, cx: &App) {
        let name = self.txt().name.read(cx).content.clone();
        self.txt_mut().preset_status = Some(PresetMessage { text, error, name });
    }

    pub(super) fn txt_save_preset(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let name = self.txt().name.read(cx).content.clone();
        if name.trim().is_empty() { return; }
        match self.txt_mut().prefs.save_preset(&name) {
            Ok(()) => {
                let index = self.txt().prefs.presets.iter().position(|p| p.name == name.trim());
                self.select_txt_preset(index, w, cx);
                self.txt_preset_message("설정 묶음을 저장했습니다.", false, cx);
                self.store_txt_prefs(cx);
            }
            Err(_) => {
                let message = if self.txt().prefs.presets.len() >= 20 {
                    "설정 묶음은 최대 20개까지 저장할 수 있습니다."
                } else { "설정 이름을 1~40자로 입력하세요." };
                self.txt_preset_message(message, true, cx);
            }
        }
    }

    pub(crate) fn cleaner_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=self.txt();
        let body=col().w_full().gap(px(12.)).p(px(10.));
        match menu {
            Menu::TxtConfirm=>{
                let title=match t.pending {
                    Some(Request::Close)=>"수정한 결과를 저장하지 않고 앱을 닫을까요?",
                    Some(Request::Reanalyze(..))=>"직접 수정한 내용이 사라집니다. 원본을 다시 분석할까요?",
                    _=>"저장하지 않은 정리 결과를 버릴까요?",
                };
                body.child(label(title,14.,640.,c.ink))
                    .child(hint("이 작업은 실행 취소할 수 없습니다. 결과를 남기려면 취소하고 먼저 저장하세요.",c))
                    .child(row().w_full().gap(px(6.)).child(grow())
                        .child(button(toggle(false,"취소",c),"txt-cancel",c,cx,Self::close_txt_dialog))
                        .child(button(toggle(true,"변경 버리기",c),"txt-discard",c,cx,Self::accept_txt)))
            }
            _=>body,
        }
    }

    pub(in crate::work::tools) fn cleaner_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let k=&event.keystroke;
        let key=k.key.as_str();
        let cmd=k.modifiers.platform || k.modifiers.control;
        let shift=k.modifiers.shift;
        let t=self.txt();
        let field=t.searches.iter().enumerate().find_map(|(i,f)| {
            [&f.term,&f.fill].into_iter().enumerate().find(|(_,input)|input.focus_handle(cx).is_focused(w))
                .map(|(j,input)|(i,j,input.read(cx).marked_range.is_some()))
        });
        match self.menu {
            Menu::TxtSymbols(_)=>return self.symbol_key(event,w,cx),
            Menu::TxtConfirm => {
                if key == "escape" { self.close_txt_dialog(w, cx); } else { return true; }
            }
            Menu::None|Menu::TxtFind=>{
                if key=="escape" && self.menu==Menu::TxtFind {self.close_txt_dialog(w,cx);}
                else if let Some((i,j,marked))=field {
                    if marked {return true;}
                    match key {
                        "enter" if j==1=>self.replace_txt(false,w,cx),
                        "enter"=>self.txt_find_move(i,!shift,w,cx),
                        "escape" => {
                            if j == 0 && !t.searches[i].term.read(cx).content.is_empty() {
                                self.clear_txt_query(i, w, cx);
                            }
                            w.prevent_default();
                        }
                        "h" if cmd=>self.txt_find_dialog(w,cx),
                        "s" if cmd && self.menu==Menu::None=>self.save_txt(false, w, cx),
                        _=>return true,
                    }
                } else if self.menu==Menu::None {
                    match key {
                        "k" if cmd=>return false,
                        "o" if cmd=>self.choose_txt(w,cx),
                        "s" if cmd=>self.save_txt(false, w, cx),
                        "h" if cmd && t.active()=>self.txt_find_dialog(w,cx),
                        "f" if cmd && t.active()=>{
                            let i=usize::from(!t.doc(0).is_some_and(|m|m.focus_handle(cx).is_focused(w)));
                            t.searches[i].term.focus_handle(cx).focus(w,cx);
                        }
                        "enter" if t.presets && t.name.focus_handle(cx).is_focused(w) && t.name.read(cx).marked_range.is_none() => self.txt_save_preset(w, cx),
                        _=>return true,
                    }
                } else {return true;}
            }
            _=>return false,
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}
