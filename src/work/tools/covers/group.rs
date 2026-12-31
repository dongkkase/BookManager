use super::*;

#[derive(Clone,Copy,PartialEq)]
pub(super) enum Row {Group(usize),File(usize)}

pub(super) struct Group {
    pub path:PathBuf,
    pub indexes:Vec<usize>,
    pub count:usize,
}

#[derive(Default)]
pub(super) struct Groups {
    pub items:Vec<Group>,
    pub rows:Vec<Row>,
    headers: Vec<usize>,
    pub index:HashMap<PathBuf,usize>,
    pub closed:HashSet<PathBuf>,
    pub positions:HashMap<usize,usize>,
}

impl Groups {
    pub fn build(&mut self,q:&Queue) {
        self.index.clear();
        self.items.clear();
        for (i,file) in q.files.iter().enumerate() {
            let Some(folder)=file.path.parent() else {continue;};
            let g=*self.index.entry(folder.to_owned()).or_insert_with(||{
                let n=self.items.len();
                self.items.push(Group{path:folder.to_owned(),indexes:vec![],count:0});
                n
            });
            let group=&mut self.items[g];
            group.indexes.push(i);
            group.count+=usize::from(file.checked);
        }
        self.closed.retain(|p|self.index.contains_key(p));
        self.flatten();
    }

    fn flatten(&mut self) {
        self.rows.clear();
        self.headers.clear();
        self.positions.clear();
        for (g,folder) in self.items.iter().enumerate() {
            self.headers.push(self.rows.len());
            self.rows.push(Row::Group(g));
            let folded=self.closed.contains(&folder.path);
            for &i in &folder.indexes {
                self.positions.insert(i,self.rows.len()-usize::from(folded));
                if !folded {self.rows.push(Row::File(i));}
            }
        }
    }

    pub(super) fn toggle_all(&mut self) {
        if self.closed.is_empty() {
            self.closed.extend(self.items.iter().map(|group| group.path.clone()));
        } else { self.closed.clear(); }
        self.flatten();
    }

    pub(super) fn fold(&mut self, g: usize) {
        if let Some(group) = self.items.get(g) {
            if !self.closed.remove(&group.path) { self.closed.insert(group.path.clone()); }
            self.flatten();
        }
    }

    pub(super) fn adjacent(&self, current: Option<usize>, key: &str) -> Option<usize> {
        let pos = current.and_then(|i| self.positions.get(&i).copied())
            .filter(|&r| matches!(self.rows[r], Row::File(_)));
        let file = |row: &Row| match row { Row::File(i) => Some(*i), _ => None };
        match (key, pos) {
            ("home", _) | ("up" | "down", None) => self.rows.iter().find_map(file),
            ("end", _) => self.rows.iter().rev().find_map(file),
            ("up", Some(r)) => self.rows[..r].iter().rev().find_map(file).or(current),
            ("down", Some(r)) => self.rows[r+1..].iter().find_map(file).or(current),
            _ => None,
        }
    }

    pub fn reveal(&mut self,q:&Queue,i:usize,open:bool) {
        if open && let Some(parent)=q.files.get(i).and_then(|v|v.path.parent()) && self.closed.remove(parent) {
            self.flatten();
        }
        if let Some(&row) = self.positions.get(&i) { self.reveal_row(q, row); }
    }

    pub(super) fn reveal_row(&self, q: &Queue, row: usize) {
        let handle = q.scroll.0.borrow().base_handle.clone();
        let height = f32::from(handle.bounds().size.height);
        if height <= 0. { return; }
        let top = -f32::from(handle.offset().y);
        let next = self.geometry().reveal(row, top, height);
        handle.set_offset(point(px(0.), px(-next)));
    }

    pub fn remove(&mut self,q:&mut Queue,g:usize) {
        let Some(folder)=self.items.get(g) else {return;};
        let selected = q.active.and_then(|i| q.files.get(i)).map(|file| file.path.clone());
        q.files.retain(|file| file.path.parent() != Some(&folder.path));
        q.checked = q.files.iter().filter(|file| file.checked).count();
        q.active = q.files.iter().position(|file| Some(&file.path) == selected.as_ref())
            .or_else(|| (!q.files.is_empty()).then_some(0));
        q.revision += 1;
        self.build(q);
    }
}

