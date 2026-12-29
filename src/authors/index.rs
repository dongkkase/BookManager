//! Author names follow authorCatalog.js. Do not use a display spelling as a
//! primary key for matching profiles or identifying co-authored books.
use crate::library::Library;
use std::collections::{HashMap,HashSet};
use unicode_normalization::UnicodeNormalization;

fn clean(name:&str)->String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").nfc().collect()
}

pub fn key(name:&str)->String {
    clean(name).to_lowercase()
}

pub fn names(value:&str)->Vec<(String,String)> {
    let mut out:Vec<(String,String)>=Vec::new();
    for part in value.split([',',';','|','\n']) {
        let display=clean(part);
        if display.is_empty() {continue;}
        let k=display.to_lowercase();
        if let Some((_,name))=out.iter_mut().find(|(id,_)|*id==k) {*name=display;}
        else {out.push((k,display));}
    }
    out
}

impl Library {
    pub(crate) fn index_authors(&mut self) {
        let mut actors:HashMap<&str,(String,Vec<usize>)>=HashMap::new();
        let mut grouped:HashMap<&str,Vec<(String,String)>>=HashMap::new();
        let mut paths=HashSet::new();
        let mut books=HashSet::new();
        for b in self.registered() {
            if !b.author.trim().is_empty() {grouped.entry(&b.author).or_insert_with(||names(&b.author));}
        }
        for (i,b) in self.registered().iter().enumerate() {
            let Some(authors)=grouped.get(b.author.as_str()) else {continue;};
            if !authors.is_empty() { books.insert((b.folder, b.file.as_ref(), b.file.is_none().then_some(i))); }
            for (key,name) in authors {
                if let Some(file)=&b.file && !paths.insert((key,b.folder,file)) {continue;}
                actors.entry(key).or_insert_with(|| (name.clone(),Vec::new())).1.push(i);
            }
        }
        let mut actors:Vec<_>=actors.into_values().collect();
        self.authored_books = books.len();
        actors.sort_unstable_by(|a,b|a.0.cmp(&b.0));
        (self.authors,self.author_items)=actors.into_iter().map(|(label,items)|((label,items.len()),items)).unzip();
    }

    // The sidebar lists names in locale order. Only the card view groups them by initial.
    pub(crate) fn author_directory(&self, query: &str) -> Vec<usize> {
        use rayon::slice::ParallelSliceMut;
        let query = query.trim().nfc().collect::<String>().to_lowercase();
        let order = crate::interface::collation::current();
        let mut ids: Vec<_> = (0..self.authors.len()).filter(|&i| {
            query.is_empty() || self.authors[i].0.to_lowercase().contains(&query) || self.matches_author(i, &query)
        }).collect();
        ids.par_sort_by(|&a, &b| order.base.compare(&self.authors[a].0, &self.authors[b].0));
        ids
    }

    pub fn matches_author(&self,id:usize,query:&str)->bool {
        let name=&self.authors[id].0;
        self.profiles.current(name).is_some_and(|profile|profile.name.to_lowercase().contains(query)
            || profile.alternate_names.iter().any(|alias|alias.to_lowercase().contains(query)))
            || self.author_items[id].iter().any(|&i|{
                let b=&self.books[i];
                b.title.to_lowercase().contains(query) || (b.file.is_some() && b.name().to_lowercase().contains(query))
            })
    }

