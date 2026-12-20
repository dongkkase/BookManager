use super::{state::*,volume::entry,LIMIT};
use crate::{Library,metadata::Field};
use std::{collections::{HashMap,HashSet},path::{Path,PathBuf},sync::Arc};

// Match the browser's UTF-16 string hash, including non-BMP titles.
fn rank(seed:u32,day:&str,key:&str)->u32 {
    let prefix=format!("{seed}|{day}|");
    let mut hash=2166136261u32;
    for code in prefix.encode_utf16().chain(key.encode_utf16()) {
        hash=(hash^u32::from(code)).wrapping_mul(16777619);
    }
    hash=(hash^(hash>>16)).wrapping_mul(0x7feb352d);
    hash=(hash^(hash>>15)).wrapping_mul(0x846ca68b);
    hash^(hash>>16)
}

fn format(ext:&str,kind:&str) -> usize {
    match ext {
        "EPUB"=>0,"PDF"=>1,"TXT"=>2,
        "3GP"|"AAC"|"AIF"|"AIFF"|"AMR"|"CAF"|"FLAC"|"M4A"|"M4B"|"MP3"|"OGA"|"OGG"|"OPUS"|"WAV"|"WAVE"|"WEBM"=>4,
        _=>match kind.trim().to_ascii_lowercase().as_str() {
            "pdf"=>1,"book"|"novel"|"document"=>2,"audio"|"audiobook"|"audio-book"=>4,_=>3,
        },
    }
}

#[derive(Default)]
pub(super) struct Source {
    id:usize,
    path:PathBuf,
    title:String,
    series:Arc<str>,
    volume:Arc<str>,
    genre:Arc<str>,
    format:usize,
    inferred:bool,
    read:bool,
}

impl Source {
    pub fn batch(lib:&Library,from:usize,to:usize)->Vec<Self> {
        (from..to).filter_map(|id|{
            let book=&lib.books[id];
            let path=lib.path(id).or_else(||(!lib.local).then(||{
                lib.folders[book.folder].path.join(format!("{}-{id}.{}",book.title,book.format))
            }))?;
            let field=|f|lib.snapshot.as_ref().and_then(|s|s.metadata.get(id,f)).cloned().unwrap_or_default();
            Some(Self {
                id,path,title:book.title.clone(),genre:book.genre.clone(),
                series:field(Field::Series),volume:field(Field::Volume),
                format:format(&book.format,lib.field(id,Field::BookType)),
                inferred:book.incomplete && !lib.explicit_volume.contains(&id),
                read:book.percent!=0,
            })
        }).collect()
    }
}

#[derive(Default)]
pub(super) struct Options {
    pub formats:[usize;5],
    pub genres:Vec<(String,String,usize)>,
}

struct Pick {
    id:usize,
    path:String,
    key:String,
    order:(usize,u32),
}

pub(super) struct Picker {
    day:String,
    seed:u32,
    saved:Vec<String>,
    prior:Vec<String>,
    previous:String,
    active:String,
    avoid:String,
    redraw:bool,
    roots:Vec<String>,
    genres:HashSet<String>,
    formats:[bool;5],
    books:HashSet<String>,
    series:HashSet<String>,
    counts:HashMap<Arc<str>,(usize,bool)>,
    options:Options,
    best:Vec<Pick>,
}

pub(super) struct Selection {
    pub ids:Vec<usize>,
    pub at:usize,
    pub record:Record,
    pub options:Options,
}

fn split(genre:&str) -> impl Iterator<Item=&str> {
    genre.split([',',';','|','\n']).map(str::trim).filter(|s|!s.is_empty())
}

