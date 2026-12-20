//! Shared-root editor. Applying the draft only changes registration. Scanning
//! and opening an ordinary read-only folder remain separate commands.
use super::*;
use shared::scan::{Registration,Scope};
use unicode_normalization::UnicodeNormalization;

mod panel;
mod browse;

pub struct Registry {
    fields:[Entity<TextInput>;2],
    draft:Vec<Registration>,
    history:browse::History,
    selected:usize,
    offset:ScrollHandle,
    error:Option<String>,
}

impl Registry {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let fields=["비워 두면 폴더 이름 표시","그룹 없음"].map(|label|cx.new(|cx|TextInput::new(label,cx)));
        for input in &fields {
            cx.observe(input,|s,_,cx|if s.menu==Menu::Registry {cx.notify();}).detach();
        }
        Self{fields,history:Default::default(),draft:Vec::new(),selected:0,offset:ScrollHandle::default(),error:None}
    }

    fn current(&self,cx:&App)->Vec<Registration> {
        let mut data=self.draft.clone();
        if let Some(item)=data.get_mut(self.selected) {
            let value=|i:usize|self.fields[i].read(cx).content.trim().nfc().collect::<String>();
            item.alias=value(0);
            item.group=value(1);
        }
        data
    }

    fn select(&mut self,slot:usize,w:&mut Window,cx:&mut Context<Desk>) {
        self.selected=slot.min(self.draft.len().saturating_sub(1));
        let v=self.draft.get(self.selected);
        for (i,input) in self.fields.iter().enumerate() {
            let text=v.map_or("",|r|if i==0 {&r.alias} else {&r.group});
            input.update(cx,|input,cx|input.set(text,w,cx));
        }
        self.offset.scroll_to_item(self.selected);
        self.error=None;
        cx.notify();
    }
}

fn rearrange(data:&mut Vec<Registration>,from:usize,to:usize,group:bool)->usize {
    if from==to || from>=data.len() || to>=data.len() {return from;}
    let target=data[to].group.clone();
    if group {
        let source=data[from].group.clone();
        if target==source {return from;}
        let selected=data[from].path.clone();
        let mut block=Vec::new();
        data.retain(|v|{
            if v.group!=source {return true;}
            block.push(v.clone());
            false
        });
        let position=if to>from {data.iter().rposition(|r|r.group==target).unwrap()+1}
            else {data.iter().position(|r|r.group==target).unwrap()};
        data.splice(position..position,block);
        data.iter().position(|r|r.path==selected).unwrap()
    } else {
        let mut entry=data.remove(from);
        entry.group=target;
        data.insert(to,entry);
        to
    }
}

impl Desk {
    pub fn library_setup(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.lib.shared.is_some() {self.edit_libraries(None,false,w,cx);}
        else {self.pick(w,cx);}
    }

    pub(crate) fn edit_libraries(&mut self,root:Option<usize>,remove:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.lib.shared.is_none() {return;}
        self.registry.draft=self.lib.registrations.clone();
        let slot=root.and_then(|i|self.lib.roots.iter().position(|&r|r==i)).unwrap_or_default();
        self.menu=Menu::None;
        self.pop(Menu::Registry,w,cx);
        self.registry.select(slot,w,cx);
        if remove {self.unregister(w,cx);}
    }

    fn unregister(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.registry.draft.is_empty() {return;}
        let slot=self.registry.selected;
        self.registry.draft.remove(slot);
        self.registry.select(slot,w,cx);
    }

