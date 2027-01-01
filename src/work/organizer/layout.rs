use super::*;
use crate::files::engine::{folded,valid};

#[derive(Default)]
pub struct Group {
    pub id:(String,String),
    pub title:String,
    pub originals: String,
    pub bytes: u64,
    pub files:Vec<usize>,
    pub count:usize,
    pub start:usize,
    children: Vec<(usize, usize)>,
    pub gaps_before: usize,
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Row {
    pub group:usize,
    pub at:Option<(usize,usize)>,
}

// Visible indices change whenever an earlier group folds. Keep selection and
// its range anchor relative to the group, in the order the user selected them.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
struct Position {
    group: usize,
    offset: usize,
}

#[derive(Default)]
pub struct Layout {
    pub groups:Vec<Group>,
    pub rows:Vec<Row>,
    pub max_count: usize,
    pub max_bytes: u64,
    pub gaps: usize,
    pub positions: Arc<HashMap<(usize, usize), (usize, usize)>>,
    pub collapsed:HashSet<(String,String)>,
    selected: indexmap::IndexSet<Position>,
    current: Position,
    anchor: Position,
    hidden: usize,
    pub len:usize,
    pub invalid:bool,
}

impl Layout {
    pub fn rebuild(&mut self,queue:&mut Queue,reset:bool) {
        if reset {self.collapsed.clear();}
        self.len=queue.files.len();
        self.invalid=false;
        self.groups.clear();
        self.max_count = 0;
        self.max_bytes = 0;
        let mut lookup=HashMap::new();
        let mut counts=HashMap::new();
        for (i,file) in queue.files.iter().enumerate() {
            let id=plan::group_key(&file.path,&file.org);
            let group=*lookup.entry(id.clone()).or_insert_with(||{
                *counts.entry(id.0.clone()).or_insert(0)+=1;
                let title = if file.org.series.is_empty() {
                    file.path.parent().map(names::folder).unwrap_or_default()
                } else { file.org.series.clone() };
                self.groups.push(Group{id,title,..Group::default()});
                self.groups.len()-1
            });
            let entry = &mut self.groups[group];
            if entry.originals.len() < 1024 {
                if !entry.files.is_empty() { entry.originals.push_str(", "); }
                entry.originals.push_str(&filename(&file.path));
            }
            entry.bytes = entry.bytes.saturating_add(file.stamp.size);
            entry.files.push(i);
            entry.children.extend((0..file.org.volumes.len()).map(|j| (i, j)));
            entry.count = entry.children.len();
        }
        self.collapsed.retain(|id|lookup.contains_key(id));
        let mut used=HashSet::new();
        // The displayed source can be a nested filename or the outer ZIP.
        // Keep queue order for numbering, cover attachment and output reservations.
        let order = &crate::interface::collation::folder_rail().base;
        let mut positions = HashMap::new();
        for (g, group) in self.groups.iter_mut().enumerate() {
            if group.count > 1 {
                let mut names = group.children.iter().map(|&(i, j)| {
                    let file = &queue.files[i];
                    (file.org.volumes[j].source_label(&file.path), (i, j))
                }).collect::<Vec<_>>();
                names.sort_by(|a, b| order.compare(&a.0, &b.0));
                for (child, (_, index)) in group.children.iter_mut().zip(names) {
                    *child = index;
                }
            }
            for (offset, &index) in group.children.iter().enumerate() {
                positions.insert(index, (g, offset + 1));
            }
            self.max_count = self.max_count.max(group.count);
            self.max_bytes = self.max_bytes.max(group.bytes);
            let first=&queue.files[group.files[0]];
            let dir=first.path.parent().unwrap();
            let automatic=if counts[&group.id.0]>1 && !first.org.series.is_empty() {
                let base=names::output_folder(&group.title);
                let mut name=base.clone();
                let mut n=1;
                while !used.insert((group.id.0.clone(),name.to_lowercase())) {
                    n+=1;
                    name=format!("{base} ({n})");
                }
                dir.join(name)
            } else {dir.to_owned()};
            for &i in &group.files {
                let item=&mut queue.files[i];
                if !item.org.manual {item.org.target.clone_from(&automatic);}
            }
        }
        self.positions = Arc::new(positions);
        self.clear_selection();
        self.build_rows();
        if reset {queue.scroll=UniformListScrollHandle::new();}
    }

