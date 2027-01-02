//! The preferences dialog has one draft shared by eight pages. A save
//! acknowledges only the submitted snapshot, never edits made afterwards.
use super::*;
use crate::work::sound;
use crate::custom_media::{self, Kind};
use anyhow::Result;

mod values;
mod view;
mod question;
use question::Question;
mod form;
mod credentials;
use credentials::Secret;
pub(crate) use credentials::StoredCredentials;
mod processing;
mod general;
mod media;
pub(crate) use processing::Slider;
mod keys;
mod choices;
mod library;
mod language;
mod viewers;
mod associations;
mod notices;
mod privacy;
mod services;
mod speech;
#[cfg(feature="visual-checks")]
mod probe;
pub(crate) use values::Values;

pub(crate) const PAGES:[(&str,&str);8]=[
    ("Settings2","일반"),("Archive","파일 처리"),("LibraryBig","라이브러리"),("BookOpen","뷰어 및 파일 연결"),
    ("Search","메타데이터 검색 및 API"),("Headphones","음성 읽기"),("ShieldCheck","개인정보"),("FileText","라이선스"),
];
const API:[&str;6]=["자주 사용하는 검색 API","검색 API 설정","AI 표지 제목 검색","태그 표준화 규칙","검색 결과 및 태그 제외","검색 캐쉬"];

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
enum Focus {
    #[default]
    Pages,
    Sections,
    Dialog,
    Dismiss,
    Panel,
    Body(usize),
    FolderClose,
    FolderInput(usize),
    Apply,
    Close,
}

#[derive(Clone,Copy,PartialEq,Eq)]
enum List {
    Language,
    Font,
    Scale,
    Motion,
    Sound,
    Loading,
    Format,
    Compression,
    Search(services::Choice),
}

#[derive(Clone,Copy,PartialEq,Eq)]
enum PrefAction {
    Credential(Secret),Reveal(Secret),Erase(Secret),
    Upload(Kind), Random(Kind), Source(usize),
    Show(List),ComicSound,Play,Data,Native,Library,Folder(library::Action),ViewerPath(usize),Viewer(usize),ClearViewer(usize),Association(associations::Action),Service(services::Action),Speech(speech::Action),
    Errors,Usage,AuthorLookup,Notice(usize),Backup,Webp,Flatten,Pass,Acceleration,Log,Detail,Threads,Quality,
}

#[derive(Default)]
pub(crate) struct Panel {
    page:usize,
    section:usize,
    opened:bool,
    loading:bool,
    waiting_archive:bool,
    saving:bool,
    ready:bool,
    confirm_reset:Option<bool>,
    question:Option<Question>,
    restart_due: bool,
    restart_choice: Option<bool>,
    pub(crate) clearing_search_cache: bool,
    clearing_duplicate_cache: bool,
    maintenance_error: Option<String>,
    choosing_viewer:bool,
    viewer_fields:Option<[Entity<TextInput>;launch::viewer::TYPES.len()]>,
    opening_folder:Option<PrefAction>,
    associations:associations::State,
    folders:Option<library::State>,
    first_library:bool,
    author_lookup_available:bool,
    search:Option<services::State>,
    speech:speech::State,
    secrets:credentials::Fields,
    revision:u64,
    returning:bool,
    data:PathBuf,
    fonts:Vec<String>,
    preview_language:bool,
    selected:Option<(List,usize)>,
    typeahead:Option<(std::time::Instant,String)>,
    previous_focus:Option<FocusHandle>,
    expanded:Vec<usize>,
    focus:Focus,
    keyboard_nav:bool,
    navigation:ScrollHandle,
    nav_measure:Option<view::NavigationWidth>,
    subnavigation:ScrollHandle,
    scroll:ScrollHandle,
    form:form::Layout,
    choices: ScrollHandle,
    popup: std::cell::RefCell<Option<choices::Popup>>,
    media: media::Draft,
    session_media: Option<std::sync::Arc<tempfile::TempDir>>,
    last_chime: std::cell::Cell<Option<usize>>,
    preview:Option<sound::Preview>,
    saved:Values,
    draft:Values,
    error:Option<String>,
    status:Option<String>,
}

impl Panel {
    fn maintenance_busy(&self) -> bool {
        self.clearing_duplicate_cache || self.clearing_search_cache || crate::narration::installer::busy()
    }

