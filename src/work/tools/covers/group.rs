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
        self.positions.clear();
        for (g,folder) in self.items.iter().enumerate() {
            self.rows.push(Row::Group(g));
            let folded=self.closed.contains(&folder.path);
            for &i in &folder.indexes {
                self.positions.insert(i,self.rows.len()-usize::from(folded));
                if !folded {self.rows.push(Row::File(i));}
            }
        }
    }

    pub fn reveal(&mut self,q:&Queue,i:usize,open:bool) {
        if open && let Some(parent)=q.files.get(i).and_then(|v|v.path.parent()) && self.closed.remove(parent) {
            self.flatten();
        }
        if let Some(&r)=self.positions.get(&i) {q.scroll.scroll_to_item(r,ScrollStrategy::Nearest);}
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

impl Desk {
    pub(super) fn tool_select_file(&mut self,i:usize,open:bool,w:&mut Window,cx:&mut Context<Self>) {
        let q=&mut self.work.queues[SLOT];
        if i>=q.files.len() {return;}
        q.active=Some(i);
        self.work.tools.covers.groups.reveal(q,i,open);
        self.focus.focus(w,cx);
        self.cover_tool_tick(w,cx);
        cx.notify();
    }

    pub(super) fn tool_select_group(&mut self,g:usize,check:bool,w:&mut Window,cx:&mut Context<Self>) {
        let q=&mut self.work.queues[SLOT];
        let groups=&mut self.work.tools.covers.groups;
        let Some(group)=groups.items.get(g) else {return;};
        if check {
            let next=group.count!=group.indexes.len();
            for &i in &group.indexes {
                if q.files[i].checked!=next {q.toggle(i);}
            }
        } else {
            if !groups.closed.remove(&group.path) {groups.closed.insert(group.path.clone());}
            if !q.active.is_some_and(|i|group.indexes.contains(&i)) {q.active=group.indexes.first().copied();}
            groups.flatten();
        }
        self.focus.focus(w,cx);
        self.cover_tool_tick(w,cx);
        cx.notify();
    }

    pub(super) fn remove_tool_group(&mut self,g:usize,w:&mut Window,cx:&mut Context<Self>) {
        self.work.tools.covers.groups.remove(&mut self.work.queues[SLOT],g);
        self.dismiss_tool_menu(w,cx);
        self.cover_tool_tick(w,cx);
    }
}
