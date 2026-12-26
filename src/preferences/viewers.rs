use super::*;
use crate::launch::viewer::{self,TYPES,TITLES};
use std::path::Path;

impl Desk {
    pub(crate) fn external_viewer(&self,book:&Path)->Option<PathBuf> {
        let kind=reader::kind(book)?;
        self.prefs.saved.viewer_paths.get(kind).filter(|path|!path.is_empty()).map(PathBuf::from)
    }

    pub(super) fn clear_viewer(&mut self,index:usize){
        let p=&mut self.prefs;
        if p.choosing_viewer {return;}
        p.draft.viewer_paths.remove(TYPES[index]);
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

    pub(super) fn preference_viewers(&self,cx:&Context<Self>)->Stateful<Div> {
        let c = self.c;
        let mut viewers = self.form_group("외부 뷰어")
            .child(form::copy("경로를 비워 두면 BookManager 내장 뷰어로 엽니다.",c));
        for (index, title) in TITLES.into_iter().enumerate() {
            viewers = viewers.child(self.viewer_field(index,title,cx));
        }
        let help = row().min_h(px(32.)).gap(px(8.)).px(px(8.))
            .child(icon("BookOpen",15.,c.accent))
            .child(label("뷰어 사용 방법",12.5,580.,c.accent).whitespace_normal())
            .child(grow()).child(icon("ChevronRight",14.,c.accent));
        viewers = viewers.child(self.form_button(self.form_field(help,PrefAction::Reader,false),PrefAction::Reader,cx));
        self.form_page().child(viewers).child(self.association_panel(cx))
    }

    fn viewer_field(&self,index:usize,title:&'static str,cx:&Context<Self>)->Div {
        let c = self.c;
        let current = self.prefs.draft.viewer_paths.get(TYPES[index]);
        let action = PrefAction::Viewer(index);
        let scale = interface::scale().max(1.);
        let narrow = self.width.min(1240.)-self.preference_sidebar()-2.*self.preference_inset() < 410.*scale;
        let name = label(title,12.5,580.,c.ink).flex_none().pl(px(10.));
        let action_button = |text:&'static str| center().flex_none().min_h(px(36.*scale)).px(px(10.))
            .border_l_1().border_color(rgb(c.line)).child(label(text,12.,570.,c.ink));
        let mut tools = row().flex_none().child(button(action_button("찾기"),("choose-viewer",index),c,cx,
            move |s,w,cx|s.preference_action(action,1,w,cx)));
        let clear = action_button("삭제");
        tools = if current.is_some() {
            tools.child(button(clear,("clear-viewer",index),c,cx,move |s,w,cx|s.preference_action(action,-1,w,cx)))
        } else {
            tools.child(clear.opacity(0.45))
        };
        let path = row().min_w_0().flex_1().px(px(8.)).min_h(px(36.*scale));
        let path = if let Some(value)=current {
            let full = value.clone();
            let scroll = row().id(("viewer-path",index)).w_full().overflow_x_scroll()
                .child(label(full.clone(),12.,500.,c.ink).flex_none())
                .tooltip(move |_,cx|crate::style::explanation(full.clone(),c,cx));
            path.child(scroll)
        } else {
            path.child(line("뷰어 프로그램 경로를 선택하세요",12.,500.,c.muted))
        };
        let field = if narrow {
            col().w_full().child(row().w_full().child(name).child(grow()).child(tools))
                .child(row().w_full().border_t_1().border_color(rgb(c.line)).child(path))
        } else {
            row().w_full().child(name).child(path).child(tools)
        };
        let mut item = col().flex_none().w_full().gap(px(6.))
            .child(self.form_field(field.overflow_hidden(),action,true));
        if index==0 {item=item.child(form::copy("ZIP, CBZ, CBR, RAR, 7Z, CB7",c));}
        if index==3 {item=item.child(form::copy("TXT, TEXT, LOG, MD",c));}
        item
    }
}