    fn dirty(&self)->bool {
        self.draft!=self.saved || self.folders.as_ref().is_some_and(library::State::dirty)
            || self.search.as_ref().is_some_and(services::State::dirty) || self.speech.dirty()
    }
    fn interactive(&self)->bool {
        self.ready && self.question.is_none() && self.restart_choice.is_none() && !self.saving && self.media.busy.is_none() && !self.choosing_viewer && !self.loading
            && !self.search.as_ref().is_some_and(services::State::active) && self.speech.confirm.is_none() && !self.speech.choosing
            && !self.associations.busy() && !self.folders.as_ref().is_some_and(library::State::busy)
    }
    fn can_apply(&self)->bool {
        self.interactive() && (!self.guiding_library() || self.has_folders()) && self.dirty() && self.secrets.valid()
    }
    fn set_page(&mut self, n: usize, w: &Window, cx: &mut App) {
        if let Some(state)=&mut self.folders {state.finish_edit(cx);}
        let changed = self.page != n % PAGES.len();
        let reveal = changed || self.focus != Focus::Pages || (self.page == 4 && self.section != 0);
        if changed { self.expanded.clear(); }
        self.page = n % PAGES.len();
        self.focus = Focus::Pages;
        if reveal { self.reveal_page(w, cx); }
        if self.page == 4 {
            self.section = 0;
            crate::style::scroll::reveal_item(&self.subnavigation, 0, w, cx);
        }
        // Selecting the API tab always returns to its first section. Other
        // selected tabs and sections retain their current scroll position.
        self.finish_navigation(changed || self.page == 4);
    }
    fn set_section(&mut self, n: usize, compact: bool, w: &Window, cx: &mut App) {
        let changed = self.section != n % API.len();
        let reveal = changed || self.focus != Focus::Sections;
        self.section=n%API.len();
        self.focus=Focus::Sections;
        if reveal { self.reveal_navigation(compact, changed, w, cx); }
        self.finish_navigation(changed);
    }
    fn finish_navigation(&mut self, reset: bool) {
        self.selected=None;
        self.popup.get_mut().take();
        self.preview=None;
        if reset {
            self.scroll = ScrollHandle::new();
            self.form = form::Layout::default();
        }
    }
    fn actions(&self)->Vec<PrefAction>{
        use PrefAction::*;
        match self.page {
            0=>{
                let mut all=vec![Show(List::Language),Show(List::Font),Show(List::Scale),Show(List::Motion),ComicSound,Play];
                if self.draft.archive.play_sound {
                    all.extend([Upload(Kind::Sound), Show(List::Sound), Random(Kind::Sound)]);
                }
                all.extend(media::sources(Kind::Sound).map(Source));
                all.extend([Upload(Kind::Image), Show(List::Loading), Random(Kind::Image)]);
                all.extend(media::sources(Kind::Image).map(Source));
                all.push(Data);
                all
            }
            1=>{
                let mut all=vec![Show(List::Format),Backup,Flatten,Pass,Quality,Show(List::Compression),Webp,Threads,Acceleration,Log];
                if self.draft.archive.logging {all.push(Detail);}
                all
            }
            2 if self.guiding_library() && self.folders.is_some()=>{
                let mut actions=vec![Folder(library::Action::Add)];
                if self.has_folders() { actions.push(Folder(library::Action::Browse)); }
                actions
            }
            2 if self.folders.is_some()=>{
                use library::Action::*;
                if self.maintenance_busy() {return vec![Folder(Add), Folder(Browse)];}
                [Add,Browse,Refresh,Clear].into_iter().map(Folder).collect()
            }
            2=>vec![Library],
            3=>self.viewer_actions().chain(self.associations.actions().map(Association)).collect(),
            4 if self.section == 5 && self.maintenance_busy() => Vec::new(),
            4=>self.search.as_ref().map(|s|s.actions(self.section)).unwrap_or_default(),
            5=>self.speech.actions(self.clearing_search_cache || self.clearing_duplicate_cache),
            6 if self.author_lookup_available=>vec![Errors,Usage,AuthorLookup],
            6=>vec![Errors,Usage],
            _=>(0..notices::all().len()).map(Notice).collect(),
        }
    }
    fn fonts_for_panel(&mut self,cx:&App) {
        self.fonts=interface::fonts(cx).to_vec();
        let name=&self.draft.font_family;
        if !self.fonts.iter().any(|n|n.eq_ignore_ascii_case(name)){self.fonts.push(name.clone());}
    }

