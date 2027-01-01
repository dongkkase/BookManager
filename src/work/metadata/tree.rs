use super::*;

#[derive(Clone,Copy,PartialEq)]
pub enum Row {Group(usize),File(usize)}

#[derive(Default)]
pub struct Group {
    pub name:String,
    pub files:Vec<usize>,
    pub row: usize,
    formats: [usize; 4],
    checked: std::cell::Cell<Option<(u64, usize)>>,
}

#[derive(Default)]
pub struct Tree {
    pub invalid:bool,
    pub len:usize,
    pub groups:Vec<Group>,
    pub rows:Vec<Row>,
    pub selected:Option<usize>,
    collapsed:HashSet<String>,
    groups_by_file:Vec<usize>,
    in_group: Vec<usize>,
    pub cursor: usize,
    pub scroll: ScrollHandle,
}

// Group headers and files have distinct heights. Keep the same row index for
// drawing, paging and revealing an item under the pinned group header.
#[derive(Clone, Copy)]
pub(super) struct Metrics {
    pub header: f32,
    pub file: f32,
}

impl Metrics {
    pub fn new() -> Self {
        Self {
            header: interface::size(28.).max(36.),
            file: (interface::size(12.) * 2.8 + 14.).max(54.),
        }
    }

    pub(super) const GROUP_GAP: f32 = 1.;

    pub fn top(self, tree: &Tree, i: usize) -> f32 {
        let headers = match tree.rows.get(i) {
            Some(Row::Group(group)) => *group,
            Some(Row::File(file)) => tree.parent(*file) + 1,
            None => tree.groups.len(),
        };
        // Leave a gap after the last row of each group, including folded headers.
        let completed = headers - usize::from(matches!(tree.rows.get(i), Some(Row::File(_))));
        headers as f32 * self.header + (i - headers) as f32 * self.file + completed as f32 * Self::GROUP_GAP
    }

    pub fn at(self, tree: &Tree, y: f32) -> usize {
        let group = tree.groups.partition_point(|g| self.top(tree, g.row) <= y).saturating_sub(1);
        let Some(g) = tree.groups.get(group) else { return 0; };
        let inner = y - self.top(tree, g.row) - self.header;
        if inner < 0. || tree.closed(group) { return g.row; }
        (g.row + 1 + (inner / self.file) as usize).min(g.row + g.files.len())
    }

    pub fn height(self, tree: &Tree) -> f32 {
        self.top(tree, tree.rows.len()) + 20.
    }

    pub fn offset(self, tree: &Tree) -> f32 {
        let view = f32::from(tree.scroll.bounds().size.height);
        (-f32::from(tree.scroll.offset().y)).clamp(0., (self.height(tree) - view).max(0.))
    }

    fn reveal(self, tree: &Tree, i: usize) {
        let view = f32::from(tree.scroll.bounds().size.height);
        if view <= 0. { return; }
        let margin = if matches!(tree.rows[i], Row::File(_)) { 10. + self.header } else { 0. };
        let upper = (10. + self.top(tree, i) - margin).max(0.);
        let lower = (10. + self.top(tree, i + 1) - view).clamp(0., upper);
        let next = self.offset(tree).clamp(lower, upper);
        tree.scroll.set_offset(point(px(0.), px(-next)));
    }
}

fn format_index(media: Media) -> usize {
    match media {
        Media::Comic => 0,
        Media::Book | Media::Text => 1,
        Media::Pdf => 2,
        Media::Audio => 3,
    }
}

impl Group {
    pub fn targets(&self, media: Media) -> usize { self.formats[format_index(media)] }

    pub fn checked(&self, queue: &Queue) -> usize {
        if let Some((revision, n)) = self.checked.get() && revision == queue.revision { return n; }
        let n = self.files.iter().filter(|&&i| queue.files[i].checked).count();
        self.checked.set(Some((queue.revision, n)));
        n
    }
}

