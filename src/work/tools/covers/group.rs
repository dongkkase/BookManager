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
        let target=q.active.and_then(|i|q.files.get(i)).map(|v|v.path.clone());
        q.files.retain(|v|v.path.parent()!=Some(&folder.path));
        q.checked=q.files.iter().filter(|v|v.checked).count();
        q.active=q.files.iter().position(|v|Some(&v.path)==target.as_ref())
            .or_else(||q.files.len().checked_sub(1).map(|n|q.active.unwrap_or(0).min(n)));
        q.revision+=1;
        self.build(q);
        if let Some(i)=q.active {self.reveal(q,i,false);}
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

    pub(super) fn reveal(&self, row: usize, top: f32, height: f32) -> f32 {
        let Some(entry) = self.rows.get(row) else { return top; };
        let start = self.offset(row);
        let (inset, size) = match entry { Row::Group(_) => (0., self.group), Row::File(_) => (self.group, self.file) };
        let bottom = start + size - height;
        let next = if start < top + inset { (start - inset).max(0.) } else { top.max(bottom) };
        next.min((self.offset(self.rows.len()) - height).max(0.))
    }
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

    pub(super) fn remove_tool_group(&mut self,g:usize,w:&mut Window,cx:&mut Context<Self>) {
        self.work.tools.covers.groups.remove(&mut self.work.queues[SLOT],g);
        self.work.tools.covers.queue_focus.focus(w, cx);
        self.work.tools.covers.queue_button = None;
        self.work.tools.covers.group_selected = false;
        self.work.tools.covers.report = None;
        self.cover_tool_tick(w,cx);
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
        let t = &mut self.work.tools.covers;
        t.report = None;
        t.queue_button = None;
        t.group_selected = false;
        t.queue_focus.focus(w, cx);
        self.cover_tool_tick(w, cx);
        cx.notify();
    }
}
