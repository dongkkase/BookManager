//! Folder editing shares the preferences draft. The guided first run and the
//! shortcut from the sidebar still have their own apply and cancel actions.
use super::*;
use crate::style::Visibility;
use shared::scan::Registration;
use unicode_normalization::UnicodeNormalization;

mod order;
mod view;
mod keys;
#[cfg(feature="visual-checks")]
mod probe;

#[derive(Clone,Copy,PartialEq,Eq)]
pub(super) enum Action { Add, Browse, Refresh, Clear }

pub(super) type Change=(Vec<Registration>,Vec<Registration>);

pub(super) struct State {
    saved:Vec<Registration>,
    rows:Vec<Registration>,
    fields:[Entity<TextInput>;2],
    active:Option<usize>,
    editor_path:Option<PathBuf>,
    editor_transition:Visibility,
    editor_progress:f32,
    cursor:usize,
    list:ScrollHandle,
    preview:ScrollHandle,
    warning:Option<String>,
    choosing:bool,
}

impl State {
    pub(super) fn new(rows:Vec<Registration>,cx:&mut Context<Desk>)->Self {
        let fields=["라이브러리에 표시할 이름","예: NAS, 로컬, 작업용"].map(|hint|cx.new(|cx|TextInput::new(hint,cx)));
        for input in &fields {
            cx.observe(input,|s,input,cx|{
                let p=&mut s.prefs;
                if !p.opened || !p.ready {return;}
                if let Some(state)=&mut p.folders && state.fields.contains(&input) && state.sync(cx) {
                    p.changed();
                    cx.notify();
                }
            }).detach();
        }
        Self{saved:rows.clone(),rows,fields,active:None,cursor:0,
            editor_path:None,editor_transition:Visibility::default(),editor_progress:0.,
            list:ScrollHandle::new(),preview:ScrollHandle::new(),warning:None,choosing:false}
    }

    pub(super) fn animation(&mut self,displayed:bool,w:&mut Window,cx:&App) {
        let reduced=cx.global::<settings::Motion>().reduced(cx);
        let opened=displayed && self.active.is_some();
        if opened && let Some(row)=self.active.and_then(|i|self.rows.get(i)) && self.editor_path.as_ref()!=Some(&row.path) {
            self.editor_path=Some(row.path.clone());
        }
        self.editor_progress=self.editor_transition.slide(opened,220.,reduced || !displayed,w);
        if !opened && self.editor_progress==0. {self.editor_path=None;}
    }

    pub(super) fn dirty(&self)->bool {self.rows!=self.saved}
    // An alias edit or reordering alone does not schedule an index refresh.
    pub(super) fn roots_changed(&self)->Option<bool> {
        if !self.dirty() {return None;}
        let keys=|rows:&[Registration]|rows.iter().map(|r|snapshot::key(&r.path)).collect::<HashSet<_>>();
        (keys(&self.saved)!=keys(&self.rows)).then_some(self.rows.is_empty())
    }

    pub(super) fn busy(&self)->bool {self.choosing}

    pub(super) fn composing(&self,cx:&App)->bool {
        self.active.is_some() && self.fields.iter().any(|field|field.read(cx).marked_range.is_some())
    }

    fn sync(&mut self,cx:&App)->bool {
        let Some(row)=self.active.and_then(|i|self.rows.get_mut(i)) else {return false;};
        let value=|i:usize|self.fields[i].read(cx).content.trim().nfc().collect::<String>();
        let mut changed=false;
        for (i,current) in [&mut row.alias,&mut row.group].into_iter().enumerate() {
            if self.fields[i].read(cx).marked_range.is_some() {continue;}
            let edit=value(i);
            if !current.trim().nfc().eq(edit.chars()) {
                *current=edit;
                changed=true;
            }
        }
        if !changed {return false;}
        self.warning=None;
        true
    }

    fn reveal(&self)->Option<usize> {
        let mut index=0;
        let mut preview=0;
        for group in order::groups(&self.rows) {
            index+=1;
            preview+=usize::from(!group.name.is_empty());
            if let Some(i)=group.rows.iter().position(|&i|i==self.cursor) {
                self.list.scroll_to_item(index+i);
                self.preview.scroll_to_item(preview+i);
                return Some(index+i);
            }
            index+=group.rows.len();
            preview+=group.rows.len();
        }
        None
    }

    fn select(&mut self,i:usize,w:&mut Window,cx:&mut Context<Desk>){
        if i>=self.rows.len() {return;}
        self.sync(cx);
        self.active=Some(i);
        self.cursor=i;
        self.warning=None;
        let row=&self.rows[i];
        for (field,value) in self.fields.iter().zip([&row.alias,&row.group]) {
            field.update(cx,|input,cx|input.set(value,w,cx));
        }
        self.reveal();
    }

    fn remove(&mut self,i:usize,cx:&App) {
        if i>=self.rows.len() {return;}
        self.sync(cx);
        self.rows.remove(i);
        self.active=self.active.filter(|&n|n!=i).map(|n|n-usize::from(n>i));
        self.cursor=self.active.unwrap_or_else(||i.min(self.rows.len().saturating_sub(1)));
        self.warning=None;
        self.reveal();
    }

