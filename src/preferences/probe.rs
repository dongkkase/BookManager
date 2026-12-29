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
        result["edits"]=json!(p.secrets.editing());
        result["expanded"]=json!(p.expanded.last());
        result["notices"]=json!(p.expanded);
        let visible=if let Focus::Body(i)=p.focus && let Some(b)=p.form.control_bounds(i) {
            let viewport=p.scroll.bounds();
            b.top()>=viewport.top() && b.bottom()<=viewport.bottom()-self.folder_scroll_padding()
        }else{false};
        result["motion"]=json!({"saved":p.saved.motion(),"draft":p.draft.motion(),
            "running":cx.try_global::<settings::Motion>(),"local":p.draft.local_motion.is_some()});
        result["form"]=json!({"focus":format!("{:?}",p.focus),"viewerPath":p.active_viewer_path(w,cx),"selection":p.selected.map(|(_,i)|i),"visible":visible,"limit":Slider::Threads.limit(),"hints":self.apply_notes().len(),
            "dragging":matches!(self.drag,Some(Drag::PreferenceSlider(_) | Drag::PreferenceRules(..)))});
        result["folders"]=self.folder_preference_report();
        result["search"]=self.service_report(cx);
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
            "quality-low"|"threads-low"=>vec![press(position(0.)),release(position(0.))],
            "quality-drag"|"threads-drag"=>vec![press(position(0.1)),moved(position(0.65)),moved(position(1.04)),release(position(1.04))],
            "quality-mid"=>vec![press(position(0.8)),release(position(0.8))],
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

    pub(crate) fn exercise_preferences(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>){
        assert!(self.automated && runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false));
        match op {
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
            "jua"=>self.preference_choose(List::Font,2),
            "normal"=>{self.preference_choose(List::Scale,4);self.preference_choose(List::Font,1);}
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
                let name=["tab","shift-tab","home","end","up","down","enter","space","pageup","pagedown","escape"]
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
            "privacy"|"processing"|"libraries"|"services"|"general"|"licenses"=>{
                self.prefs.set_page(match op{"privacy"=>6,"processing"=>1,"libraries"=>2,"services"=>4,"licenses"=>7,_=>0},cx);
            }
            "data"=>self.preference_action(PrefAction::Data,1,w,cx),
            "platform"=>self.preference_action(PrefAction::Native,1,w,cx),
            "reader"=>{self.prefs.set_page(3,cx);self.ensure_associations(cx);}
            op if op.starts_with("assoc-")=>self.exercise_association(&op[6..],w,cx),
            "viewer-comic"|"viewer-epub"|"viewer-pdf"|"viewer-text"=>{
                let index=launch::viewer::TYPES.iter().position(|&t|t==&op[7..]).unwrap();
                let path=profile::root().parent().unwrap().join(format!("{} Reader.app",launch::viewer::TYPES[index]));
                self.set_viewer(index,launch::viewer::validate(&path));
            }
            "clear-pdf"=>self.preference_action(PrefAction::Viewer(2),-1,w,cx),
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
            "voice"=>self.prefs.set_page(5,cx),
            _ if op.starts_with("tts-")=>self.exercise_speech(&op[4..],w,cx),
            "sound"=>self.preference_action(PrefAction::Play,1,w,cx),
            "sounds"=>self.preference_action(PrefAction::Show(List::Sound),1,w,cx),
            "usage"=>self.preference_action(PrefAction::Usage,1,w,cx),
            "reports"=>self.preference_action(PrefAction::Errors,1,w,cx),
            "notice"=>self.preference_action(PrefAction::Notice(0),1,w,cx),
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