    fn titles(&self,list:List)->Vec<&str>{
        match list {
            List::Search(choice)=>self.search.as_ref().map(|s|choice.values(s)).unwrap_or_default(),
            List::Font=>self.fonts.iter().map(String::as_str).collect(),
            List::Language=>interface::LANGUAGES.iter().map(|v|v.1).collect(),
            List::Scale=>vec!["80%","85%","90%","95%","100%","105%","110%","115%","120%","125%","130%","135%","140%","145%","150%","155%"],
            List::Motion=>vec!["시스템 설정 따르기","애니메이션 켜기","동작 줄이기"],
            List::Sound=>sound::SOUNDS.iter().map(|v|v.0)
                .chain(self.draft.completion_sounds.items.iter().map(|item| item.name.as_str())).collect(),
            List::Loading=>std::iter::once(interface::tr("레인보우캣"))
                .chain(self.draft.loading_images.items.iter().map(|item| item.name.as_str())).collect(),
            List::Format=>vec!["변경없음","zip","cbz","cbr","7z"],
            List::Compression=>vec!["자동 (추천)","빠름","최대 압축"],
        }
    }
    fn index(&self,list:List)->usize {
        let a=&self.draft.archive;
        match list {
            List::Search(choice)=>self.search.as_ref().map(|s|choice.index(s)),
            List::Font=>self.fonts.iter().position(|s|s.eq_ignore_ascii_case(&self.draft.font_family)),
            List::Language=>Some(interface::language(&self.draft.language)),
            List::Scale=>Some(((self.draft.font_scale.clamp(80,155)-80)/5) as usize),
            List::Motion=>general::MODES.iter().position(|&mode|mode==self.draft.motion()),
            List::Sound=>self.draft.completion_sounds.index().map(|i| i + sound::SOUNDS.len())
                .or_else(|| sound::SOUNDS.iter().position(|v|v.0==a.sound)),
            List::Loading=>self.draft.loading_images.index().map(|i| i + 1),
            List::Format=>work::renamer::FORMATS.iter().position(|&v|v==a.format),
            List::Compression=>work::renamer::MODES.iter().position(|&v|v==a.compression),
        }.unwrap_or_default()
    }
    fn select(&mut self,list:List,index:usize){
        let a=&mut self.draft.archive;
        match list {
            List::Search(choice)=>if let Some(s)=&mut self.search {
                if choice==services::Choice::Media && choice.index(s)!=index {
                    self.form.terms=Default::default();
                }
                choice.select(s,index);
            },
            List::Font=>self.draft.font_family=self.fonts[index].clone(),
            List::Language=>{
                self.draft.language=interface::LANGUAGES[index].0.to_owned();
                self.preview_language=true;
            }
            List::Scale=>self.draft.font_scale=80+index as u16*5,
            List::Motion=>self.draft.choose_motion(general::MODES[index]),
            List::Sound=>{
                let sounds = &mut self.draft.completion_sounds;
                if let Some((name, _)) = sound::SOUNDS.get(index) {
                    a.sound = (*name).into();
                    sounds.selected = None;
                } else {
                    sounds.selected = Some(sounds.items[index - sound::SOUNDS.len()].id.clone());
                }
            }
            List::Loading=>self.draft.loading_images.selected = index.checked_sub(1)
                .map(|i| self.draft.loading_images.items[i].id.clone()),
            List::Format=>a.format=work::renamer::FORMATS[index].to_owned(),
            List::Compression=>a.compression=work::renamer::MODES[index].to_owned(),
        }
        self.selected=None;
    }
    fn changed(&mut self){
        self.status=None;
    }

}

impl Desk {
    pub(crate) fn pass_skipped(&self)->bool {self.prefs.saved.pass_skip_meta}
    pub(crate) fn preference_writing(&self)->bool {self.prefs.saving}

    pub(crate) fn maintenance_notice(&mut self, revision: u64, message: String, cx: &mut Context<Self>) {
        if self.prefs.opened && self.prefs.revision == revision {
            self.prefs.maintenance_error = Some(message);
            cx.notify();
        } else {
            self.message(message, cx);
        }
    }

    #[cfg(feature="visual-checks")]
    pub(crate) fn preference_layout_pending(&self)->bool {
        self.prefs.opened && self.prefs.search.as_ref().is_some_and(|state|state.reveal.is_some())
    }

    pub(crate) fn preference_waiting(&self)->bool {
        let p = &self.prefs;
        // The panel requests the first model check during render. A probe can
        // run one frame earlier, before the background worker is registered.
        p.saving || p.clearing_duplicate_cache || p.opened && (p.restart_due || p.media.busy.is_some() || p.loading || p.associations.busy() || p.ready && p.page == 5 && p.speech.checking())
    }