impl Picker {
    pub fn new(s:&Saved,day:String,seed:u32,redraw:bool)->Self {
        let prefs=&s.preferences;
        let record=s.record.as_ref();
        let same=record.is_some_and(|v|v.day==day);
        let previous=record.map(|r|if same {r.previous_path.clone()} else {r.path.clone()}).unwrap_or_default();
        let old=record.map(|r|reading_key(&r.path)).unwrap_or_default();
        let prior:Vec<_>=record.into_iter().flat_map(|r|r.paths.iter().map(|v|reading_key(v))).collect();
        let saved=if same && !redraw {prior.clone()} else {Vec::new()};
        let avoid=if redraw && !old.is_empty() {old.clone()} else {reading_key(&previous)};
        let active=if same && !redraw {old} else {String::new()};
        Self {
            day,seed,previous,avoid,active,redraw,saved,prior,
            roots:prefs.libraries.iter().map(|p|path_key(p)).collect(),
            genres:prefs.genres.iter().cloned().collect(),
            formats:TYPES.map(|s|prefs.formats.is_empty()||prefs.formats.iter().any(|f|f==s)),
            books:prefs.excluded_books.iter().map(|v|path_key(&v.path)).collect(),
            series:prefs.excluded_series.iter().map(|v|v.key.clone()).collect(),
            counts:HashMap::new(),options:Options::default(),best:Vec::with_capacity(LIMIT+1),
        }
    }

    pub fn feed(&mut self,items:Vec<Source>,exists:impl Fn(&Path)->bool) {
        for f in items {
            self.options.formats[f.format]+=1;
            let genre=self.counts.entry(f.genre.clone()).or_insert_with(||{
                (0,self.genres.is_empty() || split(&f.genre).any(|g|self.genres.contains(&normalized(g))))
            });
            genre.0+=1;
            if !genre.1 || !self.formats[f.format] || (!self.series.is_empty() && self.series.contains(&normalized(&f.series))) {continue;}
            let Some(path)=f.path.to_str() else {continue};
            if !self.roots.is_empty() || !self.books.is_empty() {
                let name=path_key(path);
                if self.books.contains(&name) || (!self.roots.is_empty() && !self.roots.iter().any(|root|
                    name==*root || name.strip_prefix(root).is_some_and(|suffix|suffix.starts_with('/')))) {continue;}
            }
            let key=reading_key(path);
            let order=if let Some(i)=self.saved.iter().position(|v|v==&key) {
                (i,0)
            } else {
                if f.read {continue;}
                let group=if key==self.avoid {LIMIT+2} else if self.redraw && self.prior.contains(&key) {LIMIT+1} else {LIMIT};
                (group,rank(self.seed,&self.day,&key))
            };
            // The top eight suffice. Check disk presence on the worker only
            // for books that could enter the current list.
            let index=self.best.partition_point(|v| v.order<order ||
                (v.order==order && v.key.encode_utf16().cmp(key.encode_utf16()).is_lt()));
            if index>=LIMIT || self.best.iter().any(|v|v.key==key) {continue;}
            let name=f.path.file_stem().and_then(|s|s.to_str()).unwrap_or_default();
            if !entry(name,&f.title,&f.series,&f.volume,f.inferred) || !exists(&f.path) {continue;}
            self.best.insert(index,Pick {id:f.id,path:path.to_owned(),key,order});
            self.best.truncate(LIMIT);
        }
    }

