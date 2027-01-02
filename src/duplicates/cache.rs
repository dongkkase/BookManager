//! Interoperate with legacy2's a_path / match_data cache. Filenames, sizes and
//! similarity scores are hints. A cached candidate must still be a real book.
use super::*;
use anyhow::{Result,ensure};
use rusqlite::{OptionalExtension,params};
use serde_json::{json,Value};
use crate::{shared::Shared,work};

fn inside(path:&Path,roots:&[PathBuf])->bool {
    if !path.is_absolute() || !shared::scan::supported(path) || path.components().any(|p|p==std::path::Component::ParentDir) {return false;}
    let path=scan::key(path);
    roots.iter().any(|r|path.starts_with(r))
}

fn save(link:&Shared,report:&Report,progress:&work::Progress)->Result<usize> {
    let roots=link.registrations()?.iter().map(|v|scan::key(&v.path)).collect::<Vec<_>>();
    let groups=report.subjects.iter().map(|s|(s.id,s)).collect::<HashMap<_,_>>();
    let mut updates=Vec::new();
    let mut bytes=0usize;
    for (i,(id,path)) in report.verified.iter().enumerate() {
        if i.is_multiple_of(128) {
            ensure!(!progress.stopped(),"저장을 중단했습니다.");
            progress.mark("도서 경로와 크기 확인","",i,report.verified.len());
        }
        if !inside(path,&roots) {continue;}
        let Some(stamp)=import::identity(path)? else {continue;};
        let mut matches=Vec::new();
        if let Some(subject)=groups.get(id) {
            if subject.size!=stamp.size {continue;}
            for (file,score) in report.matches(subject) {
                if !inside(&file.path,&roots) {continue;}
                ensure!(matches.len()<10000,"중복 후보가 너무 많습니다. 비교 대상을 줄이세요.");
                matches.push(json!({"path":file.path,"folder":file.path.parent(),"name":file.path.file_name().and_then(|n|n.to_str()),
                    "size":file.size,"ratio":f64::from(score)/10.}));
            }
        }
        let raw=serde_json::to_string(&json!({"full_path":path,"path":path,"size":stamp.size,"mtime":stamp.modified_time(),
            "dup_count":matches.len(),"max_ratio":matches.first().map_or(json!(0),|v|v["ratio"].clone()),"duplicate_matches":matches}))?;
        bytes+=raw.len();
        ensure!(bytes<=64*1024*1024 && raw.len()<=4*1024*1024,"결과가 너무 큽니다. 대상 도서를 나눠서 저장하세요.");
        updates.push((scan::key(path),raw));
    }
    ensure!(progress.finish(),"저장을 중단했습니다.");
    link.write(|db|{
        let mut put=db.prepare("INSERT INTO dup_cache(a_path,match_data) VALUES(?1,?2) ON CONFLICT(a_path) DO UPDATE SET match_data=excluded.match_data")?;
        for (path,data) in &updates {put.execute(params![path.to_str(),data])?;}
        Ok(updates.len())
    })
}

fn read(link:&Shared,targets:&[(usize,PathBuf)],progress:&work::Progress)->Result<Report> {
    let roots=link.registrations()?.iter().map(|v|scan::key(&v.path)).collect::<Vec<_>>();
    let db=link.read()?;
    let mut get=db.prepare("SELECT match_data FROM dup_cache WHERE a_path IN (?1,?2) AND length(match_data)<=4194304 ORDER BY a_path=?1 DESC LIMIT 1")?;
    let mut result=Report::default();
    let mut seen=HashSet::new();
    for (i,(id,path)) in targets.iter().enumerate() {
        if i.is_multiple_of(128) {
            progress.mark("저장한 후보 확인","",i,targets.len());
            ensure!(!progress.stopped(),"불러오기를 중단했습니다.");
        }
        let normalized=scan::key(path);
        if !inside(path,&roots) || !seen.insert(normalized.clone()) {continue;}
        let Some(raw)=get.query_row(params![normalized.to_str(),path.to_string_lossy().nfc().collect::<String>()],
            |r|r.get::<_,String>(0)).optional()? else {continue;};
        let Ok(data)=serde_json::from_str::<Value>(&raw) else {continue;};
        let Some(list)=data["duplicate_matches"].as_array().or_else(||data.as_array()) else {continue;};
        let Ok(Some(stamp))=import::identity(path) else {continue;};
        if data["size"].as_u64().is_some_and(|n|n!=stamp.size)
            || data["mtime"].as_f64().is_some_and(|v|(v-stamp.modified_time()).abs()>0.002) {continue;}
        let mut hits=Vec::new();
        let mut other=HashSet::new();
        for candidate in list.iter().take(10000) {
            ensure!(!progress.stopped(),"불러오기를 중단했습니다.");
            let Some(file)=candidate["path"].as_str().map(Path::new) else {continue;};
            let Some(score)=candidate["ratio"].as_f64().filter(|n|(70.0..=100.0).contains(n)) else {continue;};
            if !inside(file,&roots) || scan::key(file)==normalized || !other.insert(scan::key(file)) {continue;}
            let Ok(Some(info))=import::identity(file) else {continue;};
            if candidate["size"].as_u64().is_some_and(|n|n!=info.size) {continue;}
            ensure!(result.files.len()<250000,"후보가 너무 많습니다. 범위를 좁혀 주세요.");
            hits.push((result.files.len(),(score*10.).round() as u16));
            result.files.push(scan::File{path:file.to_owned(),size:info.size,source:None});
        }
        if !hits.is_empty() {
            result.subjects.push(scan::Subject{id:*id,size:stamp.size,group:result.hits.len()});
            result.hits.push(hits);
        }
        result.verified.push((*id,path.clone()));
    }
    result.checked=result.verified.len();
    result.skipped=targets.len()-result.checked;
    Ok(result)
}

