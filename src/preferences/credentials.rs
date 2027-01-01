//! Original credentials stay in the settings store. Editors only hold values
//! typed or pasted in this session, and never record undo history.
use super::*;
use crate::providers::API_FIELDS;

#[derive(Clone,Copy,PartialEq,Eq)]
pub(super) enum Secret {
    Search(usize),
    Voice(usize),
}

const SEARCH_HINTS:[&str;API_FIELDS.len()]=[
    "yk_live_...", "", "", "", "", "", "Gemini API Key (AIza...)", "OpenAI API Key (sk-...)",
];

impl Secret {
    fn index(self)->usize {
        match self {Self::Search(i)=>i,Self::Voice(i)=>API_FIELDS.len()+i}
    }

    fn hint(self)->&'static str {
        match self {
            Self::Search(i)=>SEARCH_HINTS[i],
            Self::Voice(0)=>"OpenAI API Key (sk-...)",
            Self::Voice(_)=>"Google service account JSON or JSON file path",
        }
    }

    fn status(self,p:&Panel)->(bool,Option<bool>) {
        match self {
            Self::Search(i)=>{
                let Some(state)=&p.search else {return (false,None);};
                let key=API_FIELDS[i].0;
                (state.draft.current.keys_present.contains(key),state.draft.staged(key))
            }
            Self::Voice(i)=>{
                let Some(editor)=&p.speech.editor else {return (false,None);};
                (editor.original.present(i),editor.staged(i))
            }
        }
    }

    pub(super) fn actions(self,erase:bool)->impl Iterator<Item=PrefAction> {
        [PrefAction::Credential(self),PrefAction::Reveal(self)].into_iter()
            .chain(erase.then_some(PrefAction::Erase(self)))
    }
}

struct Editor {
    input:Entity<TextInput>,
    slot:Secret,
    last:SharedString,
    visible:bool,
    invalid:bool,
}

impl Editor {
    fn hide(&mut self,cx:&mut Context<Desk>) {
        if self.visible {
            self.visible=false;
            self.input.update(cx,|input,cx|input.mask(true,cx));
        }
    }

    fn clear(&mut self,w:&Window,cx:&mut Context<Desk>) {
        self.last=SharedString::default();
        self.invalid=false;
        self.hide(cx);
        self.input.update(cx,|input,cx|input.reset(w,cx));
    }
}

#[derive(Default)]
pub(super) struct Fields(Vec<Editor>);

impl Fields {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        let mut fields=vec![];
        for slot in (0..API_FIELDS.len()).map(Secret::Search).chain((0..2).map(Secret::Voice)) {
            let input=cx.new(|cx|{
                let mut input=TextInput::single_line(slot.hint(),cx);
                input.mask(true,cx);
                input
            });
            cx.observe(&input,move|desk,field,cx|{
                if desk.prefs.opened && desk.prefs.ready && desk.prefs.secrets.0.get(slot.index()).is_some_and(|e|e.input==field) {
                    desk.prefs.edit_credential(slot,cx);
                }
            }).detach();
            fields.push(Editor{input,slot,last:SharedString::default(),visible:false,invalid:false});
        }
        Self(fields)
    }

    pub(super) fn composing(&self,cx:&App)->bool {
        self.0.iter().any(|e|e.input.read(cx).marked_range.is_some())
    }

    pub(super) fn valid(&self)->bool {self.0.iter().all(|e|!e.invalid)}

    #[cfg(feature="visual-checks")]
    pub(super) fn editing(&self)->(usize,usize) {
        (self.0.iter().filter(|e|!e.last.is_empty()).count(),self.0.iter().filter(|e|e.visible).count())
    }
}

impl Panel {
    fn edit_credential(&mut self,slot:Secret,cx:&mut Context<Desk>) {
        let editor=&mut self.secrets.0[slot.index()];
        let input=editor.input.read(cx);
        if input.marked_range.is_some() || input.content==editor.last {return;}
        editor.last=input.content.clone();
        let value=editor.last.as_ref();
        editor.invalid=match slot {
            Secret::Search(i)=>{
                let Some(state)=&mut self.search else {return;};
                let key=API_FIELDS[i].0;
                if value.is_empty() {
                    state.draft.revert(key);
                    false
                }else{
                    state.draft.replace(key,Some(value),self.saving).is_err()
                }
            }
            Secret::Voice(i)=>{
                let Some(draft)=&mut self.speech.editor else {return;};
                if value.is_empty() {
                    if draft.staged(i).is_some() {draft.toggle_delete(i);}
                    false
                }else{draft.stage(i,value).is_err()}
            }
        };
        self.changed();
        cx.notify();
    }

