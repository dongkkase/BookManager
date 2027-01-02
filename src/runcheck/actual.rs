use super::*;
use serde::Deserialize;
use serde_json::json;
use std::io::{self, Write};

#[derive(Deserialize)]
struct Selection {
    pdf: PathBuf,
    epub: PathBuf,
    root: Option<PathBuf>,
    samples: Option<std::collections::HashMap<String, PathBuf>>,
    #[cfg(feature = "visual-checks")]
    #[serde(default)]
    recommendations: Vec<PathBuf>,
    #[serde(default)]
    organize: bool,
}

fn notify(data: serde_json::Value) {
    println!("BM {data}");
    let _ = io::stdout().flush();
}

#[cfg(feature = "visual-checks")]
fn resize_request(stage: &str) -> Option<[f32; 2]> {
    match stage {
        "resize-main-width" => Some([862., 754.]),
        "resize-main-height" => Some([1320., 598.]),
        "resize-main" => Some([862., 598.]),
        _ => None,
    }
}

pub fn start(win: WindowHandle<Desk>, manifest: &str, cx: &mut App) {
    let selected: Selection = serde_json::from_slice(&std::fs::read(manifest).expect("selection")).unwrap();
    let organize = selected.organize && std::env::var_os("BM_NATIVE_PROFILE").is_some();
    let (pdf, epub, root) = win.update(cx, |s, w, cx| {
        let file = |path: &PathBuf| s.lib.lookup(path).expect("book");
        let root = selected.root.as_ref().map(|p| s.lib.directory(p).expect("root"));
        s.browser.view = View::Grid;
        if !s.lib.local {
            s.browser.sort = Sort::Title;
            s.browser.descending = false;
        }
        let result = (file(&selected.pdf), file(&selected.epub), root.unwrap_or(s.lib.roots[0]));
        s.go(Route::Dashboard, w, cx);
        ready("dashboard".to_string(), w, cx, None);
        result
    }).unwrap();
    cx.spawn(async move |cx| {
        loop {
            let operation = cx.background_executor().spawn(async {
                let mut buffer = String::new();
                let _ = io::stdin().read_line(&mut buffer);
                buffer.trim().to_string()
            }).await;
            let end = operation.is_empty() || operation == "quit";
            #[cfg(feature="visual-checks")]
            let end=end || operation=="linked-final" || operation=="closing-exit";
            let _ = win.update(cx, |s, w, cx| {
                #[cfg(feature = "visual-checks")]
                if let Some([width, height]) = resize_request(&operation)
                    && cx.try_global::<crate::placement::Positions>().is_some() {
                    crate::runcheck::resize_workspace(w, width, height);
                    ready(operation, w, cx, None);
                    return;
                }
                match operation.as_str() {
                    "quit" | "" => {
                        reader::close(cx);
                        cx.quit();
                        return;
                    }
                    #[cfg(feature="visual-checks")]
                    "linked-close"|"linked-final" if organize && s.lib.shared.is_some()=>{
                        assert!(super::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false));
                        s.request_exit(w,cx);
                        if end {return;}
                    }
                    "home" => s.go(Route::Dashboard, w, cx),
                    #[cfg(feature = "visual-checks")]
                    "organize-recommendations" if organize && s.automated => {
                        if s.lib.snapshot.is_some() || s.lib.shared.is_some() {
                            assert!(super::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
                        }
                        assert!((1..=8).contains(&selected.recommendations.len()));
                        s.lib.suggestions = selected.recommendations.iter()
                            .map(|path| s.lib.lookup(path).expect("recommendation")).collect();
                        s.suggestion = 0;
                        s.go(Route::Dashboard, w, cx);
                        s.autoplay = false;
                    }
                    "root" => s.open_library_root(root, w, cx),
                    "all" => s.go(Route::All, w, cx),
                    #[cfg(feature="visual-checks")]
                    "fault-viewer"|"fault-viewer-retry"|"fault-main"|"fault-main-retry" if organize && s.lib.shared.is_none()=>{
                        assert!(s.automated && cx.try_global::<crate::placement::Positions>().is_some());
                        let retry=operation.ends_with("-retry");
                        if operation.starts_with("fault-viewer"){reader::exercise_failure(retry,cx);}
                        else if retry{
                            let desk=cx.entity();
                            w.on_next_frame(move|w,cx|{
                                w.dispatch_keystroke(Keystroke::parse("enter").unwrap(),cx);
                                desk.update(cx,|_,cx|ready(operation,w,cx,None));
                            });
                            cx.notify();
                            return;
                        }else{s.recovery.inject=true;}
                    }
                    #[cfg(all(feature="visual-checks",any(target_os="macos",windows)))]
                    "tray-cycle"|"closing-tray" if organize=>{
                        s.exercise_tray(operation=="closing-tray",w,cx,move|w,cx|ready(operation,w,cx,None));
                        return;
                    }
                    #[cfg(feature="visual-checks")]
                    op if organize && (op.starts_with("closing-") || op.starts_with("writer-busy-")) => {
                        let stroke = if let Some(action) = op.strip_prefix("writer-busy-") {
                            s.exercise_writer_progress(action, w, cx)
                        } else { s.exercise_exit(&op["closing-".len()..], w, cx) };
                        if op=="closing-exit"{return;}
                        let desk=cx.entity();
                        w.on_next_frame(move|w,cx|{
                            if let Some(key)=stroke {w.dispatch_keystroke(key,cx);}
                            desk.update(cx,|_,cx|ready(operation,w,cx,None));
                        });
                        cx.notify();
                        return;
                    }
                    #[cfg(feature="visual-checks")]
                    op if organize && (op.starts_with("navigation-") || op.starts_with("appearance-"))=>{
                        let events = if let Some(name) = op.strip_prefix("appearance-") {
                            s.exercise_appearance(name, w, cx)
                        } else { s.navigation_probe(&op["navigation-".len()..],w,cx) };
                        let desk=cx.entity();
                        w.on_next_frame(move|w,cx|{
                            for event in events {w.dispatch_event(event,cx);}
                            desk.update(cx,|_,cx|ready(operation,w,cx,None));
                        });
                        cx.notify();
                        return;
                    }
                    op if organize && (s.lib.snapshot.is_none() || s.lib.shared.is_some()) && op.starts_with("organize-") => {
                        #[cfg(feature="visual-checks")]
                        if op.starts_with("organize-ime-") || op.starts_with("organize-keys-") {
                            let key=if let Some(step)=op.strip_prefix("organize-keys-") {
                                s.exercise_control(step,w,cx)
                            } else {super::input_keys::exercise(&op["organize-ime-".len()..],s,w,cx)};
                            let desk=cx.entity();
                            w.on_next_frame(move |w,cx|{
                                if let Some(k)=key {w.dispatch_keystroke(k,cx);}
                                desk.update(cx,|_,cx|ready(operation,w,cx,None));
                            });
                            cx.notify();
                            return;
                        }
                        #[cfg(feature="visual-checks")]
                        if op.starts_with("organize-gesture-") {
                            if op.starts_with("organize-gesture-org-wheel-") {
                                cx.default_global::<crate::style::scroll::Samples>().0.clear();
                                cx.set_global(if op.ends_with("-reduced") { settings::Motion::Reduced } else { settings::Motion::Full });
                            }
                            let events=s.task_gesture(op,epub,cx);
                            let desk=cx.entity();
                            w.on_next_frame(move |w,cx|{
                                for input in events {w.dispatch_event(input,cx);}
                                desk.update(cx,|_,cx|ready(operation,w,cx,None));
                            });
                            cx.notify();
                            return;
                        }
                        let author=op.strip_prefix("organize-tool-writer-key-").filter(|s|matches!(*s,
                            "p" | "%" |
                            "ctrl-shift-f" | "ctrl-b" | "ctrl-i" | "ctrl-u" | "pageup" | "pagedown" |
                            "ctrl-s"|"cmd-s"|"ctrl-alt-w"|"ctrl-alt-shift-w"|"ctrl-alt-u"|"alt-f10"|"enter"|"space"|"down"|"up"|"tab"|"shift-tab"|"right"|"left"|"home"|"end"|"escape"|"alt-0"|"ctrl-alt-v"|
                            "shift-enter"|"ctrl-shift-x"|"ctrl-alt-x"|"ctrl-z"|"ctrl-alt-t"|"ctrl-alt-r"|"ctrl-alt-down"|"ctrl-alt-right"|"ctrl-alt-backspace"|
                            "ctrl-alt-delete"|"ctrl-alt-m"|"ctrl-alt-p"|"ctrl-alt-shift-h"|"ctrl-alt-shift-delete"|"ctrl-alt-2"|"ctrl-alt-0"|"ctrl-alt-shift-r"|"ctrl-alt-shift-y"|
                            "ctrl-alt-shift-f"|"ctrl-alt-shift-p"|"ctrl-alt-shift-t"|"ctrl-alt-shift-c"|"ctrl-alt-shift-b"|"ctrl-alt-shift-7"|"ctrl-alt-a"|"ctrl-alt-shift-s"|"ctrl-alt-s"|"ctrl-f"|"ctrl-k"|"cmd-k"|"ctrl-enter"));
                        let service = op.strip_prefix("organize-work-service-key-").filter(|s| matches!(*s,
                            "tab" | "shift-tab" | "up" | "down" | "home" | "end" | "enter" | "escape" | "space" | "pageup" | "pagedown"
                            | "f4" | "alt-up" | "alt-down" | "shift-up" | "shift-down" | "shift-space" | "기"));
                        if author.is_some() || service.is_some() || matches!(op, "organize-enter" | "organize-tab" | "organize-backtab" |
                            "organize-key-pageup" | "organize-key-pagedown" |
                            "organize-key-meta-latest"|"organize-key-meta-save"|"organize-key-meta-batch"|"organize-key-meta-down"|"organize-key-meta-up"|"organize-key-meta-select"|"organize-key-meta-cover"|
                            "organize-key-left"|"organize-key-right"|"organize-key-delete"|"organize-key-backspace"|"organize-key-rename"|"organize-key-undo"|"organize-key-f1"|"organize-key-f2"|"organize-key-f3"|"organize-key-escape"|"organize-key-space") {
                            let key = match op { "organize-tab" => "tab", "organize-backtab" => "shift-tab", "organize-key-f1"=>"f1","organize-key-f2"=>"f2","organize-key-f3"=>"f3",
                                "organize-key-meta-latest"=>"d","organize-key-meta-down"=>"down","organize-key-meta-up"=>"up","organize-key-meta-select"=>"c","organize-key-meta-cover"=>"x",
                                "organize-key-meta-save"=>if cfg!(target_os="macos") {"cmd-s"} else {"ctrl-s"},
                                "organize-key-meta-batch"=>if cfg!(target_os="macos") {"cmd-shift-s"} else {"ctrl-shift-s"},
                                "organize-key-delete"=>"delete","organize-key-backspace"=>"backspace",
                                "organize-key-rename"=>"shift-r","organize-key-undo"=>if cfg!(target_os="macos") {"cmd-z"} else {"ctrl-z"},
                                "organize-key-left"=>"left","organize-key-right"=>"right",
                                "organize-key-pageup" => "pageup", "organize-key-pagedown" => "pagedown",
                                "organize-key-escape"=>"escape","organize-key-space"=>"space",_=>"enter" };
                            let desk = cx.entity();
                            let stroke=Keystroke::parse_with_os(author.or(service).unwrap_or(key),if cfg!(target_os="macos") {OperatingSystem::Mac} else {OperatingSystem::Windows}).unwrap();
                            w.on_next_frame(move |w, cx| {
                                w.dispatch_keystroke(stroke, cx);
                                desk.update(cx, |_, cx| ready(operation, w, cx, None));
                            });
                            cx.notify();
                            return;
                        }
                        organize_test(op, s, pdf, epub, w, cx);
                    }
                    "favorites" => s.go(Route::Favorites, w, cx),
                    "collections" => s.go(Route::Collections, w, cx),
                    "wishlist" => s.go(Route::Want, w, cx),
                    "authors" => s.go(Route::Authors, w, cx),
                    "missing" => s.go(Route::Missing, w, cx),
                    "recent-added" => s.go(Route::Added, w, cx),
                    "recent-updated" => s.go(Route::Updated, w, cx),
                    "recent" | "recent-table" | "recent-tile" => {
                        if s.browser.route != Route::Recent { s.go(Route::Recent, w, cx); }
                        let mode = match operation.as_str() {
                            "recent-table" => View::Table,
                            "recent-tile" => View::Tile,
                            _ => View::Grid,
                        };
                        s.set_view(mode, w, cx);
                    }
                    "notes" | "notes-table" | "notes-tile" => {
                        s.go(Route::Notes, w, cx);
                        let mode = match operation.as_str() {
                            "notes-table" => View::Table,
                            "notes-tile" => View::Tile,
                            _ => View::Grid,
                        };
                        s.set_view(mode, w, cx);
                        if !s.browser.entries.is_empty() { s.choose(0, false, false, w, cx); }
                    }
                    key if key.starts_with("note-open-") => {
                        let mut notes = s.lib.notes.iter().enumerate().collect::<Vec<_>>();
                        notes.sort_by_key(|(_, (id, n))| (*id, n.bookmark, n.created_at.clone(), n.text.clone()));
                        if let Some((ix, _)) = key.strip_prefix("note-open-").and_then(|v| v.parse::<usize>().ok())
                            .and_then(|i| notes.get(i)) {
                            s.show_entry(Entry::Note(*ix), w, cx);
                        } else {
                            notify(json!({"stage":"failed", "step":"note"}));
                        }
                        return;
                    }
                    "pdf-folder" | "epub-folder" => {
                        let id = if operation == "pdf-folder" { pdf } else { epub };
                        s.go(Route::Folder(s.lib.books[id].folder), w, cx);
                    }
                    "pdf" | "epub" => {
                        let id = if operation == "pdf" { pdf } else { epub };
                        if let Some(file) = selected.samples.as_ref().and_then(|p| p.get(&operation)) {
                            s.open_file(file.clone(), vec![], w, cx);
                        } else {
                            s.show_entry(Entry::Book(id), w, cx);
                        }
                        return;
                    }
                    #[cfg(feature="visual-checks")]
                    "comic-usage"=>{
                        notify(json!({"stage":"comic-usage","usage":leaf::comic::check_usage()}));
                        return;
                    }
                    "close" => {
                        reader::close(cx);
                        let _ = reader::storage::refresh(&mut s.lib);
                        if s.browser.route == Route::Notes { s.refresh(w, cx); }
                        notify(json!({"stage":"close","active":reader::active()}));
                        return;
                    }
                    "audio-seek" => {
                        s.audio_probe_seek();
                        return;
                    }
                    "audio-close" => {
                        s.stop_audio(w, cx);
                        notify(json!({"stage":"audio-close"}));
                        return;
                    }
                    #[cfg(feature="visual-checks")]
                    "audio-mini"=>{}
                    #[cfg(feature="visual-checks")]
                    "audio-transfer" => s.transfer_audio(w,cx),
                    #[cfg(feature="visual-checks")]
                    "audio-restore" if s.mini_visible() => {
                        if s.show_audio_window(w,cx).is_err() { notify(json!({"stage":"failed","step":"restore"})); }
                        return;
                    }
                    #[cfg(feature="visual-checks")]
                    op if op.starts_with("audio-")=>{
                        s.audio_check(op,cx);
                        return;
                    }
                    key if key.starts_with("sample-") => {
                        if let Some(file) = selected.samples.as_ref().and_then(|p| p.get(key)) {
                            s.open_file(file.clone(), vec![], w, cx);
                        } else {
                            notify(json!({"stage":"failed", "step":"sample"}));
                        }
                        return;
                    }
                    _ => {
                        reader::command(&operation, cx);
                        return;
                    }
                }
                ready(operation, w, cx, None);
            });
            if end { break }
        }
    }).detach();
}

