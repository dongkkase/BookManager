use super::names;
use crate::work::{Progress,container::{Archive,Slot},intake::{self,Member}};
use anyhow::{Context,Result,ensure};
use std::{collections::{BTreeMap,HashMap},path::{Path,PathBuf},sync::LazyLock};
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Naming {
    Extracted,
    Previous,
    Edited,
    Generated,
}

#[derive(Clone)]
pub struct Volume {
    pub original:String,
    // "Root_Files" can also be the name of a real folder or nested archive.
    pub root: bool,
    pub name:String,
    pub extracted:String,
    pub(super) title_end: usize,
    pub(super) naming: Naming,
    pub spinoff:bool,
    pub suffix:String,
    pub pages:usize,
    pub nested:Option<usize>,
    pub slots:Vec<Slot>,
    pub prefix:String,
}

impl Volume {
    pub fn member_name(&self) -> Option<&str> {
        (!self.root).then_some(self.original.as_str())
    }

    // The muted source label uses the outer filename for any Root_Files
    // basename. Extraction and restoring a member still use its actual path.
    pub(super) fn source_label(&self, source: &Path) -> String {
        match Path::new(&self.original).file_name().and_then(|name| name.to_str()) {
            Some(name) if name != "Root_Files" && !self.root => name.to_owned(),
            _ => intake::filename(source),
        }
    }

    pub(super) fn proposed(&self, format: &str) -> String {
        format!("{}.{}", names::safe(&self.name), self.extension(format))
    }

    pub fn extension<'a>(&'a self,format:&'a str)->&'a str {
        if format=="none" {&self.suffix} else {format}
    }
}

#[derive(Clone,Default)]
pub struct Plan {
    pub series:String,
    pub target:PathBuf,
    pub manual:bool,
    pub volumes:Vec<Volume>,
    pub wrapper:Option<usize>,
    pub extra:bool,
    alternate: Option<Vec<Volume>>,
    flattened: bool,
}

impl Plan {
    // Keep each set of manually edited names when the preference changes.
    pub fn select_flatten(&mut self, flatten: bool) {
        if self.flattened != flatten && let Some(other) = &mut self.alternate {
            std::mem::swap(&mut self.volumes, other);
            self.flattened = flatten;
        }
    }
}

fn comparable(name:&str)->String {
    let name=name.nfc().collect::<String>().to_lowercase();
    if intake::archive(&intake::ext(Path::new(&name))) {names::stem(Path::new(&name))} else {name}
}

fn common<'a>(path:&Path,entries:&[&'a Member])->Option<&'a str> {
    let first=entries.first()?.name.split_once(['/','\\'])?.0;
    let wanted=comparable(first);
    if wanted!=comparable(&names::stem(path)) {return None;}
    entries.iter().all(|e|e.name.split_once(['/','\\']).is_some_and(|pair|pair.0==first)).then_some(first)
}

fn split(path:&Path,entries:&[Member],wrapper:Option<&str>)->Vec<Volume> {
    static SEASON:LazyLock<regex::Regex>=LazyLock::new(||regex::Regex::new(
        r"(?i)(?:제\s*)?[0-9]+\s*부(?:[^가-힣]|$)|시즌|season|part").unwrap());
    let targets=entries.iter().filter(|v|v.nested || v.image).collect::<Vec<_>>();
    let outer=wrapper.map(str::to_owned).or_else(||common(path,&targets).map(|s|format!("{s}/"))).unwrap_or_default();
    let mut volumes:Vec<Volume>=vec![];
    let mut keys=HashMap::<String,usize>::new();
    for item in targets {
        let normalized=item.name.replace('\\',"/");
        let part=normalized.strip_prefix(&outer).unwrap_or(&normalized);
        let mut components=part.split('/');
        let top=components.next().unwrap();
        let second=components.next();
        let root = !item.nested && second.is_none();
        let name=if item.nested {
            part.rsplit_once('.').map_or(part,|v|v.0).to_owned()
        } else if let Some(inner)=second {
            if SEASON.is_match(&top.nfc().collect::<String>()) && components.next().is_some() {format!("{top}/{inner}")}
            else {top.to_string()}
        } else {"Root_Files".to_owned()};
        let nested=item.nested.then_some(item.index);
        let key = if root { String::new() } else if item.nested { format!("a{}", item.index) } else { format!("f{name}") };
        let group=*keys.entry(key).or_insert_with(||{
            let prefix=if item.nested {normalized.clone()} else {
                let mut prefix=outer.clone();
                if !root {prefix.push_str(&name);prefix.push('/');}
                prefix
            };
            let suffix=if item.nested {intake::ext(Path::new(part))}
                else if root {intake::ext(path)} else {"zip".to_string()};
            let spinoff = names::spinoff(&name);
            volumes.push(Volume{original:name,root,name:String::new(),extracted:String::new(),
                title_end: 0, naming: Naming::Extracted, spinoff,suffix,pages:0,nested,slots:vec![],prefix});
            volumes.len()-1
        });
        let volume=&mut volumes[group];
        if !item.nested {
            volume.pages+=1;
            let name=normalized.strip_prefix(&volume.prefix).unwrap_or(&normalized).to_string();
            volume.slots.push(Slot{index:item.index,name});
        }
    }
    let order = &crate::interface::collation::folder_rail().base;
    volumes.sort_by(|a, b| order.compare(&a.original, &b.original));
    attach_cover(&mut volumes);
    volumes
}