impl Tree {
    pub fn build(&mut self,q:&Queue) {
        self.invalid=false;
        self.len=q.files.len();
        self.groups.clear();
        self.groups_by_file.clear();
        self.in_group.clear();
        self.selected=None;
        let mut index=HashMap::new();
        for (i,file) in q.files.iter().enumerate() {
            let name=file.path.parent().and_then(Path::file_name).map(|v|v.to_string_lossy().nfc().collect())
                .unwrap_or_else(||"Files".to_owned());
            let group=*index.entry(name.clone()).or_insert_with(||{
                self.groups.push(Group { name, ..Default::default() });
                self.groups.len()-1
            });
            self.groups_by_file.push(group);
            self.in_group.push(self.groups[group].files.len());
            self.groups[group].files.push(i);
            self.groups[group].formats[format_index(file.media())] += 1;
        }
        self.collapsed.retain(|name|index.contains_key(name));
        if let Some(&g)=q.active.and_then(|i|self.groups_by_file.get(i)) {
            self.collapsed.remove(&self.groups[g].name);
        }
        self.flatten();
    }

    pub fn parent(&self, index: usize) -> usize { self.groups_by_file[index] }

    pub fn group_position(&self, i: usize) -> usize { self.in_group[i] }

    pub fn group(&self,index:usize)->&[usize] {
        &self.groups[self.groups_by_file[index]].files
    }

    pub fn closed(&self,g:usize)->bool {self.collapsed.contains(&self.groups[g].name)}

    pub(super) fn all_closed(&self) -> bool {
        !self.groups.is_empty() && self.collapsed.len() == self.groups.len()
    }

    pub(super) fn toggle_groups(&mut self, active: Option<usize>) {
        let target = active.map(Row::File).or_else(|| self.selected.map(Row::Group))
            .or_else(|| self.rows.get(self.cursor).copied());
        let close = !self.all_closed();
        self.collapsed.clear();
        if close { self.collapsed.extend(self.groups.iter().map(|g| g.name.clone())); }
        self.flatten();
        // Folding changes visibility only. Keep the current book, its draft
        // and all checked files, and navigate from its visible parent.
        if let Some(row) = target {
            self.cursor = self.position(row);
            self.reveal(row);
        }
    }

    fn flatten(&mut self) {
        self.rows.clear();
        for (g,group) in self.groups.iter_mut().enumerate() {
            group.row = self.rows.len();
            self.rows.push(Row::Group(g));
            if !self.collapsed.contains(&group.name) {self.rows.extend(group.files.iter().copied().map(Row::File));}
        }
        self.cursor = self.cursor.min(self.rows.len().saturating_sub(1));
        self.scroll.set_offset(point(px(0.), px(-Metrics::new().offset(self))));
    }

    pub fn page(&self, key: &str, w: &Window, cx: &mut App) {
        let page = (self.scroll.bounds().size.height * 0.875).max(px(1.));
        crate::style::scroll::vertical_steps(&self.scroll, key, px(40.), page, w, cx);
    }

    pub fn show(&mut self,i:usize) {
        let Some(&g)=self.groups_by_file.get(i) else {return;};
        self.selected=None;
        if self.collapsed.remove(&self.groups[g].name) {self.flatten();}
        self.reveal(Row::File(i));
    }

    pub(super) fn position(&self, row: Row) -> usize {
        match row {
            Row::Group(g) => self.groups[g].row,
            Row::File(i) => {
                let parent = self.parent(i);
                self.groups[parent].row + if self.closed(parent) { 0 } else { 1 + self.in_group[i] }
            }
        }
    }

    pub fn focus(&mut self, index: usize, w: &Window, cx: &mut App) {
        if index >= self.rows.len() { return; }
        self.cursor = index;
        let before = self.scroll.offset();
        Metrics::new().reveal(self, index);
        crate::style::scroll::reveal(&self.scroll, before, w, cx);
    }

    fn reveal(&mut self, target: Row) {
        // The selected book and the Tab stop (group button or checkbox)
        // are independent, including when a new book is bound to the editor.
        Metrics::new().reveal(self, self.position(target));
    }

