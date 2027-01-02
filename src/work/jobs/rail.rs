//! Worker-side preview queue. Library scans publish encoded thumbnails.
//! Moves can also reuse the small, already decoded images from the shelf.
use super::*;
use std::collections::VecDeque;

const WAITING:usize=120;
const PICTURES:usize=24;
const EMPTY:usize=8;
const INTERVAL:Duration=Duration::from_millis(900);
// Generated covers are normally tens of KiB. Never retain full-size artwork.
pub(super) const BYTE_LIMIT:usize=160*1024;

#[derive(Clone,Copy,Debug,PartialEq,Eq,Default)]
pub(super) enum Mode {
    #[default]
    Files,
    Index,
    Metadata,
    Move,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Thumbnail {
    Encoded(Arc<Vec<u8>>),
    Ready(art::Picture),
}

#[derive(Clone,Debug)]
pub(super) struct Card {
    pub key:Arc<Path>,
    pub image: Option<Thumbnail>,
    pub version:u64,
}

#[derive(Default)]
pub(super) struct Rail {
    mode:Mode,
    source:VecDeque<Card>,
    queue:VecDeque<Card>,
    version:u64,
    due:Option<Duration>,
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
        self.due=None;
    }

    fn trim(&mut self, real: bool) {
        let limit = if real { PICTURES } else { EMPTY };
        let kind = |card: &&Card| card.image.is_some() == real;
        if self.source.iter().filter(kind).count() > limit
            && let Some(i) = self.source.iter().position(|card| kind(&card)) {
            self.source.remove(i);
        }
    }

    fn publish(&mut self, card: Card) {
        let real = card.image.is_some();
        self.source.push_back(card);
        self.trim(real);
    }

    // Cached previews only need a few cards in reserve. Do not read a
    // thumbnail from disk for every file in an unchanged library.
    pub fn enabled(&self) -> bool { self.mode != Mode::Files }

    pub fn needs_sample(&self) -> bool {
        matches!(self.mode, Mode::Index | Mode::Metadata) && self.queue.len() < 5
    }

    pub fn push(&mut self,path:&Path,image:Option<Vec<u8>>,now:Duration){
        let image = image.filter(|data| !data.is_empty() && data.len() <= BYTE_LIMIT)
            .map(|data| Thumbnail::Encoded(Arc::new(data)));
        self.enqueue(path, image, now);
    }

    pub fn moving(&mut self, path: &Path, picture: Option<art::Picture>, now: Duration) {
        if self.mode != Mode::Move { return; }
        self.enqueue(path, picture.map(Thumbnail::Ready), now);
    }

    fn enqueue(&mut self, path: &Path, image: Option<Thumbnail>, now: Duration) {
        if !self.enabled() || path.file_name().is_none() { return; }
        if image.is_none() && !shared::scan::supported(path){return;}
        // A cover can finish after its placeholder is visible. Upgrade it
        // in place so neither a duplicate nor a failed decode reorders books.
        if let Some(card) = self.source.iter_mut().chain(&mut self.queue).find(|c| c.key.as_ref() == path) {
            let Some(image) = image else { return; };
            if card.image.as_ref() == Some(&image) { return; }
            self.version += 1;
            card.image = Some(image);
            card.version = self.version;
            self.trim(true);
            return;
        }
        self.version += 1;
        let card = Card { key: Arc::from(path), image, version: self.version };
        if self.source.is_empty() && self.queue.is_empty() {
            self.publish(card);
        } else {
            if self.queue.len() == WAITING { self.queue.pop_front(); }
            self.queue.push_back(card);
            self.due.get_or_insert(now + INTERVAL);
        }
    }

    // A stalled window advances one card on return, never an entire backlog.
    pub fn visible(&mut self,now:Duration)->(Mode,Vec<Card>){
        if self.due.is_some_and(|t|t<=now) {
            self.due=None;
            if let Some(next)=self.queue.pop_front(){self.publish(next);}
            if !self.queue.is_empty(){self.due=Some(now+INTERVAL);}
        }
        let n=self.source.len();
        let list=self.source.iter().skip(n.saturating_sub(5)).cloned().collect();
        (self.mode,list)
    }

