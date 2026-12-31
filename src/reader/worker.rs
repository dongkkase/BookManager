//! One cancellable file worker per window. Parsing, layout, page paints and
//! search share a source. The next visible page has priority over text search.
use super::{Arc,Result,Meta,Layout,Text,Size,Picture,BookData};
use anyhow::Context;
use leaf::{Source,Raster,epub,pdf};
use std::collections::VecDeque;
use crossbeam_channel::{Sender,Receiver};

#[derive(PartialEq,Eq,Hash,Clone,Copy,Debug)]
pub struct Key {
    pub index:usize,
    pub w:u32,
    pub h:u32,
    pub generation:u64,
    pub search:u64,
    pub notes:u64,
    pub selection: Option<(u32, u32)>,
    pub small:bool,
    pub band:Option<u32>,
}

pub enum Task {
    NavigationArt,
    Pages(Vec<(Key,leaf::comic::Priority)>, super::annotations::Plan),
    Captions(Vec<usize>),
    Layout(u64,Box<Layout>,Option<(usize,u64)>),
    Find(u64,String),
    Read(u64,u64,usize,usize),
    StopReading,
    Illustration(u64,u64,usize,usize),
    Cue(u64,u64,usize,u64,usize),
}

#[derive(Clone)]
pub struct Hit {
    pub page:usize,
    pub start:usize,
    pub end:usize,
    pub summary:String,
}

pub enum Event {
    Author(String),
    NavigationArt(Option<Picture>),
    Families(Vec<String>),
    Captions(u64,Vec<(usize,String)>),
    Ready(u64, Meta, leaf::Positions, Vec<epub::ChapterLink>),
    Located(bool, Vec<super::relocate::Located>),
    Measured(usize, Size, bool),
    Superseded,
    Painted(Key,Picture,Arc<Text>,usize),
    Failed(Key),
    Artwork(u64, Option<(Picture, String, Size)>),
    Sound(super::sound::Options),
    Cue(u64,u64,Vec<u8>),
    Error,
    EmptyPublication,
    OnlyOriginal(u64),
    Found(u64,Vec<Hit>,bool),
    Transcript(u64,u64,usize,Result<String>),
}

pub fn texture(page:Raster)->Picture {
    let buffer=image::RgbaImage::from_raw(page.width,page.height,page.pixels).expect("page buffer");
    Arc::new(gpui::RenderImage::new([image::Frame::new(buffer)]))
}

pub(super) fn start(data:BookData,layout:Layout,queries:Vec<super::relocate::Query>,sound:Option<super::sound::Options>)->(Sender<Task>,async_channel::Receiver<Event>) {
    let (tx,rx)=crossbeam_channel::unbounded();
    let (events,output)=async_channel::bounded(10);
    std::thread::Builder::new().name("book-pages".into()).stack_size(8*1024*1024).spawn(move ||{
        let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||->Result<()>{
            match data {
                BookData::Epub(bytes) => {
                    let doc = epub::Document::new(bytes,layout)?;
                    if !doc.author().is_empty() && events.send_blocking(Event::Author(doc.author().to_owned())).is_err() {
                        return Ok(());
                    }
                    if layout.optimized && !doc.layout().optimized &&
                        events.send_blocking(Event::OnlyOriginal(0)).is_err() {return Ok(());}
                    if doc.has_audio() {
                        let settings=sound.unwrap_or_else(super::sound::Options::legacy);
                        if events.send_blocking(Event::Sound(settings)).is_err() {return Ok(());}
                    }
                    run(doc,&rx,&events,queries,|doc,s|{
                        doc.reflow(s)?;
                        Ok(s.optimized && !doc.layout().optimized)
                    })
                }
                BookData::Text(bytes) => {
                    let doc = epub::PlainText::new(bytes,layout)?;
                    run(doc,&rx,&events,queries,|doc,s|doc.reflow(s).map(|()|false))
                }
                BookData::Comic(doc) => run(*doc, &rx, &events, vec![], |_,_| Ok(false)),
                BookData::Pdf(bytes) => {
                    let pdf=pdf::Pdf::new(Arc::new(bytes)).context("PDF")?;
                    let source=pdf::Document::new(&pdf)?;
                    run(source,&rx,&events,vec![],|_,_|Ok(false))
                }
            }
        }));
        let failure=match result {
            Ok(Ok(()))=>return,
            Ok(Err(e)) if e.is::<epub::EmptyContent>()=>Event::EmptyPublication,
            _=>Event::Error,
        };
        let _=events.send_blocking(failure);
    }).expect("document worker");
    (tx,output)
}

fn locate(doc: &mut impl Source, positions: &leaf::Positions, queries: Vec<super::relocate::Query>,
    events: &async_channel::Sender<Event>) -> Result<()> {
    if !queries.is_empty() {
        let cover = doc.meta().added_cover;
        let located = super::relocate::find(doc, positions, queries, || events.is_closed());
        events.send_blocking(Event::Located(cover, located)).map_err(|_| anyhow::anyhow!("뷰어가 닫혔습니다."))?;
    }
    Ok(())
}

