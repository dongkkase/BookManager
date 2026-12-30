use super::*;
use super::http::Remote;
use std::{collections::VecDeque,sync::{Arc,LazyLock,Mutex},time::{Duration,Instant}};
use Provider::*;

mod storage;
use storage::{Kind, Store};

// Only names supported by the metadata editor can become static field keys.
pub(super) fn decode_fields<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Fields, D::Error> {
    use serde::Deserialize;
    let fields = std::collections::BTreeMap::<String, String>::deserialize(input)?;
    fields.into_iter().map(|(name, value)| {
        let key = TYPES.into_iter().flat_map(Media::keys).chain(["narrator"])
            .find(|&k| k == name).ok_or_else(|| serde::de::Error::custom("unknown metadata field"))?;
        Ok((key, value))
    }).collect()
}
use unicode_normalization::UnicodeNormalization;

#[derive(Default,Clone)]
pub struct Batch {
    pub items:Vec<Hit>,
    pub next:bool,
    pub errors:Vec<(Provider,String)>,
    pub received:usize,
}

#[derive(PartialEq)]
struct CacheKey {
    scope:[u8;32],
    source:Provider,
    media:Media,
    query:String,
    page:usize,
    options:[String;5],
    credential_revision:Option<[u8;32]>,
}

impl CacheKey {
    fn new(access:&Access,source:Provider,media:Media,query:&str,page:usize)->Self {
        let policy=&access.policy;
        Self{scope:access.scope,source,media,query:query.to_owned(),page,options:policy.options.clone(),
            credential_revision:source.key().map(|_|policy.keys_version)}
    }
}

struct Cached {
    key:CacheKey,
    data:Page,
    expires:Instant,
    size:usize,
}

#[derive(Default)]
struct Cache {
    store:Option<Arc<Store>>,
    entries:VecDeque<Cached>,
    revision:u64,
    bytes:usize,
    covers: VecDeque<Cover>,
}

struct Cover {
    url: String,
    bytes: Arc<[u8]>,
    expires: Instant,
}

impl Hit {
    fn weight(&self)->usize {
        [&self.title,&self.id,&self.link,&self.score,&self.issue].into_iter().chain(self.aliases.iter())
            .chain(self.covers.iter()).chain(self.fields.values()).map(|v|v.len()+64).sum::<usize>()+256
    }

    pub fn needs_detail(&self)->bool {
        match self.provider {
            Ridi=>get(&self.fields,"isbn").is_empty() || get(&self.fields,"year").is_empty(),
            Google=>slug(&self.id) && get(&self.fields,"rating").is_empty(),
            Vine|Kmas|Goodreads|Lubimy|Kobo|Amazon=>true,
            _=>false,
        }
    }
}

const CAP:usize=8<<20;
const MAX:usize=128;
const TTL: Duration = Duration::from_secs(3600);
static CACHE:LazyLock<Mutex<Cache>>=LazyLock::new(|| {
    let store = (!cfg!(test)).then(|| Arc::new(Store::new(crate::profile::root().join("metadata-cache"))));
    Mutex::new(Cache { store, ..Default::default() })
});

fn cache()->std::sync::MutexGuard<'static,Cache> {CACHE.lock().unwrap_or_else(|e|e.into_inner())}

impl Cache {
    fn lookup(&self,key:&CacheKey)->Option<Page> {
        self.entries.iter().rev().find(|row|&row.key==key && Instant::now()<row.expires)
            .map(|row|row.data.clone())
    }

    // Rankings can change between requests. Only skip IDs already returned
    // by this source for the same query, media, options and credentials.
    fn earlier(&self,access:&Access,media:Media,text:&str,page:usize)->HashSet<(Provider,String)> {
        self.entries.iter().filter(|row|{
            let k=&row.key;
            (1..page).contains(&k.page) && k.query==text && Instant::now()<row.expires
                && *k==CacheKey::new(access,k.source,media,text,k.page)
        }).flat_map(|row|row.data.items.iter().map(Hit::identity)).collect()
    }

    fn put(&mut self,revision:u64,key:CacheKey,value:&Page,expires:Instant) {
        let size=value.items.iter().map(Hit::weight).sum::<usize>()+key.query.len()+256;
        if size>CAP || revision!=self.revision {return;}
        while self.entries.len()>=MAX || self.bytes+size>CAP {
            if let Some(row)=self.entries.pop_front() {self.bytes-=row.size;}
            else {break;}
        }
        self.bytes+=size;
        self.entries.push_back(Cached{data:value.clone(),expires,key,size});
    }

