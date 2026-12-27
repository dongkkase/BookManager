use super::*;

impl State {
    pub(in crate::preferences) fn dirty(&self)->bool {
        self.pending.contains(&true) || self.draft.dirty()
    }

    pub(in crate::preferences) fn bound(&self)->bool {self.bound}

    pub(super) fn terms(&self)->&[Vec<String>;3] {
        &self.draft.current.filter(api::TYPES[self.media]).0
    }

    pub(super) fn remove_term(&mut self,group:usize,index:usize) {
        let key=api::type_key(api::TYPES[self.media]);
        if let Some(filter)=self.draft.current.filters.get_mut(key) {
            let terms=&mut filter.0[group];
            if index<terms.len() {terms.remove(index);}
        }
    }

    pub(super) fn commit_terms(&mut self,group:usize,w:&mut Window,cx:&mut Context<Desk>) {
        let field=&self.fields[group+3];
        let input=field.read(cx);
        if input.marked_range.is_some() || input.content.is_empty() {return;}
        let key=api::type_key(api::TYPES[self.media]);
        if let Some(filter)=self.draft.current.filters.get_mut(key) {
            let terms=&mut filter.0[group];
            *terms=api::split_tags(&format!("{},{}",terms.join(","),input.content));
        }
        self.pending[group]=false;
        field.update(cx,|f,cx|f.reset(w,cx));
        cx.notify();
    }

    // Flush on blur, including the first frame after an IME finishes composing.
    pub(in crate::preferences) fn finish_terms(&mut self,all:bool,w:&mut Window,cx:&mut Context<Desk>) {
        for group in 0..3 {
            if all || !self.fields[group+3].focus_handle(cx).is_focused(w) {
                self.commit_terms(group,w,cx);
            }
            let hint=if self.terms()[group].is_empty() {"입력 후 Enter..."}else{"추가"};
            let field=&self.fields[group+3];
            if field.read(cx).placeholder.as_ref()!=hint {
                field.update(cx,|input,cx|{input.placeholder=hint.into();cx.notify();});
            }
        }
    }
}

impl Desk {
    fn preference_terms(&self,state:&State,group:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let p=&self.prefs;
        let (title,hint)=api::FILTER_LABELS[group];
        let actions=p.actions();
        let edit=PrefAction::Service(Action::Edit(group+3));
        let slot=actions.iter().position(|v|*v==edit).unwrap();
        let focused=p.focus==Focus::Body(slot);
        let mut chips=row().flex_wrap().gap(px(6.)).px(px(10.)).py(px(7.)).min_h(px(40.))
            .border_1().border_color(rgb(if focused {c.accent}else{c.edge})).rounded(c.round(6.)).min_w_0();
        for (i,value) in state.terms()[group].iter().enumerate() {
            let action=PrefAction::Service(Action::Remove(group,i));
            let index=actions.iter().position(|a|*a==action).unwrap();
            let remove=center().size(px(16.)).rounded_full().flex_none().child(icon("X",12.,c.accent))
                .when(p.keyboard_nav && p.focus==Focus::Body(index),|n|n.border_1().border_color(rgb(c.accent)));
            let close=explain(button(p.form.mark(remove,index),("pref-term-remove",index),c,cx,move|s,w,cx|{
                s.prefs.keyboard_nav=false;
                s.preference_action(action,-1,w,cx);
            }),interface::translated!("{} 삭제",value),c);
            chips=chips.child(row().max_w_full().gap(px(5.)).px(px(6.)).min_h(px(24.)).rounded(px(5.)).bg(rgb(c.tint))
                .child(line(value.clone(),12.,560.,c.accent).min_w_0()).child(close));
        }
        let field=state.fields[group+3].clone();
        let input=row().flex_1().min_w(px(96.)).min_h(px(24.)).text_size(px(interface::size(12.)))
            .cursor_text().child(field.clone())
            .capture_action(cx.listener(|s, _: &crate::input::Backspace, w, cx| {
                if s.service_field_key("backspace",false,false,w,cx) {
                    cx.stop_propagation();
                    cx.notify();
                }
            })).on_mouse_down(MouseButton::Left,cx.listener(move|s,_,w,cx|{
                s.prefs.keyboard_nav=false;
                s.prefs.focus=Focus::Body(slot);
                field.focus_handle(cx).focus(w,cx);
                cx.notify();
            }));
        let title=explain(label(title,12.,620.,c.ink).whitespace_normal().id(("pref-term-title",group)),hint,c);
        let narrow=self.width.min(1240.)-self.preference_sidebar()-2.*self.preference_inset()<555.*interface::scale();
        let field=p.form.mark(chips.child(input),slot);
        if narrow {col().flex_none().gap(px(6.)).child(title).child(field)}
        else {row().flex_none().gap(px(14.)).child(div().w(relative(0.23)).child(title)).child(field.flex_1())}
    }

    pub(super) fn service_filters(&self,state:&State,cx:&Context<Self>)->Div {
        let c=self.c;
        let heading=|symbol,title|row().gap(px(8.)).mt(px(5.)).child(icon(symbol,17.,c.accent))
            .child(label(title,13.,700.,c.ink).whitespace_normal());
        self.form_group("검색 결과 및 태그 제외")
            .child(form::copy("메타데이터 검색 창과 같은 설정입니다. 변경한 내용은 아래 적용 버튼을 누르면 저장됩니다.",c))
            .child(self.form_select(List::Search(Choice::Media),"책 유형",cx))
            .child(form::copy("책 유형별로 따로 적용합니다.",c).mt(px(-8.)))
            .child(hairline(c.line))
            .child(heading("SearchX","검색 결과 제외"))
            .child(form::copy("제목에 단어가 포함되거나 장르·태그가 일치하는 책은 목록과 자동 매칭에서 숨깁니다.",c).mt(px(-7.)))
            .child(self.preference_terms(state,0,cx))
            .child(self.preference_terms(state,1,cx))
            .child(hairline(c.line).mt(px(5.)))
            .child(heading("Tags","메타데이터 적용 시 태그 제외"))
            .child(form::copy("검색 결과는 유지하고, 선택하거나 자동 매칭할 때 해당 장르·태그만 뺍니다.",c).mt(px(-7.)))
            .child(self.preference_terms(state,2,cx))
            .child(form::copy("Enter 또는 쉼표로 항목을 추가합니다.",c))
    }
}
