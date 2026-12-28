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
    fn load(db:Option<&rusqlite::Connection>,path:&Path,version:&engine::Version)->Self {
        let mut fields=publication::info::Fields::new();
        if let Some(db)=db {let _=inspect::read_row(db,path,&mut fields);}
        let image=if version.folder {None} else {art::local_cover(path)};
        let dimensions = fields.remove("resolution").filter(|s| !s.is_empty()).unwrap_or_else(|| "-".into());
        let mut amount = version.size() as f64;
        let mut unit = 0;
        while amount >= 1024. && unit < 3 { amount /= 1024.; unit += 1; }
        let size = if version.folder { "-".into() } else if unit == 0 { format!("{amount} B") }
            else { format!("{amount:.1} {}", ["B", "KB", "MB", "GB"][unit]) };
        Self { folder: version.folder, image, dimensions, size }
    }

}

pub struct MoveDialog {
    paths:Arc<Vec<PathBuf>>,
    folder:bool,
    target:Option<usize>,
    parent:bool,
    libraries: Vec<usize>,
    selection: Option<usize>,
    reviewing: bool,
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

    pub fn move_target(&mut self,entry:Entry,series:bool,w:&mut Window,cx:&mut Context<Self>) {
        if !self.lib.local || self.pending || self.opening_book || self.tracking_reader {return;}
        let entries = catalog::Picker::selected(entry, &self.browser, &self.lib);
        self.move_entries(entries, matches!(entry, Entry::Folder(_)), series, w, cx);
    }

    pub(crate) fn move_entries(&mut self, entries: Vec<Entry>, folder: bool, series: bool, w: &mut Window, cx: &mut Context<Self>) {
        if !self.lib.local || self.pending || self.opening_book || self.tracking_reader {return;}
        let mut paths=Vec::new();
        for e in entries {
            match e {
                Entry::Folder(i) if folder && !self.lib.folders[i].transient && !self.lib.roots.contains(&i)=>paths.push(self.lib.folders[i].path.clone()),
                Entry::Book(i) if !folder && i<self.lib.registered().len()=>{
                    if let Some(path)=self.lib.path(i) {paths.push(path);}
                }
                _=>{}
            }
        }
        if paths.is_empty() || self.lib.roots.is_empty() {self.message("등록 루트를 제외한 항목을 선택하세요.",cx);return;}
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
            libraries,selection:None,reviewing:false,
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
        let task=cx.background_spawn(async move {
            let db=link.and_then(|l|l.read().ok());
            [Face::load(db.as_ref(),&row.from,&row.version),Face::load(db.as_ref(),&dest,&version)]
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

    fn set_destination(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(d) = self.files.movement.as_mut() else { return };
        let Some(&id) = d.libraries.get(index) else { return };
        d.selection = None;
        if d.target != Some(id) {
            d.target = Some(id);
            self.workspace.last_move_target[usize::from(self.lib.snapshot.is_some())] = Some(self.lib.folders[id].path.clone());
            self.workspace.changed = true;
            self.build_moves(cx);
        }
        cx.notify();
    }

    fn toggle_destinations(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.files.movement.as_mut() else { return };
        if let Some(index) = d.selection { self.set_destination(index, cx); }
        else {
            d.selection = d.libraries.iter().position(|&id| d.target == Some(id));
            self.keys.inner.set_offset(Point::default());
            if let Some(i) = d.selection { self.reveal_destination(i); }
        }
    }

    fn reveal_destination(&self, index: usize) {
        let step = interface::row_height(30.);
        let visible = (self.height * 0.36 / step).floor().clamp(3., 9.);
        let old = -f32::from(self.keys.inner.offset().y);
        let top = step * index as f32;
        let y = old.clamp((top - step * (visible - 1.)).max(0.), top);
        self.keys.inner.set_offset(point(px(0.), px(-y)));
    }

    pub(crate) fn move_control_key(&mut self, key: &str, select: bool, held: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(d) = self.files.movement.as_mut() else { return false };
        if d.reviewing {
            if key != "escape" { return false; }
            if !held {
                d.apply_all = false;
                self.choose_move(Choice::Skip, w, cx);
            }
            return true;
        }
        if let Some(index) = d.selection {
            match key {
                "escape" => d.selection = None,
                "enter" | "space" | "tab" => {
                    self.set_destination(index, cx);
                    return key != "tab";
                }
                _ => {}
            }
            if key == "escape" { return true; }
        }
        if !select || d.libraries.is_empty() { return false; }
        let index = d.selection.or_else(|| d.libraries.iter().position(|&id| d.target == Some(id))).unwrap_or_default();
        let next = match key {
            "up" | "left" => index.saturating_sub(1),
            "down" | "right" => (index + 1).min(d.libraries.len() - 1),
            "home" => 0,
            "end" => d.libraries.len() - 1,
            _ => return false,
        };
        if d.selection.is_some() { d.selection = Some(next); self.reveal_destination(next); }
        else { self.set_destination(next, cx); }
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
            d.selection = None;
            self.move_faces(cx);
            self.keys.scroll.set_offset(Point::default());
            self.keys.focus_dialog_root(w, cx);
            cx.on_next_frame(w, |s,w,cx| {
                if s.move_reviewing() { s.focus_popup_option("move-skip", w, cx); }
            });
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
                if !d.folder { plan.cleanup.retain(|path| Some(path) == current); }
                self.apply_paths(plan, None, w, cx);
            }
            Err(e) => self.message(e.to_string(), cx),
        }
    }
}
