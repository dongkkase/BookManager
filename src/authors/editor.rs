use super::*;
use anyhow::{Result,ensure};

pub(super) const INPUTS: [&str; 5] = ["이름", "출생", "사망", "대표작", "소개"];

impl Editor {
    fn fit_biography(&mut self, height: Option<f32>, cx: &mut Context<Desk>) {
        let step = leading(crate::interface::size(13.), 1.7);
        self.biography_height = height.unwrap_or(22. + 5. * step).max(120.);
        self.inputs[4].update(cx, |field, cx| {
            field.textarea(self.biography_height - 22., step, cx);
            field.follow_paragraph(&self.scroll);
        });
    }

    pub(super) fn current(&self,cx:&App)->Option<&search::Report> {
        self.report.as_ref().filter(|r|self.query.read(cx).content.trim()==r.query)
    }

    pub(super) fn report_notice(&mut self) {
        let Some(report)=&self.report else {return;};
        self.notice = if report.missing_key && self.source == "naver" {
            Some("네이버 이미지 검색을 사용하려면 설정 → 메타데이터 검색 및 API에서 NAVER API HUB의 Client ID와 Client Secret을 입력하세요.".into())
        } else if !report.failures.is_empty() {
            Some(if report.items.is_empty() { "검색하지 못했습니다. 잠시 후 다시 시도해 주세요." }
                else { "일부 소스를 검색하지 못했습니다." }.into())
        } else { None };
    }

    pub(super) fn selection(&self, cx: &App) -> Option<&Profile> {
        self.current(cx)?.items.get(self.selected?)
    }

    pub(super) fn google(&self) -> bool {
        self.tab == Tab::Pictures && self.source == "google"
    }

    pub(super) fn accepts_drop(&self) -> bool {
        (self.tab == Tab::Upload || self.google()) && !self.busy && self.source_picker.is_none()
    }

    pub(super) fn reset_results(&mut self) {
        self.stop();
        self.report = None;
        self.selected = None;
        self.source_picker = None;
        self.photo_history.clear();
        self.notice = None;
        self.scroll = ScrollHandle::new();
        self.preview_scroll = ScrollHandle::new();
    }

    pub(super) fn stop(&mut self) {
        self.pending_profile=None;
        self.task.store(true,Ordering::Relaxed);
        self.task=Arc::new(AtomicBool::new(false));
        self.busy=false;
        self.searching=false;
    }

    fn start(&mut self)->Arc<AtomicBool> {
        self.stop();
        self.busy=true;
        self.notice=None;
        self.task.clone()
    }

    pub(super) fn fill(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        let p=&self.draft;
        let values = [p.name.clone(), p.birth_date.clone(), p.death_date.clone(), p.top_work.clone(), p.description.clone()];
        for (input,text) in self.inputs.iter().zip(values) {
            input.update(cx,|field,cx|field.set(&text,w,cx));
        }
    }

    fn edited(&self,cx:&App)->Result<Profile> {
        let mut next=self.draft.clone();
        let fields=self.inputs.each_ref().map(|input|input.read(cx).content.trim().to_owned());
        let [name, birth, death, work, desc] = fields;
        ensure!(!name.is_empty(), "이름을 입력해 주세요.");
        ensure!([&name, &birth, &death, &work, &desc].iter().all(|text| text.encode_utf16().count() <= 1000),
            "각 항목은 1,000자까지 입력할 수 있습니다.");
        next.name = name;
        next.birth_date = birth;
        next.death_date = death;
        next.top_work = work;
        next.description = desc;
        if next.provider.is_empty() {
            next.provider="local".into();
            next.id=format!("local:{}",uuid::Uuid::new_v4());
        }
        Ok(next)
    }

    fn profile_with_photo(&mut self) -> Option<Profile> {
        let photo = self.photo_edit.as_ref()?;
        let origin = self.photo_source.clone().unwrap_or_default();
        let mut next = self.original.clone();
        next.photo = uuid::Uuid::new_v4().to_string();
        next.photo_url.clear();
        next.image_license = origin.image_license;
        next.image_artist = origin.image_artist;
        next.image_source_url = if origin.image_source_url.is_empty() { origin.source_url }
            else { origin.image_source_url };
        if next.provider.is_empty() || next.provider == "naver" {
            next.provider = "local".into();
            next.id = format!("local:{}", next.photo);
        }
        self.photo_data = Some(photo.png.clone());
        Some(next)
    }
}

