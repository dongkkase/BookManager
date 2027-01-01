//! File indexing and metadata refresh use different scopes. Mirror the desktop
//! fingerprint, including UTF-16 ordering, milliseconds and record separators.
use super::*;
use std::time::UNIX_EPOCH;

#[derive(Clone,Debug)]
pub(super) struct Entry {
    pub path:String,
    pub size:u64,
    pub modified:f64,
    pub created:f64,
}

pub(super) fn millis(m:&fs::Metadata)->Result<f64> {
    let t=m.modified()?;
    let d=match t.duration_since(UNIX_EPOCH) {Ok(d)=>d,Err(e)=>return Ok(-e.duration().as_secs_f64()*1000.)};
    Ok(d.as_secs() as f64*1000.+f64::from(d.subsec_nanos())/1_000_000.)
}

impl Entry {
    pub fn read(path:&Path)->Result<Self> {
        let meta=path.symlink_metadata()?;
        ensure!(meta.is_file(),"일반 도서 파일을 선택하세요.");
        let modified=millis(&meta)?;
        let created=meta.created().ok().and_then(|v|v.duration_since(UNIX_EPOCH).ok()).map_or(modified,|d|d.as_secs_f64()*1000.);
        Ok(Self{path:key(path)?,size:meta.len(),modified,created})
    }

    pub fn name(&self)->&str {
        Path::new(&self.path).file_name().and_then(|s|s.to_str()).unwrap_or_default()
    }

    pub fn same(&self,size:u64,ms:f64)->bool {
        self.size==size && (ms-self.modified).abs()<2.
    }
}

pub(crate) fn supported(path:&Path)->bool {
    matches!(crate::publication::extension(path).as_str(),
        "zip"|"cbz"|"rar"|"cbr"|"7z"|"cb7"|"pdf"|"epub"|"txt"|
        "3gp"|"aac"|"aif"|"aiff"|"amr"|"caf"|"flac"|"m4a"|"m4b"|"mp3"|"oga"|"ogg"|"opus"|"wav"|"wave"|"webm")
}

#[derive(Default)]
struct Folder {
    children:usize,
    direct:usize,
    total:usize,
    modified:f64,
}

#[derive(Default)]
pub(super) struct Walk {
    pub files:Vec<Entry>,
    folders:BTreeMap<PathBuf,Folder>,
    pub(super) frontier:HashSet<PathBuf>,
}

impl Walk {
    pub fn collect(root:&Path,priority:Option<&Path>,stage:&mut Stage)->Result<Self> {
        Self::scan(root,priority,true,&[],stage)
    }

    pub fn directories(&self)->impl Iterator<Item=(&Path,usize)> {
        self.folders.iter().map(|(path,d)|(path.as_path(),d.direct))
    }

    pub fn scan(root:&Path,priority:Option<&Path>,recursive:bool,excluded:&[PathBuf],stage:&mut Stage)->Result<Self> {
        let mut tree=Self::default();
        let mut todo=vec![root.to_owned()];
        let mut searched = 0usize;
        while let Some(folder)=todo.pop() {
            stage.tick()?;
            let stat=folder.symlink_metadata()?;
            ensure!(stat.is_dir(),"라이브러리 폴더를 연결해 주세요.");
            let mut data=Folder{modified:millis(&stat)?,..Default::default()};
            let first=todo.len();
            stage.progress.searching(&folder, searched, tree.files.len());
            for item in fs::read_dir(&folder)? {
                let item=item?;
                if searched > 0 && searched.is_multiple_of(128) {
                    stage.tick()?;
                    stage.progress.searching(&folder, searched, tree.files.len());
                }
                searched += 1;
                let ty=item.file_type()?;
                if ty.is_symlink() {continue;}
                let path=item.path();
                if ty.is_dir() {
                    // The legacy scan skips hidden directories, not books with a leading dot.
                    if item.file_name().as_encoded_bytes().starts_with(b".") {continue;}
                    let child=PathBuf::from(key(&path)?);
                    if excluded.contains(&child) {continue;}
                    if recursive {todo.push(child);}
                    else {ensure!(tree.frontier.insert(child),"같은 경로를 가진 폴더가 있습니다.");}
                    data.children+=1;
                } else if ty.is_file() && supported(&path) {
                    let entry=Entry::read(&path)?;
                    if tree.files.is_empty() {
                        stage.progress.searching(&path, searched, 1);
                    }
                    stage.sample(tree.files.len(), &entry);
                    tree.files.push(entry);
                    data.direct+=1;
                }
                ensure!(todo.len()+tree.files.len()+tree.folders.len()+tree.frontier.len()<=1_000_000,"서재가 너무 큽니다. 하위 폴더를 나눠 등록하세요.");
            }
            if let Some(p)=priority && let Some(i)=todo[first..].iter().position(|v|p.starts_with(v)) {
                let end=todo.len()-1;
                todo.swap(first+i,end);
            }
            ensure!(tree.folders.insert(folder,data).is_none(),"같은 경로를 가진 폴더가 있습니다.");
        }
        stage.progress.searching(root, searched, tree.files.len());
        Ok(tree)
    }

