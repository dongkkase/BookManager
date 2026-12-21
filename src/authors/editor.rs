use super::*;
use anyhow::{Result,ensure};

pub(super) const INPUTS:[&str;7]=["이름","생년월일","사망일","대표작","소개","다른 이름","작품 목록"];

impl Editor {
    pub(super) fn current(&self,cx:&App)->Option<&search::Report> {
        self.report.as_ref().filter(|r|self.query.read(cx).content.trim()==r.query)
    }

    pub(super) fn report_notice(&mut self) {
        let Some(report)=&self.report else {return;};
        let total=report.items.len();
        let mut text=if !report.failures.is_empty() {
            crate::interface::translated!("검색 결과 {}건 · 연결 실패  {}",total,report.failures.join(", "))
        } else if total==0 {crate::interface::tr("검색 결과가 없습니다.").to_owned()}
        else {crate::interface::translated!("검색 결과 {}건",total)};
        if report.missing_key && self.source=="naver" {
            text.push_str(" · ");
            text.push_str(crate::interface::tr("API 설정에서 네이버 Client ID와 Client Secret을 입력하세요."));
        }
        self.notice=Some(text);
    }

    pub(super) fn stop(&mut self) {
        self.pending_profile=None;
        self.task.store(true,Ordering::Relaxed);
        self.task=Arc::new(AtomicBool::new(false));
        self.busy=false;
    }

    fn start(&mut self)->Arc<AtomicBool> {
        self.stop();
        self.busy=true;
        self.notice=None;
        self.task.clone()
    }

    pub(super) fn fill(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        let p=&self.draft;
        let values=[p.name.clone(),p.birth_date.clone(),p.death_date.clone(),p.top_work.clone(),
            p.description.replace(['\r','\n']," "),p.alternate_names.join(", "),p.works.join(" | ")];
        for (input,text) in self.inputs.iter().zip(values) {
            input.update(cx,|field,cx|field.set(&text,w,cx));
        }
    }

    fn edited(&self,cx:&App)->Result<Profile> {
        let mut next=self.draft.clone();
        let fields=self.inputs.each_ref().map(|input|input.read(cx).content.trim().to_owned());
        let [name,birth,death,work,desc,aliases,works]=fields;
        ensure!(!name.is_empty(),"표시할 이름을 입력하세요.");
        ensure!(name.chars().count()<=300 && birth.chars().count()<=100 && death.chars().count()<=100
            && work.chars().count()<=1000 && desc.chars().count()<=1000 && aliases.len()<=8000 && works.len()<=32000,
            "이름은 300자, 소개와 대표작은 각 1,000자까지 입력할 수 있습니다.");
        next.name=name;
        next.birth_date=birth;
        next.death_date=death;
        next.top_work=work;
        if next.description.replace(['\r','\n']," ").trim()!=desc {next.description=desc;}
        next.alternate_names=index::names(&aliases).into_iter().map(|(_,name)|name).take(32).collect();
        next.works=works.split('|').map(str::trim).filter(|s|!s.is_empty()).take(32).map(str::to_owned).collect();
        if next.provider.is_empty() {
            next.provider="local".into();
            next.id=format!("local:{}",uuid::Uuid::new_v4());
        }
        Ok(next)
    }

    pub(super) fn remove_photo(&mut self) {
        self.preview=None;
        self.photo_data=None;
        self.photo_source=None;
        self.photo_edit=None;
        self.draft.photo.clear();
        self.draft.photo_url.clear();
        self.draft.image_source_url.clear();
        self.draft.image_license.clear();
        self.draft.image_artist.clear();
    }
}

