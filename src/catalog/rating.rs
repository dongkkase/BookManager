use super::Details;
use crate::{
    Desk, Menu, import::{Identity, identity}, metadata::Field, profile,
    publication::{self, replace::{Replacement, check}}, shared::{Shared, file_key, mark_metadata}, style::*,
};
use anyhow::{Context as _, Result, ensure};
use gpui::{prelude::*, *};
use rusqlite::{Connection, params};
use std::{path::{Path,PathBuf}, time::Instant};

#[derive(Clone, PartialEq, Debug)]
struct Record {
    key: String,
    values: Option<[String;4]>,
}

#[derive(Clone)]
pub(crate) struct Source {
    file: Identity,
    db: Option<Record>,
}

fn record(db: &Connection, path: &Path) -> Result<Record> {
    let Some(key) = file_key(db, path)? else {
        return Ok(Record { key: crate::shared::key(path)?, values: None });
    };
    let values = db.query_row("SELECT CAST(coalesce(rating,'') AS TEXT),CAST(coalesce(rating_override,'') AS TEXT),
        CAST(coalesce(size,'') AS TEXT),CAST(coalesce(mtime,'') AS TEXT) FROM files WHERE path=?1",
        [&key], |r|Ok([r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?]))?;
    Ok(Record { key, values: Some(values) })
}

impl Source {
    pub(crate) fn read(path: &Path, link: Option<&Shared>, initial: u8) -> Result<Self> {
        let file = identity(path)?.context("책 파일이 없습니다. 파일 위치를 확인해 주세요.")?;
        let db = if let Some(link) = link {
            let row = record(&link.read()?,path)?;
            let rating = row.values.as_ref().and_then(|values| {
                let text = if values[1].is_empty() { &values[0] } else { &values[1] };
                text.parse::<f64>().ok()
            }).unwrap_or_default();
            ensure!((rating * 10.).round().clamp(0.,100.) as u8 == initial,
                "다른 창에서 평점을 변경했습니다. F5로 다시 확인하세요.");
            Some(row)
        } else { None };
        Ok(Self { file, db })
    }

    pub(crate) fn save(&self, path: &Path, score: u8, backup: bool, edit_file: bool, link: Option<&Shared>,
        local: impl FnOnce(&mut dyn FnMut() -> Result<()>) -> Result<()>) -> Result<(Option<Identity>, Option<String>)> {
        ensure!((1..=10).contains(&score), "1점부터 10점까지 선택하세요.");
        check(path,&self.file)?;
        let mut reason = None;
        let mut stage = if edit_file && publication::can_rate(path) {
            match Replacement::prepare(path, &self.file, backup, |source,dest|publication::write_rating(source,dest,score)) {
                Ok(stage) => Some(stage),
                Err(error) => {
                    check(path,&self.file)?;
                    reason = Some(error.to_string());
                    None
                }
            }
        } else { None };
        let mut install = || -> Result<Option<Identity>> {
            if let Some(update) = &mut stage { return Ok(Some(update.install()?)); }
            check(path,&self.file)?;
            Ok(None)
        };
        let result = if let Some(link) = link {
            link.write(|tx|{
                let current = record(tx,path)?;
                ensure!(Some(&current) == self.db.as_ref(), "다른 창에서 도서 정보를 변경했습니다. F5로 다시 확인하세요.");
                if current.values.is_none() {
                    // Match the desktop app's first rating on an unlisted book. Opening
                    // or cancelling the dialog never adds a file or a library root.
                    let title = path.file_stem().and_then(|name| name.to_str()).context("파일 이름을 읽을 수 없습니다.")?;
                    let ext = format!(".{}", publication::extension(path));
                    tx.execute("INSERT INTO files(path,ext,title,size,mtime) VALUES(?1,?2,?3,?4,?5)",
                        params![current.key, ext, title, self.file.size, self.file.modified_time()])?;
                }
                let changed = install()?;
                let score = score.to_string();
                let count = if let Some(file) = changed.as_ref() {
                    tx.execute("UPDATE files SET rating=?1,rating_override='',size=?2,mtime=?3 WHERE path=?4",
                        params![score,file.size,file.modified_time(),current.key])?
                } else {
                    tx.execute("UPDATE files SET rating=?1,rating_override=?1 WHERE path=?2",params![score,current.key])?
                };
                ensure!(count == 1, "등록된 도서를 찾지 못했습니다.");
                mark_metadata(tx,&current.key)?;
                Ok(changed)
            })
        } else {
            ensure!(self.db.is_none(), "서재 연결이 바뀌었습니다.");
            let mut changed = None;
            local(&mut || {changed = install()?; Ok(())}).map(|_|changed)
        };
        let changed = match result {
            Ok(changed) => changed,
            Err(error) => {
                if let Some(stage) = &mut stage { stage.restore()?; }
                return Err(error);
            }
        };
        if let Some(stage) = stage { stage.complete(); }
        Ok((changed, reason))
    }
}

