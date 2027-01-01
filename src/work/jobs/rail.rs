//! Worker-side preview queue. Only already generated thumbnail bytes cross
//! the lock. The window decodes just the cards it can currently display.
use super::*;
use std::collections::VecDeque;

const WAITING:usize=120;
const PICTURES:usize=24;
const EMPTY:usize=8;
const INTERVAL:Duration=Duration::from_millis(900);
const ROTATION:Duration=Duration::from_millis(1600);
// Generated covers are normally tens of KiB. Never retain full-size artwork.
pub(super) const BYTE_LIMIT:usize=160*1024;

#[derive(Clone,Copy,Debug,PartialEq,Eq,Default)]
pub(super) enum Mode {
    #[default]
    Files,
    Index,
    Metadata,
}

#[derive(Clone,Debug)]
pub(super) struct Card {
    pub key:Arc<Path>,
    pub image:Option<Arc<Vec<u8>>>,
    pub version:u64,
}

#[derive(Default)]
pub(super) struct Rail {
    mode:Mode,
    source:VecDeque<Card>,
    queue:VecDeque<Card>,
    version:u64,
    due:Option<Duration>,
    rotation:usize,
}

impl Rail {
    pub fn begin(&mut self,mode:Mode) {
        if self.mode==mode{return;}
        self.clear();
        self.mode=mode;
    }

    pub fn clear(&mut self){
        self.source.clear();
        self.queue.clear();
        self.rotation=0;
        self.due=None;
    }

    fn publish(&mut self,card:Card) {
        let real=card.image.is_some();
        let limit=if real{PICTURES}else{EMPTY};
        let kind=|item:&&Card|item.image.is_some()==real;
        if self.source.iter().filter(kind).count()>=limit
            && let Some(i)=self.source.iter().position(|item|kind(&item)){
            self.source.remove(i);
        }
        self.source.push_back(card);
    }

    // Organizer analysis has filenames but no decoded covers. Keep the
    // captions on the same moving cards as later batches finish.
    pub fn push_organizer(&mut self, path: &Path) {
        if self.source.len() >= EMPTY || self.source.iter().any(|item| item.key.as_ref() == path) {
            return;
        }
        self.push(path, None, Duration::ZERO);
        self.due = None;
    }

    pub fn push(&mut self,path:&Path,image:Option<Vec<u8>>,now:Duration){
        if self.mode==Mode::Index || path.file_name().is_none(){return;}
        let image=image.filter(|data|!data.is_empty() && data.len()<=BYTE_LIMIT);
        if image.is_none() && !shared::scan::supported(path){return;}
        let same=|item:&Card|item.key.as_ref()==path;
        let shown=self.source.iter().position(same);
        let waiting=if shown.is_none(){self.queue.iter().position(same)}else{None};
        let old=shown.and_then(|i|self.source.remove(i)).or_else(||waiting.and_then(|i|self.queue.remove(i)));
        let version=if image.is_none() && let Some(card)=&old {card.version}else{
            self.version+=1;
            self.version
        };
        let image=image.map(Arc::new).or_else(||old.as_ref().and_then(|card|card.image.clone()));
        let key=old.map_or_else(||Arc::from(path),|item|item.key);
        let card=Card{key,image,version};
        if self.mode==Mode::Files || shown.is_some() || (self.source.is_empty() && self.queue.is_empty()){
            self.publish(card);
            if self.mode==Mode::Files && self.source.len()>1 {self.due.get_or_insert(now+ROTATION);}
        }else{
            if self.queue.len()==WAITING{self.queue.pop_front();}
            self.queue.push_back(card);
            self.due.get_or_insert(now+INTERVAL);
        }
    }

    // A stalled window advances one card on return, never an entire backlog.
    pub fn visible(&mut self,now:Duration)->(Mode,Vec<Card>){
        if self.due.is_some_and(|t|t<=now) {
            self.due=None;
            if self.mode==Mode::Metadata{
                if let Some(next)=self.queue.pop_front(){self.publish(next);}
                if !self.queue.is_empty(){self.due=Some(now+INTERVAL);}
            }else if self.source.len()>1{
                self.rotation=(self.rotation+1)%self.source.len();
                self.due=Some(now+ROTATION);
            }
        }
        let n=self.source.len();
        let list=if self.mode==Mode::Metadata {
            self.source.iter().skip(n.saturating_sub(5)).cloned().collect()
        }else{
            self.source.iter().cycle().skip(self.rotation).take(n.min(8)).cloned().collect()
        };
        (self.mode,list)
    }

