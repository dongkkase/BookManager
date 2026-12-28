use super::*;
use crate::controls::exclusions;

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
        let edit=PrefAction::Service(Action::Edit(group+3));
        let slot=p.form.slot(edit).unwrap();
        let focused=p.focus==Focus::Body(slot) || matches!(p.focus,Focus::Body(i)
            if matches!(p.form.at(i),Some(PrefAction::Service(Action::Remove(g,_))) if g==group));
        let mut chips=exclusions::field(focused,c).id(("preference-terms",group))
            .overflow_y_scroll().track_scroll(&p.form.terms[group]);
        for (i,value) in state.terms()[group].iter().enumerate() {
            let action=PrefAction::Service(Action::Remove(group,i));
            let index=p.form.slot(action).unwrap();
            let hover=shell::BarButton::Preference("remove-term",index);
            let tint=mix(c.accent,c.danger,self.bar_hover.amount(hover));
            let remove=center().relative().size(px(16.)).rounded_full().flex_none().child(icon("X",12.,tint))
                .when(p.keyboard_nav && p.focus==Focus::Body(index),|n|n.child(keyboard_ring(c,10.,3.)));
            let close=explain(click(p.form.mark(remove,index),("pref-term-remove",index),cx,move|s,w,cx|{
                s.prefs.keyboard_nav=false;
                s.preference_action(action,-1,w,cx);
            }),interface::translated!("{} 삭제",value),c);
            chips=chips.child(exclusions::chip(value,self.bar_button(close,hover,cx),c));
        }
        let field=state.fields[group+3].clone();
        let input=row().flex_1().min_w(px(96.)).min_h(px(24.)).px(px(4.))
            .cursor_text().child(field.clone())
            .capture_action(cx.listener(|s, _: &crate::input::Backspace, w, cx| {
                if s.service_field_key("backspace",false,false,w,cx) {
                    cx.stop_propagation();
                    cx.notify();
                }
            }));
        let chips=chips.child(input).on_click(cx.listener(move|s,_,w,cx|{
            s.prefs.keyboard_nav=false;
            s.prefs.focus=Focus::Body(slot);
            field.focus_handle(cx).focus(w,cx);
            cx.stop_propagation();
            cx.notify();
        }));
        let inset=(self.width*0.015).clamp(14.,22.);
        let width=self.width.min(1240.)-self.preference_sidebar()-2.*(self.preference_inset()+inset)-12.;
        exclusions::rule(group,width,p.form.mark(div().w_full().child(chips),slot),c)
    }

    pub(super) fn service_filters(&self,state:&State,cx:&Context<Self>)->Div {
        let c=self.c;
        let fields=col().w_full().flex_none().mt(px(2.))
            .child(self.form_select(List::Search(Choice::Media),"책 유형",cx))
            .child(exclusions::hint("책 유형별로 따로 적용합니다.",c))
            .child(self.search_exclusions(|i|self.preference_terms(state,i,cx)));
        self.form_group("검색 결과 및 태그 제외")
            .child(form::copy("메타데이터 검색 창과 같은 설정입니다. 변경한 내용은 아래 적용 버튼을 누르면 저장됩니다.",c))
            .child(fields)
    }
}
