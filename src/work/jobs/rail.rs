//! Worker-side preview queue. Library scans publish encoded thumbnails.
//! Moves can also reuse the small, already decoded images from the shelf.
use super::*;
use std::collections::VecDeque;

const WAITING:usize=120;
pub(super) const PICTURES: usize = 24;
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

impl Thumbnail {
    pub(super) fn same_picture(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Ready(a), Self::Ready(b)) => Arc::ptr_eq(a, b)
                || a.size(0) == b.size(0) && a.as_bytes(0) == b.as_bytes(0),
            _ => self == other,
        }
    }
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
    replay: Option<Duration>,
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
        self.replay = None;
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
        matches!(self.mode, Mode::Index | Mode::Metadata)
            && self.queue.iter().filter(|card| card.image.is_some()).take(5).count() < 5
    }

    pub fn push(&mut self,path:&Path,image:Option<Vec<u8>>,now:Duration){
        let image = image.filter(|data| !data.is_empty() && data.len() <= BYTE_LIMIT)
            .map(|data| Thumbnail::Encoded(Arc::new(data)));
        self.enqueue(path, image, now);
    }

    pub fn moving(&mut self, path: &Path, picture: Option<art::Picture>, now: Duration) -> bool {
        self.mode == Mode::Move && self.enqueue(path, picture.map(Thumbnail::Ready), now)
    }

    // Return whether a real, distinct cover was accepted. Multiple files can
    // share a cover, including separately decoded copies of the same page.
    fn enqueue(&mut self, path: &Path, image: Option<Thumbnail>, now: Duration) -> bool {
        if !self.enabled() || path.file_name().is_none() { return false; }
        if let Some(picture) = &image {
            if self.source.iter().chain(&self.queue).any(|card|
                card.image.as_ref().is_some_and(|old| old.same_picture(picture))) { return false; }
        } else if !shared::scan::supported(path) { return false; }
        // A cover can finish after its placeholder is visible. Upgrade it
        // in place so neither a duplicate nor a failed decode reorders books.
        if let Some(card) = self.source.iter_mut().chain(&mut self.queue).find(|c| c.key.as_ref() == path) {
            let Some(image) = image else { return false; };
            self.version += 1;
            card.image = Some(image);
            card.version = self.version;
            self.trim(true);
            return true;
        }
        self.version += 1;
        let real = image.is_some();
        let card = Card { key: Arc::from(path), image, version: self.version };
        if self.source.is_empty() && self.queue.is_empty() {
            self.publish(card);
        } else {
            if self.queue.len() == WAITING {
                if let Some(i) = self.queue.iter().position(|v| v.image.is_none()) {
                    self.queue.remove(i);
                } else if real {
                    self.queue.pop_front();
                } else {
                    return false;
                }
            }
            self.queue.push_back(card);
            if self.due.is_none() {
                self.due = Some(self.replay.take().unwrap_or(now + INTERVAL));
            }
        }
        real
    }

    // A stalled window advances one card on return, never an entire backlog.
    pub fn visible(&mut self,now:Duration)->(Mode,Vec<Card>){
        let mut replay = self.replay.is_some_and(|t| t <= now);
        // A placeholder should never delay the first usable picture, even for
        // a short job whose first file is text or a missing cached thumbnail.
        let first = self.source.iter().all(|card| card.image.is_none())
            && self.queue.iter().any(|card| card.image.is_some());
        if first || self.due.is_some_and(|t| t <= now) {
            // Do not spend minutes showing the same placeholder while covers are queued.
            let next = self.queue.iter().position(|item| item.image.is_some()).unwrap_or(0);
            if let Some(card) = self.queue.remove(next) {
                replay = card.image.is_none() && self.source.iter().any(|v| v.image.is_some());
                self.publish(card);
            }
            self.due = (!self.queue.is_empty()).then_some(now + INTERVAL);
            if self.due.is_none() { self.replay = Some(now + INTERVAL); }
        }
        if replay && self.source.len() > 1 {
            // A slow copy can outlast its thumbnail producer. Keep the same bounded
            // pool moving, and give a new arrival the very next slot.
            let i = self.source.iter().position(|item| item.image.is_some()).unwrap_or(0);
            self.source.rotate_left(i + 1);
            if self.due.is_none() { self.replay = Some(now + INTERVAL); }
        }
        (self.mode, self.current())
    }

    pub fn current(&self) -> Vec<Card> {
        let mut visible = self.source.iter().rev().filter(|card| card.image.is_some())
            .take(5).cloned().collect::<Vec<_>>();
        visible.reverse();
        if visible.is_empty() && let Some(last) = self.source.back() {
            visible.push(last.clone());
        }
        visible
    }

    pub fn failed(&mut self, version: u64) {
        let Some(index) = self.source.iter().position(|card| card.version == version) else { return; };
        self.source[index].image = None;
        // A rejected arrival never appeared, so its successor can use this
        // slot. Updating an older tile must not advance the whole slide.
        if index + 1 == self.source.len() && self.queue.iter().any(|card| card.image.is_some()) {
            self.due = Some(Duration::ZERO);
        }
        self.trim(false);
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
        for n in 2..5 { rail.visible(INTERVAL * n); }
        let (mode, visible) = rail.visible(INTERVAL * 5);
        assert_eq!(mode, Mode::Index);
        assert_eq!(visible.len(), 5);
        assert_eq!(visible[0].key.as_ref(), Path::new("모험 01권.cbz"));
        assert_eq!(rail.visible(INTERVAL * 6).1[4].key.as_ref(), Path::new("모험 00권.cbz"));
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
        let v = rail.visible(ZERO).1;
        assert_eq!(v.len(), 1);
        assert!(v[0].image.is_none());
        rail.push(b,None,ZERO);
        rail.push(b,Some(vec![1]),ZERO);
        assert_eq!(rail.queue.len(),1);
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
        rail.push(books[0], Some(vec![7]), INTERVAL);
        rail.push(books[2], Some(vec![8]), INTERVAL);
        let first = rail.visible(INTERVAL).1;
        assert_eq!(first[0].key.as_ref(), books[0]);
        let version = first[0].version;
        rail.push(books[0], Some(vec![7]), INTERVAL);
        assert_eq!(rail.visible(INTERVAL).1[0].version, version);
        rail.failed(version);
        let next = rail.visible(INTERVAL * 2).1;
        assert_eq!(rail.source.iter().map(|item| item.key.as_ref()).collect::<Vec<_>>(), &books[..3]);
        assert!(rail.source[0].image.is_none() && rail.source[2].image.is_some());
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].key.as_ref(), books[2]);
    }

    #[::core::prelude::v1::test]
    fn rejected_images_do_not_consume_intervals_or_reduce_an_already_full_slide() {
        let mut rail = Rail::default();
        rail.begin(Mode::Metadata);
        for n in 1..=18 {
            rail.push(Path::new(&format!("{n}.epub")), Some(vec![n]), ZERO);
        }
        for n in 0..5 { rail.visible(INTERVAL * n); }
        let versions = |cards: Vec<Card>| cards.into_iter().map(|c| c.version).collect::<Vec<_>>();
        let now = INTERVAL * 5;
        for rejected in 6..=17 {
            let candidate = rail.visible(now).1;
            assert_eq!(candidate.last().unwrap().version, rejected);
            rail.failed(rejected);
            assert_eq!(versions(rail.current()), [1, 2, 3, 4, 5]);
        }
        assert_eq!(versions(rail.visible(now).1), [2, 3, 4, 5, 18]);
        assert_eq!(versions(rail.visible(now + INTERVAL - Duration::from_millis(1)).1), [2, 3, 4, 5, 18]);
        assert_eq!(versions(rail.visible(now + INTERVAL).1), [3, 4, 5, 18, 1]);
    }

    #[::core::prelude::v1::test]
    fn slides_keep_moving_after_the_last_preview_and_new_books_take_priority() {
        for mode in [Mode::Index, Mode::Metadata, Mode::Move] {
            let mut rail = Rail::default();
            rail.begin(mode);
            for n in 1..=8 {
                rail.push(Path::new(&format!("{n}.cbz")), Some(vec![n]), ZERO);
            }
            let visible = |rail: &mut Rail, tick: u32| {
                rail.visible(INTERVAL * tick).1.into_iter().map(|card| {
                    let Some(Thumbnail::Encoded(bytes)) = card.image else { panic!("placeholder") };
                    bytes[0]
                }).collect::<Vec<_>>()
            };
            for n in 0..7 { visible(&mut rail, n); }
            assert_eq!(visible(&mut rail, 7), [4, 5, 6, 7, 8]);
            assert_eq!(visible(&mut rail, 8), [5, 6, 7, 8, 1]);
            assert_eq!(visible(&mut rail, 9), [6, 7, 8, 1, 2]);
            rail.push(Path::new("9.cbz"), Some(vec![9]), INTERVAL * 9);
            assert_eq!(visible(&mut rail, 10), [7, 8, 1, 2, 9]);
            assert_eq!(visible(&mut rail, 90), [8, 1, 2, 9, 3]);
            rail.clear();
            assert!(visible(&mut rail, 91).is_empty());
        }
    }

    #[::core::prelude::v1::test]
    fn slides_prefer_distinct_images_to_duplicate_or_missing_covers() {
        let mut rail = Rail::default();
        rail.begin(Mode::Move);
        for n in 0..40 { rail.push(Path::new(&format!("{n}.epub")), None, ZERO); }
        for (i, shade) in [30, 30, 80].into_iter().enumerate() {
            let picture = art::texture(image::RgbaImage::from_pixel(5, 5, image::Rgba([shade, 0, 0, 255])));
            rail.moving(Path::new(&format!("{i}.cbz")), Some(picture), ZERO);
        }
        let first = rail.visible(ZERO).1;
        assert_eq!(first.len(), 1);
        assert!(first[0].image.is_some());
        assert_eq!(rail.visible(INTERVAL - Duration::from_millis(1)).1.len(), 1);
        let shown = rail.visible(INTERVAL).1;
        assert_eq!(shown.len(), 2);
        assert!(shown.iter().all(|card| card.image.is_some()));
    }

    #[::core::prelude::v1::test]
    fn repeated_covers_and_misses_do_not_crowd_out_a_fresh_volume() {
        let mut rail = Rail::default();
        rail.begin(Mode::Index);
        rail.push(Path::new("first.cbz"), Some(vec![1]), ZERO);
        for i in 0..2 * WAITING {
            let path = format!("copy-{i}.cbz");
            rail.push(Path::new(&path), Some(vec![1]), ZERO);
            rail.push(Path::new(&format!("missing-{i}.cbz")), None, ZERO);
        }
        assert_eq!(rail.queue.len(), WAITING);
        rail.push(Path::new("new.cbz"), Some(vec![2]), ZERO);
        let cards = rail.visible(INTERVAL).1;
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[1].key.as_ref(), Path::new("new.cbz"));
        for i in 2..=WAITING as u32 + 2 {
            let replay = rail.visible(INTERVAL * i).1;
            assert_eq!(replay.len(), 2);
            assert_eq!(replay[0].key, cards[(i as usize - 1) % 2].key);
        }
        assert_eq!(rail.source.iter().filter(|a| a.image.is_none()).count(), EMPTY);
    }

    #[::core::prelude::v1::test]
    fn a_hundred_thousand_previews_stay_bounded_and_drain_one_at_a_time(){
        let mut rail=Rail::default();
        rail.begin(Mode::Metadata);
        for i in 0u32..100_000 {
            rail.push(Path::new(&format!("{i}.epub")), (i % 3 != 0).then(|| i.to_le_bytes().to_vec()), ZERO);
        }
        assert_eq!((rail.source.len(),rail.queue.len()),(1,120));
        let mut t=Duration::from_secs(9);
        let first = rail.visible(t).1;
        assert_eq!(first.len(), 1);
        assert!(first[0].image.is_some());
        assert_eq!(rail.queue.len(),119);
        while rail.due.is_some(){
            let previous=rail.queue.len();
            t+=INTERVAL;
            assert!(rail.visible(t).1.len()<=5);
            assert_eq!(rail.queue.len()+1,previous);
            assert!(rail.source.len()<=32);
        }
        assert_eq!(rail.source.iter().filter(|a|a.image.is_some()).count(),24);
        // Empty arrivals cannot evict the last real covers from a full queue.
        assert_eq!(rail.source.iter().filter(|a| a.image.is_none()).count(), 1);
        assert!(rail.source.iter().any(|item| item.key.as_ref() == Path::new("99998.epub")));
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