    pub(crate) fn restore_preferences(&mut self, cx: &mut Context<Self>){
        if self.prefs.opened || self.prefs.saving {return;}
        let mut current=self.lib.snapshot.as_ref().and_then(|s|s.display.browse.panel_options.as_ref())
            .or(self.workspace.native_preferences.as_ref()).cloned().unwrap_or_default();
        if let Some(snap)=&self.lib.snapshot {current.motion_preference=snap.display.motion;}
        if self.lib.shared.is_none() {
            if let Some(local)=&self.workspace.native_preferences {current.motion_preference=local.motion_preference;}
            // An imported snapshot cannot select the renderer for this installation.
            current.hardware_acceleration=self.workspace.native_preferences.as_ref()
                .is_none_or(|v|v.hardware_acceleration);
            // An imported snapshot does not own this profile's managed files.
            current.loading_images = self.workspace.native_preferences.as_ref()
                .map(|v| v.loading_images.clone()).unwrap_or_default();
            current.completion_sounds = self.workspace.native_preferences.as_ref()
                .map(|v| v.completion_sounds.clone()).unwrap_or_default();
            // An imported snapshot cannot nominate programs to execute.
            current.viewer_paths=self.workspace.native_preferences.as_ref()
                .map(|v|v.viewer_paths.clone()).unwrap_or_default();
        }
        if self.lib.shared.is_some() || self.workspace.use_folders{telemetry::restore(&current);}
        self.workspace.bind_motion(&mut current);
        self.prefs.data = self.lib.shared.as_ref().map(|link| link.data_folder().to_owned()).unwrap_or_else(profile::root);
        if self.lib.shared.is_some() { self.prefs.session_media = None; }
        custom_media::loading::configure(&current.loading_images, self.prefs.media_root(), cx);
        self.prefs.saved=current.clone();
        self.prefs.draft=current;
        if self.lib.snapshot.is_none(){self.apply_archive_preferences(&self.prefs.saved.archive.clone());}
    }

    pub(crate) fn show_speech_preferences(&mut self,keyboard:bool,w:&mut Window,cx:&mut Context<Self>){
        const SPEECH:usize=5;
        tray::reveal(w,cx,self.automated);
        if self.exit.active() || self.splash.is_some() || self.service_overlay_visible()
            || self.work_busy() || self.saving_catalog || self.pending {return;}
        match self.menu {
            Menu::None=>self.open_preference_page(SPEECH,w,cx),
            Menu::Preferences=>{
                // Preserve the open draft and leave any nested confirmation in front.
                let p=&mut self.prefs;
                if p.page==SPEECH || !p.interactive() || p.confirm_reset.is_some() || p.guiding_library() || p.folder_inputs().is_some()
                    || p.secrets.composing(cx) || p.folders.as_ref().is_some_and(|s|s.composing(cx))
                    || p.search.as_ref().is_some_and(|s|s.composing(cx)) {return;}
                self.focus.focus(w,cx);
                p.set_page(SPEECH, w, cx);
            }
            _=>return,
        }
        if self.menu==Menu::Preferences {
            self.prefs.keyboard_nav=keyboard;
            cx.notify();
        }
    }

    pub(crate) fn open_preference_page(&mut self, page: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.pop(Menu::Preferences, w, cx);
        if self.menu == Menu::Preferences { self.prefs.set_page(page, w, cx); }
    }

    pub(crate) fn begin_preferences(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if self.prefs.saving {return;}
        if !self.prefs.opened{telemetry::menu("settings");}
        let revision=self.prefs.revision.wrapping_add(1);
        let next=Panel{opened:true,revision,previous_focus:w.focused(cx),focus:Focus::Dialog,
            clearing_search_cache: self.prefs.clearing_search_cache,
            clearing_duplicate_cache: self.prefs.clearing_duplicate_cache,
            keyboard_nav:w.last_input_was_keyboard(),saved:self.prefs.saved.clone(),draft:self.prefs.saved.clone(),
            author_lookup_available:self.can_automate_authors(),data:self.prefs.data.clone(),
            session_media:self.prefs.session_media.clone(),last_chime:self.prefs.last_chime.clone(),..Default::default()};
        #[cfg(feature="visual-checks")]
        let next={
            let mut panel=next;
            if self.automated {panel.associations.previous(&mut self.prefs.associations);}
            panel
        };
        self.prefs=next;
        self.menu=Menu::Preferences;
        self.focus.focus(w,cx);
        self.read_preferences(cx);
    }