// A folder can already have painted when the probe switches to the dashboard.
// Today's recommendations start on the first render of that dashboard.
pub(super) fn dashboard_pending(s:&Desk)->bool {
    #[cfg(feature = "visual-checks")]
    if s.daily.shuffle_captured() { return false; }
    s.browser.route==Route::Dashboard && (s.lib.activity.checking || s.daily.loading()
        || (s.work.folder() && !s.catalog_open() && !s.lib.roots.is_empty() && !s.daily.ready()))
}

fn ready(stage: String, w: &mut Window, cx: &mut Context<Desk>, first: Option<Instant>) {
    cx.notify();
    cx.on_next_frame(w, move |s, w, cx| {
        s.inspect_selection(cx);
        s.work_tick(w,cx);
        #[cfg(feature="visual-checks")]
        if stage == "organize-tool-image" { s.capture_art_arrival(w); }
        #[cfg(feature="visual-checks")]
        if crate::style::scroll::moving(cx) || s.table.wheel.moving() || crate::narration::manage::waiting(cx) || s.preference_layout_pending() {ready(stage,w,cx,first);return;}
        #[cfg(feature="visual-checks")]
        if stage=="fault-viewer" && reader::failed_surface(cx).is_some_and(|s|!s.0){
            ready(stage,w,cx,first);
            return;
        }
        let home = s.browser.route == Route::Dashboard;
        #[cfg(feature="visual-checks")]
        let busy = s.waiting_exit_probe(&stage)
            && (!stage.starts_with("writer-busy-") || stage == "writer-busy-release");
        #[cfg(not(feature="visual-checks"))]
        let busy=s.work_busy();
        // During a held press the next 50 ms tick precedes the 90 ms
        // preview debounce. Wait for the settled preview on release.
        let stepping_name = s.number_repeat.is_some()
            && matches!(stage.as_str(), "organize-keys-name-step-press" | "organize-keys-name-step-back");
        if stage == "organize-keys-refresh-folder" && s.browser.total_state == crate::columns::disk::TotalState::Pending {
            ready(stage, w, cx, first);
            return;
        }
        if !s.painted || s.directories.pending() || s.awaiting_directory() || reader::preview::waiting(cx) || s.pending || s.preview.pending() || dashboard_pending(s) || s.saving_catalog || s.lib.detecting_gaps || s.checking_changes
            || s.checking_matches() || s.duplicates.as_ref().is_some_and(duplicates::Dialog::checking)
            || s.history_writing() || s.preference_waiting() || s.appearance_waiting() || s.result_waiting() || s.move_waiting() || (s.files.waiting() && !stepping_name) || s.inspector.loading || s.portraits.pending() || busy || s.preview_waiting()
            || (matches!(s.menu,Menu::Rating(_)) && s.rating.waiting())
            || (s.menu == Menu::Genres && s.find.tags.waiting)
            || s.file_check.checking() || s.find.index.waiting() || s.browser.needs_results(&s.lib)
            || (s.work.folder() && !home && !s.browser.entries.is_empty() && s.visible.is_empty() && s.browser.groups.is_empty()
                && !s.table_without_columns() && !(s.browser.route==Route::Notes && s.notebook.feed)) {
            ready(stage, w, cx, first);
            return;
        }
        let listed = first.unwrap_or_else(Instant::now);
        // AppKit queues both the requested resize and the minimum-size correction.
        // Report the actual frame once it has painted, even on a slow desktop.
        #[cfg(feature = "visual-checks")]
        if let Some([width, height]) = resize_request(&stage)
            && cx.try_global::<crate::placement::Positions>().is_some() {
            let [min_w, min_h] = crate::placement::MAIN_MINIMUM.map(|n| n as f32);
            let target = size(px(width.max(min_w)), px(height.max(min_h)));
            if (crate::titlebar::viewport(w) != target || size(px(s.width), px(s.height)) != target)
                && listed.elapsed() < Duration::from_secs(2) {
                ready(stage, w, cx, Some(listed));
                return;
            }
        }
        // These dialogs focus their default control on the next frame.
        let entering_dialog = s.menu.collection_dialog() || matches!(s.menu, Menu::ArchiveConfirm | Menu::WorkReport);
        if !s.loads.is_empty() || first.is_none() && entering_dialog {
            ready(stage, w, cx, Some(listed));
            return;
        }
        let processed = s.pictures.len();
        cx.on_next_frame(w, move |s, w, cx| {
            // Saving the profile can schedule its new thumbnail during the intervening render.
            if dashboard_pending(s) || reader::preview::waiting(cx) || s.checking_matches() || s.portraits.pending()
                || !s.loads.is_empty() || processed != s.pictures.len() {
                ready(stage, w, cx, Some(listed));
                return;
            }
            let report_cards = matches!(stage.as_str(), "organize-keys-visible-cards" | "organize-keys-read-cards");
            #[cfg(feature = "visual-checks")]
            if stage.starts_with("organize-tool-writer-wheel-") && s.writer_moving(cx)
                || stage.starts_with("organize-work-service-") && s.sharing_menu_moving()
                || s.menu == Menu::Preferences && (s.prefs.choice_moving() || s.bar_hover.running())
                || s.menu == Menu::MetaSearch && s.metadata_dropdown_moving()
                || s.menu == Menu::MissingVolumes && s.notice.entering()
                || s.menu == Menu::Recommendations && s.daily.preferences_moving()
                || report_cards && s.checking_cover_stamps()
                || stage.starts_with("organize-keys-") && s.author_profile_fading()
                || (stage.starts_with("organize-keys-cover-") || stage == "organize-keys-scale-release") && s.shelf_effects.fading()
                || stage.starts_with("organize-keys-") && (s.catalog_open() || s.query_history_open()
                    || matches!(s.menu, Menu::TxtSymbols(_))) && s.bar_hover.running()
                || stage.starts_with("organize-keys-context-") && s.popup_transition.running()
                || (stage.starts_with("organize-keys-bar-") || s.keys.pointer_context)
                    && (s.bar_hover.running() || s.popup_transition.running())
                || stage.starts_with("organize-keys-") && matches!(s.menu, Menu::Section | Menu::LibraryDisplay | Menu::Columns)
                    && (s.menu_switches.running() || s.popup_transition.running())
                || (stage.starts_with("organize-keys-help-") || stage.starts_with("appearance-") || s.menu == Menu::Commands) && s.bar_hover.running()
                || (stage.starts_with("organize-keys-sidebar-") || matches!(s.menu, Menu::NoteFilter(_)))
                    && s.popup_transition.running()
                || stage.starts_with("organize-keys-resize-") && (s.details_motion.running() || s.bar_hover.running())
                || stage == "organize-keys-bar-panel" && s.sidebar_motion.running()
                || stage.starts_with("organize-keys-bar-detail-edge") && s.details_motion.running() {
                ready(stage, w, cx, Some(listed));
                return;
            }
            #[cfg(feature = "visual-checks")]
            if let Some(path) = std::env::var_os("BM_GPUI_PICTURES") {
                if capture_moving(s, cx) {
                    ready(stage, w, cx, Some(listed));
                    return;
                }
                if let Some(op)=stage.strip_prefix("organize-tool-writer-press-auth-") && op.chars().all(|c|c.is_ascii_alphanumeric() || c=='-') {
                    crate::narration::manage::capture(&PathBuf::from(&path).join(format!("auth-{op}.png")),cx);
                }
                if let Some(op)=stage.strip_prefix("organize-tool-writer-press-voice-")
                    .or_else(||stage.strip_prefix("organize-tool-writer-press-page-")) && op.chars().all(|c|c.is_ascii_alphanumeric() || c=='-') {
                    reader::preview::capture(&PathBuf::from(&path).join(format!("proof-{op}.png")),cx);
                }
                w.render_to_image().expect("surface").save(PathBuf::from(path).join(format!("{stage}.png"))).expect("png");
            }
            let mut visible = 0;
            let mut covers = 0;
            for index in s.visible.clone() {
                if let Some(id) = s.browser.entries.get(index).and_then(|entry| entry.book(&s.lib)) {
                    visible += 1;
                    if s.pictures.get(&id).is_some_and(Option::is_some) {
                        covers += 1;
                    }
                }
            }
            #[cfg(feature="visual-checks")]
            let profiles=s.author_probe();
            #[cfg(feature="visual-checks")]
            let work=s.probe_queues(w,cx);
            #[cfg(feature="visual-checks")]
            let appearance=stage.starts_with("appearance-").then(|| s.appearance_probe(w));
            #[cfg(not(feature="visual-checks"))]
            let appearance=serde_json::Value::Null;
            #[cfg(not(feature="visual-checks"))]
            let work=serde_json::Value::Null;
            #[cfg(not(feature="visual-checks"))]
            let profiles=[0;4];
            #[cfg(feature="visual-checks")]
            let controls = (stage.starts_with("organize-keys-") || stage.starts_with("organize-tool-writer-key-")
                || matches!(stage.as_str(), "organize-tool-writer-remove" | "organize-tool-writer-merge" | "organize-tool-writer-remove-chapter")
                || stage == "organize-files-move-apply" || entering_dialog).then(|| s.control_probe(w, cx));
            #[cfg(feature = "visual-checks")]
            let controls = controls.map(|mut state| {
                if stage == "organize-keys-csv-table" { state["csv"] = s.csv_fixture().into(); }
                state
            });
            #[cfg(not(feature="visual-checks"))]
            let controls=serde_json::Value::Null;
            #[cfg(feature="visual-checks")]
            let ime=stage.starts_with("organize-ime-").then(||super::input_keys::report(s,w,cx));
            #[cfg(not(feature="visual-checks"))]
            let ime=serde_json::Value::Null;
            let mut state = json!({
                "ime":ime,"controls":controls,"audioMini":s.mini_visible(),
                "shelfFocus":s.focus.is_focused(w),"renderedFocus":w.focused(cx).is_some_and(|h|h.is_rendered(w)),
                "stage":stage,"pid":std::process::id(),"authors":profiles,"work":work,"appearance":appearance,
                "surface":[f32::from(w.viewport_size().width),f32::from(w.viewport_size().height)],
                "route":format!("{:?}",s.browser.route),
                "moves":s.move_probe(),
                "deletion":s.files.deletion.as_ref().map(|b|[b.items.len(),b.count,b.failures.len(),b.errors.len()]),
                "rename":s.files.probe(),"visibleNotes":s.notes_count(),
                "inspector":s.inspector.probe(),
                "layers":s.browser.selection.active.and_then(|i|s.browser.entries.get(i)).map(|&e|s.loaded_covers(e).len()),
                "rating":if let Menu::Rating(_)=s.menu {Some(s.rating.score)} else {None},
                "poster":s.preview.probe(),
                "daily":[s.lib.suggestions.len(),s.suggestion,s.daily.filtered(),s.menu==Menu::Recommendations],
                "recommendationReady":s.daily.ready(),
                "journal":if stage=="organize-journal" || stage=="organize-month" { Some(s.journal_probe()) } else { None },
                "shared":s.lib.shared.is_some(), "reading":s.lib.reading.len(), "finished":s.lib.finished.len(),
                "stats":[s.lib.registered().len(),s.lib.added.len(),s.lib.collections.len(),s.lib.wishes()],
                "offline": s.lib.offline.len(),
                "matched":[s.lib.duplicate_counts.len(),s.lib.duplicate_counts.values().sum::<usize>()],
                "duplicates": s.duplicates.as_ref().and_then(duplicates::Dialog::counts),
                "availability": s.lib.checked.as_ref().map(|r| &r.counts),
                "count": if home {s.lib.registered().len()} else {s.browser.entries.len()},
                "viewport":[s.width,s.height], "dpr":w.scale_factor(),
                "listToReady": listed.elapsed().as_micros() as f64 / 1000.,
                "covers": if home {s.pictures.values().filter(|p| p.is_some()).count()} else {covers},
                "visible": visible,
                "rows":s.visible.len()
            });
            if stage == "organize-keys-refresh-folder" {
                assert_eq!(s.browser.total_state, crate::columns::disk::TotalState::Ready);
                state["folderTotals"] = json!([s.browser.folders, s.browser.files, s.browser.total]);
            }
            if matches!(stage.as_str(), "dashboard" | "home") && let Some(&id) = s.lib.recent.first() {
                state["latestProgress"] = json!(s.lib.progress_label(id));
            }
            #[cfg(feature = "visual-checks")]
            if stage.starts_with("organize-daily-jacket-") || stage == "organize-keys-focus-rec-book" {
                state["jacket"] = s.daily.jacket_probe();
            }
            if stage.starts_with("organize-notes") {
                state["annotationCount"] = s.lib.annotation_count.into();
            }
            if matches!(stage.as_str(), "organize-enter" | "organize-gap-notice" | "organize-keys-c"
                | "organize-files-move-apply" | "organize-key-undo") {
                state["notice"] = json!(s.status);
            }
            if matches!(stage.as_str(), "organize-files-move-apply" | "organize-keys-bar-nav-back"
                | "organize-keys-bar-nav-forward" | "organize-keys-move-source" | "organize-keys-repeated-dates" | "organize-key-undo")
                && let Route::Folder(id) = s.browser.route {
                state["folderPath"] = json!(s.lib.folders[id].path);
                state["canGoBack"] = json!(!s.browser.back.is_empty());
                state["folderName"] = json!(s.lib.folders[id].path.file_name().and_then(|v| v.to_str()));
            }
            if report_cards {
                state["folderCards"] = json!(s.browser.entries.iter().filter_map(|entry| match *entry {
                    Entry::Folder(id) => Some((&s.lib.folders[id].name, s.loaded_covers(*entry).len())),
                    _ => None,
                }).take(32).collect::<Vec<_>>());
            }
            if stage == "organize-gap-notice" {
                state["libraryCheck"] = json!(s.lib.gaps.as_ref().map(|gaps| gaps.len()));
            }
            if stage == "organize-gap-recheck" && let Some(gaps) = &s.lib.gaps {
                state["gaps"] = json!(gaps.values().map(|gap| (&gap.title, &gap.missing)).collect::<Vec<_>>());
            }
            notify(state);
        });
    });
}