    fn build_rows(&mut self) {
        self.rows.clear();
        self.gaps = 0;
        for (g,group) in self.groups.iter_mut().enumerate() {
            group.start=self.rows.len();
            group.gaps_before = self.gaps;
            self.rows.push(Row{group:g,at:None});
            if self.collapsed.contains(&group.id) {continue;}
            self.rows.extend(group.children.iter().map(|&at| Row { group: g, at: Some(at) }));
            self.gaps += usize::from(!group.children.is_empty());
        }
        self.hidden = if self.collapsed.is_empty() || !self.volumes_selected() { 0 } else {
            self.selected.iter().filter(|&&pos| self.visible(pos).is_none()).count()
        };
    }

    fn position(&self, index: usize) -> Position {
        let group = self.rows[index].group;
        Position { group, offset: index - self.groups[group].start }
    }

    fn visible(&self, pos: Position) -> Option<usize> {
        let index = self.groups.get(pos.group)?.start + pos.offset;
        self.rows.get(index).filter(|row| row.group == pos.group).map(|_| index)
    }

    pub fn active(&self) -> usize {
        self.visible(self.current).unwrap_or_else(|| self.groups.get(self.current.group).map_or(0, |g| g.start))
    }

    pub(super) fn adjacent(&self, down: bool, extend: bool) -> usize {
        if self.selected.is_empty() { return 0; }
        let index = self.active();
        if extend && self.rows[index].at.is_some() {
            // A volume range can span groups, but it never includes their headings.
            return if down {
                (index + 1..self.rows.len()).find(|&i| self.rows[i].at.is_some())
            } else {
                (0..index).rev().find(|&i| self.rows[i].at.is_some())
            }.unwrap_or(index);
        }
        if down { (index + 1).min(self.rows.len() - 1) } else { index.saturating_sub(1) }
    }

    pub fn is_selected(&self, index: usize) -> bool {
        self.selected.contains(&self.position(index))
    }

    pub fn volumes_selected(&self) -> bool {
        self.selected.first().is_some_and(|pos| pos.offset > 0)
    }

    pub fn selected_count(&self) -> usize { self.selected.len() - self.hidden }

    pub fn selected_volumes(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.selected.iter().filter_map(|&pos| self.rows[self.visible(pos)?].at)
    }

    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.hidden = 0;
        self.current = Position::default();
        self.anchor = self.current;
    }

    pub fn expand(&mut self, group: Option<usize>, show: bool) {
        for (i, g) in self.groups.iter().enumerate() {
            if group.is_some_and(|v| v != i) { continue; }
            if show { self.collapsed.remove(&g.id); } else { self.collapsed.insert(g.id.clone()); }
        }
        self.build_rows();
    }

    pub fn expand_selected(&mut self, show: bool) {
        for pos in &self.selected {
            let id = &self.groups[pos.group].id;
            if show { self.collapsed.remove(id); } else { self.collapsed.insert(id.clone()); }
        }
        self.build_rows();
    }

    pub fn select_groups(&mut self) {
        self.clear_selection();
        self.selected.extend((0..self.groups.len()).map(|group| Position { group, offset: 0 }));
        self.current = self.selected.last().copied().unwrap_or_default();
    }

    pub fn select(&mut self, i: usize, shift: bool, add: bool) {
        if i >= self.rows.len() { return; }
        let pos = self.position(i);
        let volume = pos.offset > 0;
        if shift && volume && self.anchor.offset > 0 && let Some(start) = self.visible(self.anchor) {
            self.selected.clear();
            self.hidden = 0;
            for index in start.min(i)..=start.max(i) {
                if self.rows[index].at.is_some() { self.selected.insert(self.position(index)); }
            }
            self.current = pos;
            return;
        }
        if !add || self.volumes_selected() != volume { self.clear_selection(); }
        self.anchor = pos;
        if self.selected.insert(pos) {
            self.current = pos;
        } else {
            self.selected.shift_remove(&pos);
            self.current = self.selected.last().copied().unwrap_or_default();
        }
    }