    fn read_preferences(&mut self,cx:&mut Context<Self>){
        if self.prefs.saving || self.prefs.associations.busy() || self.prefs.folders.as_ref().is_some_and(library::State::busy) {return;}
        let waiting=self.archive_preferences_pending();
        let p=&mut self.prefs;
        p.revision=p.revision.wrapping_add(1);
        p.waiting_archive=waiting;
        p.media=Default::default();
        p.preview=None;
        p.question=None;
        p.opening_folder=None;
        p.preview_language=false;
        if waiting {
            p.ready=false;
            p.loading=true;
            return;
        }
        p.error=None;
        p.status=None;
        p.selected=None;
        p.folders=None;
        p.search=None;
        p.speech=Default::default();
        p.secrets=Default::default();
        let Some(link)=self.lib.shared.clone() else {
            p.ready=true;
            p.draft=p.saved.clone();
            p.loading=false;
            p.fonts_for_panel(cx);
            return;
        };
        p.loading=true;
        p.ready=false;
        let revision=p.revision;
        let task=cx.background_spawn(async move{link.preferences()});
        cx.spawn(async move|s,cx|{
            let result=task.await;
            let _=s.update(cx,|s,cx|{
                let p=&mut s.prefs;
                if p.revision!=revision || !p.opened {return;}
                p.loading=false;
                match result {
                    Ok((page,data,folders))=>{
                        let mut config=page.general;
                        p.search=Some(services::State::new(page.search,cx));
                        p.speech.editor=Some(crate::shared::voice::Draft::new(page.voice));
                        p.secrets=credentials::Fields::new(page.credentials, cx);
                        s.workspace.bind_motion(&mut config);
                        let motion=config.motion();
                        p.folders=Some(library::State::new(folders,cx));
                        telemetry::restore(&config);
                        p.saved=config.clone();
                        p.draft=config;
                        p.data=data;
                        custom_media::loading::configure(&p.saved.loading_images, &p.data, cx);
                        p.fonts_for_panel(cx);
                        p.ready=true;
                        s.publish_motion(motion,cx);
                    }
                    Err(_)=>p.error=Some("기존 설정을 읽지 못했습니다. 저장 폴더와 권한을 확인하세요.".into()),
                }
                cx.notify();
            });
        }).detach();
    }

    pub(crate) fn preference_tick(&mut self,w:&mut Window,cx:&mut Context<Self>){
        let p=&self.prefs;
        let lang=if p.opened && p.preview_language {&p.draft.language}else{&p.saved.language};
        let previous = interface::current();
        interface::sync(lang,&p.saved.font_family,p.saved.font_scale,cx);
        if previous != interface::current() {
            if self.browser.route == crate::Route::Authors {
                self.browser.update_stats(&self.lib);
            } else if self.browser.translate_groups(&self.lib, previous) {
                self.rebuild_directory();
            } else {
                self.browser.sort_index();
            }
            self.letter_at = None;
            self.notebook.invalidate();
        }
        if !self.prefs.opened {return;}
        self.prefs.sync_choices(w, self.automated);
        self.prefs.measure_navigation(w);
        self.prefs.prepare_credentials(w, cx);
        if let Some(state)=&mut self.prefs.folders {state.animation(self.prefs.page==2,w,cx);}
        self.prefs.prepare_viewer_paths(w,cx);
        self.ensure_associations(cx);
        self.preference_speech_tick(cx);
        if let Some(state)=&mut self.prefs.search && (self.prefs.page==4 || state.bound()) {
            state.prepare(w,cx);
            let catalog=self.prefs.page==4 && self.prefs.section==1;
            state.animate_cards(catalog,self.prefs.focus,w,cx);
            if let Some(section)=state.reveal && !matches!(self.drag,Some(Drag::PreferenceRules(..))) {
                self.reveal_service_layout(section,w,cx);
            }
        }
        if self.prefs.waiting_archive && self.menu==Menu::Preferences && !self.archive_preferences_pending() {
            self.read_preferences(cx);
        }
        if self.prefs.restart_due && self.menu == Menu::Preferences && !self.prefs.returning && self.prefs.interactive() {
            self.prefs.restart_due = false;
            if !self.prefs.dirty() && !self.exit.active() {
                self.focus.focus(w,cx);
                if !self.ask_preference(Question::Restart, w, cx) {
                    self.prefs.restart_choice = Some(false);
                }
            }
        }
        if self.prefs.returning {
            if self.menu==Menu::None && !self.pending && !self.saving_catalog && !self.work_busy() {
                self.prefs.returning=false;
                self.menu=Menu::Preferences;
                self.focus.focus(w,cx);
            }
        }else if self.menu!=Menu::Preferences && !self.prefs.saving {
            self.prefs.opened=false;
            self.prefs.folders=None;
            self.prefs.search=None;
            self.prefs.speech=Default::default();
            self.prefs.secrets=Default::default();
            self.prefs.preview=None;
            self.prefs.media=Default::default();
            self.prefs.draft=self.prefs.saved.clone();
        }
    }

