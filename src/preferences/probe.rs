use super::*;
use serde_json::{json,Value};

impl Desk {
    pub(crate) fn preview_test_language(&mut self, language: &str, scale: u16) {
        assert!(self.automated);
        self.prefs.saved.language = language.to_owned();
        self.prefs.saved.font_scale = scale;
    }

    pub(crate) fn preferences_probe(&self,w:&Window,cx:&App)->Value {
        let p=&self.prefs;
        let a=&p.draft.archive;
        let mut result=json!({"boot":self.startup_stage(),"open":self.menu==Menu::Preferences,"ready":p.ready,"dirty":p.dirty(),"apply":p.can_apply(),"page":p.page,
            "comicSound":p.draft.comic_button_sound,
            "lang":interface::LANGUAGES[interface::current()].0,"langMenu":self.menu==Menu::Language,
            "captions":[interface::tr("적용"),interface::translated!("작업 목록에 {}개를 추가했습니다.",12)],
            "scale":(interface::scale()*100.).round() as usize,"font":p.index(List::Font),"fonts":p.fonts.len(),
            "draftScale":p.draft.font_scale,"draftLang":p.draft.language,"chosen":self.tested_language_cursor(w),"section":p.section,"error":p.error.is_some(),"sound":a.play_sound,"choice":p.index(List::Sound),
            "list":p.selected.is_some(),"reports":p.draft.telemetry_error_reports,"usage":p.draft.telemetry_usage_stats,
            "viewerDraft":launch::viewer::TYPES.map(|t|p.draft.viewer_paths.contains_key(t)),
            "viewerSaved":launch::viewer::TYPES.map(|t|p.saved.viewer_paths.contains_key(t)),
            "associations":p.associations.report(),"scrollY":f32::from(p.scroll.offset().y),
            "scrollMax":f32::from(p.scroll.max_offset().y),"paneHeight":f32::from(p.scroll.bounds().size.height),
            "reset":p.confirm_reset,"counts":self.task_counts(),"pass":p.draft.pass_skip_meta,
            "accel":p.draft.hardware_acceleration,"logging":a.logging,"detail":a.detailed,"webp":a.webp,"backup":a.backup,
            "quality":a.quality,"threads":a.max_threads,"source":self.lib.shared.is_some() &&
                p.data==crate::profile::source().unwrap_or_default(),"licenses":notices::all().len()});
        result["restartChoice"] = json!(p.restart_choice);
        result["restarts"] = json!(self.exit.restart_requests);
        if p.page == 0 && p.opened && p.ready {
            let list = |kind: List| {
                let titles = p.titles(kind);
                let i = p.index(kind);
                json!({"index": i, "count": titles.len(), "name": kind.display(i, titles[i])})
            };
            result["audition"] = json!(p.media.audition.as_ref().map(|a| a.index));
            result["media"] = json!({
                "loading": list(List::Loading), "chime": list(List::Sound),
                "random": [p.draft.loading_images.random, p.draft.completion_sounds.random],
                "invalid": p.media.message.is_some(), "actions": p.actions().len(),
            });
        }
        result["resetNotice"] = json!(self.status.as_deref() == Some("설정 변경으로 작업 목록을 초기화했습니다."));
        if p.page == 1 {
            result["tracks"] = json!(p.form.tracks.each_ref().map(|mark| mark.get().map(|r|
                [f32::from(r.left()), f32::from(r.center().y - self.titlebar), f32::from(r.size.width)])));
        }
        result["edits"]=json!(p.secrets.editing());
        result["savedInputs"] = json!(p.secrets.saved_inputs(cx));
        if let Some(slot) = p.focused_credential(w, cx) {
            let field = p.secrets.test_input(slot).read(cx);
            let [a, b] = field.selection_offsets();
            result["partialSelection"] = json!(a != b && !field.selected_all());
        }
        result["credentialFocused"]=json!(p.focused_credential(w,cx).is_some());
        result["expanded"]=json!(p.expanded.last());
        result["notices"]=json!(p.expanded);
        if p.page==7 && p.expanded.contains(&0) {
            let area=crate::style::Passage::Notice(0);
            result["noticeWord"]=json!(self.passages.matches_selection(area,"MIT"));
            result["noticeFull"]=json!(self.passages.matches_selection(area,notices::all()[0].1.trim()));
        }
        let visible=if let Focus::Body(i)=p.focus && let Some(b)=p.form.control_bounds(i) {
            let viewport=p.scroll.bounds();
            b.top()>=viewport.top() && b.bottom()<=viewport.bottom()-self.folder_scroll_padding()
        }else{false};
        result["motion"]=json!({"saved":p.saved.motion(),"draft":p.draft.motion(),
            "running":cx.try_global::<settings::Motion>(),"local":p.draft.local_motion.is_some()});
        result["form"]=json!({"focus":format!("{:?}",p.focus),"viewerPath":p.active_viewer_path(w,cx),"selection":p.selected.map(|(_,i)|i),"visible":visible,"limit":Slider::Threads.limit(),"hints":self.apply_notes().len(),
            "dragging":matches!(self.drag,Some(Drag::PreferenceSlider(_) | Drag::PreferenceRules(..)))});
        let choices = &p.choices;
        if self.menu == Menu::Preferences && p.page == 0
            && let Some(slot) = p.form.slot(PrefAction::Show(List::Language))
            && let (Some(row), Some(field)) = (p.form.bounds(slot), p.form.choice_bounds(slot)) {
            result["form"]["languageField"] = json!({
                "label": f32::from(row.left()) + 18.,
                "input": f32::from(field.center().x),
                "y": f32::from(field.center().y - self.titlebar),
            });
        }
        result["form"]["choiceY"] = json!(-f32::from(choices.offset().y));
        result["form"]["choiceMax"] = json!(f32::from(choices.max_offset().y));
        result["form"]["choiceHeight"] = json!(f32::from(choices.bounds().size.height));
        if let Some(fields) = &p.viewer_fields {
            result["form"]["selectedPaths"] = json!(fields.each_ref().map(|f| f.read(cx).selected_all()));
            let pdf = fields[2].read(cx);
            let end = pdf.content.encode_utf16().count();
            result["form"]["pdfStart"] = json!(pdf.selection_offsets() == [0, 0]);
            result["form"]["pdfEnd"] = json!(pdf.selection_offsets() == [end, end]);
        }
        result["folders"]=self.folder_preference_report(cx);
        if let Some(fields) = p.folder_inputs() {
            result["folders"]["selectedText"] = json!(fields.each_ref().map(|f| f.read(cx).selected_all()));
        }
        result["search"]=self.service_report(cx);
        result["navY"] = json!(-f32::from(p.navigation.offset().y));
        result["navMax"] = json!(f32::from(p.navigation.max_offset().y));
        if p.page == 4 && let Some(parent) = p.navigation.bounds_for_item(p.page) {
            result["apiTabTop"] = json!(f32::from(parent.top() + p.navigation.offset().y - p.navigation.bounds().top()));
        }
        result["speech"]=self.speech_report();
        result["rendering"]=json!({"cpu":startup::graphics::using_cpu(),
            "restart":startup::graphics::restart(p.saved.hardware_acceleration),
            "unsaved":p.draft.hardware_acceleration!=p.saved.hardware_acceleration});
        result
    }

