use super::*;

#[derive(Clone,Copy,PartialEq)]
pub enum Row {Group(usize),File(usize)}

#[derive(Default)]
pub struct Group {
    pub name:String,
    pub files:Vec<usize>,
    row: usize,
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
    pub viewport: Option<ListState>,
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
    pub fn build(&mut self,q:&mut Queue) {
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
        if q.active.is_none() && self.len!=0 {q.active=Some(0);}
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

    fn flatten(&mut self) {
        self.rows.clear();
        for (g,group) in self.groups.iter_mut().enumerate() {
            group.row = self.rows.len();
            self.rows.push(Row::Group(g));
            if !self.collapsed.contains(&group.name) {self.rows.extend(group.files.iter().copied().map(Row::File));}
        }
        self.cursor = self.cursor.min(self.rows.len().saturating_sub(1));
        // Group headers and book rows have different heights. Rebuild the
        // list only on structural changes, never during ordinary navigation.
        let top = self.viewport.as_ref().map(ListState::logical_scroll_top);
        let viewport = ListState::new(self.rows.len(), ListAlignment::Top, px(180.));
        if let Some(top) = top && top.item_ix < self.rows.len() { viewport.scroll_to(top); }
        self.viewport = Some(viewport);
    }

    pub fn show(&mut self,i:usize) {
        let Some(&g)=self.groups_by_file.get(i) else {return;};
        self.selected=None;
        if self.collapsed.remove(&self.groups[g].name) {self.flatten();}
        self.reveal(Row::File(i));
    }

    fn position(&self, row: Row) -> usize {
        match row {
            Row::Group(g) => self.groups[g].row,
            Row::File(i) => self.groups[self.parent(i)].row + 1 + self.in_group[i],
        }
    }

    pub fn focus(&mut self, index: usize) {
        if index >= self.rows.len() { return; }
        self.cursor = index;
        if let Some(viewport) = &self.viewport { viewport.scroll_to_reveal_item(index); }
    }

    fn reveal(&mut self, target: Row) {
        self.focus(self.position(target));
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
        let at = current.map_or(0, |row| self.position(row));
        if let Some(&target)=self.rows.get(at.saturating_add_signed(direction).min(self.rows.len().saturating_sub(1))) {
            self.select(q,target,false);
        }
    }

    pub fn sibling(&self,i:usize,direction:isize)->Option<usize> {
        let files=self.group(i);
        let at = *self.in_group.get(i)?;
        files.get(at.checked_add_signed(direction)?).copied()
    }

    pub fn remove(&mut self,q:&mut Queue,row:Row) {
        let at = self.position(row);
        let ids=match row {Row::Group(g)=>self.groups[g].files.clone(),Row::File(i)=>vec![i]};
        let ids:HashSet<_>=ids.into_iter().collect();
        let next=self.rows[at..].iter().chain(self.rows[..at].iter().rev()).find_map(|r|match r {
            Row::File(i) if !ids.contains(i)=>Some(q.files[*i].path.clone()),_=>None,
        });
        let mut i=0;
        q.files.retain(|_|{i+=1;!ids.contains(&(i-1))});
        q.active=next.and_then(|path|q.files.iter().position(|v|v.path==path));
        q.checked=q.files.iter().filter(|v|v.checked).count();
        q.revision+=1;
        self.build(q);
    }
}

impl Desk {
    pub(super) fn metadata_select(&mut self,row:Row,toggle:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.finish_metadata_input(w, cx);
        self.work.metadata.editing=None;
        self.work.metadata.tree.select(&mut self.work.queues[2],row,toggle);
        self.focus.focus(w,cx);
        cx.notify();
    }

    pub(super) fn metadata_remove(&mut self,row:Row,w:&mut Window,cx:&mut Context<Self>) {
        self.work.metadata.tree.remove(&mut self.work.queues[2],row);
        self.work.metadata.editing=None;
        self.focus.focus(w,cx);
        cx.notify();
    }
}
