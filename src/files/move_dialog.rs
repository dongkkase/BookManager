use super::*;
use movement::{Choice,Draft};
use std::path::Path;
mod view;
mod conflict;

struct Face {
    image:Option<Picture>,
    dimensions:String,
    folder:bool,
    size:String,
}

impl Face {
    fn load(db: Option<&rusqlite::Connection>, path: &Path, version: &engine::Version,
        cover: impl FnOnce() -> art::CoverPreview) -> Self {
        let mut fields=publication::info::Fields::new();
        if let Some(db)=db {let _=inspect::read_row(db,path,&mut fields);}
        let preview = (!version.folder).then(cover).unwrap_or_default();
        let image = preview.picture;
        let dimensions = fields.remove("resolution").filter(|s| !s.is_empty())
            .or_else(|| preview.caption?.resolution.map(|(w, h)| format!("{w}x{h}")))
            .unwrap_or_else(|| "-".into());
        let mut amount = version.size() as f64;
        let mut unit = 0;
        while amount >= 1024. && unit < 4 { amount /= 1024.; unit += 1; }
        let size = if version.folder { "-".into() } else if unit == 0 { format!("{amount} B") }
            else { format!("{:.1} {}", (amount * 10.).round() / 10., ["B", "KB", "MB", "GB", "TB"][unit]) };
        Self { folder: version.folder, image, dimensions, size }
    }

}

#[::core::prelude::v1::test]
fn conflict_reads_original_dimensions_outside_the_index_and_leaves_a_missing_cover_empty() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/books/01 Coast.pdf");
    let version = engine::Version::read(&path).unwrap();
    let plain = Face::load(None, &path, &version, || art::cover_preview(&path, art::CoverUse::Catalog));
    assert!(plain.image.is_none());
    assert_eq!(plain.dimensions, "-");
    assert_eq!(plain.size, "142.0 KB");
    let illustrated = Face::load(None, &path, &version, || {
        let mut preview = art::cover_preview(&path, art::CoverUse::Catalog);
        Arc::get_mut(preview.caption.as_mut().unwrap()).unwrap().resolution = Some((1350, 2025));
        preview
    });
    assert_eq!(illustrated.dimensions, "1350x2025");
}

pub struct MoveDialog {
    paths:Arc<Vec<PathBuf>>,
    folder:bool,
    target:Option<usize>,
    parent:bool,
    libraries: Vec<usize>,
    reviewing: bool,
    skip_focus: FocusHandle,
    apply_all:bool,
    draft:Draft,
    signal:work::Progress,
    loading:bool,
    faces:Option<[Face;2]>,
    error:Option<String>,
    scroll:UniformListScrollHandle,
}

impl MoveDialog {
    pub(crate) fn release_previews(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        if let Some(pair) = self.faces.take() {
            for picture in pair.into_iter().filter_map(|face| face.image) {
                cx.drop_image(picture, Some(w));
            }
        }
    }
}

impl Drop for MoveDialog {
    fn drop(&mut self) {self.signal.cancel();}
}

impl Desk {
    pub fn move_waiting(&self)->bool {
        self.files.movement.as_ref().is_some_and(|d|
            d.loading || (d.reviewing && d.faces.is_none()))
    }

    pub fn move_probe(&self)->[usize;3] {
        if let Some(d)=&self.files.movement {
            let (count,waiting)=d.draft.counts();
            [count,waiting,d.draft.excluded.len()]
        } else {[0,0,0]}
    }

    pub(crate) fn can_move_folder(&self, id: usize) -> bool {
        if !self.writable_files() { return false; }
        let Some(folder) = self.lib.folders.get(id) else { return false; };
        if self.lib.roots.is_empty() || folder.path.file_name().is_none() { return false; }
        !self.contains_library(id)
    }

    pub fn move_target(&mut self,entry:Entry,series:bool,w:&mut Window,cx:&mut Context<Self>) {
        if !self.lib.local || self.pending || self.opening_book || self.tracking_reader {return;}
        let entries = catalog::Picker::selected(entry, &self.browser, &self.lib);
        self.move_entries(entries, matches!(entry, Entry::Folder(_)), series, w, cx);
    }

