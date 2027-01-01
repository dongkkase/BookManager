use super::*;
use txt::search::{Query,Reply};

pub(super) struct Search {
    pub term:Entity<TextInput>,
    pub fill:Entity<TextInput>,
    pub options:Query,
    stamp:Option<(u64,Query)>,
    running:Option<Arc<AtomicBool>>,
    pub hits: Vec<Range<usize>>,
    pub current:Option<usize>,
    pub total:usize,
    pub error:String,
    jump:Option<bool>,
    pub reveal: Rc<std::cell::Cell<bool>>,
}

impl Search {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let term=cx.new(|cx|TextInput::single_line("검색",cx));
        let fill=cx.new(|cx|TextInput::single_line("바꾸기",cx));
        for field in [&term,&fill] {cx.observe(field,|_,_,cx|cx.notify()).detach();}
        Self{term,fill,options:Query::default(),stamp:None,running:None,hits:Vec::new(),
            current:None,total:0,error:String::new(),jump:None,reveal:Rc::default()}
    }
    pub fn abort(&mut self) {
        stop(&mut self.running);
        self.jump=None;
    }
    pub fn invalidate(&mut self) {
        self.abort();
        self.stamp=None;
        self.total=0;
        self.hits.clear();
        self.current=None;
        self.reveal.set(true);
        self.error.clear();
    }
    pub fn clear(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.invalidate();
        self.options=Query::default();
        for field in [&self.term,&self.fill] {field.update(cx,|v,cx|v.set("",w,cx));}
    }
    pub fn busy(&self)->bool {self.running.is_some()}
    pub fn count(&self)->String {
        if self.busy() { return "…".to_owned(); }
        format!("{}/{}", self.current.map_or(0, |i| i + 1), self.total)
    }
    pub fn toggle(&mut self,n:usize) {
        let q=&mut self.options;
        match n {
            0=>q.case_sensitive = !q.case_sensitive,
            1=>q.whole_word = !q.whole_word,
            2=>q.regex = !q.regex,
            _=>q.preserve_case = !q.preserve_case,
        }
    }
    fn query(&self,cx:&App)->Query {
        let mut q=self.options.clone();
        q.query=self.term.read(cx).content.to_string();
        q.preserve_case=false;
        q
    }
    fn current(&self,revision:u64,q:&Query)->bool {self.stamp.as_ref().is_some_and(|(v,old)|revision==*v && old==q)}
}

impl Desk {
    pub(super) fn clear_txt_query(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let search = &mut self.txt_mut().searches[i];
        search.term.update(cx, |input, cx| input.set("", w, cx));
        search.invalidate();
        search.term.focus_handle(cx).focus(w, cx);
    }

    pub(super) fn txt_search_tick(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        let Some(doc)=self.txt().doc(i) else {return;};
        let d=doc.read(cx);
        let f=&self.txt().searches[i];
        let q=f.query(cx);
        if d.composing() || f.term.read(cx).marked_range.is_some() {
            if f.busy() {self.txt_mut().searches[i].invalidate();}
            return;
        }
        if f.current(d.revision(),&q) {return;}
        let f=&mut self.txt_mut().searches[i];
        f.invalidate();
        f.stamp=Some((d.revision(),q.clone()));
        doc.update(cx,|m,cx|m.highlight(Rc::default(),cx));
        if !q.query.is_empty() {
            self.search_txt(i,q,w,cx);
        }
    }

    fn search_txt(&mut self,i:usize,q:Query,w:&mut Window,cx:&mut Context<Self>) {
        let Some(doc)=self.txt().doc(i) else {return;};
        let d=doc.read(cx);
        let revision=d.revision();
        let source=d.text().clone();
        let replacing=q.replacement.is_some();
        let flag=Arc::new(AtomicBool::new(false));
        let f=&mut self.txt_mut().searches[i];
        stop(&mut f.running);
        f.running=Some(flag.clone());
        f.error.clear();
        cx.spawn_in(w,async move|view,cx|{
            if !replacing {cx.background_executor().timer(Duration::from_millis(180)).await;}
            if flag.load(Ordering::Acquire) {return;}
            let stop=flag.clone();
            let request=q.clone();
            let result=cx.background_spawn(async move {
                txt::search::execute(&source,&request,&stop).map(|mut reply|{
                    let text=(request.all && reply.edit.is_some()).then(||Rope::from_str(&std::mem::take(&mut reply.insert)));
                    (reply,text)
                })
            }).await;
            let _=view.update_in(cx,|s,w,cx|{
                if flag.load(Ordering::Acquire) {return;}
                let f=&mut s.txt_mut().searches[i];
                f.running=None;
                cx.notify();
                let current=f.query(cx);
                if !f.current(revision,&current) || doc.read(cx).revision()!=revision || doc.read(cx).composing() {return;}
                if replacing && (f.fill.read(cx).content.as_ref()!=q.replacement.as_deref().unwrap_or("") ||
                    f.options.preserve_case!=q.preserve_case || s.work_busy() || s.menu==Menu::TxtConfirm) {return;}
                match result {
                    Ok((result,text))=>s.found_txt(i,&q,(result,text),w,cx),
                    Err(error)=>s.txt_mut().searches[i].error=error.to_string(),
                }
            });
        }).detach();
    }