fn cover(name: &str) -> bool {
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s).trim_start_matches('!');
    matches!(stem.to_ascii_lowercase().as_str(), "cover" | "frontcover" | "front" | "표지" | "앞표지")
}

fn attach_cover(volumes: &mut Vec<Volume>) {
    let Some(root) = volumes.iter().position(|v| v.root && v.slots.len() == 1
        && cover(&v.slots[0].name)) else { return; };
    if !volumes.iter().any(|v| v.nested.is_none() && !v.root) { return; }
    let mut front = volumes.remove(root).slots.remove(0);
    let first = volumes.iter_mut().find(|v| v.nested.is_none()).unwrap();
    // Keep the top-level cover ahead of numeric page names after stripping the folder.
    if !front.name.starts_with('!') { front.name.insert(0, '!'); }
    first.slots.insert(0, front);
    first.pages += 1;
}

struct Branch {
    prefix: String,
    parent_record: bool,
    separate_books: bool,
}

fn record(name: &str) -> bool {
    ["ComicInfo.xml", "ComicBook.xml", "CoMet.xml"].iter().any(|k| name.eq_ignore_ascii_case(k))
}

// Strip common wrappers down to the first branching level. A parent XML
// marks one book with sections. Separate child records identify volumes
// even when the user keeps the internal folders.
fn flat_root(entries: &[Member]) -> Option<Branch> {
    if entries.iter().any(|m| m.nested) { return None; }
    let mut pages = entries.iter().filter(|m| m.image);
    let first = pages.next()?.name.replace('\\', "/");
    let mut prefix = first.rsplit_once('/')?.0;
    for item in pages {
        let path = item.name.replace('\\', "/");
        while !path.strip_prefix(prefix).is_some_and(|s| s.starts_with('/')) {
            prefix = prefix.rsplit_once('/')?.0;
        }
    }
    let prefix = format!("{prefix}/");
    let mut books = std::collections::HashSet::new();
    let mut parent_record = false;
    for item in entries {
        let path = item.name.replace('\\', "/");
        if item.image && !path.strip_prefix(&prefix)?.contains('/') { return None; }
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
        if record(name) {
            if folder.is_empty() || prefix.starts_with(&format!("{folder}/")) { parent_record = true; }
            if let Some(child) = folder.strip_prefix(&prefix).and_then(|f| f.split('/').next()) {
                books.insert(child.to_owned());
            }
        }
    }
    Some(Branch { prefix, parent_record, separate_books: books.len() > 1 })
}

fn volumes(path: &Path, members: &[Member]) -> Plan {
    let branch = flat_root(members);
    let sections = branch.as_ref().is_some_and(|v| v.parent_record && !v.separate_books);
    let mut plan = Plan {
        volumes: split(path, members, sections.then_some("")),
        ..Default::default()
    };
    if plan.volumes.len() == 1 && !sections && let Some(branch) = branch {
        let other = split(path, members, Some(&branch.prefix));
        if other.len() > 1 {
            if branch.separate_books {
                plan.volumes = other;
            } else {
                plan.alternate = Some(other);
            }
        }
    }
    plan
}