impl Desk {
    pub(crate) fn resize_biography(&mut self, height: f32, cx: &mut Context<Self>) {
        if let Some(editor) = self.portraits.editor.as_mut().filter(|e| e.tab == Tab::Edit && !e.busy) {
            editor.fit_biography(Some(height), cx);
            cx.notify();
        }
    }

    pub fn edit_author(&mut self,id:usize,tab:Tab,w:&mut Window,cx:&mut Context<Self>) {
        if self.pending || self.saving_catalog || id>=self.lib.authors.len() {return;}
        self.portraits.queue.interrupt();
        let name=&self.lib.authors[id].0;
        let k=key(name);
        let profile=self.lib.profiles.current(name).cloned().unwrap_or_else(||Profile {name:name.clone(),..Default::default()});
        let query = cx.new(|cx| {
            let mut field = TextInput::folder_field("저자 이름 또는 작품명", cx);
            field.max_length = Some(200);
            field
        });
        query.update(cx, |q, cx| q.set(name, w, cx));
        let inputs = std::array::from_fn(|i| cx.new(|cx| {
            let mut field = TextInput::folder_field(if i == 1 || i == 2 { "예: 1970 또는 1970-01-01" } else { "" }, cx);
            field.max_length = Some(1000);
            if i == 4 { field.lines(5, cx); }
            field
        }));
        cx.observe(&query, |_, _, cx| cx.notify()).detach();
        cx.observe(&inputs[0], |_, _, cx| cx.notify()).detach();
        let mut editor=Editor {
            author:id,revision:self.lib.profiles.revision(&k),key:k,tab,
            inputs, biography_height: 0., original: profile.clone(), selected: None, editing_result: false,
            query, draft: profile, pending_profile: None, photo_edit: None, photo_data: None, photo_source: None,
            source: if tab == Tab::Pictures { "google" } else { "all" },
            source_picker: None, photo_history: VecDeque::new(), profile_provider: "all", photo_provider: "google", searching: false,
            arrival: arrival::Arrival::default(), anchors: arrival::Anchors::default(), previous_photo: None,
            animate_upload: false, open_editor: false, focus_edit: false, initial_focus: true, positions: Default::default(),
            scroll: ScrollHandle::new(), preview_scroll: ScrollHandle::new(), tab_scroll: ScrollHandle::new(),
            notice:self.lib.profiles.error.then(||"저장된 저자 정보를 읽을 수 없습니다. 저장 경로를 확인하세요.".into()),
            report:None,shown:6,busy:false,task:Arc::new(AtomicBool::new(false)),restore:false,hide:false,
        };
        editor.fit_biography(None, cx);
        editor.fill(w,cx);
        self.portraits.editor=Some(editor);
        self.pop(Menu::AuthorEdit(id),w,cx);
        let edit = self.portraits.editor.as_ref().unwrap();
        match tab {
            Tab::Edit => edit.inputs[0].focus_handle(cx).focus(w, cx),
            Tab::Find | Tab::Pictures => edit.query.focus_handle(cx).focus(w, cx),
            Tab::Upload => cx.on_next_frame(w, |s, w, cx| {
                if matches!(s.menu, Menu::AuthorEdit(_)) { s.focus_popup_option("author-pick", w, cx); }
            }),
        }
    }