impl Desk {
    pub fn edit_author(&mut self,id:usize,tab:Tab,w:&mut Window,cx:&mut Context<Self>) {
        if self.pending || self.saving_catalog || id>=self.lib.authors.len() {return;}
        self.portraits.queue.interrupt();
        let name=&self.lib.authors[id].0;
        let k=key(name);
        let profile=self.lib.profiles.current(name).cloned().unwrap_or_else(||Profile {name:name.clone(),..Default::default()});
        let preview=self.portraits.cache.get(&profile.photo).cloned().flatten();
        let query=cx.new(|cx|TextInput::new("저자 이름으로 검색",cx));
        query.update(cx,|q,cx|q.set(name,w,cx));
        let mut editor=Editor {
            author:id,revision:self.lib.profiles.revision(&k),key:k,tab,
            inputs:INPUTS.map(|name|cx.new(|cx|TextInput::new(name,cx))),
            query,draft:profile,pending_profile:None,preview,photo_edit:None,photo_data:None,photo_source:None,source:"all",
            notice:self.lib.profiles.error.then(||"저장된 저자 정보를 읽을 수 없습니다. 저장 경로를 확인하세요.".into()),
            report:None,shown:6,busy:false,task:Arc::new(AtomicBool::new(false)),restore:false,hide:false,
        };
        editor.fill(w,cx);
        self.portraits.editor=Some(editor);
        self.pop(Menu::AuthorEdit(id),w,cx);
        if tab!=Tab::Edit {self.author_tab(tab,w,cx);}
    }

    pub(super) fn author_tab(&mut self,tab:Tab,w:&mut Window,cx:&mut Context<Self>) {
        let Some(edit)=self.portraits.editor.as_mut() else {return;};
        if edit.tab!=tab {
            edit.stop();
            edit.report=None;
            edit.notice=None;
            if edit.source=="naver" {edit.source="all";}
            edit.tab=tab;
        }
        if matches!(tab,Tab::Find|Tab::Pictures) {edit.query.focus_handle(cx).focus(w,cx);}
        else {self.focus.focus(w,cx);}
        cx.notify();
    }

    pub fn author_key(&mut self,key:&str,shift:bool,cmd:bool,w:&mut Window,cx:&mut Context<Self>) {
        let Some(edit)=self.portraits.editor.as_ref() else {return;};
        if edit.inputs.iter().chain([&edit.query]).any(|f|f.read(cx).marked_range.is_some()) {return;}
        match key {
            "escape" if edit.pending_profile.is_some()=>{
                self.portraits.editor.as_mut().unwrap().pending_profile=None;
            }
            "escape"=>{
                self.portraits.editor=None;
                self.menu=Menu::None;
                self.focus.focus(w,cx);
            }
            "tab" if edit.tab==Tab::Edit=>{
                let current=edit.inputs.iter().position(|f|f.focus_handle(cx).is_focused(w));
                let next=current.map_or(0,|i|(i+if shift {INPUTS.len()-1} else {1})%INPUTS.len());
                edit.inputs[next].focus_handle(cx).focus(w,cx);
                cx.stop_propagation();
            }
            "enter" if matches!(edit.tab,Tab::Find|Tab::Pictures)=>self.author_search(cx),
            "enter" if edit.tab==Tab::Edit && cmd=>self.author_save(w,cx),
            "v" if edit.tab==Tab::Upload && cmd=>self.author_paste(cx),
            _=>return,
        }
        cx.notify();
    }

    pub(super) fn author_search(&mut self,cx:&mut Context<Self>) {
        self.lookup_author(None,false,cx);
    }

    pub(super) fn more_authors(&mut self,cx:&mut Context<Self>) {
        let Some(edit)=self.portraits.editor.as_mut() else {return;};
        let Some(report)=edit.current(cx) else {return;};
        if report.items.len()>edit.shown {
            edit.shown+=6;
        } else if let Some(next)=report.next {
            self.lookup_author(Some(next),false,cx);
        }
    }

    pub(super) fn lookup_author(&mut self,next:Option<usize>,browser:bool,cx:&mut Context<Self>) {
        let Some(edit)=self.portraits.editor.as_mut() else {return;};
        let query=edit.query.read(cx).content.trim().to_owned();
        if query.is_empty() || query.chars().count()>200 || query.chars().any(char::is_control) {
            edit.notice=Some("검색어를 1~200자로 입력하세요.".into());
            return;
        }
        let source=edit.source;
        let photos=edit.tab==Tab::Pictures;
        if self.automated {return;}
        if browser {
            if let Some(link)=search::web(source,&query,photos) {cx.open_url(&link);}
            return;
        }
        let link=self.lib.shared.clone();
        let token=edit.start();
        if next.is_none() {
            edit.report=None;
            edit.shown=6;
        }
        let task=cx.background_spawn(async move {
            let report=if let Some(start)=next {search::more(&query,start,link.as_ref(),&token)}
                else {Ok(search::lookup(&query,source,photos,link.as_ref(),&token))};
            (query,token,report)
        });
        cx.spawn(async move |view,cx|{
            let (query,token,report)=task.await;
            let _=view.update(cx,|s,cx|{
                let Some(edit)=s.portraits.editor.as_mut().filter(|edit|Arc::ptr_eq(&token,&edit.task)) else {return;};
                edit.busy=false;
                cx.notify();
                if edit.query.read(cx).content.trim()!=query {return;}
                let Ok(result)=report else {
                    edit.notice=Some("네이버 사진을 더 불러오지 못했습니다. 다시 시도해 주세요.".into());
                    return;
                };
                if let Some(previous)=&mut edit.report && next.is_some() {
                    previous.append_photos(result);
                    edit.shown+=6;
                } else {edit.report=Some(result);}
                edit.report_notice();
            });
        }).detach();
        cx.notify();
    }

