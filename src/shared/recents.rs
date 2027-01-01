//! Merge individual edits with the latest lists under legacy2's settings lock.
//! A clear removes only the entries the user actually saw.
use super::*;
use crate::{Desk,navigation::{history_key,path_list}};
use gpui::{AppContext,Context as ViewContext};
use std::collections::{HashSet,VecDeque};

#[derive(Clone,Copy,PartialEq)]
enum List { Query, Path }

impl List {
    fn key(self)->&'static str {
        match self {Self::Query=>"folder_search_history",Self::Path=>"folder_goto_history"}
    }

    fn compare(self,value:&str)->String {
        match self {Self::Query=>value.to_owned(),Self::Path=>history_key(Path::new(value))}
    }
}

#[derive(Clone)]
enum Change {
    Add(String),
    Remove(Vec<String>),
}

#[derive(Clone)]
pub(crate) struct Edit(List,Change);

impl Edit {
    pub(crate) fn search(value:&str)->Self {Self(List::Query,Change::Add(value.to_owned()))}
    pub(crate) fn forget(values:Vec<String>)->Self {Self(List::Query,Change::Remove(values))}
    pub(crate) fn visit(folder:&Path)->Self {Self(List::Path,Change::Add(folder.to_string_lossy().into_owned()))}
    pub(crate) fn clear(paths:Vec<PathBuf>)->Self {Self(List::Path,Change::Remove(strings(paths)))}

    fn apply(&self,mut entries:Vec<String>)->Vec<String> {
        let mut seen=HashSet::new();
        match &self.1 {
            Change::Add(value)=>entries.insert(0,value.clone()),
            Change::Remove(keys)=>seen.extend(keys.iter().map(|s|self.0.compare(s))),
        }
        entries.into_iter().map(|s|s.trim().to_owned()).filter(|s|!s.is_empty() && seen.insert(self.0.compare(s)))
            .take(if self.0==List::Query {20} else {15}).collect()
    }
}

fn strings(paths:Vec<PathBuf>)->Vec<String> {
    paths.into_iter().map(|p|p.to_string_lossy().into_owned()).collect()
}

impl Shared {
    fn same_history(&self,other:&Self)->bool {
        self.0.source==other.0.source
    }

    pub(super) fn save_history(&self,edit:&Edit)->Result<Saved> {
        let mut settings=self.settings()?;
        let key=edit.0.key();
        let values=match &settings.value[key] {
            Value::Null=>vec![],
            Value::Array(a)=>a.iter().map(|v|v.as_str().map(str::to_owned)
                .context("기존 기록의 형식을 확인하세요.")).collect::<Result<Vec<_>>>()?,
            _=>anyhow::bail!("기존 기록의 형식을 확인하세요."),
        };
        let next=edit.apply(values);
        settings.value[key]=serde_json::to_value(&next)?;
        let (before,after)=settings.commit_history()?;
        Ok(Saved{next,before,after})
    }
}

pub(super) struct Saved {
    next:Vec<String>,
    before:import::Identity,
    after:Option<import::Identity>,
}

#[derive(Default)]
pub(crate) struct Saves {
    writing:bool,
    pub(crate) serial:u64,
    drained:Option<tokio::sync::oneshot::Sender<()>>,
    pending:VecDeque<(Shared,Edit,Vec<String>)>,
}

impl Desk {
    pub(crate) fn history_writing(&self)->bool {self.history_saves.writing}

    // switch_catalog admits only one request at a time. Wait for queued
    // settings commits before reading the live catalog without blocking GPUI.
    pub(crate) fn wait_history(&mut self)->Option<tokio::sync::oneshot::Receiver<()>> {
        if !self.history_writing() {return None;}
        let (sent,ready)=tokio::sync::oneshot::channel();
        self.history_saves.drained=Some(sent);
        Some(ready)
    }

    fn current_history(&self,list:List)->Vec<String> {
        match list {
            List::Query=>self.lib.searches.clone(),
            List::Path=>strings(self.path_history()),
        }
    }

    fn show_history(&mut self,list:List,values:Vec<String>) {
        match list {
            List::Query=>self.lib.searches=values,
            List::Path=>{
                let paths=path_list(values.into_iter().map(PathBuf::from));
                if self.lib.shared.is_some() {
                    if let Some(snapshot)=&mut self.lib.snapshot {
                        snapshot.display.browse.folder_goto_history=paths;
                    }
                } else {
                    self.workspace.path_history=Some(paths);
                    self.workspace.changed=true;
                }
            }
        }
    }

    pub(crate) fn edit_history(&mut self,edit:Edit,cx:&mut ViewContext<Self>) {
        if let Change::Add(text)=&edit.1 && (text.len()>32768 || text.trim().is_empty()) {
            self.message("검색어나 이동 경로가 너무 길어 기록하지 못했습니다.",cx);
            return;
        }
        let before=self.current_history(edit.0);
        self.show_history(edit.0,edit.apply(before.clone()));
        if let Some(link)=self.lib.shared.clone() {
            self.history_saves.serial=self.history_saves.serial.wrapping_add(1);
            self.history_saves.pending.push_back((link,edit,before));
            self.save_next_history(cx);
        }
        cx.notify();
    }

    fn save_next_history(&mut self,cx:&mut ViewContext<Self>) {
        if self.history_saves.writing {return;}
        let Some((link,edit,_))=self.history_saves.pending.front() else {
            if let Some(done)=self.history_saves.drained.take() {let _=done.send(());}
            return;
        };
        let (target,change)=(link.clone(),edit.clone());
        self.history_saves.writing=true;
        let task=cx.background_spawn(async move {target.save_history(&change)});
        cx.spawn(async move |desk,cx| {
            let result=task.await;
            let _=desk.update(cx,|s,cx| {
                s.history_saves.writing=false;
                let Some((link,edit,original))=s.history_saves.pending.pop_front() else {return};
                let active=s.lib.shared.as_ref().is_some_and(|l|link.same_history(l));
                let mut values=match result {
                    Ok(saved)=>{
                        if active && let Some(version)=&mut s.lib.source_version {
                            version.accept_history(saved.before,saved.after);
                        }
                        saved.next
                    }
                    Err(_)=>{
                        s.message(match edit.0 {
                            List::Query => "검색 기록을 저장하지 못했습니다.",
                            List::Path => "최근 이동 경로를 저장하지 못했습니다. F5로 다시 확인하세요.",
                        }, cx);
                        original
                    }
                };
                // Keep later clicks visible and give them the correct rollback state.
                for (target,next,previous) in &mut s.history_saves.pending {
                    if edit.0==next.0 && target.same_history(&link) {
                        previous.clone_from(&values);
                        values=next.apply(values);
                    }
                }
                if active {s.show_history(edit.0,values);}
                s.save_next_history(cx);
                cx.notify();
            });
        }).detach();
    }
}
