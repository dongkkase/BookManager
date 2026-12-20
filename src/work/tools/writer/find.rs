use super::*;
use crate::{cleaner::search::Query,writer::search::{self,Results}};
use std::rc::Rc;
mod panel;

#[derive(PartialEq)]
struct Key {query:Query,index:usize,revision:u64,whole:bool}

pub(super) struct Find {
    pub open:bool,
    pub replace:bool,
    pub whole:bool,
    pub regex:bool,
    pub case:bool,
    pub term:Entity<TextInput>,
    pub fill:Entity<TextInput>,
    pub pending:bool,
    key:Option<Key>,
    stop:Arc<AtomicBool>,
    result:Option<Results>,
    select:bool,
    error:String,
}

impl Find {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let mut input=|hint:&str|{
            let e=cx.new(|cx|TextInput::new(hint,cx));
            cx.observe(&e,|_,_,cx|cx.notify()).detach();
            e
        };
        Self{term:input("본문에서 찾기"),fill:input("바꿀 내용"),open:false,replace:false,whole:false,regex:false,
            case:false,key:None,stop:Arc::new(AtomicBool::new(false)),result:None,select:false,pending:false,error:String::new()}
    }

    pub fn stop(&mut self) {
        self.stop.store(true,Ordering::Release);
        self.open=false;
        self.result=None;
        self.key=None;
        self.pending=false;
        self.error.clear();
    }

    pub(super) fn live(&self)->Option<&Results> {
        if self.pending || !self.error.is_empty() {None} else {self.result.as_ref()}
    }
}

impl Desk {
    pub(super) fn writer_find_open(&mut self,replace:bool,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let body=t.body.read(cx);
        let range=body.range();
        let find=&mut t.find;
        let term=if !range.is_empty() && range.len()<=1024 && !body.composing() {
            body.text().byte_slice(range).to_string()
        } else {String::new()};
        if !term.is_empty() && !term.contains(['\n','\u{fffc}']) && term.encode_utf16().count()<=256 && !find.regex {
            find.term.update(cx,|v,cx|v.set(&term,w,cx));
        }
        let text=find.term.read(cx).content.clone();
        find.open=true;
        find.replace=replace;
        t.toolbar.rack.scroll_to_bottom();
        find.term.update(cx,|v,cx|v.replace_selection(&text,w,cx));
        find.term.focus_handle(cx).focus(w,cx);
        cx.notify();
    }

    pub(super) fn writer_find_close(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        t.find.stop();
        t.body.update(cx,|v,cx|v.highlight(Rc::default(),cx));
        t.body.focus_handle(cx).focus(w,cx);
        cx.notify();
    }

    pub(super) fn writer_search_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=t.session.as_ref() else {return;};
        let f=&mut t.find;
        if !f.open || s.composing || f.term.read(cx).marked_range.is_some() {return;}
        let query=Query{query:f.term.read(cx).content.to_string(),case_sensitive:f.case,regex:f.regex,..Default::default()};
        let key=Key{query:query.clone(),index:s.i,whole:f.whole,revision:s.project().revision};
        if f.key.as_ref()==Some(&key) {return;}
        f.stop.store(true,Ordering::Release);
        f.stop=Arc::new(AtomicBool::new(false));
        f.error.clear();
        f.pending=false;
        let whole=f.whole;
        f.select=f.select || f.key.as_ref().is_none_or(|k|k.query!=query || k.whole!=whole);
        f.key=Some(key);
        t.body.update(cx,|m,cx|m.highlight(Rc::default(),cx));
        if query.query.is_empty() {f.result=None;return;}
        let stop=f.stop.clone();
        let prev=f.result.take();
        f.pending=true;
        let project=s.project().clone();
        let i=s.i;
        cx.spawn_in(w,async move|view,cx|{
            cx.background_executor().timer(Duration::from_millis(150)).await;
            if stop.load(Ordering::Acquire) {return;}
            let token=stop.clone();
            let result=cx.background_spawn(async move {search::find(&project,i,whole,query,prev.as_ref(),&token)}).await;
            if stop.load(Ordering::Acquire) {return;}
            let _=view.update_in(cx,|d,w,cx|{
                let t=d.studio_mut();
                let f=&mut t.find;
                if !Arc::ptr_eq(&stop,&f.stop) {return;}
                f.pending=false;
                match result {
                    Err(e)=>f.error=e.to_string(),
                    Ok(hits)=>{
                        if !t.session.as_ref().is_some_and(|s|s.project().revision==hits.revision && s.i==hits.index) {cx.notify();return;}
                        let position=t.body.read(cx).range();
                        let highlight=Rc::new(hits.matches.clone());
                        let choice=if f.select {hits.next(position,true,true)} else {None};
                        f.select=false;
                        f.result=Some(hits);
                        t.body.update(cx,|m,cx|m.highlight(highlight,cx));
                        if let Some((i,span))=choice {d.writer_show_hit(i,span,w,cx);}
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    fn writer_show_hit(&mut self,i:usize,span:Range<usize>,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&mut t.session else {return;};
        if i!=s.i {
            s.selections.insert(s.current().id.clone(),t.body.read(cx).range());
            s.choose(i,Some(span));
            s.history.chapter(&s.work.book.project.chapters[s.i].id);
            self.writer_sync(w,cx);
        } else {t.body.update(cx,|m,cx|m.show(span,false,w,cx));}
        cx.notify();
    }
    pub(super) fn writer_find_move(&mut self,next:bool,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio();
        let Some(hits)=t.find.live() else {return;};
        if let Some((index,span))=hits.next(t.body.read(cx).range(),next,false) {
            self.writer_show_hit(index,span,w,cx);
        }
    }

    pub(super) fn writer_replace(&mut self,all:bool,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio();
        let (Some(s),Some(hits))=(&t.session,t.find.live()) else {return;};
        if s.composing || hits.total==0 || hits.revision!=s.project().revision || hits.index!=s.i {return;}
        let range=t.body.read(cx).range();
        if !all && hits.at(&range).is_none() {self.writer_find_move(true,w,cx);return;}
        let book=all && hits.whole;
        let project=s.project().clone();
        let hits=hits.clone();
        let one=(!all).then(||range.clone());
        let text=t.find.fill.read(cx).content.to_string();
        self.run_job("본문 바꾸기",w,cx,move|p|{
            let changes=search::replace(&project,&hits,text,one,p.flag())?;
            ensure!(p.finish(),"중단했습니다.");
            Ok(changes)
        },move|s,out,w,cx|{
            let t=s.studio_mut();
            let Some(doc)=&mut t.session else {return;};
            if out.changed==0 {s.writer_find_move(true,w,cx);return;}
            let after=out.after.map_or_else(||range.clone(),|r|r.end..r.end);
            match doc.apply_rows(out.revision,out.chapters,book,range,after) {
                Ok(())=>{
                    t.changed();
                    t.status=crate::interface::translated!("{}개 바꿈",number(out.changed));
                    t.find.select = !all;
                    t.find.fill.focus_handle(cx).focus(w,cx);
                    s.writer_sync(w,cx);
                }
                Err(e)=>s.message(e.to_string(),cx),
            }
            cx.notify();
        });
    }
}