    fn remember_cover(&mut self, revision: u64, url: String, bytes: &[u8], expires: Instant) {
        // Keep the encoded source for both the preview and the file editor.
        // Its budget is separate so a large cover cannot evict search results.
        let size = bytes.len() + url.len();
        if self.revision != revision || size > CAP { return; }
        self.covers.retain(|c| c.url != url && Instant::now() < c.expires);
        let mut used = self.covers.iter().map(|c| c.url.len() + c.bytes.len()).sum::<usize>();
        while self.covers.len() >= MAX || used + size > CAP {
            let Some(old) = self.covers.pop_front() else { break; };
            used -= old.bytes.len() + old.url.len();
        }
        self.covers.push_back(Cover { url, bytes: bytes.into(), expires });
    }

    fn clear(&mut self) {
        *self = Self { store: self.store.clone(), revision: self.revision.wrapping_add(1), ..Default::default() };
    }
}

pub fn clear() {
    cache().clear();
}

// Never wait for SQLite while holding the memory cache lock.
pub fn purge() -> Result<()> {
    let store = cache().store.clone();
    match store {
        Some(db) => db.purge(clear),
        None => { clear(); Ok(()) }
    }
}

pub fn thumbnail(hit: &Hit, cancel: &AtomicBool) -> Option<(crate::art::Picture, Vec<u8>)> {
    thumbnail_with(&CACHE, hit, cancel, |url| {
        let parsed = url::Url::parse(url).ok()?;
        crate::net::get(url, &[parsed.host_str()?], 12 << 20).ok()
    })
}

fn thumbnail_with(pool: &Mutex<Cache>, hit: &Hit, cancel: &AtomicBool, mut fetch: impl FnMut(&str) -> Option<Vec<u8>>)
    -> Option<(crate::art::Picture, Vec<u8>)> {
    let lock = || pool.lock().unwrap_or_else(|e| e.into_inner());
    for candidate in &hit.covers {
        if cancel.load(Ordering::Acquire) { return None; }
        let Some(url) = trusted(hit.provider, candidate) else { continue; };
        let (revision, cached, store) = {
            let cache = lock();
            let found = cache.covers.iter().find(|c| c.url == url && Instant::now() < c.expires);
            (cache.revision, found.map(|c| c.bytes.clone()), cache.store.clone())
        };
        let id = storage::image_id(&url);
        let stored = if cached.is_none() {
            store.as_ref().and_then(|db| db.read(Kind::Image, &id))
        } else { None };
        if cancel.load(Ordering::Acquire) { return None; }
        if let Some((bytes, expires)) = stored
            && let Some(image) = crate::art::decode_cover(bytes.clone(), false) {
            if cancel.load(Ordering::Acquire) { return None; }
            lock().remember_cover(revision, url, &bytes, expires.min(Instant::now() + TTL));
            return Some((image, bytes));
        }
        let bytes = match &cached {
            Some(value) => value.to_vec(),
            None => match fetch(&url) { Some(data) => data, None => continue },
        };
        if cancel.load(Ordering::Acquire) { return None; }
        let Some(image) = crate::art::decode_cover(bytes.clone(), false) else { continue; };
        if cancel.load(Ordering::Acquire) { return None; }
        if cached.is_none() {
            lock().remember_cover(revision, url, &bytes, Instant::now() + TTL);
            if let Some(db) = store {
                db.write(Kind::Image, &id, &bytes, || !cancel.load(Ordering::Acquire) && lock().revision == revision);
            }
        }
        return Some((image, bytes));
    }
    None
}

