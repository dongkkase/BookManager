//! A common writer for internal names, multi-volume extraction and conversion.
use super::*;
use crate::{publication::packed::rewrite,work::bitmap::{self,Policy}};
use crate::publication::{artwork::comic, packed::MAX_XML};
use std::{borrow::Cow,fs};

pub struct Recipe<'a> {
    pub slots:Vec<Slot>,
    pub compression:&'a str,
    pub format:&'a str,
    pub policy:Policy,
}

// All volumes of a single input share the validated directory or unpacked
// streams. Dropping that input also releases its temporary files.
pub struct RenderSource {
    path: PathBuf,
    pub archive: Archive,
    directory: Option<rewrite::Directory>,
    parts: Option<Parts>,
}

impl RenderSource {
    pub fn open(path: &Path, p: &Progress) -> Result<Self> {
        Ok(Self { path: path.to_owned(), archive: Archive::open(path, p)?, directory: None, parts: None })
    }

    pub fn path(&self) -> &Path { &self.path }

    pub fn unpack(&mut self, p: &Progress) -> Result<&Parts> {
        if self.parts.is_none() { self.parts = Some(self.archive.unpack(p)?); }
        Ok(self.parts.as_ref().unwrap())
    }

    pub fn kind(&self) -> Kind {
        match self.archive.reader {
            Reader::Zip(_) => Kind::Zip,
            Reader::Seven(..) => Kind::Seven,
            Reader::Rar(_) => Kind::Rar,
        }
    }
}

#[derive(Default)]
pub struct Stats {
    pub changed:usize,
    pub webp:usize,
    pub pages: Option<comic::Map>,
}

// Page references are in viewer order. Archive offsets, the current editor
// row order and the final sort order may all be different.
fn page_order<'a>(names: impl Iterator<Item = (usize, &'a str)>) -> Vec<usize> {
    let mut pages = names.filter(|(_, name)| leaf::comic::page_name(name))
        .map(|(id, name)| (id, leaf::comic::order_key(name))).collect::<Vec<_>>();
    pages.sort_unstable_by(|a, b| leaf::comic::order(&a.1, &b.1).then(a.0.cmp(&b.0)));
    pages.into_iter().map(|(id, _)| id).collect()
}

fn positions(before: &[usize], after: &[usize]) -> Vec<Option<usize>> {
    let index = after.iter().enumerate().map(|(n, &id)| (id, n)).collect::<HashMap<_, _>>();
    before.iter().map(|id| index.get(id).copied()).collect()
}

struct XmlPages {
    id: usize,
    before: Vec<usize>,
    after: Vec<usize>,
}

// When the renamer flattens scans from several books, each nested XML
// describes its own original folder. A root XML still indexes the whole
// archive. Never apply a sibling volume's offsets to another book.
fn metadata_pages(archive: &Archive, slots: &[Slot], before: &[usize], after: &[usize])
    -> Result<Vec<XmlPages>> {
    let mut folders = HashMap::new();
    for slot in slots {
        let name = &archive.entries[slot.index].name;
        if !leaf::comic::visible(name.as_bytes()) { continue; }
        let (dir, leaf) = name.rsplit_once(['/', '\\']).unwrap_or(("", name));
        if !leaf.eq_ignore_ascii_case("ComicInfo.xml") { continue; }
        ensure!(folders.insert(leaf::comic::order_key(dir), slot.index).is_none(),
            "같은 폴더에 ComicInfo.xml 항목이 여러 개입니다.");
    }
    let mut records = Vec::new();
    let root = if folders.len() == 1 { folders.drain().next().map(|(_, id)| id) } else { folders.remove("") };
    if let Some(id) = root {
        records.push(XmlPages { id, before: before.to_vec(), after: after.to_vec() });
    }
    if !folders.is_empty() {
        let mut groups = HashMap::<usize, (Vec<usize>, Vec<usize>)>::new();
        for (old, pages) in [(true, before), (false, after)] {
            for &page in pages {
                let name = leaf::comic::order_key(&archive.entries[page].name);
                if let Some(&id) = name.rmatch_indices('/').find_map(|(at, _)| folders.get(&name[..at])) {
                    let group = groups.entry(id).or_default();
                    if old { group.0.push(page); } else { group.1.push(page); }
                }
            }
        }
        for (id, (was, now)) in groups {
            if was != now { records.push(XmlPages { id, before: was, after: now }); }
        }
    }
    Ok(records)
}

