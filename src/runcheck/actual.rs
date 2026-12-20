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
}

fn notify(data: serde_json::Value) {
    println!("BM {data}");
    let _ = io::stdout().flush();
}

pub fn start(win: WindowHandle<Desk>, manifest: &str, cx: &mut App) {
    let selected: Selection = serde_json::from_slice(&std::fs::read(manifest).expect("selection")).unwrap();
    let (pdf, epub, root) = win.update(cx, |s, w, cx| {
        let file = |path: &PathBuf| s.lib.lookup(path).expect("book");
        let root = selected.root.as_ref().map(|p| s.lib.directory(p).expect("root"));
        s.browser.view = View::Grid;
        s.browser.sort = Sort::Title;
        s.browser.descending = false;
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
            let _ = win.update(cx, |s, w, cx| {
                match operation.as_str() {
                    "quit" | "" => {
                        reader::close(cx);
                        cx.quit();
                        return;
                    }
                    "home" => s.go(Route::Dashboard, w, cx),
                    "root" => s.go(Route::Folder(root), w, cx),
                    "all" => s.go(Route::All, w, cx),
                    "missing" => s.go(Route::Missing, w, cx),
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
                    "close" => {
                        reader::close(cx);
                        let _ = reader::storage::apply(&mut s.lib);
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

fn ready(stage: String, w: &mut Window, cx: &mut Context<Desk>, first: Option<Instant>) {
    cx.notify();
    cx.on_next_frame(w, move |s, w, cx| {
        let home = s.browser.route == Route::Dashboard;
        if !s.painted || s.lib.detecting_gaps || (!home && !s.browser.entries.is_empty() && s.visible.is_empty()) {
            ready(stage, w, cx, first);
            return;
        }
        let listed = first.unwrap_or_else(Instant::now);
        if !s.loads.is_empty() {
            ready(stage, w, cx, Some(listed));
            return;
        }
        let processed = s.pictures.len();
        cx.on_next_frame(w, move |s, w, cx| {
            if !s.loads.is_empty() || processed != s.pictures.len() {
                ready(stage, w, cx, Some(listed));
                return;
            }
            #[cfg(feature = "visual-checks")]
            if let Some(path) = std::env::var_os("BM_GPUI_PICTURES") {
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
            notify(json!({
                "stage":stage,"pid":std::process::id(),
                "stats":[s.lib.books.len(),s.lib.added.len(),s.lib.collections.len(),s.lib.wishes()],
                "count": if home {s.lib.books.len()} else {s.browser.entries.len()},
                "viewport":[s.width,s.height], "dpr":w.scale_factor(),
                "listToReady": listed.elapsed().as_micros() as f64 / 1000.,
                "covers": if home {s.pictures.values().filter(|p| p.is_some()).count()} else {covers},
                "visible": visible,
                "rows":s.visible.len()
            }));
        });
    });
}