    pub fn select_area(&mut self, range: std::ops::Range<usize>, reverse: bool) {
        self.clear_selection();
        for index in range {
            if self.rows.get(index).is_some_and(|row| row.at.is_some()) {
                self.selected.insert(self.position(index));
            }
        }
        let active = if reverse { self.selected.first() } else { self.selected.last() };
        self.current = active.copied().unwrap_or_default();
        self.anchor = self.current;
    }

    pub fn selected_files(&self) -> HashSet<usize> {
        self.selected.iter().flat_map(|pos| self.groups[pos.group].files.iter().copied()).collect()
    }

    pub fn remove(&mut self, queue: &mut Queue, targets: &HashSet<usize>) -> bool {
        let Some(first) = self.groups.iter().position(|g| g.files.iter().any(|i| targets.contains(i))) else {
            return false;
        };
        let previous = self.groups[first].id.clone();
        let mut index = 0;
        queue.files.retain(|_| {
            index += 1;
            !targets.contains(&(index - 1))
        });
        queue.checked = queue.files.iter().filter(|f| f.checked).count();
        queue.revision += 1;
        queue.totals.set(None);
        self.rebuild(queue, false);
        // A checked subset can leave the original group in a different position.
        let next = self.groups.iter().find(|g| g.id == previous)
            .or_else(|| self.groups.get(first)).or_else(|| self.groups.last());
        queue.active = next.map(|group| group.files[0]);
        if let Some(group) = next {
            self.select(group.start, false, false);
        } else {
            queue.scroll = UniformListScrollHandle::new();
        }
        true
    }

    pub fn targets(&self,q:&Queue,group:Option<usize>)->Vec<usize> {
        self.groups.iter().enumerate().filter(|(i,_)|group.is_none_or(|g|g==*i))
            .flat_map(|(_,g)|g.files.iter().copied()).filter(|&i|group.is_some() || q.files[i].checked).collect()
    }

    pub fn path_rule(&self,q:&mut Queue,group:Option<usize>,choice:usize)->usize {
        let mut changed = 0;
        for (index, item) in self.groups.iter().enumerate() {
            if group.is_some_and(|g| g != index) { continue; }
            // Files grouped across spacing/case variants share the first series spelling.
            let title = names::output_folder(&q.files[item.files[0]].org.series);
            for &i in &item.files {
                let f = &mut q.files[i];
                if group.is_none() && !f.checked { continue; }
                let parent = f.path.parent().unwrap();
                f.org.target = match choice {
                    1 if title.is_empty() || title == "제목없음" => parent.join("제목없음_수정필요"),
                    1 => parent.join(&title),
                    2 => {
                        let name = names::stem(&f.path);
                        parent.join(match name.trim().trim_end_matches(['.', ' ']) {
                            "" | "." | ".." => "파일명_수정필요",
                            stem => stem,
                        })
                    }
                    _ => parent.to_owned(),
                };
                f.org.manual = true;
                changed += 1;
            }
        }
        changed
    }

    pub fn action(&self,q:&mut Queue,group:Option<usize>,action:usize)->usize {
        let targets=self.targets(q,group);
        let mut counts=HashMap::new();
        for &i in &targets {
            let plan=&q.files[i].org;
            *counts.entry(names::sequence_key(&plan.target)).or_insert(0usize)+=plan.volumes.len();
        }
        let mut sequence=HashMap::<PathBuf,usize>::new();
        for &i in &targets {
            let f=&mut q.files[i];
            let plan=&mut f.org;
            let tag=names::sequence_key(&plan.target);
            let total=counts[&tag];
            let counter=sequence.entry(tag).or_default();
            let n=plan.volumes.len();
            for volume in &mut plan.volumes {
                *counter+=1;
                let name = names::apply(action, &f.path, volume, n, (&plan.target, *counter, total));
                if !name.is_empty() {
                    volume.name = name;
                    volume.naming = match action {
                        0 | 1 if volume.naming == plan::Naming::Generated => plan::Naming::Generated,
                        2 | 3 | 5..=7 => plan::Naming::Generated,
                        _ => plan::Naming::Edited,
                    };
                }
            }
        }
        targets.len()
    }
}

#[derive(Clone,Debug)]
pub struct Desired {
    pub index:(usize,usize),
    pub source:PathBuf,
    pub path:PathBuf,
}