    pub fn author_id(&self,name:&str)->Option<usize> {
        if let Ok(i)=self.authors.binary_search_by(|(label,_)|label.as_str().cmp(name)) {return Some(i);}
        let search=key(name);
        self.authors.iter().position(|(stored,_)|stored.to_lowercase()==search)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{browser::{Browser,Route,Entry},library::Book};
    use std::path::Path;

    #[test]
    #[ignore = "requires an isolated read-only catalog snapshot"]
    fn count_catalog_memberships()->anyhow::Result<()> {
        let root=std::path::PathBuf::from(std::env::var_os("BM_AUDIT_SNAPSHOT").unwrap());
        anyhow::ensure!(root.join("library.db").metadata()?.permissions().readonly());
        let mut lib=crate::snapshot::Snapshot::load(root)?;
        let now=std::time::Instant::now();
        lib.index_authors();
        let count=lib.author_items.iter().map(Vec::len).sum::<usize>();
        let mut seen=HashSet::new();
        let mut files=HashSet::new();
        for ((name,total),items) in lib.authors.iter().zip(&lib.author_items) {
            assert_eq!(*total,items.len());
            let k=key(name);
            assert!(seen.insert(k.clone()));
            for &id in items {
                files.insert(id);
                assert!(names(&lib.books[id].author).iter().any(|(n,_)|*n==k));
            }
        }
        eprintln!("{} authors, {count} memberships, {} files, checked in {:?}",lib.authors.len(),files.len(),now.elapsed());
        assert!(count>=files.len());
        Ok(())
    }

    #[test]
    fn author_pages_keep_numeric_title_order_selection_and_search_across_the_hundredth_book() {
        let mut lib = Library::local(vec![Path::new("examples/books").canonicalize().unwrap()]).unwrap();
        lib.books = (1..=201).rev().map(|n| Book {
            title: format!("연작 {n}권"), author: "한서연".into(), ..Default::default()
        }).collect();
        lib.index_authors();
        let mut b = Browser::default();
        b.visit(Route::Author(0), &lib, true);
        assert_eq!((b.entries.len(), b.author_pending.len()), (100, 101));
        assert_eq!(b.entries[1].title(&lib), "연작 2권");
        b.selection.choose(99, false, false, &b.entries, &lib);
        b.more_author_books();
        assert_eq!((b.entries.len(), b.author_pending.len()), (200, 1));
        assert_eq!(b.selection.active, Some(99));
        assert_eq!(b.entries[99].title(&lib), "연작 100권");
        assert_eq!(b.entries[100].title(&lib), "연작 101권");
        b.more_author_books();
        b.more_author_books();
        assert_eq!(b.entries.len(), 201);
        assert!(b.author_pending.is_empty());
        b.filter_author_books("연작 201", &lib);
        assert_eq!(b.entries, [Entry::Book(0)]);
        b.filter_author_books("", &lib);
        assert_eq!((b.entries.len(), b.author_pending.len()), (100, 101));
        b.visit(Route::Authors, &lib, true);
        assert!(b.author_pending.is_empty());
        assert_eq!(b.entries, [Entry::Author(0)]);
    }

    #[test]
    fn normalized_writer_lists_keep_each_path_only_once() {
        let mut lib=Library::local(vec![Path::new("examples/books").canonicalize().unwrap()]).unwrap();
        let decomposed="김 예지".nfd().collect::<String>();
        lib.books[0].author=format!("  Kim   G, {decomposed}; KIM G | 김 예지\n나");
        lib.books[1].author="  김   예지 ; Kim G  ".into();
        let duplicate=Book {title:"기타".into(),author:"김 예지 | 쌍둥이".into(),file:lib.books[1].file.clone(),
            folder:lib.books[1].folder,..Default::default()};
        lib.books.push(duplicate);
        lib.index_authors();
        let i=lib.author_id("김  예지").unwrap();
        let j=lib.author_id("kim g").unwrap();
        assert_eq!(lib.authors.len(),4);
        assert_eq!(lib.authored_books, 2);
        assert_eq!(lib.authors[i].1,2);
        assert_eq!(lib.author_items[j],[0,1]);
        let mut b=Browser {route:Route::Author(i),..Default::default()};
        b.rebuild(&lib);
        assert_eq!(b.entries.len(),2);
        assert!(b.entries.contains(&Entry::Book(0)) && b.entries.contains(&Entry::Book(1)));
        lib.books[0].title="파란 등대".into();
        lib.activity.added_at=vec![2,5,7];
        b.view = crate::browser::View::Table;
        b.visit(Route::Authors,&lib,true);
        assert_eq!(b.shelf_view(), crate::browser::View::Grid);
        assert_eq!(b.groups, [(0,"ㄱ".into(),1), (1,"ㄴ".into(),1), (2,"ㅅ".into(),1), (3,"K".into(),1)]);
        b.query="등대".into();
        b.rebuild(&lib);
        assert_eq!(b.entries.len(),3);
        b.visit(Route::Author(i),&lib,true);
        assert_eq!(b.view, crate::browser::View::Table);
        b.sort=crate::browser::Sort::Activity;
        b.descending=true;
        b.rebuild(&lib);
        assert_eq!(b.entries,[Entry::Book(1),Entry::Book(0)]);
        lib.books[0].author=" ; || \n".into();
        lib.index_authors();
        assert!(lib.author_id("나").is_none());
    }
}
