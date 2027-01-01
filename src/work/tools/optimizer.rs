//! Never send optimizer paths through metadata collection: even an arbitrary,
//! unregistered file is a valid target, and its raw spelling is significant.
use super::*;
use crate::files::engine::{self,Change,Plan,Remap,Version};
use anyhow::{Context as _,Result,ensure};

mod names;
mod scan;
mod panel;
mod table;
mod actions;
mod dialogs;
#[cfg(test)]
mod tests;
#[cfg(feature="visual-checks")]
mod probe;
use scan::{Listing,Rules,Scope,State};

const PAGE:usize=150;

fn name_label(key: &'static str) -> &'static str {
    let [en, ja] = match key {
        "하위 폴더 포함" => ["Include subfolders", "サブフォルダを含める"],
        "숨김 항목 포함" => ["Include dotfiles", "隠し項目を含める"],
        "백업 포함" => ["Include backups", "バックアップを含める"],
        "변경할 파일명이 없습니다." => ["No filenames to change.", "変更するファイル名はありません。"],
        "직접 수정" => ["Edited", "手動修正"],
        "확인 필요" => ["Review", "要確認"],
        "최적화 실행" => ["Optimize", "最適化を実行"],
        "최근 결과" => ["Last results", "前回の結果"],
        _ => return interface::tr(key),
    };
    [key, en, ja][interface::current()]
}

struct Group {
    folder:PathBuf,
    files:std::ops::Range<usize>,
    ready:usize,
    checked:usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Line {Folder(usize),Item(usize)}

use crate::work::results::{LogEntry, Outcome, Report};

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
    pages: Vec<usize>,
    conflicts: usize,
    pub(super) checking: bool,
    revision: u64,
    editing: Option<usize>,
    options: ScrollHandle,
    table_focus: FocusHandle,
    edit_origin: FocusHandle,
    removed: layout::RowGap,
    page_origin: FocusHandle,
    checked:usize,
    ready:usize,
    page:usize,
    active:Option<usize>,
    scroll: ScrollHandle,
    custom:Entity<TextInput>,
    edit:Entity<TextInput>,
    undo:Option<String>,
    report:Option<Report>,
    undo_notice: Option<Report>,
}

impl Optimizer {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        let custom=cx.new(|cx|TextInput::single_line("txt, zip, cbz",cx));
        let edit=cx.new(|cx|TextInput::single_line("새 파일명",cx));
        cx.observe(&custom,|s,field,cx|{
            let tool = &mut s.work.tools.optimizer;
            let text = &field.read(cx).content;
            if text.as_ref() != tool.rules.custom {
                tool.change_rules(|r| r.custom = text.to_string());
            }
            cx.notify();
        }).detach();
        cx.observe(&edit,|_,_,cx|cx.notify()).detach();
        Self{paths:vec![],offer:None,rules:Rules::default(),previous:None,stale:false,list:Default::default(),groups:vec![],
            folded:HashSet::new(),ignored:HashSet::new(),lines:vec![],checked:0,ready:0,page:0,active:None,
            removed: layout::RowGap::default(), page_origin: cx.focus_handle().tab_stop(false),
            scroll: ScrollHandle::new(), table_focus: cx.focus_handle().tab_stop(true), edit_origin: cx.focus_handle().tab_stop(false), custom, edit, undo: None, report: None, undo_notice: None,
            pages: vec![0], conflicts: 0, checking: false, revision: 0, editing: None, options: ScrollHandle::new() }
    }

    pub(super) fn clear(&mut self) {
        self.undo = None;
        self.report = None;
        self.undo_notice = None;
        self.clear_preview();
    }

    fn clear_preview(&mut self) {
        self.removed = layout::RowGap::default();
        self.editing = None;
        self.scroll = ScrollHandle::new();
        self.paths.clear();
        self.offer=None;
        self.previous=None;
        self.stale=false;
        self.list=Listing::default();
        self.ignored.clear();
        self.folded.clear();
        self.rebuild();
    }

    fn change_rules(&mut self, change: impl FnOnce(&mut Rules)) {
        change(&mut self.rules);
        // A scan belongs to the original set of options. Once changed, even
        // restoring every checkbox requires a fresh scan before applying it.
        self.stale |= self.previous.as_ref().is_some_and(|v| v != &self.rules);
    }

    fn modified(&self)->bool {
        self.stale || self.previous.as_ref().is_some_and(|v|v!=&self.rules)
    }

    pub(super) fn remap(&mut self,map:&Remap) {
        for path in &mut self.paths {map.update(path);}
        self.ignored=std::mem::take(&mut self.ignored).into_iter().map(|mut p|{map.update(&mut p);p}).collect();
        if self.list.rows.iter().any(|r|map.find(&r.path).is_some()) {self.stale=true;}
    }

    fn pages(&self) -> usize { self.pages.len() }

    fn visible(&self) -> &[Line] {
        let end = self.pages.get(self.page + 1).copied().unwrap_or(self.lines.len());
        &self.lines[self.pages[self.page]..end]
    }

    fn rebuild(&mut self) {
        self.list.conflicts();
        self.layout();
    }

    fn layout(&mut self) {
        self.groups.clear();
        self.lines.clear();
        self.pages.clear();
        self.pages.push(0);
        self.conflicts = 0;
        self.checking = false;
        let mut visible = 0;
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
                self.conflicts += usize::from(rows[end].duplicate || rows[end].state == State::Occupied);
                self.checking |= matches!(rows[end].state, State::Checking(_));
                checked+=usize::from(rows[end].checked);
                ready+=usize::from(rows[end].valid());
                end+=1;
            }
            // Pagination counts files. A collapsed folder occupies one position.
            // A group spanning two pages needs its heading on both pages.
            let folded = self.folded.contains(folder);
            for row in i..if folded { i + 1 } else { end } {
                let first = visible % PAGE == 0;
                if first && visible > 0 { self.pages.push(self.lines.len()); }
                if row == i || first { self.lines.push(Line::Folder(self.groups.len())); }
                if !folded { self.lines.push(Line::Item(row)); }
                visible += 1;
            }
            self.groups.push(Group{folder:folder.to_owned(),files:i..end,ready,checked});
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

    fn exclude_row(&mut self, line: Line, w: &mut Window, cx: &mut Context<Desk>) {
        let visible = self.visible();
        let Some(mut slot) = visible.iter().position(|v| *v == line) else { return; };
        let mut retained_group = None;
        if matches!(line, Line::Item(_)) && slot > 0 && let Line::Folder(group) = visible[slot - 1] {
            if self.groups[group].files.len() == 1 {
                // The final file takes the group heading out of the tab order too.
                slot -= 1;
            } else {
                retained_group = Some(Line::Folder(group));
            }
        }
        let page = self.page;
        self.exclude(Some(line));
        let count = self.visible().len();
        if self.page != page {
            self.scroll = ScrollHandle::new();
            // A group spanning pages retains its heading when the last
            // page empties. Its new first row follows the old position.
            slot = self.visible().iter().position(|v| Some(*v) == retained_group).map_or(count, |i| i + 1);
        }
        self.removed.leave_at(slot.min(count), w, cx);
    }

    fn exclude(&mut self,line:Option<Line>) {
        self.editing = None;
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
        self.removed = layout::RowGap::default();
        self.editing = None;
        self.page=page.min(self.pages()-1);
        self.scroll = ScrollHandle::new();
        self.active=None;
    }
}