fn rating_saved(file: bool, supported: bool, reason: Option<&str>) -> String {
    use crate::interface::tr;
    if file { return tr("파일에 평점을 저장했습니다.").to_owned(); }
    let saved = tr("북매니저 DB에 평점을 저장했습니다.");
    if let Some(reason) = reason.filter(|message| !message.is_empty()) {
        format!("{saved} {}", tr(reason))
    } else if !supported {
        format!("{saved} {}", tr("이 형식은 파일에 평점을 기록할 수 없습니다."))
    } else {
        saved.to_owned()
    }
}

struct StarState {
    score: u8,
    preview: u8,
    hover: u8,
    pressed: u8,
    reduced: bool,
    flash: Option<Instant>,
}

#[derive(Default)]
pub struct Draft {
    pub score: u8,
    pub hover: u8,
    flash: Option<Instant>,
    label_reveal: Option<Instant>,
    pressed: u8,
    stars: [stars::Motion; 5],
    pub edit_file: bool,
    backup: bool,
    generation: usize,
    source: Option<Source>,
    error: Option<String>,
}

impl Draft {
    fn pick(&mut self, score: u8, now: Instant) {
        self.pressed = 0;
        self.hover = 0;
        // The stars replay every time. The label is keyed by the score.
        if score != self.score { self.label_reveal = Some(now); }
        self.score = score;
        self.flash = Some(now);
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn moving(&self) -> bool {
        self.stars.iter().any(stars::Motion::moving)
            || self.flash.is_some_and(|start| start.elapsed().as_secs_f32() < 0.56)
            || self.label_reveal.is_some_and(|start| start.elapsed().as_secs_f32() < 0.22)
    }

    pub fn waiting(&self) -> bool { self.source.is_none() && self.error.is_none() }
}

impl Desk {
    pub fn rate_book(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.saving_catalog { return; }
        let Some(path) = self.lib.path(id) else {return;};
        let initial = self.lib.books[id].rating;
        let score = if initial == 0 { 0 } else { ((initial+5)/10).clamp(1,10) };
        let generation = self.rating.generation.wrapping_add(1);
        self.rating = Draft {
            score, generation, edit_file: publication::can_rate(&path) && (self.lib.shared.is_some() || self.lib.snapshot.is_none()),
            backup: self.backup_originals(),
            label_reveal: (score != 0).then(Instant::now),
            stars: std::array::from_fn(|i| stars::Motion::new(score as usize > i * 2)),
            ..Default::default()
        };
        self.placeholders.update(self.c, w, cx);
        self.pop(Menu::Rating(id),w,cx);
        self.request_cover(id,w,cx);
        self.rating_source(id,path,initial,cx);
    }

    fn rating_source(&mut self,id:usize,path:PathBuf,initial:u8,cx:&mut Context<Self>) {
        let generation = self.rating.generation;
        let link = self.lib.shared.clone();
        self.rating.error = None;
        let registered = id < self.lib.registered().len();
        let task = cx.background_spawn(async move {
            let source = Source::read(&path, link.as_ref(), initial)?;
            ensure!(!registered || source.db.as_ref().is_none_or(|row| row.values.is_some()), "등록된 도서가 아닙니다.");
            Ok::<_, anyhow::Error>(source)
        });
        cx.spawn(async move |view,cx| {
            let result = task.await;
            let _ = view.update(cx,|s,cx|{
                if s.menu != Menu::Rating(id) || s.rating.generation != generation { return; }
                match result {
                    Ok(source) => s.rating.source = Some(source),
                    Err(e) => s.rating.error = Some(e.to_string()),
                }
                cx.notify();
            });
        }).detach();
    }

