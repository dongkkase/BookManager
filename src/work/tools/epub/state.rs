use super::*;

impl Book {
    pub(super) fn new(path:PathBuf,result:Result<Analysis>)->Self {
        let mut item=Self{checked:true,name:engine::label(&path),search:normalized(&path.to_string_lossy()),path,
            data:None,error:String::new(),settings:Settings::default(),estimate:Estimate::default(),outcome:None};
        item.load(result);
        item
    }

    pub(super) fn load(&mut self,result:Result<Analysis>) {
        self.outcome = None;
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

    pub(super) fn review(&self)->bool {self.data.is_none() || self.outcome == Some("중단됨")}
    pub(super) fn size(&self)->u64 {self.data.as_ref().map_or(0,|v|v.stamp.size)}
    pub(super) fn rate(&self)->f64 {self.estimate.likely as f64/self.size().max(1) as f64}
    pub(super) fn refresh(&mut self) {
        if self.outcome.is_some() { self.outcome = Some("설정 변경됨"); }
        self.estimate=self.data.as_ref().map_or_else(Estimate::default,|d|self.settings.estimate(d));
    }
}

impl Editor {
    pub(super) fn selected(&self)->Option<&Book> {self.books.get(self.active?)}
    pub(super) fn selected_mut(&mut self)->Option<&mut Book> {self.books.get_mut(self.active?)}
    pub(in crate::work::tools) fn choice(&self, slot: usize) -> usize {
        let f = &self.filters;
        [f.kind, f.order, f.condition, f.sort][slot]
    }

    pub(in crate::work::tools) fn set_choice(&mut self, slot: usize, index: usize, cx: &App) {
        match slot {
            0 => self.filters.kind = index,
            1 => self.filters.order = index,
            2 => self.filters.condition = index,
            _ => self.filters.sort = index,
        }
        if slot < 2 { self.list(true, cx); } else { self.refilter(cx); }
    }

    pub(super) fn refilter(&mut self, cx: &App) {
        self.anchor = None;
        self.queue_button = None;
        self.filter(cx);
        self.scroll.0.borrow().base_handle.set_offset(Point::default());
        if self.filters.condition == 0 && self.filters.books.read(cx).content.trim().is_empty()
            && let Some(pos) = self.visible.iter().position(|&i| Some(i) == self.active) {
            self.scroll.scroll_to_item(pos, ScrollStrategy::Nearest);
        }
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
                self.estimates.1+=b.estimate.likely;
                self.estimates.2+=usize::from(b.data.is_some());
            }
            let include=match self.filters.condition {1=>b.checked,2=>!b.checked,3=>b.review(),_=>true};
            if self.count()<=4 || include && b.search.contains(&query) {self.visible.push(i);}
        }
        if self.count()<=4 {self.compare=false;return;}
        let books=&self.books;
        match self.filters.sort {
            1=>self.visible.sort_by(|&a,&b|leaf::comic::natural(&books[a].name,&books[b].name)),
            2=>self.visible.sort_by_key(|&i|std::cmp::Reverse((books[i].data.is_some(), books[i].size()))),
            3=>self.visible.sort_by_key(|&i|std::cmp::Reverse((books[i].data.is_some(), books[i].estimate.likely))),
            4=>self.visible.sort_by(|&a,&b|books[b].data.is_some().cmp(&books[a].data.is_some()).then_with(|| books[b].rate().total_cmp(&books[a].rate()))),
            _=>{}
        }
    }

    pub(super) fn list(&mut self,reset:bool,cx:&App) {
        if reset {self.page=0;self.assets=ScrollHandle::new();self.table.set_offset(Point::default());}
        self.resources.clear();
        let Some(item)=self.active.and_then(|i|self.books.get(i)) else {return;};
        let Some(data)=&item.data else {return;};
        let f=&self.filters;
        let query=normalized(&f.assets.read(cx).content);
        for (i,r) in data.resources.iter().enumerate() {
            let a=item.settings.action(r,data.fixed);
            let matches = match f.kind {
                0 => true,
                1 => a.convert,
                2 => a.remove,
                3 => r.removable(),
                index => Kind::ALL.get(index - 4) == Some(&r.kind),
            };
            if !matches { continue; }
            if !query.is_empty() && !normalized(&r.name).contains(&query) {continue;}
            self.resources.push(i);
        }
        let resources=&data.resources;
        match f.order {
            0 => self.resources.sort_by(|&a, &b| resources[b].packed.cmp(&resources[a].packed)
                .then_with(|| leaf::comic::natural(&resources[a].name, &resources[b].name))),
            1 => self.resources.sort_by(|&a, &b| leaf::comic::natural(&resources[a].name, &resources[b].name)),
            _=>{}
        }
        self.page=self.page.min(self.resources.len().saturating_sub(1)/PAGE);
    }

    pub(super) fn reset_filter(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.filters.kind=0;
        self.filters.order=0;
        self.filters.assets.update(cx,|field,cx|field.set("",w,cx));
        self.list(true,cx);
    }

    pub(super) fn sync(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        if let Some(item) = self.selected() {
            let value = item.settings.general.dimension.to_string();
            self.dimension.update(cx, |v, cx| v.set(&value, w, cx));
        }
    }

    pub(super) fn select_book(&mut self, i: usize, w: &mut Window, cx: &mut Context<Desk>) {
        if self.active!=Some(i) {
            self.active=Some(i);
            self.warnings = false;
            self.overrides.clear();
            self.summary.set_offset(Point::default());
            self.reset_filter(w,cx);
            self.sync(w,cx);
        }
    }

    pub(super) fn activate(&mut self,i:usize,w:&mut Window,cx:&mut Context<Desk>) {
        if i>=self.count() {return;}
        self.select_book(i, w, cx);
        if let Some(n)=self.visible.iter().position(|&b|b==i) {
            if self.count() > 4 {
                crate::style::scroll::reveal_row(&self.scroll, n, px(self.queue_row_height()), w, cx);
            } else {
                crate::style::scroll::reveal_item(&self.cards, n, w, cx);
            }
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
            if only {
                if self.filters.condition == 2 { self.filters.condition = 1; }
                for b in &mut self.books { b.checked = false; }
            }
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
