use super::*;
use txt::search::{Query,Reply};

pub(super) struct Search {
    pub term:Entity<TextInput>,
    pub fill:Entity<TextInput>,
    pub options:Query,
    stamp:Option<(u64,Query)>,
    running:Option<Arc<AtomicBool>>,
    pub hits:Rc<Vec<Range<usize>>>,
    pub current:Option<usize>,
    pub total:usize,
    pub error:String,
    pub replacing:bool,
    jump:Option<bool>,
}

impl Search {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let term=cx.new(|cx|TextInput::new("찾기",cx));
        let fill=cx.new(|cx|TextInput::new("바꿀 내용",cx));
        for field in [&term,&fill] {cx.observe(field,|_,_,cx|cx.notify()).detach();}
        Self{term,fill,options:Query::default(),stamp:None,running:None,hits:Rc::default(),
            current:None,total:0,error:String::new(),replacing:false,jump:None}
    }
    pub fn abort(&mut self) {
        stop(&mut self.running);
        self.replacing=false;
        self.jump=None;
    }
    pub fn invalidate(&mut self) {
        self.abort();
        self.stamp=None;
        self.total=0;
        self.hits=Rc::default();
        self.current=None;
        self.error.clear();
    }
    pub fn clear(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.invalidate();
        self.options=Query::default();
        for field in [&self.term,&self.fill] {field.update(cx,|v,cx|v.set("",w,cx));}
    }
    pub fn busy(&self)->bool {self.running.is_some()}
    pub fn count(&self)->String {
        if self.busy() {return if self.replacing {"바꾸는 중"} else {"찾는 중"}.into();}
        if !self.error.is_empty() {return crate::interface::tr("오류").into();}
        if self.total==0 {return "0".into();}
        format!("{}/{}{}",self.current.map_or(0,|i|i+1),number(self.total),if self.total>self.hits.len() {format!(" {}",crate::interface::tr("· 10만 건 표시"))} else {String::new()})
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
        let new_term=f.stamp.as_ref().is_none_or(|(_,last)|last!=&q);
        let f=&mut self.txt_mut().searches[i];
        f.invalidate();
        f.stamp=Some((d.revision(),q.clone()));
        doc.update(cx,|m,cx|m.highlight(Rc::default(),cx));
        if !q.query.is_empty() {
            f.jump=new_term.then_some(true);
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
        f.replacing=replacing;
        f.error.clear();
        cx.spawn_in(w,async move|view,cx|{
            if !replacing {cx.background_executor().timer(Duration::from_millis(175)).await;}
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
                f.replacing=false;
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
        f.hits=Rc::new(reply.matches);
        f.total=reply.total;
        f.stamp=Some((doc.read(cx).revision(),f.query(cx)));
        doc.update(cx,|m,cx|m.highlight(f.hits.clone(),cx));
        let next=if replacing {reply.next} else {doc.read(cx).range().start};
        let direction=f.jump.take().or_else(||replacing.then_some(true));
        let found=f.hits.partition_point(|v|v.start<next);
        let n=f.hits.len();
        f.current=if direction.is_some() && n>0 {
            Some(if direction==Some(false) {(found+n-1)%n} else {found%n})
        } else {None};
        if let Some(k)=f.current {doc.update(cx,|m,cx|m.show(f.hits[k].clone(),true,w,cx));}
        if replacing {self.message(crate::interface::translated!("{}건을 바꿨습니다.",number(reply.count)),cx);}
    }

    pub(super) fn txt_find_move(&mut self,i:usize,forward:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.txt_search_tick(i,w,cx);
        let Some(doc)=self.txt().doc(i) else {return;};
        let f=&mut self.txt_mut().searches[i];
        if f.busy() {f.jump=Some(forward);return;}
        let n=f.hits.len();
        if n==0 {return;}
        let range=doc.read(cx).range();
        let cur=f.current.filter(|&k|f.hits.get(k)==Some(&range));
        let next=if let Some(k)=cur {
            if forward {(k+1)%n} else {(k+n-1)%n}
        } else {
            let at=f.hits.partition_point(|v|v.start<range.start);
            if forward {at%n} else {(at+n-1)%n}
        };
        f.current=Some(next);
        doc.update(cx,|m,cx|m.show(f.hits[next].clone(),true,w,cx));
    }

    pub(super) fn replace_txt(&mut self,all:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.txt_search_tick(1,w,cx);
        let Some(doc)=self.txt().doc(1) else {return;};
        let f=&self.txt().searches[1];
        if f.busy() || !f.error.is_empty() || f.total==0 || doc.read(cx).composing() || f.fill.read(cx).marked_range.is_some() {return;}
        let mut q=f.query(cx);
        q.replacement=Some(f.fill.read(cx).content.to_string());
        q.preserve_case=f.options.preserve_case;
        q.all=all;
        let range=doc.read(cx).range();
        q.start=f.current.and_then(|k|f.hits.get(k)).filter(|h|**h==range).map_or(doc.read(cx).head(),|h|h.start);
        self.search_txt(1,q,w,cx);
    }
}