    pub(super) fn prepare_credentials(&mut self,cx:&mut Context<Desk>) {
        if self.secrets.0.is_empty() {return;}
        let actions=if matches!(self.page,4|5) {self.actions()}else{Vec::new()};
        for index in 0..self.secrets.0.len() {
            let slot=self.secrets.0[index].slot;
            let (present,staged)=slot.status(self);
            let field=&mut self.secrets.0[index];
            if field.visible && (!actions.contains(&PrefAction::Credential(slot)) || self.saving) {
                field.hide(cx);
            }
            let placeholder=if staged==Some(false) {"적용 시 삭제"}else if present || staged==Some(true) {"••••••••"}else{slot.hint()};
            if field.input.read(cx).placeholder.as_ref()!=placeholder {
                field.input.update(cx,|v,cx|{v.placeholder=placeholder.into();cx.notify();});
            }
        }
    }

    pub(super) fn saved_credentials(&mut self,w:&Window,cx:&mut Context<Desk>) {
        for i in 0..self.secrets.0.len() {
            let field=&self.secrets.0[i];
            if !field.invalid && field.slot.status(self).1.is_none() && !field.last.is_empty() {
                self.secrets.0[i].clear(w,cx);
            }
        }
    }

    pub(super) fn focused_credential(&self,w:&Window,cx:&App)->Option<Secret> {
        self.secrets.0.iter().find(|e|e.input.focus_handle(cx).is_focused(w)).map(|e|e.slot)
    }
}

impl Desk {
    pub(super) fn credential_key(&mut self,slot:Secret,k:&str,shift:bool,cmd:bool,w:&mut Window,cx:&mut Context<Self>)->bool {
        if self.prefs.secrets.composing(cx) {return false;}
        self.prefs.edit_credential(slot,cx);
        match k {
            "enter" if shift && !cmd && slot==Secret::Voice(1)=>self.speech_action(speech::Action::File,w,cx),
            "tab"=>{
                self.focus.focus(w,cx);
                self.preference_command(k,shift,cmd,w,cx);
            }
            "enter" if !cmd=>{},
            "pageup"|"pagedown" if !cmd && !shift=>{self.prefs.page_scroll(k, false, w, cx);}
            "escape"=>self.close_preferences(w,cx),
            "s"|"enter"|"w"|"q" if cmd=>self.preference_command(k,shift,cmd,w,cx),
            _=>return false,
        }
        true
    }

    pub(super) fn credential_action(&mut self,action:PrefAction,slot:Secret,w:&mut Window,cx:&mut Context<Self>) {
        let p=&mut self.prefs;
        if p.saving || p.speech.choosing || p.secrets.composing(cx) {return;}
        let (present,staged)=slot.status(p);
        let Some(editor)=p.secrets.0.get_mut(slot.index()) else {return;};
        match action {
            PrefAction::Credential(_)=>editor.input.focus_handle(cx).focus(w,cx),
            PrefAction::Reveal(_)=>{
                editor.visible= !editor.visible;
                editor.input.update(cx,|input,cx|input.mask(!editor.visible,cx));
            }
            PrefAction::Erase(_)=>{
                editor.clear(w,cx);
                match slot {
                    Secret::Search(i)=>if let Some(state)=&mut p.search {
                        let key=API_FIELDS[i].0;
                        if staged.is_some() {state.draft.revert(key);}
                        else if present {let _=state.draft.replace(key,None,false);}
                    }
                    Secret::Voice(i)=>if let Some(draft)=&mut p.speech.editor {draft.toggle_delete(i);},
                }
                p.changed();
                if let Some(i)=p.actions().iter().position(|v|*v==PrefAction::Credential(slot)) {
                    p.focus=Focus::Body(i);
                }
            }
            _=>return,
        }
        cx.notify();
    }
}

impl Desk {
    pub(super) fn enter_credential(&mut self,slot:Secret,text:&str,w:&mut Window,cx:&mut Context<Self>) {
        if let Some(field)=self.prefs.secrets.0.get(slot.index()) {
            field.input.update(cx,|v,cx|v.set(text,w,cx));
            self.prefs.edit_credential(slot,cx);
        }
    }

