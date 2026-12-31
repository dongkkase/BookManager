use super::*;

impl Session {
    pub(super) fn new(work:Recovery)->Self {
        let flow=Arc::new(Flow::new(&work.book.project.chapters[0].content));
        Self{work,i:0,flow,painted:None,history:History::default(),selections:HashMap::new(),select:0..0,styles:None,
            composing:false,reload:true,last_type:None}
    }
    pub(super) fn project(&self)->&Project {&self.work.book.project}
    pub(super) fn current(&self)->&Chapter {&self.project().chapters[self.i]}
    pub(super) fn update(&mut self)->&mut Chapter {Arc::make_mut(&mut self.work.book.project.chapters[self.i])}
    pub(super) fn bump(&mut self) {self.work.book.project.revision+=1;}

    pub(super) fn choose(&mut self,index:usize,selection:Option<Range<usize>>) {
        self.i=index.min(self.project().chapters.len()-1);
        self.flow=Arc::new(Flow::new(&self.current().content));
        self.painted=None;
        self.select=selection.or_else(||self.selections.get(&self.current().id).cloned()).unwrap_or(0..0);
        self.styles=None;
        self.composing=false;
        self.reload=true;
        self.last_type=None;
    }

    pub(super) fn structure(&mut self,range:Range<usize>,changes_content:bool,action:impl FnOnce(&mut Project,usize,&Flow)->Result<usize>)->Result<()> {
        let scope=Scope::Structure;
        let before=SavedPoint::capture(&scope,self.project(),self.i,range.clone());
        let mut p=self.project().clone();
        let i=action(&mut p,self.i,&self.flow)?;
        ensure!(i<p.chapters.len(),"변경 후의 장을 찾을 수 없습니다.");
        self.selections.insert(self.current().id.clone(),range);
        self.work.book.project=p;
        self.bump();
        self.choose(i,None);
        let after=SavedPoint::capture(&scope,self.project(),i,self.select.clone());
        self.history.push_structure(before, after, changes_content);
        Ok(())
    }

    pub(super) fn history(&mut self,redo:bool,structure:bool)->Result<bool> {
        let scope=if structure {Scope::Structure} else {self.history.selected(&self.current().id,redo)};
        // A reorder leaves the active manuscript open. A merge or split restores its snapshot.
        let keep = (scope == Scope::Structure && self.history.order_only(redo)).then(|| self.current().id.clone());
        let Some((i,selection))=self.history.step(&mut self.work.book.project,&scope,redo)? else {return Ok(false);};
        self.bump();
        if let Some(id) = keep {
            self.selections.insert(id.clone(), self.select.clone());
            self.choose(self.project().chapter(&id).unwrap_or(0), None);
        } else {
            self.choose(i,Some(selection));
        }
        Ok(true)
    }

    pub(super) fn replace_body(&mut self,content:Arc<Node>,before_range:Range<usize>,after_range:Range<usize>,join:bool)->Result<()> {
        let scope=Scope::Text(self.current().id.clone());
        let before=SavedPoint::capture(&scope,self.project(),self.i,before_range);
        let mut next=self.current().clone();
        next.content=content;
        next.validate()?;
        self.flow=Arc::new(Flow::new(&next.content));
        *self.update()=next;
        self.select=after_range;
        self.bump();
        let after=SavedPoint::capture(&scope,self.project(),self.i,self.select.clone());
        self.history.push(scope,before,after,join);
        Ok(())
    }

    pub(super) fn input(&mut self,v:&Revision)->Result<()> {
        let e=v.edit;
        ensure!(!self.reload && e.at+e.removed<=self.flow.text.len_bytes() && e.at+e.added<=v.text.len_bytes(),"입력 위치를 다시 선택하세요.");
        let mut root=self.current().content.clone();
        let range=e.at..e.at+e.removed;
        if self.select!=range && !self.composing {self.styles=None;}
        if let Some((a,b))=v.pair {
            self.flow.apply_text(&mut root,range.end..range.end,&b.to_string(),None)?;
            Flow::new(&root).apply_text(&mut root,range.start..range.start,&a.to_string(),None)?;
        } else {
            let value=v.text.byte_slice(e.at..e.at+e.added).to_string();
            self.flow.apply_text(&mut root,range.clone(),&value,self.styles.as_deref())?;
        }
        let simple=e.removed==0 && e.added<=4 && v.pair.is_none() && v.text.byte_slice(e.at..e.at+e.added)!="\n";
        let join=self.composing || simple && self.last_type.is_some_and(|(end,t)|end==e.at && t.elapsed()<Duration::from_millis(650));
        self.replace_body(root,range,v.range.clone(),join)?;
        self.composing=v.composing;
        self.last_type=simple.then_some((e.at+e.added,Instant::now()));
        self.reload=self.flow.text.len_bytes()!=v.text.len_bytes();
        Ok(())
    }

    pub(super) fn paste(&mut self,r:Range<usize>,copy:&crate::writer::selection::Fragment)->Result<()> {
        ensure!(!self.composing && !self.reload,"글자 입력을 마친 뒤 붙여넣으세요.");
        let fragment=copy.prepare(&self.work.book,&self.current().id)?;
        let mut root=self.current().content.clone();
        self.select=r.clone();
        let position=self.flow.replace_fragment(&mut root,r,&fragment,true)?;
        self.edited(root,position)
    }
}