    pub(super) fn author_tab(&mut self, tab: Tab, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.portraits.editor.as_mut() else { return; };
        if edit.busy || edit.pending_profile.is_some() { return; }
        if edit.tab != tab {
            edit.reset_results();
            edit.tab = tab;
            if tab == Tab::Edit { edit.fit_biography(None, cx); }
            edit.source = if tab == Tab::Pictures { edit.photo_provider } else { edit.profile_provider };
        }
        edit.initial_focus = false;
        self.focus_popup_option("author-tab", w, cx);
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
        edit.searching = true;
        if next.is_none() {
            if edit.google() && let Some(old) = edit.report.take() && old.query != query {
                edit.photo_history.push_back(old);
                if edit.photo_history.len() > 8 { edit.photo_history.pop_front(); }
            }
            if photos {
                edit.photo_edit = None;
                edit.photo_source = None;
            }
            edit.selected = None;
            edit.scroll = ScrollHandle::new();
            edit.preview_scroll = ScrollHandle::new();
            edit.report=None;
            edit.shown = if photos { 24 } else { 80 };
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
                edit.searching=false;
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
        if edit.busy {return;}
        let original = report.originals.get(&p.photo_url).cloned();
        edit.selected = Some(slot);
        edit.preview_scroll = ScrollHandle::new();
        if edit.tab==Tab::Pictures {
            self.focus_popup_option("close", w, cx);
            if self.automated {
                #[cfg(feature = "visual-checks")]
                self.sample_author_picture(p, slot, cx);
                return;
            }
            if let Some(original) = original {
                self.read_portrait(Some(p),move ||crate::work::image_bytes(&original),cx);
            } else {self.download_portrait(p,cx);}
        } else {
            edit.notice = None;
            cx.notify();
        }
    }

    pub(super) fn edit_selected_profile(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.portraits.editor.as_mut() else { return; };
        if edit.busy { return; }
        let Some(next) = edit.selection(cx).cloned() else { return; };
        edit.draft = next;
        edit.editing_result = true;
        edit.fill(w, cx);
        self.author_tab(Tab::Edit, w, cx);
        let edit = self.portraits.editor.as_mut().unwrap();
        edit.initial_focus = true;
        edit.inputs[0].focus_handle(cx).focus(w, cx);
    }

    pub(super) fn resolve_candidate(&mut self, keep: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.portraits.editor.as_mut() else { return; };
        let Some(mut p) = edit.pending_profile.take() else { return; };
        if keep {
            p.photo.clone_from(&edit.original.photo);
            p.photo_url.clone_from(&edit.original.photo_url);
            p.image_source_url.clone_from(&edit.original.image_source_url);
            p.image_artist.clone_from(&edit.original.image_artist);
            p.image_license.clone_from(&edit.original.image_license);
        }
        self.persist_author(Update::Manual(Some(p)), w, cx);
    }

    pub(super) fn author_save(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.portraits.editor.as_mut() else { return; };
        if edit.busy || edit.pending_profile.is_some() || self.saving_catalog || self.lib.profiles.error { return; }
        edit.photo_data = None;
        let change = if edit.hide { Update::Manual(None) } else if edit.restore { Update::Restore } else {
            let next = match edit.tab {
                Tab::Edit => match edit.edited(cx) {
                    Ok(profile) => profile,
                    Err(error) => { edit.notice = Some(error.to_string()); cx.notify(); return; }
                },
                Tab::Find => {
                    let Some(p) = edit.selection(cx).cloned() else { return; };
                    p
                }
                Tab::Upload | Tab::Pictures => {
                    let Some(p) = edit.profile_with_photo() else { return; };
                    p
                }
            };
            let replace = edit.tab == Tab::Find || (edit.tab == Tab::Edit && edit.editing_result);
            if replace && (!edit.original.photo.is_empty() || !edit.original.photo_url.is_empty()) {
                edit.pending_profile = Some(next);
                self.focus.focus(w, cx);
                cx.on_next_frame(w, |s, w, cx| {
                    if matches!(s.menu, Menu::AuthorEdit(_)) { s.focus_popup_option("author-keep-photo", w, cx); }
                });
                cx.notify();
                return;
            }
            Update::Manual(Some(next))
        };
        self.persist_author(change, w, cx);
    }

    fn persist_author(&mut self,mut change:Update,w:&mut Window,cx:&mut Context<Self>) {
        let Some(edit)=self.portraits.editor.as_mut() else {return;};
        if self.saving_catalog || self.pending || self.lib.profiles.error || edit.busy {return;}
        let k=edit.key.clone();
        let revision=edit.revision;
        let fetch = matches!(&change, Update::Manual(Some(p)) if p.photo_url != edit.original.photo_url);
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
                let fetched=search::photo(&record.photo_url).and_then(|data|photo::normalized(&data));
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
                        s.lib.profiles.apply(key,change,revision+1);
                        s.menu=Menu::None;
                        s.portraits.editor=None;
                        s.restore_control(true,w,cx);
                        if missing { s.message("저자 정보는 저장했지만 사진을 가져올 수 없습니다.", cx); }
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
            files:true,directories:false,multiple:false,prompt:Some(crate::interface::tr("사진 파일 선택").into()),
        });
        cx.spawn_in(w,async move |view,cx|{
            if let Ok(Ok(Some(paths)))=paths.await && !token.load(Ordering::Relaxed) {
                let _=view.update(cx,|s,cx|s.author_drop(&paths,cx));
            }
        }).detach();
    }

    pub fn author_drop(&mut self,paths:&[PathBuf],cx:&mut Context<Self>) {
        if !self.portraits.editor.as_ref().is_some_and(Editor::accepts_drop) {return;}
        if paths.len()!=1 {
            if let Some(e)=self.portraits.editor.as_mut() {e.notice=Some(photo::FILE_HINT.into());}
            cx.notify();
            return;
        }
        let path=paths[0].clone();
        self.load_portrait(None, false, move || photo::Edit::from_file(&path), cx);
    }

    pub(super) fn receive_portrait(&mut self,input:crate::work::ImageInput,cx:&mut Context<Self>) {
        use crate::work::{self,ImageInput};
        if !self.portraits.editor.as_ref().is_some_and(Editor::accepts_drop) {return;}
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
                            if let Some(edit)=self.portraits.editor.as_mut() {edit.notice=Some(photo::FILE_HINT.into());}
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


    pub(super) fn edit_current_portrait(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.portraits.editor.as_ref() else { return; };
        let profile = edit.original.clone();
        if !profile.photo.is_empty() {
            let id = profile.photo.clone();
            self.load_portrait(Some(profile), true, move || photo::Edit::new(&store::photo(&profile::root(), &id)?), cx);
        } else if !profile.photo_url.is_empty() && !self.automated {
            let url = profile.photo_url.clone();
            self.load_portrait(Some(profile), true, move || photo::Edit::new(&search::photo(&url)?), cx);
        }
    }

    pub(super) fn read_portrait(&mut self, origin: Option<Profile>, load: impl FnOnce() -> Result<Vec<u8>> + Send + 'static,
        cx: &mut Context<Self>) {
        self.load_portrait(origin, false, move || photo::Edit::new(&load()?), cx);
    }

    pub(super) fn adjust_portrait(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.portraits.editor.as_mut() else { return; };
        if edit.busy || self.saving_catalog { return; }
        let Some(photo) = &edit.photo_edit else { return; };
        let asset = photo.asset.clone();
        let origin = edit.photo_source.clone();
        let file_name = photo.file_name.clone();
        self.edit_picture(asset, true, w, cx, move |s, result, _, cx| {
            s.load_portrait(origin, false, move || {
                let mut photo = photo::Edit::edited(result)?;
                photo.file_name = file_name;
                Ok(photo)
            }, cx);
        });
    }

    fn load_portrait(&mut self, origin: Option<Profile>, open_editor: bool,
        load: impl FnOnce() -> Result<photo::Edit> + Send + 'static, cx: &mut Context<Self>) {
        let Some(edit) = self.portraits.editor.as_mut() else { return; };
        if edit.busy || !matches!(edit.tab, Tab::Upload | Tab::Pictures) { return; }
        let token = edit.start();
        let task = cx.background_spawn(async move { load() });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |s, cx| {
                let Some(edit) = s.portraits.editor.as_mut().filter(|edit| Arc::ptr_eq(&token, &edit.task)) else { return; };
                edit.busy = false;
                match result {
                    Err(error) if error.to_string() == photo::FILE_HINT => edit.notice = Some(photo::FILE_HINT.into()),
                    Err(error) => edit.notice = Some(crate::interface::translated!("사진을 열지 못했습니다 · {}",
                        crate::interface::tr(&error.to_string()))),
                    Ok(photo) => {
                        edit.animate_upload = edit.tab == Tab::Upload && !photo.modified && !open_editor;
                        edit.previous_photo = edit.photo_edit.take().map(|p| p.image);
                        edit.photo_edit = Some(photo);
                        edit.photo_source = origin;
                        edit.open_editor = open_editor;
                        edit.preview_scroll = ScrollHandle::new();
                    }
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }
}