struct Search {
    id:u64,
    query:String,
    next:usize,
    count:usize,
    results:Vec<Hit>,
}

impl Search {
    fn step(&mut self,doc:&mut impl Source,events:&async_channel::Sender<Event>)->bool {
        let i=self.next;
        self.next+=1;
        if let Ok(text)=doc.search_text(i) {
            let hits=super::search::hits(i,&text.value,&self.query,super::search::LIMIT-self.count);
            self.count+=hits.len();
            self.results.extend(hits);
        }
        let done=self.next>=doc.meta().sizes.len() || self.count>=super::search::LIMIT;
        if (done || (!self.results.is_empty() && (self.next.is_multiple_of(16) || self.count==self.results.len())))
            && events.send_blocking(Event::Found(self.id,std::mem::take(&mut self.results),done)).is_err()
        {return true;}
        done
    }
}

fn run<D:Source>(mut doc:D,rx:&Receiver<Task>,events:&async_channel::Sender<Event>,
    queries:Vec<super::relocate::Query>,reflow:impl Fn(&mut D,Layout)->Result<bool>)->Result<()> {
    let positions=doc.positions();
    locate(&mut doc,&positions,queries,events)?;
    let families=doc.families();
    if !families.is_empty() && events.send_blocking(Event::Families(families)).is_err() {return Ok(());}
    if events.send_blocking(Event::Ready(0, doc.navigation_meta(), positions, doc.chapter_links())).is_err(){return Ok(());}
    let mut generation=0;
    let mut queue=VecDeque::new();
    let mut paint_plan = super::annotations::Plan::default();
    let mut captions=VecDeque::new();
    let mut search:Option<Search>=None;
    let mut pass=0;
    let mut read=None;
    let mut cue=None;
    let mut phrases=crate::narration::Replacements::default();
    loop {
        let first=if queue.is_empty() && captions.is_empty() && search.is_none() && read.is_none() && cue.is_none() {
            let Ok(t)=rx.recv() else {break;};
            Some(t)
        } else {None};
        let mut layout=None;
        let mut artwork=None;
        for task in first.into_iter().chain(rx.try_iter()) {
            match task {
                Task::NavigationArt => {
                    let art = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        doc.navigation_art().map(texture)
                    })).ok().flatten();
                    if events.send_blocking(Event::NavigationArt(art)).is_err() { return Ok(()); }
                }
                Task::Pages(wanted, plan) => {
                    queue = wanted.into();
                    paint_plan = plan;
                }
                Task::Captions(pages)=>captions=pages.into(),
                Task::Cue(token,epoch,page,id,source)=>cue=Some((token,epoch,page,id,source)),
                Task::Illustration(token,epoch,page,id)=>artwork=Some((token,epoch,page,id)),
                Task::Layout(id,s,toggle)=>{
                    if let Some((page,key))=toggle {doc.toggle(page,key);}
                    generation=id;
                    layout=Some(*s);
                    queue.clear();
                    captions.clear();
                    search=None;
                    read=None;
                    phrases=Default::default();
                }
                Task::StopReading=>{read=None;phrases=Default::default();}
                Task::Read(id,layout,first,last)=>{
                    if layout!=generation {continue;}
                    if pass!=id {pass=id;phrases=Default::default();}
                    read=Some((first,last));
                }
                Task::Find(id,query)=>{
                    search=(!query.trim().is_empty()).then_some(Search{id,query,next:0,count:0,results:vec![]});
                }
            }
        }
        if events.is_closed(){break;}
        if let Some((token,epoch,page,id))=artwork {
            let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||{
                if epoch!=generation {return None;}
                let (pixels, alt) = doc.illustration(page, id).ok()?;
                let size = doc.illustration_size(page, id).unwrap_or(Size {
                    w: pixels.width as f32, h: pixels.height as f32,
                });
                Some((texture(pixels), alt, size))
            })).ok().flatten();
            if events.send_blocking(Event::Artwork(token,result)).is_err(){break;}
        }
        if let Some(s)=layout {
            if reflow(&mut doc,s)? && events.send_blocking(Event::OnlyOriginal(generation)).is_err() {break;}
            if events.send_blocking(Event::Ready(generation, doc.navigation_meta(), doc.positions(), doc.chapter_links())).is_err(){break;}
        } else if let Some((key,priority))=queue.pop_front() {
            if key.generation!=generation {continue;}
            let painted=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||->Result<Event>{
                let stop=||events.is_closed() || !rx.is_empty();
                if !doc.prepare_image(key.index,priority,&stop)? {return Ok(Event::Superseded);}
                if let Some(size) = doc.measure(key.index)? {
                    return Ok(Event::Measured(key.index,size,doc.tiled(key.index)));
                }
                let bounds=Size{w:key.w as f32,h:key.h as f32};
                let bitmap=if let Some((paper, ink)) = key.selection {
                    doc.selection_layer(key.index, bounds, paper, ink).context("선택 영역을 그릴 수 없습니다.")?
                } else if let Some(start)=key.band {
                    let Some(image)=doc.band(key.index,start,bounds,&stop)? else {return Ok(Event::Superseded);};
                    image
                } else if key.search != 0 || key.notes != 0 {
                    let text = doc.text(key.index)?;
                    let marks = paint_plan.for_page(key, &text.value);
                    let bitmap = doc.render_marked(key.index, bounds, &marks)?;
                    return Ok(Event::Painted(key, texture(bitmap), text, marks.len()));
                } else {doc.render(key.index,bounds)?};
                let text=if key.small || key.selection.is_some() {Arc::new(Text::default())} else {doc.text(key.index).unwrap_or_default()};
                Ok(Event::Painted(key,texture(bitmap),text,0))
            }));
            doc.release_image();
            let result=painted.ok().and_then(Result::ok).unwrap_or(Event::Failed(key));
            if matches!(result,Event::Superseded) {
                if events.is_closed() {break;}
                queue.push_front((key,priority));
                continue;
            }
            if matches!(result, Event::Measured(..)) { queue.clear(); }
            if events.send_blocking(result).is_err(){break;}
        } else if let Some((token,epoch,page,id,source))=cue.take() {
            if generation!=epoch {continue;}
            let bytes=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||doc.audio(page,id,source)))
                .ok().and_then(Result::ok).unwrap_or_default();
            if events.send_blocking(Event::Cue(token,epoch,bytes)).is_err(){break;}
        } else if let Some((first,last))=read.take() {
            let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||->Result<String>{
                let mut lines=vec![];
                for i in first..=last {
                    let page=doc.text(i)?;
                    lines.push(phrases.extract(&page,0..page.value.len())?);
                }
                Ok(lines.join("\n"))
            })).unwrap_or_else(|_|Err(anyhow::anyhow!("낭독할 문장을 가져올 수 없습니다.")));
            if events.send_blocking(Event::Transcript(pass,generation,first,result)).is_err() {break;}
        } else if !captions.is_empty() {
            let mut values=Vec::new();
            while values.len()<8 && rx.is_empty() && !events.is_closed() && let Some(page)=captions.pop_front() {
                let text=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||{
                    if let Some(title) = doc.chapter_title(page) {
                        super::tray::excerpt(title)
                    } else {
                        doc.search_text(page).map(|t|super::tray::excerpt(&t.value)).unwrap_or_default()
                    }
                })).unwrap_or_default();
                values.push((page,text));
            }
            if !values.is_empty() && events.send_blocking(Event::Captions(generation,values)).is_err() {break;}
        } else if let Some(s)=&mut search && s.step(&mut doc,events) {
            search=None;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use leaf::comic::Priority;
    use std::time::{Duration,Instant};

    struct Waiting(Sender<usize>);

    impl Source for Waiting {
        fn meta(&self)->Meta {
            Meta{sizes:vec![Size{w:64.,h:96.};5].into(),toc:Arc::from([]),locators:Arc::from([]),added_cover:false}
        }

        fn prepare_image(&mut self,i:usize,_:Priority,stop:&dyn Fn()->bool)->Result<bool> {
            self.0.send(i)?;
            let start=Instant::now();
            while !stop() {
                assert!(start.elapsed()<Duration::from_secs(5),"discarded request still active");
                std::thread::yield_now();
            }
            Ok(false)
        }

        fn release_image(&mut self) {self.0.send(usize::MAX).unwrap();}
        fn text(&mut self,_:usize)->Result<Arc<Text>> {unreachable!()}
        fn render(&mut self,_:usize,_:Size)->Result<Raster> {unreachable!()}
    }

    #[test]
    fn replacement_and_close_interrupt_work_even_if_the_event_consumer_is_still_waiting() {
        let (commands,rx)=crossbeam_channel::unbounded();
        let (events,consumer)=async_channel::bounded(4);
        let close=consumer.clone();
        let (signal,seen)=crossbeam_channel::unbounded();
        let worker=std::thread::spawn(move||run(Waiting(signal),&rx,&events,vec![],|_,_|Ok(false)));
        let next=||seen.recv_timeout(Duration::from_secs(3)).expect("no release");
        let ask=|index,priority|{
            let key=Key{index,w:64,h:96,generation:0,search:0,notes:0,selection:None,small:priority==Priority::Thumbnail,band:None};
            commands.send(Task::Pages(vec![(key,priority)], Default::default())).unwrap();
        };
        assert!(matches!(consumer.recv_blocking().unwrap(),Event::Ready(..)));
        ask(1,Priority::Thumbnail);
        assert_eq!(next(),1);
        ask(4,Priority::Visible);
        assert_eq!(next(),usize::MAX);
        assert_eq!(next(),4);
        close.close();
        assert_eq!(next(),usize::MAX);
        worker.join().unwrap().unwrap();
        assert!(consumer.is_closed() && consumer.is_empty());
    }
}