    fn choose_library(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let dialog=cx.prompt_for_paths(PathPromptOptions {
            files:false,directories:true,multiple:true,prompt:Some("라이브러리 추가".into()),
        });
        cx.spawn_in(w,async move|view,cx|{
            let Ok(Ok(Some(paths)))=dialog.await else {return;};
            let _=view.update_in(cx,|s,w,cx|{
                if s.menu!=Menu::Registry {return;}
                let reg=&mut s.registry;
                reg.draft=reg.current(cx);
                let n=reg.draft.len();
                let mut duplicates=0;
                for path in paths {
                    let id=snapshot::key(&path);
                    if reg.draft.iter().any(|r|snapshot::key(&r.path)==id) {duplicates+=1;}
                    else {reg.draft.push(Registration::new(path));}
                }
                if reg.draft.len()>n {reg.select(n,w,cx);}
                if duplicates>0 {reg.error=Some(format!("이미 등록된 폴더 {duplicates}개를 제외했습니다."));}
                cx.notify();
            });
        }).detach();
    }

    fn apply_registration(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(link)=self.lib.shared.clone() else {return;};
        let next=self.registry.current(cx);
        let before=self.lib.registrations.clone();
        if next==before {self.menu=Menu::None;self.focus.focus(w,cx);cx.notify();return;}
        if self.automated && !self.safe_registry_fixture(next.iter().map(|r|&r.path)) {return;}
        let first=next.iter().find(|r|!before.iter().any(|old|old.path==r.path)).map(|r|r.path.clone());
        self.run_job("라이브러리 설정 적용",w,cx,move |progress|{
            ensure_ready(&progress)?;
            Ok(link.register(&before,&next).map_err(|e|e.to_string()))
        },move|s,result,w,cx|{
            if let Err(e)=result {
                s.menu=Menu::Registry;
                s.registry.error=Some(e);
                return;
            }
            s.rescan(w,cx);
            s.message(if first.is_some() {"폴더를 등록했습니다. 라이브러리에서 갱신을 눌러 도서를 불러오세요."}
                else {"라이브러리 설정을 적용했습니다."},cx);
        });
    }