impl Desk {
    pub(super) fn writer_signal(&mut self,event:&Signal,cx:&mut Context<Self>) {
        if self.work.tools.current!=Tool::Writer {return;}
        let t=self.studio_mut();
        let Some(s)=t.session.as_mut() else {return;};
        let result=match event {
            Signal::Quick(q)=>{t.quick=Some(*q);cx.notify();return;}
            Signal::Paste(range,copy)=>s.paste(range.clone(),copy).map(|_|true),
            Signal::Scale(at,value,limit)=>s.scale_picture(*at,*value,*limit).map(|_|true),
            Signal::Resize(at,col,width)=>s.resize_column(*at,*col,*width).map(|_|true),
            Signal::Element(at,op)=>{s.select=t.body.read(cx).range();s.move_element(*at,*op).map(|_|true)}
            Signal::Revision(v)=>s.input(v).map(|_|true),
            Signal::History(redo) => {
                s.select = t.body.read(cx).range();
                s.history(*redo,false)
            }
            Signal::Limit=>Err(anyhow::anyhow!("편집 가능한 장 크기를 넘습니다.")),
            Signal::Committed=>{s.composing=false;Ok(false)}
            Signal::Scroll(_)|Signal::Edited(_)=>return,
        };
        match result {
            Ok(true)=>t.changed(),
            Ok(false)=>{}
            Err(e)=>{s.reload=true;s.composing=false;self.message(e.to_string(),cx);}
        }
        cx.notify();
    }

    pub(super) fn writer_sync(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&mut t.session else {return;};
        // A frame may run between an input change and its observer. Only push
        // values back into the fields when the project has actually changed.
        if !s.reload && s.painted == Some(s.project().revision) { return; }
        let same_chapter = t.displayed.as_ref() == Some(&s.current().id);
        if s.reload && !same_chapter
            && let Some(previous)=t.displayed.replace(s.current().id.clone()) {
            t.positions.insert(previous,t.body.read(cx).chapter_position());
        }
        if s.painted!=Some(s.project().revision) {
            t.body.update(cx, |m, cx| {
                m.paper(&s.work.book, s.i, s.flow.clone(), cx);
                let show_title = crate::writer::output::body_title(s.current()).is_none();
                m.chapter_sheet(s.project(), s.i, show_title, t.paper_title.clone());
            });
            s.painted=Some(s.project().revision);
        }
        let ch = s.current();
        if t.toc.read(cx).placeholder.as_ref() != ch.title {
            t.toc.update(cx, |f, _| f.placeholder = ch.title.clone().into());
        }
        for (field, value) in [(&t.title, &ch.title), (&t.paper_title, &ch.title), (&t.toc, &ch.toc_title)] {
            let input = field.read(cx);
            if input.content.as_ref() != value && (s.reload || input.marked_range.is_none()) {
                field.update(cx, |f, cx| f.set(value, w, cx));
            }
        }
        if !s.reload {return;}
        s.reload=false;
        let text=s.flow.text.clone();
        let sel=s.select.clone();
        t.body.update(cx, |m, cx| {
            if same_chapter { m.reload_chapter(text, sel, w, cx); }
            else { m.load(text, sel, w, cx); }
        });
        t.filter(cx);
    }

    pub(super) fn writer_title(&mut self,title:bool,value:String,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&mut t.session else {return;};
        if s.reload {return;}
        let field=if title {&s.current().title} else {&s.current().toc_title};
        if value==*field {return;}
        if value.encode_utf16().count()>2000 {s.reload=true;self.message("제목은 2,000자까지 입력할 수 있습니다.",cx);return;}
        if title {s.update().title=value;} else {s.update().toc_title=value;}
        s.bump();
        t.changed();
        t.filter(cx);
        cx.notify();
    }

    pub(super) fn writer_choose(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        self.commit_source(w, cx);
        let t=self.studio_mut();
        let Some(s)=&mut t.session else {return;};
        if i>=s.project().chapters.len() || s.i==i {return;}
        s.selections.insert(s.current().id.clone(),t.body.read(cx).range());
        s.choose(i,None);
        s.history.chapter(&s.work.book.project.chapters[s.i].id);
        let position=t.positions.get(&s.current().id).copied();
        if let Some(local) = t.writer_css_tab() { t.load_style(local, w, cx); }
        self.restore_writer_focus(w, cx);
        self.writer_sync(w,cx);
        if let Some(position)=position {self.studio().body.update(cx,|m,cx|m.restore_position(position,cx));}
        cx.notify();
    }

    pub(super) fn writer_history(&mut self,redo:bool,structure:bool,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&mut t.session else {return;};
        s.select = t.body.read(cx).range();
        match s.history(redo,structure) {
            Ok(true)=>{t.changed();self.writer_sync(w,cx);}
            Ok(false)=>self.message("이 영역에는 변경 이력이 없습니다.",cx),
            Err(e)=>self.message(e.to_string(),cx),
        }
        cx.notify();
    }
}