    pub fn verify(&self,stage:&mut Stage)->Result<()> {
        for (i,(p,data)) in self.folders.iter().enumerate() {
            if i.is_multiple_of(128) {
                stage.tick()?;
                stage.progress.mark("폴더 변경 확인",&p.file_name().unwrap_or_default().to_string_lossy(),i,self.folders.len());
            }
            let now=p.symlink_metadata()?;
            ensure!(now.is_dir() && data.modified==millis(&now)?,"확인 중 폴더가 변경되었습니다. 다시 갱신하세요.");
        }
        Ok(())
    }

    pub fn save(mut self,db:&Connection,root:&Path,at:&str)->Result<()> {
        let library=key(root)?;
        db.execute("DELETE FROM library_folders WHERE library_path IN (?1,?2)",params![library,library.nfc().collect::<String>()])?;
        let mut q=db.prepare("INSERT INTO library_folders (library_path,folder_path,parent_path,name,child_folder_count,
            direct_file_count,recursive_file_count,last_seen_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)")?;
        while let Some((path,mut info))=self.folders.pop_last() {
            info.total+=info.direct;
            let parent=if path==root {String::new()} else {
                let parent=path.parent().context("상위 폴더가 없습니다.")?;
                self.folders.get_mut(parent).context("상위 폴더가 등록되지 않았습니다.")?.total+=info.total;
                key(parent)?
            };
            q.execute(params![library,key(&path)?,parent,path.file_name().unwrap_or_default().to_string_lossy(),
                info.children,info.direct,info.total,at])?;
        }
        Ok(())
    }
}

pub(super) fn fingerprint(files:&[Entry])->String {
    let mut entries:Vec<_>=files.iter().collect();
    entries.sort_unstable_by(|a,b|a.path.encode_utf16().cmp(b.path.encode_utf16()));
    let mut hash=sha1_smol::Sha1::new();
    for item in entries {
        hash.update(item.path.as_bytes());
        // JS prints the even decimal at a tie (e.g. .03125 becomes .0312 at
        // current epoch milliseconds). Rust Display rounds the tie up.
        let modified = if item.modified.fract() == 0. {
            item.modified.to_string()
        } else {
            serde_json::Value::from(item.modified).to_string()
        };
        hash.update(format!("\x1f{}\x1f{}\x1e", item.size, modified).as_bytes());
    }
    format!("sha1:{}:{}",files.len(),hash.digest())
}

#[test]
fn signature_matches_node_at_decimal_ties_and_whole_milliseconds() {
    let epoch = 1_798_380_000_000.;
    let files: Vec<_> = [epoch + 0.03125, epoch + 0.09375, epoch]
        .into_iter().enumerate()
        .map(|(i, modified)| Entry { path: format!("/book{i}"), size: 10, created: 0., modified })
        .collect();
    assert_eq!(fingerprint(&files), "sha1:3:9b308669e317c4be0a349c7c1c3b45f2fa9be29a");
}

#[test]
fn signature_handles_fractional_mtimes_and_non_bmp_paths() {
    let input=["/한글/\u{e000}","/한글/𐐀","/한글/가"].map(|path|Entry{path:path.into(),size:57,created:0.,modified:1740319978753.2346});
    assert_eq!(fingerprint(&input),"sha1:3:f761425cf8cd888c38721048cba1dbde4860e8a9");
}
