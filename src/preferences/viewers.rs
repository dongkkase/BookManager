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

    pub(super) fn viewer_row(&self,index:usize,focused:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let current=self.prefs.draft.viewer_paths.get(TYPES[index]);
        let small=self.width<640. || self.width<900. && interface::scale()>1.25;
        let mut body=col().flex_none().w_full().gap(px(7.)).p(px(11.)).bg(rgb(c.card)).rounded(px(9.))
            .border_1().border_color(rgb(if focused {c.accent}else{c.line}));
        let mut tools=row().flex_none().gap(px(6.));
        let remove=outline(c).child(label("삭제",12.,580.,c.muted));
        tools=tools.child(button(chip("FolderOpen","찾기",c),("choose-viewer",index),c,cx,
            move|s,w,cx|s.preference_action(PrefAction::Viewer(index),1,w,cx)));
        if current.is_some(){
            tools=tools.child(button(remove,("clear-viewer",index),c,cx,
                move|s,w,cx|s.preference_action(PrefAction::Viewer(index),-1,w,cx)));
        }else{tools=tools.child(remove.opacity(0.45));}
        let mut group=row().w_full().flex_none().gap(px(10.));
        let name=label(TITLES[index],13.,640.,c.ink).min_w(px(72.)).flex_none();
        let path=div().flex_1().min_w_0().p(px(8.)).rounded(px(6.)).bg(rgb(c.soft));
        let data=if let Some(value)=current {
            let name=Path::new(value).file_name().and_then(|v|v.to_str()).unwrap_or(value);
            path.child(col().gap(px(3.))
                .child(line(name.to_owned(),12.5,640.,c.ink))
                .child(row().id(("viewer-path",index)).overflow_x_scroll()
                    .child(label(value.clone(),11.,500.,c.muted).flex_none())))
        }else{path.child(label("내장 뷰어",12.,520.,c.muted))};
        if small {
            group=group.child(name).child(grow()).child(tools);
            body=body.child(group).child(row().w_full().child(data));
        }else{
            body=body.child(group.child(name).child(data).child(tools));
        }
        if index==0 {body=body.child(view::help("ZIP, CBZ, CBR, RAR, 7Z, CB7".to_owned(),c));}
        if index==3 {body=body.child(view::help("TXT, TEXT, LOG, MD".to_owned(),c));}
        body
    }
}