    fn exercise_processing(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>){
        assert!(self.menu==Menu::Preferences && self.prefs.page==1);
        let slider=if op.starts_with("quality-") {Slider::Quality}else{Slider::Threads};
        let p=&self.prefs;
        let track=p.form.tracks[slider as usize].get().expect("slider");
        let position=|fraction:f32|track.origin+point(track.size.width*fraction,track.size.height*0.5);
        let press=|position|PlatformInput::MouseDown(MouseDownEvent{
            position,button:MouseButton::Left,click_count:1,..Default::default()});
        let release=|position|PlatformInput::MouseUp(MouseUpEvent{
            position,button:MouseButton::Left,click_count:1,..Default::default()});
        let moved=|position|PlatformInput::MouseMove(MouseMoveEvent{
            position,pressed_button:Some(MouseButton::Left),modifiers:Default::default()});
        let events=match op {
            op if op.starts_with("quality-at-") => {
                let (gesture, x) = op[11..].split_once('-').expect("quality gesture");
                let at = point(px(x.parse::<u16>().unwrap() as f32), track.center().y);
                assert!(track.contains(&at) && p.scroll.bounds().contains(&at));
                match gesture {
                    "hover" => vec![PlatformInput::MouseMove(MouseMoveEvent {
                        position: at, pressed_button: None, modifiers: Default::default(),
                    })],
                    "down" => vec![press(at)],
                    "drag" => vec![moved(at)],
                    "up" => vec![release(at)],
                    _ => panic!("unknown quality gesture"),
                }
            }
            "quality-low"|"threads-low"=>vec![press(position(0.)),release(position(0.))],
            "quality-drag"|"threads-drag"=>vec![press(position(0.1)),moved(position(0.65)),moved(position(1.04)),release(position(1.04))],
            "quality-mid"=>vec![press(position(0.8)),release(position(0.8))],
            "quality-hover" | "quality-leave" => vec![PlatformInput::MouseMove(MouseMoveEvent {
                position: if op == "quality-hover" { position(0.5) } else { point(px(1.), px(1.)) },
                pressed_button: None, modifiers: Default::default(),
            })],
            "quality-down" => vec![press(position(0.5))],
            "quality-up" => vec![release(position(0.5))],
            "quality-edge" | "quality-move" | "quality-drop" => {
                let edge = position(50. / 99.) + point(px(6.), px(0.));
                match op {
                    "quality-edge" => vec![press(edge)],
                    "quality-move" => vec![moved(position(61. / 99.))],
                    _ => vec![release(position(61. / 99.))],
                }
            }
            "threads-restore"=>{
                let at=position((p.saved.archive.max_threads-1) as f32/(slider.limit()-1).max(1) as f32);
                vec![press(at),release(at)]
            }
            "quality-focus"|"threads-focus"=>{
                let action=if slider==Slider::Quality {PrefAction::Quality}else{PrefAction::Threads};
                let i=p.actions().iter().position(|&a|a==action).unwrap();
                self.prefs.focus=Focus::Body(i);
                self.prefs.keyboard_nav=true;
                self.scroll_preference(i);
                cx.notify();
                return;
            }
            _=>panic!("unknown processing slider check"),
        };
        w.on_next_frame(move|w,cx|{for e in events {w.dispatch_event(e,cx);}});
        cx.notify();
    }