fn remap_pages(archive: &mut Archive, slots: &[Slot], deleted: bool,
    parts: Option<&Parts>, cache: &Path, edited: &mut HashMap<usize, PathBuf>) -> Result<Option<comic::Map>> {
    let original = |index: usize| {
        let entry = &archive.entries[index];
        (!entry.directory).then_some((index, entry.name.as_str()))
    };
    let before = if deleted {
        page_order((0..archive.entries.len()).filter_map(original))
    } else {
        page_order(slots.iter().filter_map(|slot| original(slot.index)))
    };
    let after = page_order(slots.iter().map(|s| (s.index, s.name.as_str())));
    if before == after { return Ok(None); }
    ensure!(!after.is_empty(), "저장할 이미지가 없습니다.");
    for XmlPages { id, before: was, after: now } in metadata_pages(archive, slots, &before, &after)? {
        ensure!(archive.entries[id].size <= MAX_XML, "ComicInfo.xml이 너무 큽니다.");
        let bytes = if let Some(file) = parts.and_then(|parts| parts.path(id)) {
            fs::read(file)?
        } else { archive.read(id, MAX_XML)? };
        let text = std::str::from_utf8(&bytes).context("ComicInfo.xml이 UTF-8이 아닙니다.")?;
        let data = comic::remap(text, &positions(&was, &now), now.len())?;
        ensure!(data.len() as u64 <= MAX_XML, "ComicInfo.xml이 너무 큽니다.");
        if data != bytes {
            let file = cache.join(id.to_string());
            fs::write(&file, data)?;
            edited.insert(id, file);
        }
    }
    // Keep local reading records. If the current image was deleted, resume
    // at its next surviving neighbour, or at the last survivor at the end.
    let positions = positions(&before, &after);
    let mut next = positions.iter().rev().flatten().next().copied().context("저장할 페이지를 확인하세요.")?;
    let mut pages = Vec::with_capacity(positions.len());
    for new in positions.into_iter().rev() {
        next = new.unwrap_or(next);
        pages.push(next);
    }
    pages.reverse();
    Ok(Some(comic::Map { pages, total: after.len() }))
}

