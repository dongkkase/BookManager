use super::*;

pub(super) fn numbers(fields:&[Entity<TextInput>;2],cx:&App)->Option<(u8,u32)> {
    let q=fields[0].read(cx).content.trim().parse().ok()?;
    let d=fields[1].read(cx).content.trim().parse().ok()?;
    ((40..=100).contains(&q) && (d==0 || (256..=8192).contains(&d))).then_some((q,d))
}

impl Book {
    pub(super) fn new(path:PathBuf,result:Result<Analysis>)->Self {
        let mut item=Self{checked:true,name:engine::label(&path),search:normalized(&path.to_string_lossy()),path,
            data:None,error:String::new(),settings:Settings::default(),estimate:Estimate::default(),outcome:String::new()};
        item.load(result);
        item
    }

    pub(super) fn load(&mut self,result:Result<Analysis>) {
        self.outcome.clear();
        match result {
            Ok(book)=>{
                let present=book.resources.iter().map(|r|r.name.as_str()).collect::<HashSet<_>>();
                self.settings.resources.retain(|name,_|present.contains(name.as_str()));
                self.error.clear();
                self.estimate=self.settings.estimate(&book);
                self.data=Some(Arc::new(book));
            }
            Err(e)=>self.invalidate(e.to_string()),
        }
    }

    pub(super) fn invalidate(&mut self,note:String) {
        self.error=note;
        self.data=None;
        self.estimate=Estimate::default();
    }

    pub(super) fn review(&self)->bool {self.data.as_ref().is_none_or(|d|!d.warnings.is_empty())}
    pub(super) fn size(&self)->u64 {self.data.as_ref().map_or(0,|v|v.stamp.size)}
    pub(super) fn rate(&self)->f64 {self.estimate.likely as f64/self.size().max(1) as f64}
    pub(super) fn refresh(&mut self) {
        self.outcome.clear();
        self.estimate=self.data.as_ref().map_or_else(Estimate::default,|d|self.settings.estimate(d));
    }
}

impl Editor {
    pub(super) fn selected(&self)->Option<&Book> {self.books.get(self.active?)}
    pub(super) fn selected_mut(&mut self)->Option<&mut Book> {self.books.get_mut(self.active?)}
    pub(super) fn valid(&self,cx:&App)->bool {
        self.selected().is_none_or(|item|item.data.is_none() || !item.settings.general.images || numbers(&self.inputs,cx).is_some())
    }

    pub(super) fn filter(&mut self,cx:&App) {
        let query=if self.count()>4 {normalized(&self.filters.books.read(cx).content)} else {String::new()};
        self.visible.clear();
        self.checked=0;
        self.estimates=(0,0,0);
        for (i,b) in self.books.iter().enumerate() {
            if b.checked {
                self.checked+=1;
                self.estimates.0+=b.size();
                self.estimates.1+=b.estimate.maximum;
                self.estimates.2+=usize::from(b.data.is_some());
            }
            let include=match self.filters.condition {1=>b.checked,2=>!b.checked,3=>b.review(),_=>true};
            if self.count()<=4 || include && b.search.contains(&query) {self.visible.push(i);}
        }
        if self.count()<=4 {self.compare=false;return;}
        let books=&self.books;
        match self.filters.sort {
            1=>self.visible.sort_by(|&a,&b|books[a].name.cmp(&books[b].name)),
            2=>self.visible.sort_by_key(|&i|std::cmp::Reverse(books[i].size())),
            3=>self.visible.sort_by_key(|&i|std::cmp::Reverse(books[i].estimate.likely)),
            4=>self.visible.sort_by(|&a,&b|books[b].rate().total_cmp(&books[a].rate())),
            _=>{}
        }
    }