fn fetch(pool: &Mutex<Cache>, c:&Client,source:Provider,media:Media,text:&str,n:usize)->Result<Page> {
    c.active()?;
    c.access.policy.targets(media,source)?;
    let key=CacheKey::new(c.access,source,media,text,n);
    let lock = || pool.lock().unwrap_or_else(|e| e.into_inner());
    let (revision, store) = {
        let cache=lock();
        if let Some(value)=cache.lookup(&key) {return Ok(value);}
        (cache.revision, cache.store.clone())
    };
    let id = key.id();
    if let Some((bytes, expires)) = store.as_ref().and_then(|db| db.read(Kind::Page, &id))
        && let Ok(data) = serde_json::from_slice::<Page>(&bytes)
        && !data.items.is_empty()
        && data.items.iter().all(|hit| hit.provider == source
            && (hit.link.is_empty() || trusted(source, &hit.link).is_some())
            && hit.covers.iter().all(|url| trusted(source, url).is_some())) {
        c.active()?;
        lock().put(revision, key, &data, expires.min(Instant::now() + TTL));
        return Ok(data);
    }
    c.active()?;
    let data=match source {
        Ridi|Munpia|Kmas|Yes24=>korea::page(source,text,n,c),
        Anilist|Vine=>comics::page(source,text,n,c),
        Goodreads|Kobo|Lubimy|Amazon=>web::page(source,text,n,c),
        Audible|AudNexus|Libro=>audio::page(source,text,n,c),
        Google|OpenLibrary|Itunes|Hardcover|Ranobe|MangaBaka=>catalog::page(source,text,media,n,c),
        Library|Unified=>anyhow::bail!("개별 검색원을 확인하세요."),
    }?;
    c.active()?;
    // An empty response (including a transient empty catalogue) must be
    // retried on the next request, as in the Electron provider handler.
    if data.items.is_empty() { return Ok(data); }
    lock().put(revision,key,&data,Instant::now()+TTL);
    if let Some(db) = store && let Ok(bytes) = serde_json::to_vec(&data) {
        db.write(Kind::Page, &id, &bytes, || c.active().is_ok() && lock().revision == revision);
    }
    Ok(data)
}

pub fn search(access:&Access,media:Media,source:Provider,text:&str,n:usize,cancel:&AtomicBool)->Result<Batch> {
    let transport=Remote::default();
    run(&Client{access,cancel,transport:&transport},media,source,text,n)
}

pub(super) fn run(c:&Client,media:Media,source:Provider,text:&str,n:usize)->Result<Batch> {
    use rayon::prelude::*;
    let query=text.trim().nfc().collect::<String>();
    let text=query.as_str();
    ensure!(!text.is_empty() && text.chars().count()<=512,"검색어를 1~512자로 입력하세요.");
    ensure!((1..=10000).contains(&n),"조회할 페이지를 확인하세요.");
    c.active()?;
    let providers=c.access.policy.targets(media,source)?;
    let pool=rayon::ThreadPoolBuilder::new().num_threads(providers.len().min(3)).build()?;
    let pages=pool.install(||providers.par_iter().map(|&p|(p,fetch(&CACHE,c,p,media,text,n))).collect::<Vec<_>>());
    c.active()?;
    let mut output=Batch::default();
    let mut seen=if n>1 {cache().earlier(c.access,media,text,n)} else {HashSet::new()};
    for (p,result) in pages {
        match result {
            Ok(page)=>{
                output.received+=1;
                output.next|=page.next;
                output.items.extend(page.items.into_iter().filter(|v|seen.insert(v.identity())));
            }
            Err(e)=>output.errors.push((p,e.to_string())),
        }
    }
    if source==Unified {rank::rank(&mut output.items,text);}
    Ok(output)
}

pub fn detail(access:&Access,media:Media,hit:Hit,cancel:&AtomicBool)->Result<Hit> {
    let transport=Remote::default();
    enrich(&Client{access,cancel,transport:&transport},media,hit)
}