    pub fn select(&mut self,q:&mut Queue,row:Row,toggle:bool) {
        match row {
            Row::Group(g)=>{
                self.selected=Some(g);
                q.active=None;
                if toggle {
                    let name=&self.groups[g].name;
                    if !self.collapsed.remove(name) {self.collapsed.insert(name.clone());}
                    self.flatten();
                }
                self.reveal(row);
            }
            Row::File(i)=>{q.active=Some(i);self.show(i);}
        }
    }

    pub fn step(&mut self,q:&mut Queue,direction:isize) {
        let current=self.selected.map(Row::Group).or_else(||q.active.map(Row::File));
        let last = self.rows.len().saturating_sub(1);
        let at = current.map_or_else(|| if direction < 0 { last } else { 0 },
            |row| self.position(row).saturating_add_signed(direction).min(last));
        if let Some(&target) = self.rows.get(at) {
            self.select(q,target,false);
        }
    }

    pub fn sibling(&self,i:usize,direction:isize)->Option<usize> {
        let files=self.group(i);
        let at = *self.in_group.get(i)?;
        files.get(at.checked_add_signed(direction)?).copied()
    }

    pub fn remove(&mut self, q: &mut Queue, row: Row) {
        q.remove_metadata_files(|i, _| match row {
            Row::Group(g) => self.parent(i) == g,
            Row::File(index) => i == index,
        });
        self.build(q);
    }
}

impl Queue {
    // Follow the file list order, including files hidden by a folded group.
    // A removed book leaves its ordinal selected. A group owns no book.
    fn remove_metadata_files(&mut self, mut remove: impl FnMut(usize, &Source) -> bool) {
        let selected = self.active;
        let mut active = None;
        let mut index = 0;
        let mut retained = 0usize;
        let mut checked = 0;
        self.files.retain(|file| {
            let keep = !remove(index, file);
            if keep {
                if Some(index) == selected { active = Some(retained); }
                retained += 1;
                checked += usize::from(file.checked);
            }
            index += 1;
            keep
        });
        self.active = active.or_else(|| selected.zip(retained.checked_sub(1)).map(|(i, last)| i.min(last)));
        self.checked = checked;
        self.revision += 1;
    }

    pub(in crate::work) fn remove_checked(&mut self, tab: Tab) {
        if tab == Tab::Metadata {
            self.remove_metadata_files(|_, file| file.checked);
        } else {
            self.remove(false);
        }
    }
}

impl Desk {
    pub(in crate::work) fn remove_metadata_checked(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let queue = &mut self.work.queues[2];
        let retained = queue.active.filter(|&i| !queue.files[i].checked);
        queue.remove_checked(Tab::Metadata);
        // In the web tree, revealing a different book or position also moves
        // the starting point for Tab. Otherwise it stays at the disabled button.
        let state = &mut self.work.metadata;
        state.resume_file = retained != queue.active;
        state.remove_anchor.focus(w, cx);
    }

    pub(super) fn metadata_select(&mut self,row:Row,toggle:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.finish_metadata_input(w, cx);
        self.work.metadata.editing=None;
        let tree = &mut self.work.metadata.tree;
        let before = tree.scroll.offset();
        tree.select(&mut self.work.queues[2],row,toggle);
        crate::style::scroll::reveal(&tree.scroll, before, w, cx);
        self.focus.focus(w,cx);
        cx.notify();
    }

    pub(super) fn metadata_remove(&mut self,row:Row,w:&mut Window,cx:&mut Context<Self>) {
        let state = &mut self.work.metadata;
        let button = state.tree_focus.is_focused(w);
        let focused = button.then(|| state.tree.rows.get(state.tree.cursor)).flatten().and_then(|target| {
            if let Row::Group(g) = target { Some(state.tree.groups[*g].name.clone()) } else { None }
        });
        state.tree.remove(&mut self.work.queues[2], row);
        state.editing = None;
        if state.tree.rows.is_empty() {
            self.focus.focus(w, cx);
        } else if let Some(name) = focused
            && let Some(group) = state.tree.groups.iter().find(|g| g.name == name) {
            state.tree.cursor = group.row;
        } else if button || matches!(row, Row::Group(_)) {
            state.tree_panel.focus(w, cx);
        }
        cx.notify();
    }
}