// The folder row stays above its files until the following folder pushes it out.
pub(super) struct Geometry<'a> {
    rows: &'a [Row],
    headers: &'a [usize],
    pub group: f32,
    pub file: f32,
}

impl Groups {
    pub(super) fn geometry(&self) -> Geometry<'_> {
        Geometry {
            rows: &self.rows, headers: &self.headers, group: style::header_hit().max(36.),
            file: interface::size(34.).max(37.),
        }
    }
}

impl Geometry<'_> {
    pub(super) fn offset(&self, row: usize) -> f32 {
        let groups = self.headers.partition_point(|&start| start < row);
        groups as f32 * self.group + (row - groups) as f32 * self.file
    }

    fn header_offset(&self, group: usize) -> f32 {
        group as f32 * self.group + (self.headers[group] - group) as f32 * self.file
    }

    pub(super) fn window(&self, top: f32, height: f32) -> Option<(usize, f32, std::ops::Range<usize>)> {
        let total = self.offset(self.rows.len());
        let top = top.clamp(0., (total - height).max(0.));
        let count = self.headers.partition_point(|&start| {
            // Compute the folder's ordinal without visiting its files.
            let Row::Group(group) = self.rows[start] else { return false; };
            self.header_offset(group) <= top
        });
        let group = count.checked_sub(1)?;
        let header = self.headers[group];
        let limit = if count == self.headers.len() { total } else { self.header_offset(count) };
        let pinned = top.min(limit - self.group);
        let skip = ((top - self.header_offset(group) - self.group) / self.file).floor().max(0.) as usize;
        let first = header + 1 + skip;
        let overscan = (height / self.group.min(self.file)).ceil() as usize + 2;
        let next = (first + overscan).min(self.rows.len());
        Some((header, pinned, first..next))
    }

    // The legacy table mounts each folder with eight extra files at both
    // edges. Tab skips over the spacers, including on reverse entry.
    pub(super) fn tab_row(&self, mut row: usize, reverse: bool, top: f32, height: f32) -> Option<usize> {
        let mut limit = self.rows.len();
        if self.headers.len() > 64 {
            let first = self.headers.partition_point(|&r| self.offset(r) < top - self.group * 3.).saturating_sub(1);
            let end = self.headers.partition_point(|&r| self.offset(r) <= top + height + self.group * 3.);
            limit = self.headers.get(end).copied().unwrap_or(limit);
            if reverse {
                if row < self.headers[first] { return None; }
                row = row.min(limit.checked_sub(1)?);
            } else {
                row = row.max(self.headers[first]);
            }
        }
        if row >= limit { return None; }
        if let Row::Group(_) = self.rows[row] { return Some(row); }
        let g = self.headers.partition_point(|&r| r <= row).checked_sub(1)?;
        let header = self.headers[g];
        let start = self.header_offset(g);
        let next = self.headers.get(g + 1).copied().unwrap_or(limit);
        let skip = (((top - start - self.group) / self.file).floor() - 8.).max(0.) as usize;
        let take = (((top + height - start) / self.file).ceil() + 8.).max(0.) as usize;
        let first = (header + 1 + skip).min(next);
        let end = (header + 1 + take).min(next);
        if reverse {
            Some(if first >= end || row < first { header } else { row.min(end - 1) })
        } else {
            let target = if row >= end { next } else { row.max(first) };
            (target < limit).then_some(target)
        }
    }

    pub(super) fn reveal_control(&self, row: usize, column: usize, top: f32, height: f32, header: f32) -> f32 {
        let start = self.offset(row);
        let (unit, size) = match self.rows[row] {
            // Earlier sticky headers remain in the Tab order under the visible one.
            Row::Group(_) if start <= top => return top,
            Row::Group(_) => (self.group, 26.),
            Row::File(_) => (self.file, if column == 0 { interface::size(15.) } else { 27. }),
        };
        let center = start + (unit - 1.) * 0.5;
        let above = center - size * 0.5;
        let below = center + size * 0.5;
        let next = if below <= top - header || above >= top + height {
            center - (height - header) * 0.5
        } else if above < top - header {
            above + header
        } else if below > top + height {
            below - height
        } else {
            top
        };
        next.round().clamp(0., (self.offset(self.rows.len()) - height).max(0.))
    }

    pub(super) fn reveal(&self, row: usize, top: f32, height: f32) -> f32 {
        let Some(entry) = self.rows.get(row) else { return top; };
        let start = self.offset(row);
        let (inset, size) = match entry { Row::Group(_) => (0., self.group), Row::File(_) => (self.group, self.file) };
        let bottom = start + size - height;
        let next = if start < top + inset { (start - inset).max(0.) } else { top.max(bottom) };
        next.min((self.offset(self.rows.len()) - height).max(0.))
    }
}