    pub(super) fn list(&mut self,reset:bool,cx:&App) {
        if reset {self.page=0;self.assets=ScrollHandle::new();}
        self.resources.clear();
        let Some(item)=self.active.and_then(|i|self.books.get(i)) else {return;};
        let Some(data)=&item.data else {return;};
        let f=&self.filters;
        let query=normalized(&f.assets.read(cx).content);
        for (i,r) in data.resources.iter().enumerate() {
            let a=item.settings.action(r,data.fixed);
            if f.kind!=0 && r.kind as usize+1!=f.kind {continue;}
            if !match f.status {1=>a.convert,2=>a.remove,3=>r.removable(),4=>a.repack,_=>true} {continue;}
            if !query.is_empty() && !normalized(&r.name).contains(&query) {continue;}
            self.resources.push(i);
        }
        let resources=&data.resources;
        match f.order {
            0=>self.resources.sort_by_key(|&i|std::cmp::Reverse(resources[i].packed)),
            1=>self.resources.sort_by(|&a,&b|resources[a].name.cmp(&resources[b].name)),
            _=>{}
        }
        self.page=self.page.min(self.resources.len().saturating_sub(1)/PAGE);
    }

    pub(super) fn reset_filter(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.filters.kind=0;
        self.filters.status=0;
        self.filters.order=0;
        self.filters.assets.update(cx,|field,cx|field.set("",w,cx));
        self.list(true,cx);
    }

    pub(super) fn sync(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        if let Some(item)=self.selected() {
            let g=item.settings.general;
            self.inputs[0].update(cx,|v,cx|v.set(&g.quality.to_string(),w,cx));
            self.inputs[1].update(cx,|v,cx|v.set(&g.dimension.to_string(),w,cx));
        }
    }

    pub(super) fn activate(&mut self,i:usize,w:&mut Window,cx:&mut Context<Desk>) {
        if i>=self.count() {return;}
        if self.active!=Some(i) {
            self.active=Some(i);
            self.reset_filter(w,cx);
            self.sync(w,cx);
        }
        if let Some(n)=self.visible.iter().position(|&b|b==i) {
            self.scroll.scroll_to_item(n,ScrollStrategy::Nearest);
        }
    }

    pub(super) fn changed(&mut self,cx:&App) {
        if let Some(b)=self.selected_mut() {b.refresh();}
        self.filter(cx);
        self.list(false,cx);
    }

    pub(super) fn toggle(&mut self,i:usize,shift:bool,cx:&App) {
        let Some(item)=self.books.get(i) else {return;};
        let value=!item.checked;
        let position=|id|self.visible.iter().position(|&v|v==id);
        if shift && let Some(a)=self.anchor.and_then(position) && let Some(b)=position(i) {
            for &i in &self.visible[a.min(b)..=a.max(b)] {self.books[i].checked=value;}
        } else {self.books[i].checked=value;}
        self.anchor=Some(i);
        self.filter(cx);
    }

    pub(super) fn check_all(&mut self,visible:bool,only:bool,cx:&App) {
        if visible {
            let checked=only || !self.visible.iter().all(|&i|self.books[i].checked);
            if only {for b in &mut self.books {b.checked=false;}}
            for &i in &self.visible {self.books[i].checked=checked;}
        } else {
            let checked=self.checked!=self.count();
            for b in &mut self.books {b.checked=checked;}
        }
        self.anchor=None;
        self.filter(cx);
    }

    pub(super) fn copy(&mut self,cx:&App) {
        let Some(item)=self.selected() else {return;};
        let general=item.settings.general;
        for (i,b) in self.books.iter_mut().enumerate() {
            if Some(i)!=self.active && b.checked {b.settings.general=general;b.refresh();}
        }
        self.filter(cx);
    }

    pub(super) fn change_one(&mut self,index:usize,cx:&App,edit:impl FnOnce(&mut Exception)) {
        let Some(item)=self.selected_mut() else {return;};
        let Some(r)=item.data.as_ref().and_then(|d|d.resources.get(index)) else {return;};
        if !item.settings.general.manual {return;}
        let value=item.settings.resources.entry(r.name.clone()).or_default();
        edit(value);
        if *value==Exception::default() {item.settings.resources.remove(&r.name);}
        self.changed(cx);
    }
}