    fn add(&mut self,paths:Vec<PathBuf>,w:&mut Window,cx:&mut Context<Desk>) {
        self.sync(cx);
        let n=self.rows.len();
        let mut duplicates=0;
        let mut seen:HashSet<_>=self.rows.iter().map(|r|snapshot::key(&r.path)).collect();
        for path in paths {
            if seen.insert(snapshot::key(&path)) {self.rows.push(Registration::new(path));}
            else {duplicates+=1;}
        }
        if self.rows.len()>n {self.select(n,w,cx);}
        if duplicates>0 {
            self.warning=Some(interface::format("이미 등록된 폴더 {}개를 제외했습니다.",&[&number(duplicates)]));
        }
    }
}

impl Panel {
    pub(super) fn folder_changes(&mut self,cx:&App)->Option<Change>{
        let state=self.folders.as_mut()?;
        state.sync(cx);
        state.dirty().then(||(state.saved.clone(),state.rows.clone()))
    }

    pub(super) fn acknowledge_folders(&mut self,rows:Vec<Registration>){
        if let Some(state)=&mut self.folders {
            state.saved=rows;
            state.warning=None;
        }
    }

    pub(super) fn editing_folders(&self)->bool {
        self.page==2 && self.ready && self.opened && !self.loading && !self.saving
            && self.confirm_reset.is_none() && self.folders.as_ref().is_some_and(|v|!v.busy())
    }

    fn folder_cursor(&self)->bool {
        self.page==2 && self.focus==Focus::Body(1)
    }
}

impl Desk {
    pub(crate) fn open_library_settings(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.lib.shared.is_none() || self.lib.registrations.is_empty() {self.library_setup(w,cx);return;}
        self.open_preference_page(2, w, cx);
    }

    fn select_preference_folder(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        if !self.prefs.editing_folders(){return;}
        let state=self.prefs.folders.as_mut().unwrap();
        state.select(i,w,cx);
        self.prefs.focus=Focus::Body(1);
        state.fields[0].focus_handle(cx).focus(w,cx);
        cx.notify();
    }

    fn dismiss_folder_editor(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if let Some(state)=&mut self.prefs.folders {
            state.sync(cx);
            state.active=None;
        }
        self.prefs.focus=Focus::Panel;
        self.focus.focus(w,cx);
        cx.notify();
    }

    fn remove_preference_folder(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        if !self.prefs.editing_folders(){return;}
        let state=self.prefs.folders.as_mut().unwrap();
        state.remove(i,cx);
        self.prefs.focus=Focus::Body(usize::from(!state.rows.is_empty()));
        self.prefs.changed();
        self.focus.focus(w,cx);
        cx.notify();
    }

    fn move_preference_folder(&mut self,from:usize,whole:bool,slot:order::Slot,after:bool,w:&mut Window,cx:&mut Context<Self>) {
        if !self.prefs.editing_folders(){return;}
        let state=self.prefs.folders.as_mut().unwrap();
        state.sync(cx);
        if let Some(next)=order::move_to(&mut state.rows,from,whole,slot,after) {
            state.active=None;
            state.cursor=next;
            state.warning=None;
            state.reveal();
            self.prefs.focus=Focus::Body(1);
            self.prefs.changed();
            self.focus.focus(w,cx);
            cx.notify();
        }
    }

    fn choose_preference_folder(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated || !self.prefs.editing_folders(){return;}
        let revision=self.prefs.revision;
        self.prefs.folders.as_mut().unwrap().choosing=true;
        let dialog=cx.prompt_for_paths(PathPromptOptions {
            files:false,directories:true,multiple:true,prompt:Some(interface::tr("라이브러리 추가").into()),
        });
        cx.spawn_in(w,async move|view,cx|{
            let result=dialog.await;
            let _=view.update_in(cx,|s,w,cx|{
                let p=&mut s.prefs;
                if !p.opened || p.revision!=revision {return;}
                let Some(state)=p.folders.as_mut().filter(|f|f.choosing) else {return;};
                state.choosing=false;
                match result {
                    Ok(Ok(Some(paths)))=>{
                        state.add(paths,w,cx);
                        p.focus=Focus::Body(1);
                        if state.active.is_some() {state.fields[0].focus_handle(cx).focus(w,cx);}
                        p.changed();
                    }
                    Ok(Ok(None))=>{}
                    _=>state.warning=Some(interface::tr("추가할 라이브러리의 실제 폴더를 확인하세요.").into()),
                }
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn library_action(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>) {
        if !self.prefs.editing_folders() || self.work_busy() || self.pending || self.saving_catalog {return;}
        let state=self.prefs.folders.as_ref().unwrap();
        match action {
            Action::Add=>self.choose_preference_folder(w,cx),
            Action::Browse=>{
                let i=state.cursor;
                if state.rows.is_empty() {self.choose_preference_folder(w,cx);}
                else {self.select_preference_folder(i,w,cx);}
            }
            Action::Refresh=>{
                let roots=state.saved.iter().map(|r|r.path.clone()).collect::<Vec<_>>();
                if roots.is_empty() || (self.automated && !self.safe_registry_fixture(roots.iter())) {return;}
                self.prefs.returning=true;
                self.refresh_registered_folders(roots,w,cx);
            }
            Action::Clear=>if !self.ask_preference(Question::Duplicates,w,cx) {
                self.pop(Menu::ClearDuplicates,w,cx);
                self.prefs.returning=self.menu==Menu::ClearDuplicates;
            }
        }
    }
}