    fn viewer_pointer(&mut self, op: &str, w: &mut Window, cx: &mut Context<Self>) {
        let p = &self.prefs;
        assert!(self.menu == Menu::Preferences && p.page == 3);
        let (target, gesture) = op.split_once('-').expect("viewer pointer action");
        let field = match target {
            "name" => PrefAction::ViewerPath(0),
            "start" | "end" => PrefAction::ViewerPath(2),
            "find" => PrefAction::Viewer(0),
            "zip" => PrefAction::Association(associations::Action::Toggle("zip")),
            "all" => PrefAction::Association(associations::Action::All),
            _ => panic!("unknown viewer target"),
        };
        let i = p.form.slot(field).expect("viewer field");
        if gesture == "reveal" {
            self.scroll_preference(i);
            cx.notify();
            return;
        }
        let bounds = p.form.control_bounds(i).expect("visible viewer control");
        let position = match target {
            "name" => point(bounds.left() - px(18.), bounds.center().y),
            "start" => point(bounds.left() + px(4.), bounds.center().y),
            "end" => point(bounds.right() - px(4.), bounds.center().y),
            "zip" => bounds.center() + point(px(74.), px(0.)),
            _ => bounds.center(),
        };
        self.preference_pointer(position,gesture,w,cx);
    }