#[cfg(test)]
#[::core::prelude::v1::test]
fn cover_tab_keeps_the_sticky_folder_and_uses_the_mounted_file_range() {
    let rows: Vec<_> = std::iter::once(Row::Group(0)).chain((0..152).map(Row::File)).collect();
    let geometry = Geometry { rows: &rows, headers: &[0], group: 36., file: 37. };
    let top = 5528.;
    let height = 132.;
    let header = 34.;
    assert_eq!(geometry.tab_row(0, false, top, height + header), Some(0));
    assert_eq!(geometry.reveal_control(0, 2, top, height, header), top);
    assert_eq!(geometry.tab_row(1, false, top, height + header), Some(141));
    assert_eq!(geometry.tab_row(1, true, top, height + header), Some(0));
    assert_eq!(geometry.reveal_control(141, 0, top, height, header), 5185.);
    assert_eq!(geometry.tab_row(152, true, 0., height + header), Some(13));
    assert_eq!(geometry.tab_row(152, false, 0., height + header), None);
}

impl Desk {
    pub(super) fn tool_select_file(&mut self,i:usize,open:bool,w:&mut Window,cx:&mut Context<Self>) {
        let q=&mut self.work.queues[SLOT];
        if i>=q.files.len() {return;}
        q.active=Some(i);
        self.work.tools.covers.groups.reveal(q,i,open);
        let editor = &mut self.work.tools.covers;
        editor.queue_button = None;
        editor.group_selected = false;
        editor.queue_focus.focus(w, cx);
        self.cover_tool_tick(w,cx);
        cx.notify();
    }

    pub(super) fn remove_tool_group(&mut self, g: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.work.tools.covers.groups.remove(&mut self.work.queues[SLOT], g);
        self.after_cover_removal(w, cx);
    }

    fn after_cover_removal(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let t = &mut self.work.tools.covers;
        t.report = None;
        t.queue_button = None;
        t.group_selected = false;
        let target = if self.work.queues[SLOT].files.is_empty() { &t.queue_origin } else { &t.queue_focus };
        target.focus(w, cx);
        self.cover_tool_tick(w, cx);
        cx.notify();
    }
}

impl Desk {
    pub(super) fn choose_cover_folder(&mut self, group: usize, w: &mut Window, cx: &mut Context<Self>) {
        let t = &mut self.work.tools.covers;
        let Some(group) = t.groups.items.get(group) else { return; };
        let q = &mut self.work.queues[SLOT];
        if !q.active.is_some_and(|i| group.indexes.contains(&i)) { q.active = group.indexes.first().copied(); }
        t.group_selected = true;
        t.queue_focus.focus(w, cx);
        self.cover_tool_tick(w, cx);
        cx.notify();
    }

    pub(super) fn remove_art_file(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let q = &mut self.work.queues[SLOT];
        if i >= q.files.len() { return; }
        let file = q.files.remove(i);
        q.checked -= usize::from(file.checked);
        q.revision += 1;
        q.active = q.files.len().checked_sub(1).map(|last| {
            let active = q.active.unwrap_or_default();
            (active - usize::from(active > i)).min(last)
        });
        self.after_cover_removal(w, cx);
    }
}