    fn close_preferences(&mut self,w:&mut Window,cx:&mut Context<Self>){
        let p=&mut self.prefs;
        if p.saving || p.question.is_some() || p.associations.busy(){return;}
        p.selected=None;
        p.popup.get_mut().take();
        p.opened=false;
        p.folders=None;
        p.search=None;
        p.speech=Default::default();
        p.secrets=Default::default();
        p.preview=None;
        p.media=Default::default();
        p.draft=p.saved.clone();
        self.menu=Menu::None;
        let previous=p.previous_focus.take();
        self.restore_control(false,w,cx);
        if self.focus.is_focused(w) && let Some(origin)=previous {origin.focus(w,cx);}
        cx.notify();
    }

    fn save_preferences(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if self.prefs.secrets.composing(cx) {return;}
        if let Some(state)=&mut self.prefs.search {state.finish_terms(true,w,cx);}
        if !self.prefs.can_apply() || self.prefs.confirm_reset.is_some() ||
            self.prefs.folders.as_ref().is_some_and(|state|state.composing(cx))
            || self.prefs.search.as_ref().is_some_and(|state|state.composing(cx)) {return;}
        if self.prefs.draft.requires_reset(&self.prefs.saved) && self.task_counts()!=[0;3] {
            self.prefs.confirm_reset=Some(false);
            self.prefs.selected=None;
            cx.notify();
            return;
        }
        self.commit_preferences(w,cx);
    }

    fn commit_preferences(&mut self,w:&mut Window,cx:&mut Context<Self>){
        self.prefs.confirm_reset=None;
        if !self.prefs.can_apply(){return;}
        if self.prefs.draft.requires_reset(&self.prefs.saved) && self.task_editing_busy(){
            self.prefs.error=Some(interface::tr("작업이 끝난 뒤 다시 적용해 주세요.").to_owned());
            cx.notify();
            return;
        }
        let folders=self.prefs.folder_changes(cx);
        if let Some((_,rows))=&folders && (self.lib.shared.is_none() || self.pending || self.work_busy()
            || self.saving_catalog || self.find.index.busy() || (self.automated && !self.safe_registry_fixture(rows.iter().map(|r|&r.path)))) {
            self.prefs.error=Some(interface::tr("진행 중인 작업이 끝난 뒤 다시 시도하세요.").to_owned());
            cx.notify();
            return;
        }
        let services=self.prefs.search.as_ref().zip(self.prefs.speech.editor.as_ref())
            .map(|(s,v)|crate::shared::Services{search:s.draft.clone(),voice:v.clone()});
        self.submit_preferences(self.prefs.draft.clone(),folders,services,w,cx);
    }

    fn submit_preferences(&mut self,submitted:Values,folders:Option<library::Change>,
        services:Option<crate::shared::Services>,w:&mut Window,cx:&mut Context<Self>){
        let p=&mut self.prefs;
        if p.focused_credential(w,cx).is_some() {self.focus.focus(w,cx);}
        telemetry::submit(&submitted);
        p.saving=true;
        p.error=None;
        p.status=None;
        p.selected=None;
        let old=p.saved.clone();
        let starting = p.guiding_library();
        if let Some(link)=self.lib.shared.clone(){
            let task=cx.background_spawn(async move{
                let edit=folders.as_ref().map(|(before,after)|(before.as_slice(),after.as_slice()));
                let output=link.apply_preferences(&old,&submitted,edit,services.as_ref());
                (submitted,output,folders.map(|(_,after)|after),services)
            });
            cx.spawn_in(w,async move|s,cx|{
                let (submitted,result,after,services)=task.await;
                let _=s.update_in(cx,|s,w,cx|{
                    let mut changed=None;
                    let saved=result.map(|(page,scan)|{
                        if let Some(submitted)=services && let Some(state)=&mut s.prefs.search {
                            if submitted.search.invalidates_cache() {crate::providers::clear();}
                            state.acknowledge(&submitted.search,page.search.clone(),w,cx);
                            s.prefs.speech.editor=Some(crate::shared::voice::Draft::new(page.voice));
                            s.prefs.saved_credentials(page.credentials, w, cx);
                            s.adopt_search_preferences(page.search);
                        }
                        if let Some(rows)=after {
                            changed=Some((rows.is_empty(),scan));
                            s.prefs.acknowledge_folders(rows);
                        }
                        page.general
                    });
                    s.preference_result(submitted,saved,w,cx);
                    if let Some((empty,scan))=changed {
                        if starting && !empty {
                            s.close_preferences(w,cx);
                        } else {
                            s.prefs.returning=true;
                            s.menu=Menu::None;
                        }
                        if empty || starting {s.go(Route::Dashboard,w,cx);}
                        if scan.is_empty() {s.replace_catalog(Vec::new(),true,w,cx);}
                        else {
                            s.return_folder(w,cx);
                            s.refresh_registered_folders(scan,None,w,cx);
                        }
                    }
                });
            }).detach();
        }else{
            let result=self.workspace.apply_preferences(&submitted).map(|_|submitted.clone());
            self.preference_result(submitted,result,w,cx);
        }
        cx.notify();
    }