    pub(super) fn use_candidate(&mut self,slot:usize,w:&mut Window,cx:&mut Context<Self>) {
        let Some(edit)=self.portraits.editor.as_mut() else {return;};
        let Some(report)=edit.current(cx) else {return;};
        let Some(p)=report.items.get(slot).cloned() else {return;};
        if edit.tab==Tab::Pictures {
            if let Some(original)=report.originals.get(&p.photo_url).cloned() {
                if self.automated {return;}
                self.read_portrait(Some(p),move ||crate::work::image_bytes(&original),cx);
            } else {self.download_portrait(p,cx);}
        } else {
            let has_photo=!edit.draft.photo.is_empty() || !edit.draft.photo_url.is_empty();
            edit.pending_profile=Some(p);
            if !has_photo {self.resolve_candidate(false,w,cx);}
            cx.notify();
        }
    }

    pub(super) fn resolve_candidate(&mut self,keep:bool,w:&mut Window,cx:&mut Context<Self>) {
        let Some(edit)=self.portraits.editor.as_mut() else {return;};
        let Some(mut p)=edit.pending_profile.take() else {return;};
        if keep {
            p.photo.clone_from(&edit.draft.photo);
            p.photo_url.clone_from(&edit.draft.photo_url);
            p.image_source_url.clone_from(&edit.draft.image_source_url);
            p.image_artist.clone_from(&edit.draft.image_artist);
            p.image_license.clone_from(&edit.draft.image_license);
        } else {edit.remove_photo();}
        edit.draft=p;
        edit.hide=false;
        edit.restore=false;
        edit.fill(w,cx);
        self.author_tab(Tab::Edit,w,cx);
    }

    pub(super) fn automatic_author(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(edit)=self.portraits.editor.as_mut() else {return;};
        let Some(report)=edit.current(cx) else {return;};
        let works=self.lib.author_items[edit.author].iter().map(|&i|key(&self.lib.books[i].title)).collect::<HashSet<_>>();
        let info=search::automatic(report,&edit.key,&works);
        if info.is_none() {
            edit.notice=Some("저자를 한 명으로 확인할 수 없습니다. 후보를 직접 선택해 주세요.".into());
            return;
        }
        let update=Update::Automatic(Automatic {info,expires:chrono::Utc::now().timestamp_millis()+7*86_400_000,failed:false});
        self.persist_author(update,w,cx);
    }

    pub(super) fn author_save(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(edit)=self.portraits.editor.as_mut() else {return;};
        if edit.busy {return;}
        let change=if edit.hide {Update::Manual(None)} else if edit.restore {Update::Restore} else {
            match edit.edited(cx) {
                Ok(profile)=>Update::Manual(Some(profile)),
                Err(error)=>{edit.notice=Some(error.to_string());cx.notify();return;}
            }
        };
        self.persist_author(change,w,cx);
    }