    pub(crate) fn move_entries(&mut self, entries: Vec<Entry>, folder: bool, series: bool, w: &mut Window, cx: &mut Context<Self>) {
        if !self.writable_files() || self.pending || self.opening_book || self.tracking_reader {return;}
        let mut paths=Vec::new();
        for e in entries {
            match e {
                Entry::Folder(i) if folder && self.can_move_folder(i)=>paths.push(self.lib.folders[i].path.clone()),
                Entry::Book(i) if !folder && (i < self.lib.registered().len() || !self.browser.route.reading_list())=>{
                    if let Some(path)=self.lib.path(i) {paths.push(path);}
                }
                _=>{}
            }
        }
        if !series && self.lib.roots.is_empty() {
            let message = interface::tr("환경설정에서 대상 라이브러리를 먼저 등록해주세요.");
            if self.automated {
                self.notice(notice::Tone::Warning, message, cx);
            } else {
                drop(w.prompt(gpui::PromptLevel::Warning, interface::tr("경고"), Some(message), &[interface::tr("확인")], cx));
            }
            return;
        }
        if paths.is_empty() { self.message("등록 루트를 제외한 항목을 선택하세요.", cx); return; }
        let libraries = self.lib.roots.iter().copied().filter(|&id| {
            !folder || !paths.iter().any(|path| self.lib.folders[id].path.starts_with(path))
        }).collect::<Vec<_>>();
        let imported = self.lib.snapshot.as_ref().map(|s| &s.display.browse);
        let slot = usize::from(imported.is_some());
        let saved = self.workspace.last_move_target[slot].as_ref()
            .or_else(|| imported?.last_library_move_target.as_ref())
            .or(self.workspace.last_library[slot].as_ref())
            .or_else(|| imported?.last_selected_library.as_ref());
        let target = if series { None } else {
            if libraries.is_empty() { self.message("이동할 수 있는 항목이 없습니다. 다른 위치를 선택하세요.", cx); return; }
            let key = saved.map(|path| snapshot::key(path));
            libraries.iter().find(|&&i| key.as_ref().is_some_and(|k| *k == snapshot::key(&self.lib.folders[i].path)))
                .or_else(|| libraries.first()).copied()
        };
        self.files.movement=Some(MoveDialog {paths:Arc::new(paths),folder,target,parent:true,
            libraries,reviewing:false,skip_focus:cx.focus_handle().tab_stop(true),
            apply_all:false,draft:Draft::default(),signal:work::Progress::default(),loading:true,
            faces:None,error:None,scroll:UniformListScrollHandle::new()});
        self.pop(Menu::MoveFiles,w,cx);
        self.build_moves(cx);
    }