    fn preference_result(&mut self,submitted:Values,result:Result<Values>,w:&mut Window,cx:&mut Context<Self>){
        let p=&mut self.prefs;
        p.saving=false;
        let p_was_open=p.opened;
        let associate=std::mem::take(&mut p.associations.saving) && result.is_ok();
        match result {
            Ok(saved)=>{
                telemetry::saved(&saved);
                let restart=startup::graphics::restart(saved.hardware_acceleration);
                p.restart_due = p_was_open && submitted.hardware_acceleration != p.saved.hardware_acceleration
                    && submitted.hardware_acceleration == saved.hardware_acceleration;
                let reset=submitted.requires_reset(&p.saved) && saved.requires_reset(&p.saved);
                p.draft=Values::reconcile(&saved,&submitted,&p.draft).unwrap_or_else(|_|p.draft.clone());
                let root = p.media_root().to_owned();
                let cleaned = p.media.applied(&root, &p.saved, &submitted, &saved);
                custom_media::loading::configure(&saved.loading_images, &root, cx);
                p.saved=saved.clone();
                if p.opened {p.fonts_for_panel(cx);}
                let mut status=vec![];
                if !cleaned { status.push(interface::tr("설정은 저장했지만 일부 등록 파일을 삭제하지 못했습니다.")); }
                if p.dirty() {status.push(interface::tr("저장 중 편집한 항목은 아직 적용 전입니다."));}
                if restart {status.push(interface::tr("적용했습니다. 하드웨어 가속 변경은 다시 시작한 뒤 반영됩니다."));}
                p.status = (!status.is_empty()).then(|| status.join(" "));
                if reset {
                    self.reset_task_queues(w,cx);
                    self.message("설정 변경으로 작업 목록을 초기화했습니다.", cx);
                }
                self.apply_archive_preferences(&saved.archive);
                self.apply_saved_motion(&saved,cx);
                if let Some(snap)=&mut self.lib.snapshot {
                    snap.display.motion=saved.motion_preference;
                    snap.display.browse.archive_actions=saved.archive.clone();
                    snap.display.browse.panel_options=Some(saved);
                }
            }
            Err(e)=>{
                if let Some(code)=telemetry::Fault::classify(&e,telemetry::Fault::Settings){
                    telemetry::fault(telemetry::Area::Main,code,None);
                }
                p.preview_language=false;
                p.error=Some(format!("{} {}",interface::tr("설정을 저장하지 못했습니다."),interface::tr(&e.to_string())));
            }
        }
        if associate {self.apply_associations(cx);}
        if !p_was_open {
            if let Some(e)=self.prefs.error.take(){self.message(e,cx);}
            self.prefs.draft=self.prefs.saved.clone();
        }
        cx.notify();
    }

    fn listen(&mut self){
        let p=&mut self.prefs;
        p.media.audition = None;
        p.preview=None;
        if !self.automated && p.draft.archive.play_sound {
            p.preview=Some(sound::preview(&p.draft.archive.sound, p.chime(true)).0);
        }
    }

    fn accept_preference_choice(&mut self, list: List, index: usize) {
        let p = &mut self.prefs;
        p.typeahead = None;
        if p.selected.take().is_some_and(|(open, _)| open == list) {
            if p.index(list) != index { self.preference_choose(list, index); }
            else if list == List::Sound { self.listen(); }
        }
    }

    fn preference_choose(&mut self,list:List,n:usize){
        self.prefs.select(list,n);
        self.prefs.changed();
        if list==List::Sound {self.listen();}
    }