    pub fn rating_key(&mut self,id:usize,key:&str,w:&mut Window,cx:&mut Context<Self>) {
        if self.saving_catalog {return;}
        let current = self.rating.score;
        match key {
            "escape" => { self.menu = Menu::None; self.restore_control(true, w, cx); }
            "enter" => self.save_rating(id,w,cx),
            "right" | "down" => self.select_rating(current.max(1) % 10 + 1),
            "left" | "up" => self.select_rating(if current <= 1 { 10 } else { current - 1 }),
            "space" => self.select_rating(current.max(1)),
            _ => return,
        }
        if matches!(key, "right" | "down" | "left" | "up") {
            self.focus_popup_option("rating-value", w, cx);
        }
        cx.notify();
    }

    fn select_rating(&mut self, score:u8) {
        if !self.saving_catalog {
            self.rating.pick(score, Instant::now());
        }
    }

    fn install_rated_file(&mut self,id:usize,file:Identity) {
        if let Some(db) = &mut self.lib.snapshot { db.measured_sizes.remove(&id); }
        let book = &mut self.lib.books[id];
        let old = book.size;
        book.size = file.size;
        book.modified_ms = (file.modified_time() * 1000.) as i64;
        let mut next = Some(book.folder);
        while let Some(dir) = next.and_then(|i|self.lib.folders.get_mut(i)) {
            dir.bytes = dir.bytes.saturating_sub(old).saturating_add(file.size);
            dir.latest = dir.latest.max(book.modified_ms / 1000);
            dir.disk_size = Default::default();
            next = dir.parent;
        }
    }

    pub fn save_rating(&mut self,id:usize,w:&mut Window,cx:&mut Context<Self>) {
        if self.pending || self.saving_catalog || self.menu != Menu::Rating(id) {return;}
        let Some(path) = self.lib.path(id) else {return;};
        let Some(source) = self.rating.source.clone() else {
            if self.rating.error.is_some() { self.rating_source(id,path,self.lib.books[id].rating,cx); }
            return;
        };
        let score = self.rating.score;
        if !(1..=10).contains(&score) { return; }
        let mut edited = Details::from(&self.lib.books[id]);
        edited.rating = score*10;
        let base = Details::original(&self.lib,id);
        let revision = self.lib.catalog_revision;
        let link = self.lib.shared.clone();
        let supported = publication::can_rate(&path);
        let edit_file = self.rating.edit_file;
        let backup = self.rating.backup;
        self.saving_catalog = true;
        self.rating.error = None;
        self.rating.hover = 0;
        self.keys.focus_dialog_root(w, cx);
        cx.notify();
        let task = cx.background_spawn(async move {
            let result = source.save(&path,score,backup,edit_file,link.as_ref(),|install|
                edited.save_with(&profile::root(),revision,&path,&base,install))?;
            Ok::<_,anyhow::Error>((edited,result))
        });
        cx.spawn_in(w,async move |view,cx| {
            let result = task.await;
            let _ = view.update_in(cx,|s,w,cx|{
                s.saving_catalog = false;
                match result {
                    Err(e) => {
                        s.rating.error = Some(crate::interface::translated!("평점을 저장하지 못했습니다. {}", crate::interface::tr(&e.to_string())));
                        cx.on_next_frame(w, |s,w,cx| s.focus_popup_option("rating-value", w, cx));
                    }
                    Ok((edited,(changed,reason))) => {
                        s.menu = Menu::None;
                        s.focus.focus(w,cx);
                        let status = rating_saved(changed.is_some(), supported, reason.as_deref());
                        if let Some(file) = changed { s.install_rated_file(id, file); }
                        s.catalog_updated(id,edited,w,cx);
                        s.restore_control(true, w, cx);
                        s.message(status,cx);
                    }
                }
                cx.notify();
            });
        }).detach();
    }
}

mod dialog;
mod stars;

#[::core::prelude::v1::test]
fn rating_feedback_describes_where_the_score_was_saved() {
    crate::interface::with_language(0, || {
        assert_eq!(rating_saved(true, true, None), "파일에 평점을 저장했습니다.");
        assert_eq!(rating_saved(false, true, None), "북매니저 DB에 평점을 저장했습니다.");
        assert_eq!(rating_saved(false, false, None),
            "북매니저 DB에 평점을 저장했습니다. 이 형식은 파일에 평점을 기록할 수 없습니다.");
        assert_eq!(rating_saved(false, true, Some("읽기 전용")), "북매니저 DB에 평점을 저장했습니다. 읽기 전용");
    });
}