    fn provider_pointer(&mut self, op: &str, w: &mut Window, cx: &mut Context<Self>) {
        let p = &self.prefs;
        assert!(self.menu == Menu::Preferences && p.page == 4 && p.section == 1);
        let (target, gesture) = op.split_once('-').expect("provider pointer action");
        let field = match target {
            "naver" => PrefAction::Service(services::Action::Help(None)),
            "id" => PrefAction::Credential(Secret::Search(4)),
            "eye" => PrefAction::Reveal(Secret::Search(4)),
            "ridi" => PrefAction::Service(services::Action::Switch(crate::providers::Provider::Ridi)),
            _ => panic!("unknown provider target"),
        };
        let i = p.form.slot(field).expect("provider field");
        let bounds = p.form.control_bounds(i).expect("visible provider control");
        let position = if target == "id" { point(bounds.left() - px(18.), bounds.center().y) } else { bounds.center() };
        self.preference_pointer(position,gesture,w,cx);
    }

    fn preference_pointer(&self, position: Point<Pixels>, gesture: &str, w: &mut Window, cx: &mut Context<Self>) {
        let down = PlatformInput::MouseDown(MouseDownEvent {
            position, button: MouseButton::Left, click_count: 1, ..Default::default()
        });
        let up = PlatformInput::MouseUp(MouseUpEvent {
            position, button: MouseButton::Left, click_count: 1, ..Default::default()
        });
        let events = match gesture {
            "hover" | "leave" => vec![PlatformInput::MouseMove(MouseMoveEvent {
                position: if gesture == "hover" { position } else { point(px(1.),px(1.)) },
                pressed_button: None, modifiers: Default::default(),
            })],
            "down" => vec![down],
            "up" => vec![up],
            "click" => vec![down,up],
            _ => panic!("unknown preference pointer gesture"),
        };
        w.on_next_frame(move |w,cx| { for event in events { w.dispatch_event(event,cx); } });
        cx.notify();
    }