    fn preference_action(&mut self,action:PrefAction,delta:i32,w:&mut Window,cx:&mut Context<Self>){
        let p=&mut self.prefs;
        if !p.ready || p.loading || p.question.is_some() || p.confirm_reset.is_some(){return;}
        if let Some(state)=&mut p.search && !matches!(action,PrefAction::Service(services::Action::Edit(_) | services::Action::Remove(..))) {
            state.finish_terms(true,w,cx);
            self.focus.focus(w,cx);
        }
        if !matches!(action, PrefAction::Service(services::Action::Remove(..)))
            && let Some(i)=p.actions().iter().position(|v|*v==action) {
            p.focus=Focus::Body(i);
        }
        let v=&mut p.draft;
        use PrefAction::*;
        match action {
            Upload(kind) => { self.pick_media(kind, w, cx); return; }
            Source(index) => { if !self.automated { cx.open_url(media::SITES[index].url); } return; }
            Random(kind) => {
                if p.saving || kind == Kind::Sound && !v.archive.play_sound { return; }
                let set = v.collection_mut(kind);
                set.random = !set.random;
            }
            Show(List::Sound) if !v.archive.play_sound => return,
            Show(list) => { p.toggle_choices(list, w); return; }
            ComicSound => v.comic_button_sound = !v.comic_button_sound,
            Play=>{v.archive.play_sound= !v.archive.play_sound;p.preview=None;}
            Credential(slot)|Reveal(slot)|Erase(slot)=>{self.credential_action(action,slot,w,cx);return;}
            Speech(command)=>{self.speech_action(command,w,cx);return;}
            Service(command)=>{self.service_action(command,w,cx);return;}
            Association(command)=>{self.association_action(command,w,cx);return;}
            Folder(command)=>{self.library_action(command,w,cx);return;}
            ViewerPath(_)=>return,
            ClearViewer(index)=>{
                self.clear_viewer(index);
                self.focus.focus(w,cx);
                return;
            }
            Viewer(index)=>{
                self.focus.focus(w,cx);
                self.pick_viewer(index,w,cx);
                return;
            }
            Data|Native=>{
                if p.opening_folder.is_some() {return;}
                p.opening_folder=Some(action);
                let requested=if action==Native {profile::root()}else{p.data.clone()};
                let revision=p.revision;
                let simulate=self.automated;
                p.error=None;
                let task=cx.background_spawn(async move{launch::folder(&requested,simulate)});
                cx.spawn(async move|s,cx|{
                    let result=task.await;
                    let _=s.update(cx,|s,cx|{
                        if s.prefs.opened && s.prefs.revision==revision {
                            s.prefs.opening_folder=None;
                            if let Err(error)=result {
                                s.prefs.error=Some(crate::interface::translated!("폴더를 열 수 없습니다. {}", error));
                            }
                            cx.notify();
                        }
                    });
                }).detach();
                return;
            }
            Notice(i)=>{
                if let Some(pos)=p.expanded.iter().position(|&n|n==i) {
                    p.expanded.remove(pos);
                } else {
                    p.expanded.push(i);
                }
                return;
            }
            Library=>{
                if p.saving{return;}
                p.preview=None;
                p.returning=true;
                self.library_setup(w,cx);
                if self.menu==Menu::Preferences {self.prefs.returning=false;}
                return;
            }
            AuthorLookup=>{
                if !p.saving && p.page==6 && p.author_lookup_available && self.can_automate_authors() {
                    self.pop(Menu::AuthorAuto,w,cx);
                    self.prefs.returning=self.menu==Menu::AuthorAuto;
                }
                return;
            }
            Errors=>v.telemetry_error_reports= !v.telemetry_error_reports,
            Usage=>v.telemetry_usage_stats= !v.telemetry_usage_stats,
            Backup=>v.archive.backup= !v.archive.backup,
            Webp=>v.archive.webp= !v.archive.webp,
            Flatten=>v.archive.flatten= !v.archive.flatten,
            Pass=>v.pass_skip_meta= !v.pass_skip_meta,
            Acceleration=>v.hardware_acceleration= !v.hardware_acceleration,
            Log=>v.archive.logging= !v.archive.logging,
            Detail if !v.archive.logging=>return,
            Detail=>v.archive.detailed= !v.archive.detailed,
            Quality|Threads if delta==0=>return,
            Quality=>v.archive.quality=(i32::from(v.archive.quality)+delta).clamp(1,100) as u8,
            Threads=>v.archive.max_threads=(v.archive.max_threads as i32+delta).clamp(1,values::core_limit(values::cores()) as i32) as usize,
        }
        p.changed();
    }
}