    fn persist_author(&mut self,mut change:Update,w:&mut Window,cx:&mut Context<Self>) {
        let Some(edit)=self.portraits.editor.as_mut() else {return;};
        if self.saving_catalog || self.pending || self.lib.profiles.error || edit.busy {return;}
        let k=edit.key.clone();
        let revision=edit.revision;
        let fetch=matches!(change,Update::Automatic(_)) || self.lib.profiles.current(&self.lib.authors[edit.author].0)
            .is_none_or(|old|old.photo_url!=edit.draft.photo_url);
        let image=if matches!(change,Update::Manual(Some(_))) {edit.photo_data.clone()} else {None};
        let root=profile::root();
        self.saving_catalog=true;
        cx.notify();
        let task=cx.background_spawn(async move {
            let record=match &mut change {
                Update::Manual(p)=>p.as_mut(),
                Update::Automatic(a)=>a.info.as_mut(),
                _=>None,
            };
            let mut missing=false;
            let mut image=image;
            if fetch && let Some(record)=record && record.photo.is_empty() && !record.photo_url.is_empty() {
                let fetched=search::photo(&record.photo_url).and_then(|data|photo::Edit::new(&data)?.crop());
                if let Ok(data)=fetched {
                    record.photo=uuid::Uuid::new_v4().to_string();
                    image=Some(data);
                } else {missing=true;}
            }
            store::save(&root,&k,revision,&change,image.as_deref())?;
            Ok::<_,anyhow::Error>((k,change,missing))
        });
        cx.spawn_in(w,async move |view,cx|{
            let result=task.await;
            let _=view.update_in(cx,|s,w,cx|{
                s.saving_catalog=false;
                match result {
                    Ok((key,change,missing))=>{
                        let manual_override=matches!(change,Update::Automatic(_)) && s.lib.profiles.manual.contains_key(&key);
                        s.lib.profiles.apply(key,change,revision+1);
                        s.menu=Menu::None;
                        s.portraits.editor=None;
                        s.focus.focus(w,cx);
                        s.message(if missing {"저자 정보는 저장했지만 사진을 가져올 수 없습니다."}
                            else if manual_override {"자동 정보를 저장했습니다. 직접 저장한 정보가 우선 표시됩니다."}
                            else {"저자 정보를 저장했습니다."},cx);
                    }
                    Err(e)=>if let Some(edit)=s.portraits.editor.as_mut() {
                        edit.notice=Some(crate::interface::translated!("저자 정보 저장 실패 · {}", crate::interface::tr(&e.to_string())));
                    }
                }
                cx.notify();
            });
        }).detach();
    }
}

impl Desk {
    pub(super) fn author_choose_photo(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(edit)=self.portraits.editor.as_ref() else {return;};
        let token=edit.task.clone();
        let paths=cx.prompt_for_paths(PathPromptOptions {
            files:true,directories:false,multiple:false,prompt:Some("저자 사진 선택".into()),
        });
        cx.spawn_in(w,async move |view,cx|{
            if let Ok(Ok(Some(paths)))=paths.await && !token.load(Ordering::Relaxed) {
                let _=view.update(cx,|s,cx|s.author_drop(&paths,cx));
            }
        }).detach();
    }

    pub fn author_drop(&mut self,paths:&[PathBuf],cx:&mut Context<Self>) {
        if paths.len()!=1 {
            if let Some(e)=self.portraits.editor.as_mut() {e.notice=Some("사진 파일 한 장을 선택하세요.".into());}
            cx.notify();
            return;
        }
        let path=paths[0].clone();
        self.read_portrait(None,move ||photo::bytes(&path),cx);
    }

    pub(super) fn receive_portrait(&mut self,input:crate::work::ImageInput,cx:&mut Context<Self>) {
        use crate::work::{self,ImageInput};
        match input {
            ImageInput::Bytes(data)=>self.read_portrait(None,move ||Ok(data),cx),
            ImageInput::Path(path)=>self.author_drop(&[path],cx),
            ImageInput::Address(url)=>{
                let origin=work::image_origin(&url).map(|image_source_url|Profile{image_source_url,..Default::default()});
                if self.automated || origin.is_none() {
                    if let Some(edit)=self.portraits.editor.as_mut() {edit.notice=Some("공개 웹 이미지 주소를 사용하세요.".into());}
                    cx.notify();
                    return;
                }
                self.read_portrait(origin,move ||work::image_bytes(&url),cx);
            }
        }
    }