fn organize_test(op: &str, s: &mut Desk, pdf: usize, epub: usize, w: &mut Window, cx: &mut Context<Desk>) {
    match op {
        #[cfg(feature="visual-checks")]
        op if op.starts_with("organize-recents-")=>{
            assert!(s.automated && s.lib.shared.is_some() &&
                super::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false));
            match op.trim_start_matches("organize-recents-") {
                "burst"=>{
                    s.go(Route::All,w,cx);
                    for text in ["  나무  ","도서","다시","나무"] {
                        s.apply_search(text.to_string(),w,cx);
                    }
                }
                "remove"=>{
                    assert_eq!(s.lib.searches,["나무","다시","도서"]);
                    s.edit_history(shared::recents::Edit::forget(vec![s.lib.searches[1].clone()]),cx);
                }
                "clear"=>{
                    assert_eq!(s.lib.searches,["외부","나무","도서"]);
                    s.edit_history(shared::recents::Edit::forget(s.lib.searches.clone()),cx);
                    s.edit_history(shared::recents::Edit::clear(s.path_history()),cx);
                    s.apply_search(String::new(),w,cx);
                }
                "loaded"=>{
                    assert_eq!(s.path_history(),vec![s.lib.folders[s.lib.roots[0]].path.clone()]);
                    assert_eq!(s.lib.searches,["갱신","보존"]);
                    s.edit_history(shared::recents::Edit::clear(s.path_history()),cx);
                    s.edit_history(shared::recents::Edit::forget(s.lib.searches.clone()),cx);
                    s.rescan(w,cx);
                }
                "empty"=>{
                    assert!(s.path_history().is_empty() && s.lib.searches.is_empty());
                    s.go(Route::Dashboard,w,cx);
                }
                _=>panic!("unknown history check"),
            }
        }
        #[cfg(feature="visual-checks")]
        op if op.starts_with("organize-files-")=>s.probe_files(op,epub,w,cx),
        #[cfg(feature="visual-checks")]
        op if op.starts_with("organize-sample-")=>s.exercise_tool_sample(op,w,cx),
        #[cfg(feature="visual-checks")]
        op if op.starts_with("organize-tool-")=>s.exercise_tools(op,w,cx),
        #[cfg(feature="visual-checks")]
        op if op.starts_with("organize-meta-")=>s.exercise_metadata(op,w,cx),
        #[cfg(feature="visual-checks")]
        op if op.starts_with("organize-org-")=>s.exercise_organizer(op,w,cx),
        #[cfg(feature="visual-checks")]
        op if op.starts_with("organize-ren-")=>s.exercise_renamer(op,w,cx),
        #[cfg(feature="visual-checks")]
        op if op.starts_with("organize-work-")=>s.exercise_work(op,pdf,epub,w,cx),
        #[cfg(feature="visual-checks")]
        op if op.starts_with("organize-author-")=>s.probe_author(op,w,cx),
        "organize-registry"=>s.library_setup(w,cx),
        "organize-root"=>s.root_actions(s.lib.roots[0],w,cx),
        "organize-scan-dialog"=>s.select_scan(s.lib.roots[0],false,w,cx),
        "organize-scan-smart"|"organize-scan-force"|"organize-scan-metadata"=>{
            assert!(super::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
            s.scan_root(s.lib.roots[0],op.ends_with("metadata"),op.ends_with("force"),w,cx);
        }
        "organize-scan-selected"=>s.refresh_selected(epub,w,cx),
        "organize-info-pdf" => s.pop(Menu::Book(pdf),w,cx),
        "organize-info-epub" => s.pop(Menu::Book(epub),w,cx),
        "organize-info-folder" => {
            s.go(Route::Libraries,w,cx);
            s.detail=true;
            s.choose(0,false,false,w,cx);
        }
        "organize-info-side" => {
            s.go(Route::All,w,cx);
            s.detail=true;
            s.right_detail=true;
            s.choose(s.browser.entries.iter().position(|e|*e==Entry::Book(pdf)).unwrap(),false,false,w,cx);
        }
        "organize-rating" | "organize-rating-long" => {
            if op == "organize-rating-long" {
                s.lib.books[epub].title = "긴 제목과 시리즈 이름 ".repeat(48);
            }
            s.rate_book(epub,w,cx);
            s.rating.edit_file = false;
        }
        #[cfg(feature = "visual-checks")]
        "organize-rating-linked" => {
            let args = std::env::args().collect::<Vec<_>>();
            assert!(super::shared_fixture(&args).unwrap());
            let root = profile::root();
            let dir = root.parent().unwrap().join("books");
            let path = s.lib.path(epub).unwrap();
            assert_eq!(path.canonicalize().unwrap().parent(),Some(dir.as_path()));
            assert!(s.lib.shared.is_some());
            s.rate_book(epub,w,cx);
            assert!(s.rating.edit_file);
        }
        "organize-rating-half" => {
            assert_eq!(s.menu, Menu::Rating(epub));
            for _ in 0..10 {
                if s.rating.score == 7 { break; }
                s.rating_key(epub, "right", w, cx);
            }
            assert_eq!(s.rating.score, 7);
        }
        "organize-rating-cancel" => s.rating_key(epub,"escape",w,cx),
        "organize-cover"=>s.preview_cover(s.lib.suggestions[s.suggestion],cover::Source::Daily,w,cx),
        "organize-cover-shelf"=>{
            let index=s.browser.entries.iter().position(|item|item.book(&s.lib).is_some_and(|i|s.has_picture(i))).unwrap();
            s.choose(index,false,false,w,cx);
            s.preview_cover(s.browser.entries[index].book(&s.lib).unwrap(),cover::Source::Shelf,w,cx);
        }
        "organize-cover-next"=>s.step_cover(1,w,cx),
        "organize-cover-back"=>s.step_cover(-1,w,cx),
        "organize-cover-close"=>s.close_cover(w,cx),
        op if op.starts_with("organize-daily") => s.probe_daily(op,w,cx),
        op if op.starts_with("organize-notes") => s.probe_notes(op,w,cx),
        #[cfg(feature="visual-checks")]
        "organize-journal-books" => {
            s.go(Route::Dashboard, w, cx);
            s.today();
            assert!(s.lib.books.len() >= 4);
            let date = format!("{:04}-{:02}-{:02}", s.year, s.month, s.day);
            let books = (0..4).map(|i| (i, (4 - i) as f64 * 60.)).collect();
            s.lib.activity.local_daily.insert(date, books);
        }
        "organize-journal" | "organize-month" => {
            s.go(Route::Dashboard,w,cx);
            s.today();
            s.journal_details = op=="organize-month";
            s.calendar_focus.focus(w,cx);
            let last = s.day;
            assert!(s.calendar_key("right",w,cx));
            assert_eq!(s.day,last);
            assert!(s.calendar_key("up",w,cx));
            assert_eq!(s.day,last.saturating_sub(7).max(1));
            s.today();
            if s.journal_details { s.home_scroll.scroll_to_bottom(); }
            else { s.home_scroll.scroll_to_top_of_item(1); }
        }
        "organize-rescan" => s.rescan(w, cx),
        "organize-sync" => {
            s.menu = Menu::None;
            s.focus.focus(w,cx);
            s.refresh_if_changed(w,cx);
            assert!(s.checking_changes);
        }
        "organize-links" => {
            s.go(Route::Dashboard,w,cx);
            s.sections[0] = false;
            s.pop(Menu::Section,w,cx);
            s.popup_origin = point(px(208.),px(81.));
            assert!(s.link_key("left",false,w,cx));
            assert!(s.link_key("down",false,w,cx));
            assert!(s.link_key("right",false,w,cx));
            assert_eq!(s.links().visible().next().unwrap().1,Route::Collections);
            s.link_key("space",false,w,cx);
            assert_eq!(s.links().visible().count(),8);
        }
        "organize-link-check" => {
            assert_eq!(s.menu,Menu::Section);
            s.link_key("space",false,w,cx);
            s.move_link(1,0,cx);
            assert_eq!(s.links().visible().next().unwrap().1,Route::Favorites);
            s.link_key("escape",false,w,cx);
            s.sections[0] = true;
            s.go(Route::Added,w,cx);
            assert_eq!(s.browser.period,14);
            s.browser.period = 1;
            s.browser.formats.insert("PDF".to_owned());
            s.set_sort(Sort::Title,w,cx);
            s.apply_search("pdf".to_owned(),w,cx);
            s.search.update(cx,|field,cx|field.set("검색 전",w,cx));
            s.go(Route::Updated,w,cx);
            assert_eq!(s.browser.period,14);
            assert!(s.browser.formats.is_empty());
            // History restores both the applied search and its unsent draft.
            s.history(false, w, cx);
            assert_eq!(s.browser.route, Route::Added);
            assert_eq!(s.browser.query, "pdf");
            assert_eq!(s.search.read(cx).content.as_ref(), "검색 전");
            s.history(true, w, cx);
            assert_eq!(s.browser.route, Route::Updated);
            // A new sidebar visit keeps only the toolbar choices for this list.
            s.go(Route::Added,w,cx);
            assert_eq!(s.browser.period,1);
            assert_eq!(s.browser.sort,Sort::Title);
            assert!(s.browser.formats.contains("PDF"));
            assert!(s.browser.query.is_empty());
            assert!(s.search.read(cx).content.is_empty());
        }
        "organize-period" => {
            s.reset_list(w,cx);
            assert!(!s.browser.filter_on());
            assert_eq!(s.browser.sort,Sort::Activity);
            assert_eq!(s.browser.period,14);
            assert!(s.search.read(cx).content.is_empty());
        }
        "organize-favorites" => {
            s.go(Route::Favorites,w,cx);
            assert_eq!(s.browser.entries.len(),1);
            s.show_entry(s.browser.entries[0],w,cx);
            assert_eq!(s.parent_route(s.browser.route),Route::Favorites);
            s.history(false,w,cx);
            s.browser.all(&s.lib);
            s.remove_favorites(cx);
            assert!(s.browser.entries.is_empty());
            s.toggle_favorite(s.lib.roots[0],cx);
            assert_eq!(s.browser.entries.len(),1);
            s.go(Route::All,w,cx);
        }
        "organize-address" => {
            s.edit_path(w, cx);
            s.goto(s.lib.path(pdf).unwrap(), w, cx);
            assert!(matches!(s.browser.route, Route::Folder(_)));
            assert_eq!(s.path_history().len(), 1);
            assert_eq!(s.browser.selection.active.map(|i| s.browser.entries[i]), Some(Entry::Book(pdf)));
        }
        "organize-go-to" => s.edit_path(w, cx),
        "organize-groups" => {
            s.browser.group = Group::Format;
            s.refresh(w,cx);
            assert_eq!(s.browser.groups.len(), 2);
        }
        "organize-fold" => {
            s.fold_groups(None, true, w,cx);
            assert!(s.browser.entries.is_empty());
            assert_eq!(s.browser.export_rows().len(), 2);
            s.menu = Menu::None;
        }
        "organize-expand" => {
            s.fold_groups(Some(1),false,w,cx);
            assert_eq!(s.browser.entries.len(), 1);
            s.choose(0,false,false,w,cx);
            s.fold_groups(Some(0),false,w,cx);
            assert_eq!(s.browser.selection.active, Some(1));
            s.browser.group = Group::Off;
            s.refresh(w,cx);
        }
        "organize-layout" => {
            s.set_view(View::Table, w, cx);
            s.edit_layout(None, w, cx);
            s.table.editor.current.columns.swap(2,8);
            s.table.editor.current.columns[2].width = 266;
        }
        "organize-layout-save" => {
            s.apply_layout(w,cx);
            s.menu = Menu::SaveLayout;
            s.layout_name.update(cx, |t, cx| t.set("독서용", w, cx));
            s.finish_preset(w, cx);
            let chosen = &s.table.saved.named["독서용"];
            assert_eq!(chosen.columns[2].key, "name");
            assert_eq!(chosen.columns[2].width, 266);
        }
        "organize-layout-right" => {
            s.table.offset = s.table.max(s.grid.width);
            assert!(s.table.offset > 0.);
        }
        "organize-layout-check" => {
            assert_eq!(s.table.saved.named["독서용"].columns[2].width, 266);
            s.set_view(View::Grid, w,cx);
        }
        "organize-invert" => {
            s.menu = Menu::None;
            s.browser.invert(&s.lib);
            assert_eq!(s.browser.selection.active.map(|i| s.browser.entries[i]), Some(Entry::Book(epub)));
        }
        "organize-remember" => {
            s.apply_search("pdf".to_owned(), w, cx);
        }
        "organize-revisit" => {
            assert_eq!(s.browser.entries.len(), 1);
            s.choose(0, false, false, w, cx);
            s.go(Route::Dashboard, w, cx);
            s.history(false, w, cx);
            assert_eq!(s.browser.query, "pdf");
            assert_eq!(s.browser.selection.active, Some(0));
            s.rescan(w, cx);
        }
        "organize-recalled" => {
            assert_eq!(s.browser.query, "pdf");
            assert_eq!(s.search.read(cx).content.as_ref(), "pdf");
            assert_eq!(s.browser.selection.active.map(|i| s.browser.entries[i]), Some(Entry::Book(pdf)));
            s.apply_search(String::new(), w, cx);
        }
        "organize-tags" => s.open_tags(w,cx),
        #[cfg(feature = "visual-checks")]
        "organize-tags-many" => {
            s.lib.books[epub].genre = (0..265).map(|i| format!("태그 {i} 검색할 문자열")).collect::<Vec<_>>().join(",").into();
            s.open_tags(w, cx);
        }
        "organize-tag-choice" => {
            let p = &mut s.find.tags;
            assert_eq!(p.catalog.total,2);
            if s.lib.shared.is_some() {
                for i in [1usize,2] {
                    assert_eq!(p.catalog.values[i].len(),2);
                    assert!(p.catalog.values[i].iter().all(|(_,count)|*count==1));
                }
                assert_eq!(p.catalog.values[14][0].0.name,"2021");
                assert_eq!(p.catalog.values[5][0].1,2);
            }
            p.filter("확장자");
            let pdf = p.catalog.values[15].iter().find(|v|v.0.name=="pdf").unwrap().0.clone();
            p.draft.toggle(pdf);
            s.tag_text.update(cx,|t,cx|t.set("확장자",w,cx));
        }
        "organize-tag-apply" => {
            s.apply_tags(w,cx);
            assert_eq!(s.browser.entries,[Entry::Book(pdf)]);
        }
        "organize-tag-all" => {
            let p = &mut s.find.tags;
            let epub = p.catalog.values[15].iter().find(|v|v.0.name=="epub").unwrap().0.clone();
            p.draft.toggle(epub);
            s.apply_tags(w,cx);
            assert!(s.browser.entries.is_empty());
        }
        "organize-tag-any" => {
            s.find.tags.draft.any = true;
            s.apply_tags(w,cx);
            assert_eq!(s.browser.entries.len(),2);
        }
        "organize-tag-reset" => {
            s.browser.tags = Default::default();
            s.refresh(w,cx);
        }
        "organize-index" => s.open_index(w,cx),
        "organize-index-changes" => s.index_action(find::Action::Changes,w,cx),
        "organize-index-full" => s.index_action(find::Action::All,w,cx),
        "organize-index-clear" => s.index_action(find::Action::Clear,w,cx),
        "organize-content" => {
            s.browser.target = find::Target::Content;
            s.browser.global_search = true;
            s.apply_search("조약돌검사".into(),w,cx);
        }
        "organize-combined" => {
            assert_eq!(s.browser.entries,vec![Entry::Book(epub)]);
            s.browser.target = find::Target::All;
            s.apply_search("pdf".into(),w,cx);
        }
        "organize-clear-query" => {
            s.browser.target = find::Target::Metadata;
            s.apply_search(String::new(),w,cx);
        }
        "organize-recent-pair" => {
            s.go(Route::Recent, w, cx);
            for id in [epub, pdf] {
                let index = s.browser.entries.iter().position(|e| *e == Entry::Book(id)).expect("recent");
                s.choose(index, false, id == pdf, w, cx);
            }
            assert_eq!(s.browser.selection.indices.len(), 2);
        }
        "organize-recent-retained" => {
            let link = s.lib.shared.as_ref().unwrap();
            let (_, state) = shared::Progress::begin(link, &s.lib.path(pdf).unwrap()).unwrap().unwrap();
            assert!(!state.is_null() && state["pageIndex"].is_number());
        }
        "organize-local-read" | "organize-local-reset" => {
            assert!(s.lib.shared.is_none());
            s.go(Route::All, w, cx);
            let action = if op.ends_with("reset") { shared::Update::Reset } else { shared::Update::Read };
            s.set_reading_progress(vec![Entry::Book(epub), Entry::Book(pdf)], action, w, cx);
        }
        "organize-history" => {
            s.go(Route::Recent, w, cx);
            s.confirm_history(w, cx);
        }
        "organize-history-clear" => {
            assert_eq!(s.menu, Menu::ClearHistory);
            s.menu = Menu::None;
            s.clear_history(w, cx);
        }
        "organize-finish" => {
            s.go(Route::All, w, cx);
            s.set_reading_progress(vec![Entry::Book(epub)], shared::Update::Read, w, cx);
        }
        "organize-files" => s.pop(Menu::FileCheck, w, cx),
        "organize-verify" => s.check_files(w, cx),
        "organize-browse" => s.browse_check(w, cx),
        "organize-dup-save"=>s.save_matches(w,cx),
        "organize-dup-off"=>s.stop_matching(w,cx),
        "organize-dup-auto"=>{s.go(Route::All,w,cx);s.auto_matches(w,cx);}
        "organize-dup-detail" | "organize-dup-side" => {
            assert!(s.matching_enabled());
            let candidates = s.tracking.matches(pdf).collect::<Vec<_>>();
            assert!(!candidates.is_empty());
            assert_eq!(s.lib.duplicate_counts[&pdf], candidates.len());
            assert!(candidates.iter().all(|(path, _, score)| !path.as_os_str().is_empty() && (700..=1000).contains(score)));
            let index = s.browser.entries.iter().position(|e| *e == Entry::Book(pdf)).unwrap();
            s.choose(index, false, false, w, cx);
            if s.right_detail != (op == "organize-dup-side") { s.toggle_right(); }
            s.detail = true;
        }
        "organize-dup-load"=>{s.go(Route::All,w,cx);s.duplicate_dialog(None,w,cx);s.load_matches(w,cx);}
        "organize-dup-clear"=>s.pop(Menu::ClearDuplicates,w,cx),
        "organize-dup-delete"=>s.clear_matches(w,cx),
        "organize-gap-notice" => {},
        "organize-gap-recheck"=>s.recheck_volumes(w,cx),
        "organize-duplicate" => s.duplicate_dialog(Some(pdf), w, cx),
        "organize-compare" => s.check_duplicates(w, cx),
        "organize-check-list" => {
            s.go(Route::All, w, cx);
            s.duplicate_dialog(None, w, cx);
            s.check_duplicates(w, cx);
        }
        "organize-edit" => {
            s.go(Route::All, w, cx);
            s.edit_book(pdf, w, cx);
            assert!(s.fields[0].focus_handle(cx).is_focused(w));
            for (field, value) in s.fields.iter().zip(["함께 걷는 해안", "테스트 작가", "여행", "책방", "8.5"]) {
                field.update(cx, |input, cx| input.set(value, w, cx));
            }
        }
        "organize-author" => assert!(s.fields[1].focus_handle(cx).is_focused(w)),
        "organize-check" => {
            let book = &s.lib.books[pdf];
            assert_eq!(book.title, "함께 걷는 해안");
            assert_eq!(book.rating, 85);
            assert!(book.matches("함께 작가 여행 책방"));
            assert_eq!(s.lib.authors, [("테스트 작가".to_string(), 1)]);
            s.go(Route::Author(0), w, cx);
        }
        "organize-reset" => {
            s.edit_book(pdf, w, cx);
            s.fill_details(pdf, true, w, cx);
        }
        "organize-restored" => {
            assert_eq!(s.browser.route, Route::Authors);
            assert!(s.lib.authors.is_empty() && s.lib.original_details.is_empty());
            assert_eq!(s.lib.books[pdf].rating, 0);
            assert!(s.lib.books[pdf].incomplete);
        }
        "organize-long" => {
            s.edit_book(pdf, w, cx);
            s.fields[0].update(cx, |field, cx| field.set(&"긴 책 제목과 저자 이름 ".repeat(10), w, cx));
            s.fields[4].update(cx, |field, cx| field.set("10.5", w, cx));
            s.save_details(pdf, w, cx);
            assert!(s.form_error.is_some());
        }
        "organize-choose" => {
            s.go(Route::All, w, cx);
            for (i, id) in [pdf, epub].into_iter().enumerate() {
                let index = s.browser.entries.iter().position(|e| *e == Entry::Book(id)).unwrap();
                s.choose(index, false, i == 1, w, cx);
            }
            s.pick_collection(Entry::Book(pdf), w, cx);
            assert_eq!(s.picker.entries.len(), 2);
        }
        "organize-new" => {
            assert_eq!(s.menu, Menu::PickCollection);
            s.editor.focus_handle(cx).focus(w, cx);
            s.editor.update(cx, |input, cx| input.set("주말에 읽을 책", w, cx));
        }
        "organize-list-second" | "organize-list-long" => {
            assert_eq!(s.menu, Menu::PickCollection);
            s.editor.focus_handle(cx).focus(w, cx);
            let value = if op == "organize-list-long" { "책과 장르 123 ".repeat(9) } else { "소설 모음".to_owned() };
            s.editor.update(cx, |input, cx| input.set(&value, w, cx));
        }
        "organize-list-edit" => {
            s.edit_collection(Some(0), w, cx);
            s.editor.update(cx, |input, cx| input.set("입력하던 새 이름", w, cx));
            s.focus_popup_option(("rename-list", 0usize), w, cx);
        }
        "organize-list-verify" => {
            assert_eq!(s.picker.editing, Some(0));
            assert_eq!(s.editor.read(cx).content.as_ref(), "입력하던 새 이름");
        }
        "organize-add" => {
            assert_eq!(s.picker.entries.len(), 2);
            assert_eq!(s.picker.selected, Some(0));
            assert!(s.lib.collections[0].files.is_empty());
            s.add_members(w, cx);
        }
        "organize-wishes" => {
            let target = Entry::Book(pdf);
            s.save_wishes(target, true, w, cx);
        }
        "organize-wishes-remove" => {
            s.go(Route::Want, w, cx);
            s.save_wishes(Entry::Book(pdf), false, w, cx);
        }
        "organize-open" => {
            assert_eq!(s.menu, Menu::None);
            s.go(Route::Collections, w, cx);
            assert_eq!(s.browser.entries.len(), 1);
            s.show_entry(Entry::Collection(0), w, cx);
        }
        "organize-rename" => {
            assert_eq!(s.lib.collections[0].name, "주말에 읽을 책");
            s.edit_collection(Some(0), w, cx);
            s.editor.focus_handle(cx).focus(w, cx);
            s.editor.update(cx, |input, cx| input.set("여행", w, cx));
        }
        "organize-add-duplicate" => {
            assert_eq!(s.lib.collections[0].name, "여행");
            s.pick_collection(Entry::Book(pdf), w, cx);
            s.picker.selected = Some(0);
            s.add_members(w, cx);
            assert!(s.form_error.is_none() && s.picker.notice.is_some());
            assert_eq!(s.lib.collections[0].files.len(), 2);
        }
        "organize-exclude" => {
            s.menu = Menu::None;
            s.exclude_members(0, Entry::Book(pdf), w, cx);
        }
        "organize-confirm" => {
            assert_eq!(s.browser.entries, [Entry::Book(epub)]);
            s.prompt_collection_delete(0, w, cx);
        }
        "organize-delete" => {
            assert_eq!(s.menu, Menu::NewCollection);
            assert_eq!(s.picker.deleting, Some(0));
            s.clear_collection(0, w, cx);
        }
        _ => panic!("unknown profile test"),
    }
}
