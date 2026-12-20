//! Never send optimizer paths through metadata collection: even an arbitrary,
//! unregistered file is a valid target, and its raw spelling is significant.
use super::*;
use crate::files::engine::{self,Change,Plan,Remap,Version};
use anyhow::{Context as _,Result,ensure};

mod names;
mod scan;
mod panel;
mod actions;
mod dialogs;
#[cfg(test)]
mod tests;
#[cfg(feature="visual-checks")]
mod probe;
use scan::{Listing,Rules,Scope,State};

const PAGE:usize=150;

struct Group {
    folder:PathBuf,
    files:std::ops::Range<usize>,
    ready:usize,
    checked:usize,
}

#[derive(Clone,Copy)]
enum Line {Folder(usize),Item(usize)}

struct Report {
    title:String,
    logs:Vec<(PathBuf,String,bool)>,
    stopped:usize,
}

pub(super) struct Optimizer {
    pub(super) paths:Vec<PathBuf>,
    pub(super) offer:Option<Vec<PathBuf>>,
    rules:Rules,
    previous:Option<Rules>,
    stale:bool,
    list:Listing,
    groups:Vec<Group>,
    folded:HashSet<PathBuf>,
    ignored:HashSet<PathBuf>,
    lines:Vec<Line>,
    checked:usize,
    ready:usize,
    page:usize,
    active:Option<usize>,
    scroll:UniformListScrollHandle,
    custom:Entity<TextInput>,
    edit:Entity<TextInput>,
    undo:Option<String>,
    report:Option<Report>,
}

impl Optimizer {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        let custom=cx.new(|cx|TextInput::new("txt, epub, cbz",cx));
        let edit=cx.new(|cx|TextInput::new("새 파일명",cx));
        cx.observe(&custom,|s,field,cx|{
            s.work.tools.optimizer.rules.custom=field.read(cx).content.to_string();
            cx.notify();
        }).detach();
        cx.observe(&edit,|_,_,cx|cx.notify()).detach();
        Self{paths:vec![],offer:None,rules:Rules::default(),previous:None,stale:false,list:Default::default(),groups:vec![],
            folded:HashSet::new(),ignored:HashSet::new(),lines:vec![],checked:0,ready:0,page:0,active:None,
            scroll:UniformListScrollHandle::new(),custom,edit,undo:None,report:None}
    }

    pub(super) fn clear(&mut self) {
        self.paths.clear();
        self.offer=None;
        self.previous=None;
        self.stale=false;
        self.list=Listing::default();
        self.ignored.clear();
        self.folded.clear();
        self.undo=None;
        self.report=None;
        self.rebuild();
    }

    fn modified(&self)->bool {
        self.stale || self.previous.as_ref().is_some_and(|v|v!=&self.rules)
    }

    pub(super) fn remap(&mut self,map:&Remap) {
        for path in &mut self.paths {map.update(path);}
        self.ignored=std::mem::take(&mut self.ignored).into_iter().map(|mut p|{map.update(&mut p);p}).collect();
        if self.list.rows.iter().any(|r|map.find(&r.path).is_some()) {self.stale=true;}
    }

    fn pages(&self)->usize {self.lines.len().div_ceil(PAGE).max(1)}

    fn rebuild(&mut self) {
        self.list.conflicts();
        self.layout();
    }

    fn layout(&mut self) {
        self.groups.clear();
        self.lines.clear();
        self.ready=0;
        self.checked=0;
        let mut i=0;
        let rows=&self.list.rows;
        while i<rows.len() {
            let folder=rows[i].path.parent().unwrap_or(Path::new(""));
            let mut end=i;
            let mut ready=0;
            let mut checked=0;
            while end<rows.len() && rows[end].path.parent()==Some(folder) {
                checked+=usize::from(rows[end].checked);
                ready+=usize::from(rows[end].valid());
                end+=1;
            }
            self.lines.push(Line::Folder(self.groups.len()));
            self.groups.push(Group{folder:folder.to_owned(),files:i..end,ready,checked});
            if !self.folded.contains(folder) {self.lines.extend((i..end).map(Line::Item));}
            self.ready+=ready;
            self.checked+=checked;
            i=end;
        }
        self.page=self.page.min(self.pages()-1);
        self.active=self.active.filter(|i|*i<rows.len());
    }

    fn select(&mut self,target:Option<Line>) {
        let (indices,on)=match target {
            Some(Line::Item(i))=>(i..i+1,!self.list.rows[i].checked),
            Some(Line::Folder(i))=>{
                let g=&self.groups[i];
                (g.files.clone(),g.checked!=g.ready)
            }
            None=>(0..self.list.rows.len(),self.checked!=self.ready),
        };
        if let Some(Line::Item(i))=target {
            let row=&mut self.list.rows[i];
            if !row.valid() {return;}
            let group=self.groups.partition_point(|g|g.files.end<=i);
            row.checked=on;
            if on {self.checked+=1;self.groups[group].checked+=1;}
            else {self.checked-=1;self.groups[group].checked-=1;}
            return;
        }
        for i in indices {self.list.rows[i].checked=on && self.list.rows[i].valid();}
        if let Some(Line::Folder(i))=target {
            let group=&mut self.groups[i];
            self.checked-=group.checked;
            group.checked=if on {group.ready} else {0};
            self.checked+=group.checked;
        } else {
            self.checked=if on {self.ready} else {0};
            for group in &mut self.groups {group.checked=if on {group.ready} else {0};}
        }
    }

    fn exclude(&mut self,line:Option<Line>) {
        let range=line.map(|v|match v {Line::Item(i)=>i..i+1,Line::Folder(i)=>self.groups[i].files.clone()});
        let mut i=0;
        self.list.rows.retain(|r|{
            let remove=range.as_ref().map_or(r.checked,|set|set.contains(&i));
            if remove {self.ignored.insert(r.path.clone());}
            i+=1;
            !remove
        });
        self.active=None;
        self.rebuild();
    }

    fn show(&mut self,page:usize) {
        self.page=page.min(self.pages()-1);
        self.scroll=UniformListScrollHandle::new();
        self.active=None;
    }
}

