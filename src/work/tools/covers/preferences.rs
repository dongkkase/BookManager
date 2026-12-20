use super::*;
use crate::shared::Shared;

#[derive(Default)]
pub(super) struct Prefs {
    link:Option<Shared>,
    saved:Option<Choices>,
    pub busy:bool,
    failed:bool,
    pub policy:api::Policy,
    pub selected:Option<Provider>,
}

impl Editor {
    fn preferences(&self)->Choices {
        Choices{options:self.options,group:self.by_group,source:self.prefs.selected.unwrap_or(Provider::Unified)}
    }

    fn follow(&mut self,saved:Choices) {
        self.options=saved.options;
        self.by_group=saved.group;
        self.prefs.selected=Some(saved.source);
        self.changed();
    }
}

impl Desk {
    pub(super) fn cover_options_tick(&mut self,active:bool,cx:&mut Context<Self>) {
        if self.pending {return;}
        let Some(link)=self.lib.shared.clone() else {return;};
        let editor=&mut self.work.tools.covers;
        if editor.prefs.busy {return;}
        let next=editor.preferences();
        let previous=editor.prefs.saved;
        let changed=editor.prefs.link.as_ref().is_none_or(|s|!s.same_catalog(&link));
        let read=changed && active && (previous.is_none_or(|v|v==next) || editor.prefs.failed || self.automated);
        if !read && (changed || self.automated || previous.is_none_or(|v|v==next) || editor.prefs.failed) {return;}
        editor.prefs.busy=true;
        editor.prefs.link=Some(link.clone());
        cx.spawn(async move |view,cx|{
            let result=cx.background_spawn(async move {
                if read {return link.cover_choices().map(|(v,p)|(v,Some(p)));}
                link.save_cover_choices(previous.expect("previously loaded preferences"),next).map(|v|(v,None))
            }).await;
            let _=view.update(cx,|s,cx|{
                let editor=&mut s.work.tools.covers;
                editor.prefs.busy=false;
                editor.prefs.failed=result.is_err();
                match result {
                    Ok((saved,policy))=>{
                        if let Some(p)=policy {editor.prefs.policy=p;}
                        editor.prefs.saved=Some(saved);
                        if editor.preferences()==next {editor.follow(saved);}
                    }
                    Err(_)=>s.message("표지 설정을 동기화하지 못했습니다. 다른 창에서 바뀐 값을 확인하세요.",cx)
                }
                cx.notify();
            });
        }).detach();
    }
}