impl Desk {
    pub(super) fn optimizer_tick(&mut self, w: &Window, cx: &mut Context<Self>) {
        let tool = &self.work.tools.optimizer;
        if tool.editing.is_some() && !tool.edit.focus_handle(cx).is_focused(w) {
            self.commit_name_edit(cx);
        }
    }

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
        self.commit_name_edit(cx);
        let tool = &mut self.work.tools.optimizer;
        if tool.checking { return; }
        let rescan = paths.is_empty();
        let roots=if replace {paths} else {intake::unique(tool.paths.iter().cloned().chain(paths),true)};
        if roots.is_empty() {return;}
        if tool.rules.validate().is_err() {
            tool.clear_preview();
            tool.paths = roots;
            tool.stale = true;
            cx.notify();
            return;
        }
        let reset = replace || tool.modified() || rescan;
        let (omit,old)=if reset {(Default::default(),vec![])} else {(tool.ignored.clone(),tool.list.rows.clone())};
        let rules=tool.rules.clone();
        self.intake_job("분리된 한글 파일명을 검사하고 있습니다",w,cx,move |p|{
            let list=Listing::scan(&roots,&rules,&omit,old,&p)?;
            ensure!(p.finish(),"검사를 중단했습니다.");
            Ok((roots,rules,list))
        },move |s,(paths,rules,list),_,cx|{
            let tool=&mut s.work.tools.optimizer;
            if reset { tool.clear_preview(); }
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