    pub fn failed(&mut self,version:u64){
        if let Some(i)=self.source.iter().position(|card|card.version==version)
            && let Some(mut card)=self.source.remove(i){
            card.image=None;
            self.publish(card);
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    const ZERO:Duration=Duration::ZERO;

    #[::core::prelude::v1::test]
    fn organizer_intake_keeps_visible_captions_when_more_files_arrive() {
        let mut rail = Rail::default();
        for i in 0..32 {
            let path = format!("모험 {i:02}권.cbz");
            rail.push_organizer(Path::new(&path));
            rail.push_organizer(Path::new("모험 00권.cbz"));
            let (_, cards) = rail.visible(Duration::from_secs(i * 3));
            assert_eq!(cards.len(), (i as usize + 1).min(EMPTY));
            for (n, card) in cards.iter().enumerate() {
                assert_eq!(card.key.as_ref(), Path::new(&format!("모험 {n:02}권.cbz")));
                assert_eq!(card.version, n as u64 + 1);
            }
        }
        assert!(rail.queue.is_empty() && rail.due.is_none());
    }

    #[::core::prelude::v1::test]
    fn collection_delay_duplicate_replacement_and_cleanup(){
        let mut rail=Rail::default();
        let a=Path::new("/one/first.PDF");
        let b=Path::new("/two/first.PDF");
        rail.begin(Mode::Index);
        rail.push(a,Some(vec![2]),ZERO);
        assert!(rail.visible(ZERO).1.is_empty());
        rail.begin(Mode::Metadata);
        rail.push(Path::new("image.png"),None,ZERO);
        assert!(rail.visible(ZERO).1.is_empty());
        rail.push(a,None,ZERO);
        rail.push(b,None,ZERO);
        rail.push(b,Some(vec![1]),ZERO);
        assert_eq!(rail.queue.len(),1);
        let v=rail.visible(ZERO).1;
        assert_eq!(v.len(),1);
        assert!(v[0].image.is_none());
        rail.push(a,Some(vec![2]),ZERO);
        rail.push(a,None,ZERO);
        let v=rail.visible(Duration::from_millis(899)).1;
        assert_eq!(v.len(),1);
        assert_eq!(v[0].image.as_deref().unwrap(),&vec![2]);
        let weak=Arc::downgrade(v[0].image.as_ref().unwrap());
        drop(v);
        let v=rail.visible(INTERVAL).1;
        assert_eq!(v.len(),2);
        assert_eq!(v[1].image.as_deref().unwrap(),&vec![1]);
        assert!(rail.due.is_none());
        rail.failed(v[1].version);
        assert!(rail.source[1].image.is_none());
        drop(v);
        rail.clear();
        assert!(weak.upgrade().is_none());
        assert!(rail.queue.is_empty() && rail.source.is_empty() && rail.due.is_none());
    }

    #[::core::prelude::v1::test]
    fn a_hundred_thousand_previews_stay_bounded_and_drain_one_at_a_time(){
        let mut rail=Rail::default();
        rail.begin(Mode::Metadata);
        for i in 0..100_000{
            rail.push(Path::new(&format!("{i}.epub")),(i%3!=0).then(||vec![1]),ZERO);
        }
        assert_eq!((rail.source.len(),rail.queue.len()),(1,120));
        let mut t=Duration::from_secs(9);
        assert_eq!(rail.visible(t).1.len(),2);
        assert_eq!(rail.queue.len(),119);
        while rail.due.is_some(){
            let previous=rail.queue.len();
            t+=INTERVAL;
            assert!(rail.visible(t).1.len()<=5);
            assert_eq!(rail.queue.len()+1,previous);
            assert!(rail.source.len()<=32);
        }
        assert_eq!(rail.source.iter().filter(|a|a.image.is_some()).count(),24);
        assert_eq!(rail.source.iter().filter(|a|a.image.is_none()).count(),8);
        assert_eq!(rail.source.back().unwrap().key.as_ref(),Path::new("99999.epub"));
        rail.begin(Mode::Files);
        for i in 0..35{
            rail.push(Path::new(&format!("{i}.cbz")),Some(vec![5]),t);
        }
        assert!(rail.queue.is_empty());
        let before=rail.visible(t).1;
        assert_eq!(before.len(),8);
        assert_eq!(rail.visible(t+ROTATION).1[0].version,before[1].version);
        rail.push(Path::new("oversized.cbz"),Some(vec![3;BYTE_LIMIT+1]),t);
        assert!(rail.source.back().unwrap().image.is_none());
    }
}
