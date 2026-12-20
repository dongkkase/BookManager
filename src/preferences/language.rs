use super::*;

impl Desk {
    pub(crate) fn open_language(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if self.prefs.opened || self.prefs.saving || self.work_busy() || self.saving_catalog {return;}
        self.prefs.lang_index=interface::current();
        self.pop(Menu::Language,w,cx);
        self.popup_origin=point(px(self.width-246.),px(52.));
    }

    fn choose_language(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>){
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

    pub(crate) fn language_key(&mut self,key:&str,w:&mut Window,cx:&mut Context<Self>){
        let count=interface::LANGUAGES.len();
        let i=self.prefs.lang_index;
        match key {
            "escape"|"tab"=>{self.menu=Menu::None;self.focus.focus(w,cx);}
            "up"|"left"=>self.prefs.lang_index=(i+count-1)%count,
            "down"|"right"=>self.prefs.lang_index=(i+1)%count,
            "home"=>self.prefs.lang_index=0,
            "end"=>self.prefs.lang_index=count-1,
            "enter"|"space"=>self.choose_language(i,w,cx),
            _=>{}
        }
        cx.notify();
    }

    pub(crate) fn language_options(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut node=col().gap(px(3.));
        for (i,&(_,name)) in interface::LANGUAGES.iter().enumerate(){
            let selected=interface::current()==i;
            let item=row().w_full().h(px(37.)).px(px(9.)).rounded(px(7.))
                .when(self.prefs.lang_index==i,|n|n.bg(rgb(c.tint)))
                .child(label(name.to_owned(),13.,600.,if selected {c.accent}else{c.ink}))
                .child(grow()).when(selected,|n|n.child(icon("Check",15.,c.accent)));
            node=node.child(button(item,("language-item",i),c,cx,move|s,w,cx|s.choose_language(i,w,cx)));
        }
        node
    }
}
