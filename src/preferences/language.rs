use super::*;

impl Desk {
    pub(crate) fn open_language(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if self.prefs.opened || self.prefs.saving || self.work_busy() || self.saving_catalog {return;}
        self.pop(Menu::Language,w,cx);
    }

    pub(super) fn choose_language(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>){
        self.menu=Menu::None;
        self.focus.focus(w,cx);
        let p=&mut self.prefs;
        if p.opened || p.saving || i>=interface::LANGUAGES.len(){return;}
        p.draft=p.saved.clone();
        p.draft.language=interface::LANGUAGES[i].0.to_owned();
        p.ready=true;
        p.loading=false;
        self.save_preferences(w,cx);
        cx.notify();
    }

    pub(crate) fn language_options(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut node = col().w_full().child(row().w_full().h(px(interface::row_height(33.))).px(px(8.))
            .child(label("언어 변경", 12., 650., c.muted)));
        for (i,&(_,name)) in interface::LANGUAGES.iter().enumerate(){
            let selected=interface::current()==i;
            let item=row().w_full().h(px(interface::row_height(33.))).px(px(9.)).rounded(px(7.))
                .when(selected,|n|n.bg(rgb(c.tint)))
                .child(label(name.to_owned(),13.,450.,if selected {c.accent}else{c.ink}))
                .child(grow()).when(selected,|n|n.child(icon("Check",15.,c.accent)));
            node=node.child(button(item,("language-item",i),c,cx,move|s,w,cx|s.choose_language(i,w,cx)));
            keyboard::checked(selected);
        }
        node
    }
}