    fn credential_button(&self,action:PrefAction,symbol:&'static str,tip:&'static str,on:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let Some(index)=self.prefs.form.slot(action) else {return div();};
        let target=shell::BarButton::Preference("secret",index);
        let highlight=if on {1.}else{self.bar_hover.amount(target)};
        let focused=self.prefs.keyboard_nav && self.prefs.focus==Focus::Body(index);
        let control=center().relative().w(px(interface::size(28.).max(36.))).min_h(px(interface::size(28.).max(38.)))
            .flex_none().self_stretch().rounded_r(px(5.)).bg(rgb(mix(c.card,c.tint,highlight)))
            .child(icon(symbol,15.,mix(c.muted,c.ink,highlight)))
            .when(focused,|n|n.child(visible_ring(c.accent,4.,-1.)));
        let button=click(self.prefs.form.mark(control,index),("pref-secret",index),cx,move|s,w,cx|{
            s.prefs.keyboard_nav=false;
            s.preference_action(action,1,w,cx);
        });
        let button = self.bar_button(button, target, cx);
        div().flex_none().child(if tip.is_empty() { button } else { explain(button, tip, c) })
    }

    pub(super) fn credential_input(&self,slot:Secret,label_text:&'static str,cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let c=self.c;
        let Some(editor)=p.secrets.0.get(slot.index()) else {return div();};
        let (present,staged)=slot.status(p);
        let visible=editor.visible;
        let input=editor.input.clone();
        let action=PrefAction::Credential(slot);
        let inline=matches!(slot,Secret::Search(0..=5));
        let value=row().flex_1().min_w(px(42.)).min_h(px(interface::size(28.).max(38.)))
            .px(px(if inline {8.}else{10.})).when(!inline,|n|n.ml(px(8.)))
            .text_size(px(interface::size(12.))).font(interface::ui_font(400.));
        let value = TextInput::padded(&input, value)
            .on_mouse_down(MouseButton::Left,cx.listener(move|s,_,w,cx|{
                s.prefs.keyboard_nav=false;
                if let Some(i)=s.prefs.actions().iter().position(|v|*v==action) {s.prefs.focus=Focus::Body(i);}
                input.focus_handle(cx).focus(w,cx);
                cx.notify();
            }));
        let value=if let Some(index)=p.form.slot(action) {p.form.mark(value,index)}else{value};
        let caption=label(label_text,12.,500.,c.ink).max_w(relative(0.44)).whitespace_normal()
            .line_height(px(interface::size(12.)*1.5)).py(px(6.));
        let mut row=row().flex_none().w_full().pl(px(12.));
        row=if slot==Secret::Voice(1) {
            let hint=format!("Shift + Enter · {}",interface::tr("서비스 계정 JSON 선택"));
            row.child(explain(click(caption,"google-voice-file",cx,move |s,w,cx|{
                if w.modifiers().shift {s.speech_action(speech::Action::File,w,cx);}
                else {s.preference_action(action,1,w,cx);}
            }),hint,c))
        }else{row.child(click(caption,("pref-secret-label",slot.index()),cx,move|s,w,cx|s.preference_action(action,1,w,cx)))};
        row=row.child(value);
        let replacing=!editor.last.is_empty();
        let tip=if present && !replacing && staged.is_none() {"저장된 인증 정보는 표시하지 않습니다. 새 입력값만 확인할 수 있습니다."}
            else {""};
        row=row.child(self.credential_button(PrefAction::Reveal(slot),if visible {"EyeOff"}else{"Eye"},tip,visible,cx));
        if present || staged.is_some() {
            row=row.child(self.credential_button(PrefAction::Erase(slot),if staged.is_some() {"RotateCcw"}else{"X"},
                if staged.is_some() {"되돌리기"}else{"삭제"},false,cx));
        }
        let focused=matches!(p.focus,Focus::Body(i) if matches!(p.form.at(i),
            Some(PrefAction::Credential(key)|PrefAction::Reveal(key)|PrefAction::Erase(key)) if key==slot));
        let field=row.rounded(px(8.)).bg(rgb(c.card)).border_1()
            .border_color(rgb(if editor.invalid {c.danger}else if focused {c.accent}else{c.line}))
            .when(focused && !editor.invalid,|n|n.shadow(vec![outline_ring(c.tint,2.)]));
        col().w_full().flex_none().child(field)
            .when(editor.invalid,|n|n.child(form::copy("인증 값의 형식을 확인하세요.",c).text_color(rgb(c.danger))))
            .when(p.saving || p.speech.choosing,|n|n.relative().opacity(0.55).child(div().absolute().inset_0().occlude()))
    }
}