    fn found_txt(&mut self,i:usize,query:&Query,(reply,text):(Reply,Option<Rope>),w:&mut Window,cx:&mut Context<Self>) {
        let Some(doc)=self.txt().doc(i) else {return;};
        let replacing=query.replacement.is_some();
        if let Some(r)=reply.edit {
            if i!=1 {return;}
            if let Some(text)=text {
                if !doc.update(cx,|m,cx|m.replace_all(text,w,cx)) {return;}
            } else if !doc.update(cx,|m,cx|m.replace(r,&reply.insert,w,cx)) && !reply.insert.is_empty() {return;}
        }
        let f=&mut self.txt_mut().searches[i];
        f.hits = reply.matches;
        f.total = reply.total;
        f.stamp = Some((doc.read(cx).revision(), f.query(cx)));
        f.reveal.set(true);
        let pending = f.jump.take();
        f.current = None;
        // Typing only counts matches. The preview can show a candidate
        // without selecting it or moving either editor.
        if replacing {
            let index = f.hits.partition_point(|hit| hit.start < reply.next);
            if !f.hits.is_empty() {
                f.current = Some(if index < f.hits.len() { index } else { 0 });
            }
            self.show_txt_match(i, false, w, cx);
        } else if let Some(forward) = pending {
            self.txt_find_move(i, forward, w, cx);
        }
        if replacing {self.message(crate::interface::translated!("{}건을 바꿨습니다.",number(reply.count)),cx);}
    }

    pub(super) fn txt_find_move(&mut self,i:usize,forward:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.txt_search_tick(i,w,cx);
        if self.txt().doc(i).is_none() {return;}
        let f=&mut self.txt_mut().searches[i];
        if f.busy() {f.jump=Some(forward);return;}
        let n=f.hits.len();
        if n==0 {return;}
        f.current = Some(match (f.current, forward) {
            (Some(k), true) => (k + 1) % n,
            (Some(k), false) => (k + n - 1) % n,
            (None, true) => 0,
            (None, false) => n - 1,
        });
        f.reveal.set(true);
        self.show_txt_match(i, true, w, cx);
    }

    fn show_txt_match(&self, i: usize, focus_query: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.txt().doc(i) else { return };
        let f = &self.txt().searches[i];
        let hit = f.current.and_then(|index| f.hits.get(index)).cloned();
        doc.update(cx, |m, cx| {
            m.highlight(Rc::new(hit.iter().cloned().collect()), cx);
            if let Some(range) = hit { m.show(range, true, w, cx); }
        });
        if focus_query && (self.menu == Menu::None || i == 1 && self.menu == Menu::TxtFind) {
            f.term.focus_handle(cx).focus(w, cx);
        }
    }

    pub(super) fn replace_txt(&mut self,all:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.txt_search_tick(1,w,cx);
        let Some(doc)=self.txt().doc(1) else {return;};
        let f=&self.txt().searches[1];
        if f.busy() || !f.error.is_empty() || f.total == 0 || doc.read(cx).composing()
            || f.term.read(cx).marked_range.is_some() || f.fill.read(cx).marked_range.is_some()
            || !f.current(doc.read(cx).revision(), &f.query(cx)) { return; }
        let mut q=f.query(cx);
        q.replacement=Some(f.fill.read(cx).content.to_string());
        q.preserve_case=f.options.preserve_case;
        q.all=all;
        q.start = f.current.and_then(|k| f.hits.get(k)).map_or_else(|| doc.read(cx).range().start, |hit| hit.start);
        self.search_txt(1,q,w,cx);
    }
}