#[derive(Clone,Default)]
pub struct Output {
    pub path:PathBuf,
    pub conflict:bool,
}

pub fn desired(files:&[Source],format:&str)->Vec<Desired> {
    files.iter().enumerate().filter(|(_,file)|file.checked).flat_map(|(i,f)|{
        f.org.volumes.iter().enumerate().map(move|(j,v)|{
            Desired{index:(i,j),source:f.path.clone(),path:f.org.target.join(v.proposed(format))}
        })
    }).collect()
}

#[derive(Clone, Copy)]
pub(super) struct Conflict {
    pub group: usize,
    pub offset: usize,
    pub index: (usize, usize),
}

// Follow the visible groups even when the queue interleaves files from several series.
// A repeated draft introduces the original and the new row together. Existing files
// follow those pairs. This order never participates in assigning output filenames.
pub(super) fn conflict_order(requested: &[Desired], outputs: &HashMap<(usize, usize), Output>,
    positions: &HashMap<(usize, usize), (usize, usize)>) -> Vec<Conflict> {
    let mut warnings = requested.iter().filter(|item| outputs[&item.index].conflict)
        .map(|item| {
            let (group, offset) = positions[&item.index];
            (Conflict { group, offset, index: item.index }, &item.path)
        }).collect::<Vec<_>>();
    warnings.sort_unstable_by_key(|(row, _)| (row.group, row.offset));
    let mut order = Vec::with_capacity(warnings.len());
    let mut first = HashMap::<PathBuf, usize>::new();
    let mut singles = Vec::<Option<Conflict>>::new();
    for (row, path) in warnings {
        let key = folded(path);
        if let Some(&i) = first.get(&key) {
            if let Some(original) = singles[i].take() { order.push(original); }
            order.push(row);
        } else {
            first.insert(key, singles.len());
            singles.push(Some(row));
        }
    }
    order.extend(singles.into_iter().flatten());
    order
}

pub fn resolve(requested:&[Desired],cancel:impl Fn()->bool)->anyhow::Result<HashMap<(usize,usize),Output>> {
    use anyhow::{Context,ensure};
    let mut results = HashMap::<(usize,usize), Output>::new();
    let mut proposed = HashMap::new();
    let mut reserved=HashSet::new();
    let mut counters=HashMap::<PathBuf,usize>::new();
    for request in requested {
        ensure!(!cancel(),"작업 중단");
        let base=&request.path;
        let stem=names::stem(base);
        let suffix=intake::ext(base);
        ensure!(intake::archive(&suffix) && valid(stem.trim_end_matches('.')) && base.is_absolute() &&
            !base.components().any(|v|v==std::path::Component::ParentDir),"저장 경로 또는 파일명을 확인하세요.");
        let folder=base.parent().context("출력 폴더가 없습니다.")?;
        let mut path=base.clone();
        // Mark every repeated draft, including the first. Reserving the final
        // filenames still happens in input order, without overwriting files.
        let requested_key = folded(base);
        let mut conflict = if let Some(first) = proposed.get(&requested_key) {
            results.get_mut(first).expect("reserved output").conflict = true;
            true
        } else {
            proposed.insert(requested_key, request.index);
            false
        };
        loop {
            ensure!(!cancel(),"작업 중단");
            ensure!(valid(&filename(&path)),"출력 파일명이 너무 깁니다.");
            let id=folded(&path);
            if !reserved.contains(&id) {
                // Any volume may reuse its own source, never a generated suffix.
                if path == *base && snapshot::key(&path) == snapshot::key(&request.source) {
                    path=request.source.clone();
                    reserved.insert(id);
                    break;
                }
                if !path.try_exists().context("저장 폴더를 읽을 수 없습니다.")? && !path.is_symlink() {
                    reserved.insert(id);
                    break;
                }
            }
            conflict=true;
            let counter=counters.entry(folded(base)).or_default();
            *counter+=1;
            ensure!(*counter<=1_000_000,"같은 이름의 파일이 너무 많습니다.");
            path=folder.join(format!("{stem}_{counter}.{suffix}"));
        }
        results.insert(request.index,Output{path,conflict});
    }
    Ok(results)
}
