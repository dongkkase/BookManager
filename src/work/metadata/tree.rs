use super::*;

#[derive(Clone,Copy,PartialEq)]
pub enum Row {Group(usize),File(usize)}

#[derive(Default)]
pub struct Group {
    pub name:String,
    pub files:Vec<usize>,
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
}

impl Tree {
    pub fn build(&mut self,q:&mut Queue) {
        self.invalid=false;
        self.len=q.files.len();
        self.groups.clear();
        self.groups_by_file.clear();
        self.selected=None;
        let mut index=HashMap::new();
        for (i,file) in q.files.iter().enumerate() {
            let name=file.path.parent().and_then(Path::file_name).map(|v|v.to_string_lossy().nfc().collect())
                .unwrap_or_else(||"Files".to_owned());
            let group=*index.entry(name.clone()).or_insert_with(||{
                self.groups.push(Group{name,files:vec![]});
                self.groups.len()-1
            });
            self.groups_by_file.push(group);
            self.groups[group].files.push(i);
        }
        self.collapsed.retain(|name|index.contains_key(name));
        if q.active.is_none() && self.len!=0 {q.active=Some(0);}
        if let Some(&g)=q.active.and_then(|i|self.groups_by_file.get(i)) {
            self.collapsed.remove(&self.groups[g].name);
        }
        self.flatten();
    }

    pub fn group(&self,index:usize)->&[usize] {
        &self.groups[self.groups_by_file[index]].files
    }

    pub fn closed(&self,g:usize)->bool {self.collapsed.contains(&self.groups[g].name)}

    fn flatten(&mut self) {
        self.rows.clear();
        for (g,group) in self.groups.iter().enumerate() {
            self.rows.push(Row::Group(g));
            if !self.closed(g) {self.rows.extend(group.files.iter().copied().map(Row::File));}
        }
    }

    pub fn show(&mut self,q:&Queue,i:usize) {
        let Some(&g)=self.groups_by_file.get(i) else {return;};
        self.selected=None;
        if self.collapsed.remove(&self.groups[g].name) {self.flatten();}
        self.reveal(q,Row::File(i));
    }

    fn reveal(&self,q:&Queue,target:Row) {
        if let Some(i)=self.rows.iter().position(|r|*r==target) {q.scroll.scroll_to_item(i,ScrollStrategy::Nearest);}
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
                self.reveal(q,row);
            }
            Row::File(i)=>{q.active=Some(i);self.show(q,i);}
        }
    }

    pub fn step(&mut self,q:&mut Queue,direction:isize) {
        let current=self.selected.map(Row::Group).or_else(||q.active.map(Row::File));
        let at=self.rows.iter().position(|r|Some(*r)==current).unwrap_or_default();
        if let Some(&target)=self.rows.get(at.saturating_add_signed(direction).min(self.rows.len().saturating_sub(1))) {
            self.select(q,target,false);
        }
    }

    pub fn sibling(&self,i:usize,direction:isize)->Option<usize> {
        let files=self.group(i);
        let at=files.iter().position(|v|*v==i)?;
        files.get(at.checked_add_signed(direction)?).copied()
    }

    pub fn remove(&mut self,q:&mut Queue,row:Row) {
        let at=self.rows.iter().position(|r|*r==row).unwrap_or_default();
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
        self.flush_metadata(cx);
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