impl Desk {
    fn cache_target(&self)->Option<Shared> {
        if self.automated && !runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false) {return None;}
        self.lib.shared.clone()
    }

    pub(crate) fn save_matches(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(link)=self.cache_target() else {return;};
        let Some(report)=self.duplicates.as_ref().and_then(|d|d.result.clone()) else {return;};
        self.run_job("중복 검사 결과 저장",w,cx,move|progress|save(&link,&report,&progress),|s,count,_,cx|{
            s.message(crate::interface::translated!("등록한 도서 {}권의 중복 검사 결과를 저장했습니다.",number(count)),cx);
        });
    }

    pub(crate) fn load_matches(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(link)=self.lib.shared.clone() else {return;};
        let Some(d)=&self.duplicates else {return;};
        let targets=d.targets.iter().filter_map(|i|self.lib.path(*i).map(|path|(*i,path))).collect::<Vec<_>>();
        let ids=d.targets.clone();
        let (scope, target) = (d.scope, d.target);
        self.run_job("저장한 중복 후보 열기",w,cx,move|progress|read(&link,&targets,&progress),move|s,report,_,cx|{
            let roots=s.lib.connections().into_iter().map(|r|(r,true)).collect::<Vec<_>>();
            let mut dialog = Dialog::new(scope, target, ids);
            dialog.roots=roots.clone();
            s.menu=Menu::Duplicates;
            if report.verified.is_empty() {dialog.warning=Some("현재 목록에 저장된 결과가 없습니다.".into());}
            else {
                let report=Arc::new(report);
                dialog.result=Some(report.clone());
                dialog.stored=true;
                s.apply_matches(report,roots,true);
            }
            s.duplicates=Some(dialog);
            cx.notify();
        });
    }

    pub fn confirm_clear_duplicates(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        col().p(px(10.)).gap(px(13.))
            .child(div().text_size(px(13.)).line_height(px(21.)).text_color(rgb(c.muted))
                .child("두 앱에서 저장한 중복 검사 결과를 모두 삭제합니다. 도서 파일, 라이브러리 색인, 독서 기록은 유지됩니다."))
            .child(row().justify_end().gap(px(7.))
                .child(button(outline(c).child(label("취소",12.,620.,c.ink)),"cancel-dup-clear",c,cx,
                    |s,w,cx|{s.menu=Menu::None;s.focus.focus(w,cx);}))
                .child(button(chip("Trash2","결과 비우기",c),"confirm-dup-clear",c,cx,Self::clear_matches)))
    }

    pub(crate) fn clear_matches(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu!=Menu::ClearDuplicates {return;}
        let Some(link)=self.cache_target() else {return;};
        let clear = move || link.write(|db|Ok(db.execute("DELETE FROM dup_cache",[])?));
        if self.prefs.confirming_library_cache() {
            self.clear_preference_matches(clear, w, cx);
            return;
        }
        self.run_job("중복 검사 결과 비우기",w,cx,move|progress|{
            ensure!(progress.finish(),"작업을 중단했습니다.");
            clear()
        },|s,count,w,cx|{
            s.stop_matching(w,cx);
            s.message(crate::interface::translated!("저장한 중복 검사 결과 {}건을 비웠습니다.",number(count)),cx);
        });
    }
}