    fn build_moves(&mut self,cx:&mut Context<Self>) {
        let Some(d)=self.files.movement.as_mut() else {return;};
        d.signal.cancel();
        d.signal=work::Progress::default();
        let worker=d.signal.clone();
        let paths=d.paths.clone();
        let parent=d.parent;
        let target=d.target.map(|i|self.lib.folders[i].path.clone());
        d.draft=Draft::default();
        d.error=None;
        d.faces=None;
        d.loading=true;
        d.scroll=UniformListScrollHandle::new();
        let task=cx.background_spawn(async move {
            let result=Draft::build(&paths,target,parent,&worker);
            (worker,result)
        });
        cx.spawn(async move|view,cx|{
            let (worker,result)=task.await;
            if worker.stopped() {return;}
            let _=view.update(cx,|s,cx|{
                if worker.stopped() || s.menu!=Menu::MoveFiles {return;}
                let Some(d)=s.files.movement.as_mut() else {return;};
                d.loading=false;
                match result {
                    Ok(draft)=>d.draft=draft,
                    Err(err)=>d.error=Some(err.to_string()),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    fn move_faces(&mut self,cx:&mut Context<Self>) {
        let Some(d)=self.files.movement.as_mut() else {return;};
        let Some(current)=d.draft.current() else {return;};
        let Some(other)=current.conflict.as_ref() else {return;};
        let row=current.change.clone();
        let dest=other.other.clone();
        let version=other.version.clone();
        let cursor=d.draft.cursor;
        let signal=d.signal.clone();
        d.faces=None;
        let link=self.lib.shared.clone();
        let source_cover = self.comparison_cover(&row.from);
        let other_cover = self.comparison_cover(&dest);
        let task=cx.background_spawn(async move {
            let db=link.and_then(|l|l.read().ok());
            [Face::load(db.as_ref(), &row.from, &row.version, source_cover),
                Face::load(db.as_ref(), &dest, &version, other_cover)]
        });
        cx.spawn(async move|view,cx|{
            let images=task.await;
            let _=view.update(cx,|s,cx|{
                if !signal.stopped() && let Some(d)=s.files.movement.as_mut() && d.draft.cursor==cursor {
                    d.faces=Some(images);
                    cx.notify();
                }
            });
        }).detach();
    }


    pub(crate) fn move_reviewing(&self) -> bool {
        self.menu == Menu::MoveFiles && self.files.movement.as_ref().is_some_and(|d| d.reviewing)
    }

    pub(crate) fn move_destination_visible(&self) -> bool {
        self.files.movement.as_ref().is_some_and(|d| d.target.is_some() && !d.reviewing)
    }

    pub(super) fn destinations(&self) -> Option<(usize, Vec<String>)> {
        let d = self.files.movement.as_ref()?;
        let selected = d.libraries.iter().position(|&id| Some(id) == d.target)?;
        let labels = d.libraries.iter().map(|&id| view::path_text(&self.lib.folders[id].path)).collect();
        Some((selected, labels))
    }

    pub(super) fn set_destination(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(d) = self.files.movement.as_mut() else { return };
        let Some(&id) = d.libraries.get(index) else { return };
        if d.target != Some(id) {
            d.target = Some(id);
            self.workspace.last_move_target[usize::from(self.lib.snapshot.is_some())] = Some(self.lib.folders[id].path.clone());
            self.workspace.changed = true;
            self.build_moves(cx);
        }
        cx.notify();
    }

    pub(crate) fn move_control_key(&mut self, key: &str, held: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if key != "escape" || !self.move_reviewing() { return false; }
        if !held {
            if let Some(d) = &mut self.files.movement { d.apply_all = false; }
            self.choose_move(Choice::Skip, w, cx);
        }
        true
    }

    fn choose_move(&mut self, action: Choice, w: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.files.movement.as_mut() else { return };
        if !d.reviewing { return; }
        d.release_previews(w, cx);
        d.draft.choose(action, d.apply_all);
        d.apply_all = false;
        self.confirm_moves(w, cx);
    }

    pub(super) fn confirm_moves(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.files.movement.as_mut() else { return };
        if d.loading || d.error.is_some() { return; }
        let (count, waiting) = d.draft.counts();
        if waiting > 0 {
            d.reviewing = true;
            d.skip_focus.focus(w, cx);
            self.move_faces(cx);
            self.keys.scroll.set_offset(Point::default());
            cx.notify();
            return;
        }
        if count == 0 {
            self.close_folder_dialog(w, cx);
            cx.notify();
            return;
        }
        let current = match self.browser.route {
            Route::Folder(id) => Some(&self.lib.folders[id].path),
            _ => None,
        };
        match d.draft.plan(d.folder || current.is_some()) {
            Ok(mut plan) => {
                if !d.folder {
                    plan.selected_paths = d.paths.iter().cloned().collect();
                    plan.cleanup.retain(|path| Some(path) == current);
                }
                let action = if let Some(root) = d.target {
                    let folder = if d.folder {
                        Some(match d.draft.folder_plans.as_slice() {
                            [(_, dest)] => dest.clone(),
                            _ => self.lib.folders[root].path.clone(),
                        })
                    } else if current.is_some() {
                        // Use the effective destination after resolving collisions,
                        // skipping any existing files renamed solely for rollback.
                        let mut parents = plan.rows.iter().enumerate()
                            .filter(|(i, _)| plan.preserved.binary_search(i).is_err())
                            .filter_map(|(_, row)| row.to.parent());
                        parents.next().map(|first| if parents.all(|p| p == first) {
                            first.to_owned()
                        } else { self.lib.folders[root].path.clone() })
                    } else { None };
                    PathAction::Library { count, root, folder }
                } else { PathAction::Series(count) };
                self.apply_paths(plan, action, w, cx);
            }
            Err(e) => self.message(e.to_string(), cx),
        }
    }
}