pub(super) fn enrich(c:&Client,media:Media,mut hit:Hit)->Result<Hit> {
    c.active()?;
    if !hit.needs_detail() {return Ok(hit);}
    let p=hit.provider;
    c.access.policy.targets(media,p)?;
    let key=CacheKey::new(c.access,p,media,&hit.id,0);
    let revision={
        let cache=cache();
        if let Some(v)=cache.lookup(&key).and_then(|mut v|v.items.pop()) {return Ok(v);}
        cache.revision
    };
    match p {
        Ridi|Kmas=>korea::detail(&mut hit,c)?,
        Google=>catalog::google_rating(&mut hit,c)?,
        Vine=>comics::detail(&mut hit,c)?,
        Kobo|Goodreads|Lubimy|Amazon=>web::detail(&mut hit,c)?,
        _=>(),
    }
    c.active()?;
    cache().put(revision,key,&Page::new(vec![hit.clone()],Some(false)),Instant::now()+TTL);
    Ok(hit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_previews_reuse_validated_bytes_and_respect_expiry_cancellation_and_clear() {
        let pool = Mutex::new(Cache::default());
        let cancel = AtomicBool::new(false);
        let mut hit = Hit::new(OpenLibrary, "표지");
        hit.covers.push("https://example.org/not-a-provider".into());
        hit.cover("https://covers.openlibrary.org/b/id/42.jpg");
        let image = include_bytes!("../../assets/app.png");
        let mut requests = 0;
        let mut fetch = |url: &str| {
            assert_eq!(url, hit.covers[1]);
            requests += 1;
            Some(image.to_vec())
        };
        for _ in 0..2 {
            let (_, bytes) = thumbnail_with(&pool, &hit, &cancel, &mut fetch).unwrap();
            assert_eq!(bytes, image);
        }
        assert_eq!(requests, 1);
        pool.lock().unwrap().covers[0].expires -= TTL;
        assert!(thumbnail_with(&pool, &hit, &cancel, |_| Some(vec![0])).is_none());
        assert!(thumbnail_with(&pool, &hit, &cancel, |_| {
            pool.lock().unwrap().clear();
            Some(image.to_vec())
        }).is_some());
        assert!(pool.lock().unwrap().covers.is_empty());
        assert!(thumbnail_with(&pool, &hit, &cancel, |_| {
            cancel.store(true, Ordering::Release);
            Some(image.to_vec())
        }).is_none());
        assert!(pool.lock().unwrap().covers.is_empty());
    }

    #[test]
    fn large_covers_do_not_displace_search_results_or_exceed_the_image_budget() {
        let mut pool = Cache::default();
        let key = CacheKey::new(&Access::read(&Value::Null),OpenLibrary,Media::Book,"책",1);
        pool.put(0, key, &Page::default(), Instant::now() + TTL);
        for i in 0..=MAX { pool.remember_cover(0, i.to_string(), &[1], Instant::now() + TTL); }
        assert_eq!(pool.covers.len(), MAX);
        assert_eq!(pool.covers[0].url, "1");
        let large = vec![0; CAP / 2];
        for url in ["first", "second"] { pool.remember_cover(0, url.into(), &large, Instant::now() + TTL); }
        assert_eq!(pool.covers.len(), 1);
        assert_eq!(pool.covers[0].url, "second");
        assert_eq!(pool.entries.len(), 1);
        pool.clear();
        assert!(pool.covers.is_empty() && pool.entries.is_empty());
    }

    #[test]
    fn updating_an_api_key_invalidates_authenticated_pages_and_details() {
        let original=Access::read(&json!({"api_keys":{"hardcover":"before"}}));
        let revised=Access::read(&json!({"api_keys":{"hardcover":"after"}}));
        for page in [0,1] {
            let key=|policy,p|CacheKey::new(policy,p,Media::Book,"검색",page);
            assert!(key(&original,Hardcover)!=key(&revised,Hardcover));
            assert!(key(&original,OpenLibrary)==key(&revised,OpenLibrary));
        }
    }

    #[test]
    fn repeated_page_ids_do_not_hide_another_edition_or_a_different_search() {
        let policy=Access::read(&Value::Null);
        let mut pool=Cache::default();
        let media=Media::Audio;
        let key=|page|CacheKey::new(&policy,Libro,media,"Dune",page);
        let book=|id:&str|Hit::identified(Libro,id.to_owned(),"Dune").unwrap();
        for (page,id) in [(0,"detail"),(1,"one"),(2,"two")] {
            pool.put(0,key(page),&Page::new(vec![book(id)],Some(true)),Instant::now()+TTL);
        }
        let mut seen=pool.earlier(&policy,media,"Dune",2);
        assert_eq!(seen.len(),1);
        assert!(!seen.insert(book("one").identity()));
        assert!(seen.insert(book("two").identity()));
        assert!(seen.insert((Audible,"one".into())));
        assert!(pool.earlier(&policy,media,"Another",2).is_empty());
        assert!(pool.earlier(&policy,Media::Book,"Dune",2).is_empty());
        pool.entries[1].expires-=TTL;
        assert!(pool.earlier(&policy,media,"Dune",2).is_empty());
    }
}