    fn safe_registry_fixture<'a>(&self,paths:impl Iterator<Item=&'a PathBuf>)->bool {
        let root=profile::root().parent().unwrap().join("books");
        runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false)
            && paths.into_iter().all(|p|p.starts_with(&root))
    }

    pub fn drag_registration(&mut self,from:usize,start:f32,y:f32,group:bool) {
        let to=(from as isize+((y-start)/46.).round() as isize).clamp(0,self.registry.draft.len().saturating_sub(1) as isize);
        self.drag=Some(Drag::Registration(from,start,to as usize,group));
    }

    pub fn move_registration(&mut self,from:usize,to:usize,group:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu!=Menu::Registry {return;}
        let reg=&mut self.registry;
        reg.draft=reg.current(cx);
        let next=rearrange(&mut reg.draft,from,to,group);
        reg.select(next,w,cx);
        self.focus.focus(w,cx);
    }

    fn step_registration(&mut self,down:bool,group:bool,w:&mut Window,cx:&mut Context<Self>) {
        let from=self.registry.selected;
        let rows=self.registry.current(cx);
        let target=|&i:&usize|!group || rows[i].group!=rows[from].group;
        let to=if down {((from+1)..rows.len()).find(target)} else {(0..from).rev().find(target)};
        if let Some(to)=to {self.move_registration(from,to,group,w,cx);}
    }

    pub fn registration_key(&mut self,key:&str,alt:bool,shift:bool,cmd:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.registry.fields.iter().any(|t|t.read(cx).marked_range.is_some()) {return;}
        match key {
            "up"|"down" if alt=>self.step_registration(key=="down",shift,w,cx),
            "escape"=>{self.menu=Menu::None;self.focus.focus(w,cx);}
            "enter" if cmd=>self.apply_registration(w,cx),
            "tab"|"enter" if !self.registry.draft.is_empty()=>{
                let i=usize::from(self.registry.fields[0].focus_handle(cx).is_focused(w));
                self.registry.fields[i].focus_handle(cx).focus(w,cx);
            }
            _=>return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub fn root_actions(&mut self,id:usize,w:&mut Window,cx:&mut Context<Self>) {
        if self.lib.shared.is_some() {
            self.pop(Menu::Root(id),w,cx);
        } else {
            self.go(Route::Folder(id),w,cx);
            self.pop(Menu::Folders,w,cx);
        }
    }

    pub fn select_scan(&mut self,id:usize,metadata:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.lib.shared.is_none() || !self.lib.roots.contains(&id) {return;}
        self.pop(Menu::Scan(id,metadata),w,cx);
    }

    pub fn refresh_selected(&mut self,id:usize,w:&mut Window,cx:&mut Context<Self>) {
        let selection=catalog::Picker::selected(Entry::Book(id),&self.browser,&self.lib);
        let paths=selection.into_iter().filter_map(|e|match e {
            Entry::Book(i) if i<self.lib.registered().len()=>self.lib.path(i),
            _=>None,
        }).collect();
        self.start_scan(Scope::Books(paths),w,cx);
    }

    pub fn scan_root(&mut self,id:usize,metadata:bool,force:bool,w:&mut Window,cx:&mut Context<Self>) {
        if !self.lib.roots.contains(&id) {return;}
        let priority=if let Route::Folder(i)=self.browser.route {Some(self.lib.folders[i].path.clone())} else {None};
        self.start_scan(Scope::Library{root:self.lib.folders[id].path.clone(),priority,metadata,force},w,cx);
    }

    fn start_scan(&mut self,scope:Scope,w:&mut Window,cx:&mut Context<Self>) {
        let Some(link)=self.lib.shared.clone() else {return;};
        if self.automated && !self.safe_registry_fixture(self.lib.registrations.iter().map(|r|&r.path)) {return;}
        let title=match scope {
            Scope::Books(_)=>"선택 도서 강제 업데이트",
            Scope::Library{metadata:true,..}=>"메타데이터 최적화",
            Scope::Library{..}=>"라이브러리 갱신",
        };
        self.stop_volumes();
        self.tracking.invalidate();
        self.run_job(title,w,cx,move|progress|{
            let result=link.scan(scope,&progress);
            let message=match result {
                Ok(r)=>{
                    let mut text=format!("총 {}권 · 정보 {}권 · 표지 {}개",number(r.total),number(r.processed),number(r.covers));
                    if r.added+r.updated+r.removed>0 {text.push_str(&format!(" · 추가 {} · 변경 {} · 색인 제외 {}",r.added,r.updated,r.removed));}
                    if r.hidden>0 {text.push_str(&format!(" · 미연결 {}권 보존",r.hidden));}
                    if r.failed>0 {text.push_str(&format!(" · 읽기 실패 {}권",r.failed));}
                    text
                }
                Err(_) if progress.stopped()=>"중단했습니다. 이전 서재 목록을 유지합니다.".into(),
                Err(err)=>err.to_string(),
            };
            Ok(message)
        },|s,message,w,cx|{
            s.rescan(w,cx);
            s.message(message,cx);
        });
    }
}

fn ensure_ready(progress:&work::Progress)->anyhow::Result<()> {
    anyhow::ensure!(progress.finish(),"설정 변경을 중단했습니다.");
    Ok(())
}

#[cfg(test)]
#[::core::prelude::v1::test]
fn registration_order_moves_blocks_or_transfers_a_folder_across_boundaries() {
    let mut rows=["a","a","b","b","c"].into_iter().enumerate().map(|(i,name)|Registration{
        path:PathBuf::from(i.to_string()),alias:String::new(),group:name.into()
    }).collect::<Vec<_>>();
    assert_eq!(rearrange(&mut rows,0,1,true),0);
    assert_eq!(rearrange(&mut rows,1,2,true),3);
    assert_eq!(rows[3].path,PathBuf::from("1"));
    assert_eq!(rearrange(&mut rows,4,1,false),1);
    assert_eq!(rows[1].group,"b");
    assert_eq!(rows[1].path,PathBuf::from("4"));
    assert_eq!(rearrange(&mut rows,0,0,false),0);
}