impl Desk {
    pub(super) fn optimizer_intake(&mut self,launch:Launch,w:&mut Window,cx:&mut Context<Self>) {
        let paths=intake::unique(launch.paths,true);
        if paths.is_empty() {self.message("검사할 폴더나 파일을 선택하세요.",cx);return;}
        let tool=&mut self.work.tools.optimizer;
        if launch.folder && !tool.paths.is_empty() {
            tool.offer=Some(paths);
            self.pop(Menu::ToolReceive,w,cx);
        } else {self.start_name_scan(paths,launch.replace,w,cx);}
    }

    fn start_name_scan(&mut self,paths:Vec<PathBuf>,replace:bool,w:&mut Window,cx:&mut Context<Self>) {
        let tool=&self.work.tools.optimizer;
        if let Err(e)=tool.rules.validate() {self.message(e.to_string(),cx);return;}
        let roots=if replace {paths} else {intake::unique(tool.paths.iter().cloned().chain(paths),true)};
        if roots.is_empty() {return;}
        let (omit,old)=if replace {(Default::default(),vec![])} else {(tool.ignored.clone(),tool.list.rows.clone())};
        let rules=tool.rules.clone();
        self.intake_job("분리된 한글 파일명을 검사하고 있습니다",w,cx,move |p|{
            let list=Listing::scan(&roots,&rules,&omit,old,&p)?;
            ensure!(p.finish(),"검사를 중단했습니다.");
            Ok((roots,rules,list))
        },move |s,(paths,rules,list),_,cx|{
            let tool=&mut s.work.tools.optimizer;
            if replace {tool.clear();}
            tool.paths=paths;
            tool.previous=Some(rules);
            tool.stale=false;
            tool.list=list;
            tool.show(0);
            tool.layout();
            if tool.list.rows.is_empty() && tool.list.errors.is_empty() {s.message("변경할 파일명이 없습니다.",cx);}
        });
    }

    pub(super) fn receive_name_paths(&mut self,replace:bool,w:&mut Window,cx:&mut Context<Self>) {
        if let Some(paths)=self.work.tools.optimizer.offer.take() {
            self.dismiss_tool_menu(w,cx);
            self.start_name_scan(paths,replace,w,cx);
        }
    }
}