fn add_attachments(plan:&mut Plan,archive:&Archive) {
    let mut claimed=vec![false;archive.entries.len()];
    let mut groups=BTreeMap::new();
    let mut first=None;
    for (i,v) in plan.volumes.iter().enumerate() {
        if let Some(at)=v.nested {claimed[at]=true;}
        else {
            first.get_or_insert(i);
            groups.insert(v.prefix.clone(),i);
            for s in &v.slots {claimed[s.index]=true;}
        }
    }
    let have_records = groups.len() > 1 && archive.entries.iter().any(|e| {
        let path = e.name.replace('\\', "/");
        !e.directory && path.rfind('/').is_some_and(|at| groups.contains_key(&path[..=at]) && record(&path[at+1..]))
    });
    for (i,e) in archive.entries.iter().enumerate() {
        if claimed[i] || e.directory {continue;}
        let name=e.name.replace('\\',"/");
        let Some(index)=name.rmatch_indices('/').find_map(|(at,_)|groups.get(&name[..=at]).copied())
            .or_else(||groups.get("").copied()).or(first) else {
            // The file belongs to the outer container and cannot be represented
            // inside a nested archive without changing that archive.
            plan.extra=true;
            continue;
        };
        let v=&mut plan.volumes[index];
        // An outer record cannot replace a volume's own ComicInfo. Preserve
        // the original container in the backup, even with backups disabled.
        if have_records && leaf::comic::visible(name.as_bytes()) && !name.starts_with(&v.prefix)
            && record(name.rsplit('/').next().unwrap()) {
            plan.extra = true;
            continue;
        }
        let leaf=name.strip_prefix(&v.prefix).unwrap_or(&name).to_string();
        v.slots.push(Slot{index:i,name:leaf});
    }
}

fn name_volumes(path: &Path, plan: &mut Plan) {
    // Resolve the book once, after opening any same-name wrapper, before adding non-image slots.
    let first = &plan.volumes[0];
    let inner = if first.nested.is_some() {
        Some(first.prefix.as_str())
    } else {
        first.slots.iter().map(|s| s.name.as_str()).find(|name| !cover(name))
    };
    let title = names::BookTitle::resolve(path, inner);
    for volumes in std::iter::once(&mut plan.volumes).chain(&mut plan.alternate) {
        let count = volumes.len();
        // Identical proposals stay visible. Reserve unique paths only
        // when resolving the complete set of checked outputs.
        for volume in volumes {
            let member = volume.member_name().filter(|&name| count != 1 || name != "Root_Files");
            (volume.extracted, volume.title_end) = title.suggestion(member, count);
            volume.name.clone_from(&volume.extracted);
        }
    }
    plan.series = title.series;
}

pub fn analyze(path: &Path, members: &[Member], mut archive: Archive, p: &Progress) -> Result<Plan> {
    let mut plan = volumes(path, members);
    ensure!(!plan.volumes.is_empty(),"이미지나 내부 압축 파일이 없습니다.");
    plan.target = path.parent().context("원본 폴더를 확인하세요.")?.to_owned();
    if plan.volumes.len()==1 && let Some(i)=plan.volumes[0].nested
        && matches!(intake::ext(path).as_str(),"zip"|"cbz") && matches!(plan.volumes[0].suffix.as_str(),"zip"|"cbz")
        && comparable(&names::stem(Path::new(&plan.volumes[0].prefix)))==comparable(&names::stem(path)) {
        let tmp=archive.extract(i,p)?;
        let child = Archive::open(tmp.path(), p)?;
        let children = intake::archive_members(&child)?;
        let inner = volumes(Path::new(&plan.volumes[0].prefix), &children);
        if inner.volumes.len()>1 || inner.alternate.is_some() {
            plan.volumes=inner.volumes;
            plan.alternate=inner.alternate;
            plan.wrapper=Some(i);
            plan.extra=archive.entries.iter().enumerate().any(|(j,e)|j!=i && !e.directory);
            archive = child;
        } else {
            plan.volumes[0].pages=children.iter().filter(|m|m.image).count().max(1);
        }
    }
    name_volumes(path, &mut plan);
    // A child name is used to identify wrappers, but "original format"
    // always refers to the archive the user added to the queue.
    let outer = intake::ext(path);
    for volume in &mut plan.volumes { volume.suffix.clone_from(&outer); }
    add_attachments(&mut plan,&archive);
    if let Some(volumes) = plan.alternate.take() {
        let mut other = Plan { volumes, ..Default::default() };
        for volume in &mut other.volumes { volume.suffix.clone_from(&outer); }
        add_attachments(&mut other, &archive);
        plan.extra |= other.extra;
        plan.alternate = Some(other.volumes);
    }
    Ok(plan)
}

pub fn group_key(path:&Path,plan:&Plan)->(String,String) {
    (path.parent().map(intake::key).unwrap_or_default(),plan.series.split_whitespace().collect::<String>().to_lowercase())
}