    pub(crate) fn exercise_preferences(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>){
        assert!(self.automated && runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false));
        match op {
            op if op.starts_with("hover-") => {
                let (x, y) = op[6..].split_once('-').expect("hover position");
                let position = point(px(x.parse::<u16>().unwrap() as f32), self.titlebar + px(y.parse::<u16>().unwrap() as f32));
                assert!(self.menu == Menu::Preferences && self.prefs.ready && w.viewport_size().width >= position.x
                    && w.viewport_size().height >= position.y);
                self.preference_pointer(position, "hover", w, cx);
            }
            "drag-choices" => {
                assert!(self.menu == Menu::Preferences && self.prefs.selected.is_some());
                let bounds = self.prefs.choices.bounds();
                Self::exercise_thumb_drag(bounds, bounds.right() - px(5.), true, w);
            }
            op if op.starts_with("choicehit-") => {
                let p = &self.prefs;
                assert!(self.menu == Menu::Preferences && p.page == 0 && !p.saving);
                let (gesture, coords) = op[10..].split_once('-').expect("choice gesture");
                let (x, y) = coords.split_once('-').expect("choice position");
                let position = point(px(x.parse::<u16>().unwrap() as f32), self.titlebar + px(y.parse::<u16>().unwrap() as f32));
                assert!(p.scroll.bounds().contains(&position) || p.selected.is_some() && p.choices.bounds().contains(&position));
                self.preference_pointer(position, gesture, w, cx);
            }
            op if op.starts_with("providerhit-")=>self.provider_pointer(&op[12..],w,cx),
            op if op.starts_with("viewhit-")=>self.viewer_pointer(&op[8..],w,cx),
            op if op.starts_with("slide-")=>self.exercise_processing(&op[6..],w,cx),
            "form-wide"=>crate::runcheck::resize_workspace(w, 1440., 960.),
            "form-narrow"=>crate::runcheck::resize_workspace(w, 802., 580.),
            "backtab"=>self.preference_command("tab",true,false,w,cx),
            "shift-left"=>self.preference_command("left",true,false,w,cx),
            op if op.starts_with("folders-")=>self.exercise_folder_preferences(&op["folders-".len()..],w,cx),
            op if op.starts_with("boot-")=>self.exercise_startup(op,w,cx),
            "quick"=>self.open_language(w,cx),
            "rapid"=>{
                assert!(self.menu==Menu::Language);
                self.choose_language(self.tested_language_cursor(w).unwrap(),w,cx);
                assert!(self.prefs.saving);
                self.open_language(w,cx);
                assert!(self.menu==Menu::None);
            }
            "motion"=>self.preference_action(PrefAction::Show(List::Motion),1,w,cx),
            "motion-system"=>self.set_motion(settings::Motion::System,w,cx),
            "motion-full"=>self.set_motion(settings::Motion::Full,w,cx),
            "motion-reduced"=>self.set_motion(settings::Motion::Reduced,w,cx),
            "motion-race"=>{
                self.save_preferences(w,cx);
                assert!(self.prefs.saving);
                self.preference_choose(List::Motion,0);
            }
            "langs"=>self.preference_action(PrefAction::Show(List::Language),1,w,cx),
            "fonts"=>self.preference_action(PrefAction::Show(List::Font),1,w,cx),
            "scales"=>self.preference_action(PrefAction::Show(List::Scale),1,w,cx),
            "english"=>self.preference_choose(List::Language,1),
            "japanese"=>self.preference_choose(List::Language,2),
            "korean"=>self.preference_choose(List::Language,0),
            "jua" | "normal" => {
                let name = if op == "jua" { "Jua" } else {
                    self.preference_choose(List::Scale, 4);
                    "Noto Sans KR"
                };
                let index = self.prefs.fonts.iter().position(|f| f == name).expect("bundled font");
                self.preference_choose(List::Font, index);
            }
            "large"=>self.preference_choose(List::Scale,15),
            "small"=>self.preference_choose(List::Scale,0),
            "snapshot"|"english-saved"|"japanese-saved"|"general-large"|"english-home"=>{},
            _ if self.menu==Menu::Language=>{
                let key=["home","down","up","end","enter","escape","tab","space"].into_iter()
                    .find(|&key|key==op).expect("allowed language menu key");
                let stroke=Keystroke::parse(key).unwrap();
                w.on_next_frame(move|w,cx|{w.dispatch_keystroke(stroke,cx);});
            }
            "open"=>self.pop(Menu::Preferences,w,cx),
            op if op.starts_with("press-")=>{
                let name=["tab","shift-tab","home","end","up","down","left","right","enter","space","pageup","pagedown","escape",
                    "f4","alt-up","alt-down","shift-space","e","n","k","a","b","s","1","5","delete","backspace"]
                    .into_iter().find(|name|*name==&op[6..]).expect("preference key");
                let stroke=Keystroke::parse(name).unwrap();
                w.on_next_frame(move|w,cx|{w.dispatch_keystroke(stroke,cx);});
            }
            "library-shortcut"=>self.open_library_settings(w,cx),
            "read"=>self.read_preferences(cx),
            "cancel"=>self.close_preferences(w,cx),
            "apply"=>self.save_preferences(w,cx),
            "race"=>{
                self.save_preferences(w,cx);
                self.save_preferences(w,cx);
                self.preference_action(PrefAction::Usage,1,w,cx);
            }
            _ if op.starts_with("search-")=>self.exercise_services(&op[7..],w,cx),
            "privacy-hit" => {
                assert!(self.menu == Menu::Preferences && self.prefs.page == 5 && !self.preference_compact());
                let nav = &self.prefs.navigation;
                let position = nav.bounds_for_item(6).expect("privacy page").center() + nav.offset();
                assert!(nav.bounds().contains(&position));
                self.preference_pointer(position, "click", w, cx);
            }
            "privacy" | "processing" | "libraries" | "services" | "general" | "licenses" | "voice" | "reader" => {
                let page = match op {
                    "processing" => 1, "libraries" => 2, "reader" => 3, "services" => 4,
                    "voice" => 5, "privacy" => 6, "licenses" => 7, _ => 0,
                };
                self.click_preference_page(page, w, cx);
                if page == 3 { self.ensure_associations(cx); }
            }
            "data"=>self.preference_action(PrefAction::Data,1,w,cx),
            "platform"=>self.preference_action(PrefAction::Native,1,w,cx),
            op if op.starts_with("assoc-")=>self.exercise_association(&op[6..],w,cx),
            "viewer-comic"|"viewer-epub"|"viewer-pdf"|"viewer-text"=>{
                let index=launch::viewer::TYPES.iter().position(|&t|t==&op[7..]).unwrap();
                let path=profile::root().parent().unwrap().join(format!("{} Reader.app",launch::viewer::TYPES[index]));
                self.set_viewer(index,launch::viewer::validate(&path));
            }
            "clear-pdf"=>self.preference_action(PrefAction::ClearViewer(2),1,w,cx),
            "open-pdf"|"open-comic"|"open-text"|"open-epub"=>{
                assert!(!self.prefs.opened && !self.saving_catalog);
                let name=match op {
                    "open-pdf"=>"Sample - one & two.PDF",
                    "open-comic"=>"Trial 01.CBR",
                    "open-text"=>"Outside.MD",
                    _=>"Sample.epub",
                };
                let mut dir=profile::root().parent().unwrap().to_owned();
                if op!="open-text" {dir.push("books");}
                let file=dir.join(name);
                assert!(self.external_viewer(&file).is_some());
                self.open_file(file,Vec::new(),w,cx);
            }
            _ if op.starts_with("tts-")=>self.exercise_speech(&op[4..],w,cx),
            "loading-images" => self.preference_action(PrefAction::Show(List::Loading), 1, w, cx),
            "shuffle-sounds" => self.preference_action(PrefAction::Random(Kind::Sound), 1, w, cx),
            "shuffle-images" => self.preference_action(PrefAction::Random(Kind::Image), 1, w, cx),
            "upload-image" | "upload-sound" | "upload-invalid" => {
                let (kind, name) = match op {
                    "upload-image" => (Kind::Image, "자유 그림.gif"),
                    "upload-sound" => (Kind::Sound, "알림.wav"),
                    _ => (Kind::Image, "broken.gif"),
                };
                let path = profile::root().parent().unwrap().join(name);
                self.add_media(kind, vec![path], cx);
            }
            "drop-images" | "drop-sounds" => {
                let (kind, files) = if op == "drop-images" {
                    (Kind::Image, ["자유 그림.gif", "표지.png"])
                } else { (Kind::Sound, ["알림.wav", "Default.wav"]) };
                let field = self.prefs.form.slot(PrefAction::Upload(kind)).unwrap();
                let position = self.prefs.form.bounds(field).unwrap().center();
                assert!(self.prefs.scroll.bounds().contains(&position));
                let paths = ExternalPaths(files.into_iter().map(|name| profile::root().parent().unwrap().join(name)).collect());
                w.on_next_frame(move |w, cx| {
                    for event in [
                        FileDropEvent::Entered { position, paths }, FileDropEvent::Pending { position },
                        FileDropEvent::Submit { position }, FileDropEvent::Ended,
                    ] { w.dispatch_event(PlatformInput::FileDrop(event), cx); }
                });
                cx.notify();
            }
            "click-shuffle" => {
                let p = &self.prefs;
                let Focus::Body(i) = p.focus else { panic!("no focused control") };
                assert!(matches!(p.form.at(i), Some(PrefAction::Random(_))));
                let position = p.form.bounds(i).unwrap().center();
                assert!(p.scroll.bounds().contains(&position));
                self.preference_pointer(position, "click", w, cx);
            }
            "preview-previous" | "preview-first" => {
                let p = &self.prefs;
                let (List::Sound, index) = p.selected.unwrap() else { panic!("expected sound choices") };
                let bounds = p.choices.bounds();
                let gutter = if p.choices.max_offset().y > px(0.) { 10. } else { 0. };
                let h = List::Sound.row_height();
                let y = if op == "preview-first" {
                    assert_eq!(index, 0);
                    bounds.top() + px(h * 0.5 + 5.)
                } else {
                    assert_eq!(index + 1, p.titles(List::Sound).len());
                    bounds.bottom() - px(h * 1.5 + 5.)
                };
                self.preference_pointer(point(bounds.right() - px(59. + gutter), y), "click", w, cx);
            }
            "remove-last" => {
                let p = &self.prefs;
                let (list, index) = p.selected.unwrap();
                assert!(list.uploads().is_some_and(|(_, i)| index >= i) && index + 1 == p.titles(list).len());
                let bounds = p.choices.bounds();
                let gutter = if p.choices.max_offset().y > px(0.) { 10. } else { 0. };
                self.preference_pointer(point(bounds.right() - px(23. + gutter),
                    bounds.bottom() - px(list.row_height() / 2. + 6.)), "click", w, cx);
            }
            "sound"=>self.preference_action(PrefAction::Play,1,w,cx),
            "sounds"=>self.preference_action(PrefAction::Show(List::Sound),1,w,cx),
            "usage"=>self.preference_action(PrefAction::Usage,1,w,cx),
            "reports"=>self.preference_action(PrefAction::Errors,1,w,cx),
            "notice"=>self.preference_action(PrefAction::Notice(0),1,w,cx),
            "notice-word"=>{
                assert!(self.prefs.page==7 && self.prefs.expanded.contains(&0));
                let heading=self.prefs.form.bounds(0).expect("license summary");
                let position=point(heading.left()+px(23.),heading.bottom()+px(15.+interface::size(11.)*0.825));
                assert!(self.prefs.scroll.bounds().contains(&position));
                w.on_next_frame(move|w,cx|{
                    w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                        position,button:MouseButton::Left,click_count:2,..Default::default()
                    }),cx);
                    w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                        position,button:MouseButton::Left,click_count:2,..Default::default()
                    }),cx);
                });
            }
            "notice-all"|"notice-copy"=>{
                assert!(self.prefs.page==7 && self.prefs.expanded.contains(&0));
                let name=match (cfg!(target_os="macos"),op=="notice-all") {
                    (true,true)=>"cmd-a",(true,false)=>"cmd-c",(false,true)=>"ctrl-a",(false,false)=>"ctrl-c",
                };
                let key=Keystroke::parse(name).unwrap();
                w.on_next_frame(move|w,cx|{w.dispatch_keystroke(key,cx);});
            }
            "pass"=>self.preference_action(PrefAction::Pass,1,w,cx),
            "accel"=>self.preference_action(PrefAction::Acceleration,1,w,cx),
            "log"=>self.preference_action(PrefAction::Log,1,w,cx),
            "detail"=>self.preference_action(PrefAction::Detail,1,w,cx),
            "webp"=>self.preference_action(PrefAction::Webp,1,w,cx),
            "low"=>self.preference_action(PrefAction::Quality,-200,w,cx),
            "high"=>self.preference_action(PrefAction::Quality,200,w,cx),
            "format"=>self.preference_choose(List::Format,1),
            "quality"=>self.preference_action(PrefAction::Quality,-1,w,cx),
            "scroll"=>self.prefs.scroll.set_offset(point(px(0.),px(-5000.))),
            "back"=>self.prefs.scroll.set_offset(point(px(0.),px(0.))),
            "inspect"=>{},
            "home"|"end"|"up"|"down"|"tab"|"enter"|"space"|"escape"|"left"|"right"|"backspace"|"pageup"|"pagedown"|"e"|"n"=>self.preference_command(op,false,false,w,cx),
            _=>panic!("unknown preference check"),
        }
    }
}