    pub fn failed(&mut self, version: u64) {
        if let Some(card) = self.source.iter_mut().find(|c| c.version == version) {
            card.image = None;
            self.trim(false);
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    const ZERO:Duration=Duration::ZERO;

    #[::core::prelude::v1::test]
    fn indexing_shows_a_bounded_slide_and_metadata_starts_its_own_queue() {
        let mut rail = Rail::default();
        assert!(!rail.needs_sample());
        rail.begin(Mode::Index);
        for i in 0..6 {
            assert!(rail.needs_sample());
            rail.push(Path::new(&format!("모험 {i:02}권.cbz")), Some(vec![i]), ZERO);
        }
        assert!(!rail.needs_sample());
        assert_eq!(rail.visible(ZERO).1.len(), 1);
        assert_eq!(rail.visible(INTERVAL).1.len(), 2);
        assert!(rail.needs_sample());
        for n in 2..=5 { rail.visible(INTERVAL * n); }
        let (mode, visible) = rail.visible(INTERVAL * 6);
        assert_eq!(mode, Mode::Index);
        assert_eq!(visible.len(), 5);
        assert_eq!(visible[0].key.as_ref(), Path::new("모험 01권.cbz"));
        rail.begin(Mode::Metadata);
        assert!(rail.visible(INTERVAL * 7).1.is_empty());
    }

    #[::core::prelude::v1::test]
    fn collection_delay_duplicate_replacement_and_cleanup(){
        let mut rail=Rail::default();
        let a=Path::new("/one/first.PDF");
        let b=Path::new("/two/first.PDF");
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
        let Some(Thumbnail::Encoded(bytes)) = &v[0].image else { panic!("expected encoded cover"); };
        assert_eq!(bytes.as_slice(), &[2]);
        let weak = Arc::downgrade(bytes);
        drop(v);
        let v=rail.visible(INTERVAL).1;
        assert_eq!(v.len(),2);
        assert_eq!(v[1].image, Some(Thumbnail::Encoded(Arc::new(vec![1]))));
        assert!(rail.due.is_none());
        rail.failed(v[1].version);
        assert!(rail.source[1].image.is_none());
        drop(v);
        rail.clear();
        assert!(weak.upgrade().is_none());
        assert!(rail.queue.is_empty() && rail.source.is_empty() && rail.due.is_none());
    }

    #[::core::prelude::v1::test]
    fn replacements_do_not_start_an_extra_slide_or_move_a_queued_cover() {
        let mut rail = Rail::default();
        rail.begin(Mode::Move);
        let books = ["A.cbz", "B.cbz", "C.cbz", "D.cbz"].map(Path::new);
        for book in books { rail.push(book, None, ZERO); }
        rail.visible(INTERVAL);
        for book in [books[0], books[2]] { rail.push(book, Some(vec![7]), INTERVAL); }
        let first = rail.visible(INTERVAL).1;
        assert_eq!(first[0].key.as_ref(), books[0]);
        let version = first[0].version;
        rail.push(books[0], Some(vec![7]), INTERVAL);
        assert_eq!(rail.visible(INTERVAL).1[0].version, version);
        rail.failed(version);
        let next = rail.visible(INTERVAL * 2).1;
        assert_eq!(next.iter().map(|item| item.key.as_ref()).collect::<Vec<_>>(), &books[..3]);
        assert!(next[0].image.is_none() && next[2].image.is_some());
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
        assert!(rail.queue.is_empty() && rail.visible(t).1.is_empty());
        rail.begin(Mode::Move);
        rail.push(Path::new("oversized.cbz"),Some(vec![3;BYTE_LIMIT+1]),t);
        assert!(rail.source.back().unwrap().image.is_none());
    }
}