    pub(super) fn author_paste(&mut self,cx:&mut Context<Self>) {
        if self.automated {return;}
        if let Some(clipboard)=cx.read_from_clipboard() {
            for item in clipboard.entries() {
                match item {
                    ClipboardEntry::Image(image)=>{
                        if image.bytes.len() as u64>photo::MAX {
                            if let Some(edit)=self.portraits.editor.as_mut() {edit.notice=Some("16 MB 이하의 사진을 선택하세요.".into());}
                            cx.notify();
                            return;
                        }
                        self.receive_portrait(crate::work::ImageInput::Bytes(image.bytes.clone()),cx);
                        return;
                    }
                    ClipboardEntry::ExternalPaths(paths)=>{self.author_drop(paths.paths(),cx);return;}
                    _=>{}
                }
            }
            if let Some(input)=clipboard.text().and_then(|text|crate::work::image_address(&text)) {
                self.receive_portrait(input,cx);
                return;
            }
        }
        if let Some(input)=crate::writer::selection::clipboard_html().and_then(|text|crate::work::image_address(&text)) {
            self.receive_portrait(input,cx);
            return;
        }
        if let Some(e)=self.portraits.editor.as_mut() {e.notice=Some("클립보드에서 사진을 찾지 못했습니다.".into());}
        cx.notify();
    }

    fn download_portrait(&mut self,p:Profile,cx:&mut Context<Self>) {
        let url=p.photo_url.clone();
        self.read_portrait(Some(p),move ||search::photo(&url),cx);
    }

    pub(super) fn edit_current_portrait(&mut self,cx:&mut Context<Self>) {
        let Some(edit)=self.portraits.editor.as_ref() else {return;};
        let p=edit.draft.clone();
        if let Some(data)=edit.photo_data.clone() {self.read_portrait(Some(p),move ||Ok(data),cx);}
        else if !p.photo.is_empty() {
            let id=p.photo.clone();
            self.read_portrait(Some(p),move ||store::photo(&profile::root(),&id),cx);
        } else if !p.photo_url.is_empty() {self.download_portrait(p,cx);}
    }

    fn read_portrait(&mut self,origin:Option<Profile>,load:impl FnOnce()->Result<Vec<u8>>+Send+'static,cx:&mut Context<Self>) {
        let Some(edit)=self.portraits.editor.as_mut() else {return;};
        let token=edit.start();
        edit.tab=Tab::Upload;
        let task=cx.background_spawn(async move {photo::Edit::new(&load()?)});
        cx.spawn(async move |view,cx|{
            let result=task.await;
            let _=view.update(cx,|s,cx|{
                let Some(edit)=s.portraits.editor.as_mut().filter(|edit|Arc::ptr_eq(&token,&edit.task)) else {return;};
                edit.busy=false;
                match result {
                    Err(e)=>edit.notice=Some(crate::interface::translated!("사진을 열지 못했습니다 · {}", crate::interface::tr(&e.to_string()))),
                    Ok(photo)=>{
                        edit.photo_edit=Some(photo);
                        edit.photo_source=origin;
                        edit.notice=Some("사진을 조정하고 편집 적용을 누르세요.".into());
                    }
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(super) fn apply_portrait(&mut self,cx:&mut Context<Self>) {
        let Some(edit)=self.portraits.editor.as_mut() else {return;};
        let Some(photo)=edit.photo_edit.clone() else {return;};
        let token=edit.start();
        let task=cx.background_spawn(async move {
            let png=photo.crop()?;
            Ok::<_,anyhow::Error>((photo::thumbnail(&png)?,png))
        });
        cx.spawn(async move |view,cx|{
            let result=task.await;
            let _=view.update(cx,|s,cx|{
                let Some(edit)=s.portraits.editor.as_mut().filter(|edit|Arc::ptr_eq(&token,&edit.task)) else {return;};
                edit.busy=false;
                match result {
                    Err(e)=>edit.notice=Some(e.to_string()),
                    Ok((preview,data))=>{
                        let origin=edit.photo_source.take().unwrap_or_default();
                        edit.remove_photo();
                        edit.preview=Some(preview);
                        edit.photo_data=Some(data);
                        edit.draft.photo=uuid::Uuid::new_v4().to_string();
                        edit.draft.image_license=origin.image_license;
                        edit.draft.image_artist=origin.image_artist;
                        edit.draft.image_source_url=if origin.image_source_url.is_empty() {origin.source_url}
                            else {origin.image_source_url};
                        edit.hide=false;
                        edit.restore=false;
                        edit.tab=Tab::Edit;
                        edit.notice=Some("사진을 적용했습니다. 이 정보 사용을 누르면 저장됩니다.".into());
                    }
                }
                cx.notify();
            });
        }).detach();
    }
}