    pub fn finish(mut self)->Selection {
        if self.redraw && self.best.len()>1 && self.best.iter().map(|p|&p.key).eq(self.prior.iter()) {
            let index=self.best.iter().enumerate().skip(1).find(|(_,v)|v.key!=self.avoid).map_or(1,|(i,_)|i);
            self.best.rotate_left(index);
        }
        let at=self.best.iter().position(|p|p.key==self.active).unwrap_or(0);
        let record=Record {
            version:1,day:self.day,path:self.best.get(at).map(|p|p.path.clone()).unwrap_or_default(),
            previous_path:self.previous,seed:self.seed,paths:self.best.iter().map(|p|p.path.clone()).collect(),
        };
        let mut groups=HashMap::<String,(String,usize)>::new();
        for (raw,(n,_)) in self.counts {
            let mut seen=HashSet::new();
            for title in split(&raw) {
                let key=normalized(title);
                if !seen.insert(key.clone()) {continue;}
                let value=groups.entry(key).or_insert_with(||(title.to_owned(),0));
                if title<value.0.as_str() {value.0=title.to_owned();}
                value.1+=n;
            }
        }
        self.options.genres=groups.into_iter().map(|(key,(title,n))|(key,title,n)).collect();
        self.options.genres.sort_by(|a,b|a.0.cmp(&b.0));
        Selection {ids:self.best.into_iter().map(|p|p.id).collect(),at,record,options:self.options}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(id:usize)->Source {
        Source{id,path:format!("/서가/책{id}.epub").into(),format:0,..Default::default()}
    }
    fn pick(saved:&Saved,day:&str,redraw:bool,items:Vec<Source>)->Selection {
        let mut p=Picker::new(saved,day.into(),124456,redraw);
        p.feed(items,|_|true);
        p.finish()
    }

    #[test]
    fn same_utf16_order_as_existing_viewer_and_restore_single_saved_position() {
        let day="2024-10-19";
        let first=pick(&Saved::default(),day,false,(0..20).rev().map(sample).collect());
        assert_eq!(first.ids,[7,6,17,16,0,10,13,15]);
        let mut record=first.record;
        record.path=record.paths[3].clone();
        let saved=Saved{record:Some(record),..Default::default()};
        let read=|| (0..20).map(|id|Source{read:id==7,..sample(id)}).collect();
        let same=pick(&saved,day,false,read());
        assert_eq!(same.ids,first.ids);
        assert_eq!(same.at,3);
        let next=pick(&saved,"2024-10-20",false,read());
        assert!(!next.ids.contains(&7) && !next.ids.contains(&16));
        let fresh=pick(&saved,day,true,read());
        assert!(fresh.ids.iter().all(|id|!same.ids.contains(id)));
        let partial=pick(&saved,day,false,(0..19).filter(|&id|id!=6)
            .map(|id|Source {volume:if id==17 {"2"} else {""}.into(),..sample(id)}).collect());
        assert_eq!(partial.ids[..6],[7,16,0,10,13,15]);
        assert_eq!(partial.at,1);
        assert_eq!(partial.ids.len(),8);
    }

    #[test]
    fn preferences_match_whole_library_names_and_restore_series_independently() {
        let mut saved=Saved::default();
        let prefs=&mut saved.preferences;
        prefs.formats.push("epub".into());
        prefs.genres.push("sf".into());
        prefs.libraries.push("/서가".into());
        prefs.exclude_book("/서가/책1.epub".into(),"책".into());
        prefs.exclude_series("시리즈".into(),"시리즈".into());
        let items=|| (0..9).map(|i| {
            let path=if i==4 {"/서가2/책1.epub".into()} else {sample(i).path};
            Source {path,read:i==6,series:if i==2 {"시리즈"} else {""}.into(),
                format:if i==3 {1} else {0},genre:if i==5 {"산문"} else {"ＳＦ; SF|기타"}.into(),..sample(i)}
        }).collect();
        let mut p=Picker::new(&saved,"2026-06-01".into(),9,false);
        p.feed(items(),|path|!path.ends_with("책7.epub"));
        let r=p.finish();
        assert_eq!(r.ids.len(),2);
        assert!(r.ids.contains(&0)&&r.ids.contains(&8));
        assert_eq!(r.options.genres.iter().find(|g|g.0=="sf").unwrap().2,8);
        saved.preferences.excluded_series.clear();
        assert!(pick(&saved,"2026-06-01",false,items()).ids.contains(&2));
        assert!(pick(&saved,"2026-06-01",true,vec![Source {read:true,..sample(1)}]).ids.is_empty());
    }
}