impl Recipe<'_> {
    pub fn render(&mut self,source:&Path,dest:&Path,deleted:bool,p:&Progress)->Result<Stats> {
        self.render_from(&mut RenderSource::open(source, p)?, dest, deleted, p)
    }

    pub fn render_from(&mut self, input: &mut RenderSource, dest: &Path, deleted: bool, p: &Progress) -> Result<Stats> {
        let kind = input.kind();
        let target = kind.target(self.format);
        let raw = kind == Kind::Zip && target == Kind::Zip;
        if !raw { input.unpack(p)?; }
        let source = input.path.as_path();
        let archive = &mut input.archive;
        let mut stats=Stats::default();
        let cache=tempfile::Builder::new().prefix("bookmanager-page-").tempdir()?;
        let mut edited=HashMap::<usize,PathBuf>::new();
        let parts = input.parts.as_ref();
        let mut names=HashSet::new();
        let mut ids=HashSet::new();
        let total=self.slots.len();
        for (n,slot) in self.slots.iter_mut().enumerate() {
            ensure!(!p.stopped(),"작업 중단");
            let id=slot.index;
            ensure!(ids.insert(id),"중복된 압축 항목입니다.");
            let item=archive.entries.get(id).context("내부 항목이 변경됐습니다.")?;
            let original=item.name.clone();
            if !item.directory && leaf::comic::page_name(&original) && self.policy.enabled() {
                p.mark("이미지 최적화",&original,n,total);
                ensure!(item.size<=bitmap::MAX_BYTES,"변환할 이미지의 크기 한도를 넘었습니다.");
                let data=if let Some(path)=parts.and_then(|v|v.path(id)) {
                    fs::read(path)?
                } else {archive.read(id,bitmap::MAX_BYTES)?};
                let mut converted=false;
                if let Some((after,webp))=bitmap::edit(&data,self.policy)? {
                    let path=cache.path().join(id.to_string());
                    fs::write(&path,after)?;
                    edited.insert(id,path);
                    stats.changed+=1;
                    stats.webp+=usize::from(webp);
                    converted=webp;
                }
                if self.policy.webp {
                    let source_ext=original.rsplit_once('.').map_or("jpg",|v|v.1);
                    let suffix=if converted {"webp"} else {source_ext};
                    let stem=slot.name.rsplit_once('.').context("이미지 확장자를 확인하세요.")?.0;
                    slot.name=format!("{stem}.{suffix}");
                }
            }
            ensure!(names.insert(check_name(&slot.name)?),"저장할 내부 파일명이 중복됩니다.");
        }
        stats.pages = remap_pages(archive, &self.slots, deleted, parts, cache.path(), &mut edited)?;
        if raw {
            let Reader::Zip(zip) = &mut archive.reader else { unreachable!() };
            if input.directory.is_none() { input.directory = Some(rewrite::Directory::open(source, zip)?); }
            let directory = input.directory.as_mut().unwrap();
            let write=|mode:&str,to:&Path|directory.write(zip,to,&self.slots,mode,||p.stopped(),|i,z|{
                if let Some(path)=edited.get(&i) {return Ok(Some(fs::read(path)?));}
                if mode!="auto" {
                    let item=z.by_index(i)?;
                    let size=item.size();
                    if item.is_file() && size<=bitmap::MAX_BYTES && leaf::comic::page_name(item.name()) {
                        let mut bytes=Vec::new();
                        item.take(size+1).read_to_end(&mut bytes)?;
                        ensure!(bytes.len() as u64==size,"원본 이미지 데이터가 손상됐습니다.");
                        return Ok(Some(bytes));
                    }
                }
                Ok(None)
            });
            retry_smaller(source,dest,self.compression,self.policy.enabled(),p,write)?;
        } else {
            let parts=parts.unwrap();
            let items=self.slots.iter().map(|step|{
                let name:Cow<'_,str>=if step.name.contains('\\') {Cow::Owned(step.name.replace('\\',"/"))}
                    else {Cow::Borrowed(&step.name)};
                Item{name:name.into_owned(),file:edited.get(&step.index).cloned().or_else(||parts.path(step.index).map(Path::to_owned))}
            }).collect::<Vec<_>>();
            let comment=archive.comment()?;
            retry_smaller(source,dest,self.compression,self.policy.enabled(),p,|mode,to|
                pack(target,to,&items,&comment,mode=="maximum",p))?;
        }
        Ok(stats)
    }
}

fn retry_smaller(source:&Path,dest:&Path,mode:&str,optimize:bool,p:&Progress,
    mut write:impl FnMut(&str,&Path)->Result<()>)->Result<()> {
    write(mode,dest)?;
    if mode=="auto" && optimize && dest.metadata()?.len()>source.metadata()?.len() {
        ensure!(!p.stopped(),"작업 중단");
        let alt=tempfile::NamedTempFile::new_in(dest.parent().unwrap())?.into_temp_path();
        if write("maximum",&alt).is_ok() && alt.metadata()?.len()<dest.metadata()?.len() {
            fs::copy(alt,dest)?;
        }
    }
    ensure!(!p.stopped(),"작업 중단");
    Ok(())
}
