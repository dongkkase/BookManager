//! Groups can span more than one viewport. Track the individual controls so
//! keyboard focus reveals the right row even when the helper text wraps.
use super::*;
use std::{cell::{Cell,RefCell},rc::Rc};

type Marker=Rc<Cell<Option<Bounds<Pixels>>>>;

#[derive(Default)]
pub(super) struct Layout {
    rows:Rc<RefCell<Vec<Option<Bounds<Pixels>>>>>,
    pub(super) tracks:[Marker;2],
}

impl Layout {
    pub(super) fn bounds(&self,i:usize)->Option<Bounds<Pixels>> {
        self.rows.borrow().get(i).copied().flatten()
    }

    pub(super) fn mark(&self,node:Div,i:usize)->Div {
        let rows=self.rows.clone();
        node.relative().child(canvas(move|bounds,_,_|{
            let mut slots=rows.borrow_mut();
            if slots.len()<=i {slots.resize(i+1,None);}
            slots[i]=Some(bounds);
        },|_,_,_,_|{}).absolute().size_full())
    }
}

pub(super) fn fieldset(c:Colors,inset:f32)->Div {
    col().w_full().flex_none().border_1().border_color(rgb(c.line)).bg(rgb(c.card))
        .p(px(inset)).rounded(px(13.)).gap(px(16.)).shadow_sm()
}

pub(super) fn copy(text:impl crate::interface::Caption,c:Colors)->Div {
    div().min_w_0().max_w_full().whitespace_normal()
        .text_size(px(interface::size(11.5))).line_height(px(interface::size(18.5)))
        .font(interface::ui_font(450.)).text_color(rgb(c.muted)).child(text.caption())
}

impl Desk {
    pub(super) fn form_page(&self)->Stateful<Div> {
        let p=&self.prefs;
        col().w_full().flex_1().gap(px(18.)).pr(px(6.)).pb(px(10.))
            .id("preferences-content").track_scroll(&p.scroll).overflow_y_scroll()
    }

    pub(super) fn form_group(&self,title:&'static str)->Div {
        fieldset(self.c,(self.width*0.015).clamp(14.,22.)).gap(px(12.))
            .child(label(title,14.,700.,self.c.ink).whitespace_normal().mb(px(4.)))
    }

    pub(super) fn form_field(&self,field:Div,action:PrefAction,border:bool)->Div {
        let p=&self.prefs;
        let index=p.actions().iter().position(|v|*v==action);
        let focused=p.keyboard_nav && index.is_some_and(|i|p.focus==Focus::Body(i));
        let field=field.flex_none().border_1().rounded(px(8.)).border_color(
            if focused {rgb(self.c.accent)}else if border {rgb(self.c.line)}else {rgba(0)});
        if let Some(i)=index {p.form.mark(field,i)}else{field}
    }

    pub(super) fn form_button(&self,node:Div,action:PrefAction,cx:&Context<Self>)->Div {
        let Some(i)=self.prefs.actions().iter().position(|v|*v==action) else {return node.opacity(0.55);};
        let c=self.c;
        let button=button(node,("prefs-row",i),c,cx,move|s,w,cx|{
            s.prefs.keyboard_nav=false;
            s.preference_action(action,1,w,cx);
        });
        col().flex_none().child(if action==PrefAction::Listen {explain(button,"미리 듣기",c)}else{button})
    }

    pub(super) fn form_select(&self,list:List,title:&'static str,cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let c=self.c;
        let action=PrefAction::Show(list);
        let text=view::choice_name(list,p.titles(list)[p.index(list)]);
        let node=row().min_h(px(interface::row_height(40.))).pl(px(12.)).pr(px(7.)).gap(px(10.))
            .child(label(title,12.5,530.,c.ink).whitespace_normal().max_w(relative(0.54)))
            .child(line(text,12.5,530.,c.ink).flex_1().text_right()).child(icon("ChevronDown",15.,c.ink));
        self.form_button(self.form_field(node,action,true),action,cx)
    }

    pub(super) fn form_switch(&self,action:PrefAction,on:bool,title:&'static str,description:impl crate::interface::Caption,cx:&Context<Self>)->Div {
        let c=self.c;
        let description=description.caption();
        let words=col().flex_1().gap(px(3.)).child(label(title,12.5,550.,c.ink).whitespace_normal())
            .when(!description.is_empty(),|n|n.child(copy(description,c)));
        let node=row().gap(px(12.)).min_h(px(36.)).child(words).child(view::toggle(on,c));
        let button=self.form_button(self.form_field(node,action,false),action,cx);
        if action==PrefAction::Detail {
            col().flex_none().ml(px(16.)).pl(px(16.)).border_l_2().border_color(rgb(c.edge)).child(button)
        }else{button}
    }
}
