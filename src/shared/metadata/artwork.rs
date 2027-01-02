//! Cover-only changes must not turn inferred titles or empty editor fields
//! into overrides. Only the picture, file identity and page data are updated.
use super::*;
use crate::{files::output::Batch,publication::artwork::{self as art,Candidate},shared::positions::Pages};
use cover::Cover;
mod settings;
pub(crate) use settings::Choices;

#[derive(Clone,Copy,Debug,PartialEq)]
pub enum Method {Replace,Append,Linked,Text,Convert}

#[derive(Clone,Copy,Default,Debug,PartialEq)]
pub struct Options {
    pub prepend:bool,
    pub renumber:bool,
    pub backup:bool,
}

impl Options {
    pub fn method(&self,path:&Path)->Method {
        match Media::of(path) {
            Media::Text=>Method::Text,
            Media::Pdf=>Method::Linked,
            Media::Audio if !crate::publication::can_rate(path)=>Method::Linked,
            Media::Comic if matches!(extension(path).as_str(),"cbr"|"rar")=>Method::Convert,
            Media::Comic|Media::Book if self.prepend=>Method::Append,
            _=>Method::Replace,
        }
    }
}

pub struct Request {
    pub path:PathBuf,
    pub stamp:Identity,
    pub image:Candidate,
    pub options:Options,
    pub draft:Box<Draft>,
}

pub struct Saved {
    pub path:PathBuf,
    pub backup:Option<PathBuf>,
    pub linked:Option<PathBuf>,
}

fn target(db:&Connection,path:&Path)->Result<PathBuf> {
    let stem=path.file_stem().and_then(|s|s.to_str()).context("파일 이름을 확인하세요.")?;
    for i in 0..10000 {
        let name = if i == 0 { format!("{stem}_cover.cbz") } else { format!("{stem}_cover ({i}).cbz") };
        let next = path.with_file_name(name);
        if !next.try_exists()? && !next.is_symlink() && file_key(db,&next)?.is_none()
            && progress::state_path(db,&next)?.is_none() {return Ok(next);}
    }
    anyhow::bail!("비어 있는 CBZ 이름을 찾을 수 없습니다.")
}

fn minimal(path:&Path,before:&Value,stamp:&Identity)->Result<Value> {
    let mut row=json!({"path":key(path)?,"size":stamp.size,"mtime":stamp.modified_time(),"ext":format!(".{}",extension(path))});
    if before.is_null() {
        row["title"]=json!(path.file_stem().unwrap_or_default().to_string_lossy().nfc().collect::<String>());
        row["book_type"]=json!(Media::of(path).kind());
        row["has_metadata"]=json!(0);
    }
    Ok(row)
}

impl Draft {
    pub fn artwork_snapshot(&self)->Box<Self> {
        Box::new(Self{media:self.media,hash:self.hash.clone(),state:self.state.clone(),cover:self.cover.clone(),loaded:self.loaded,..Default::default()})
    }
}

impl Request {
    fn convert(&self,link:&Shared,root:&Path,cover:Cover,job:&Job,edit:ReaderEdit)->Result<Saved> {
        let source=&self.path;
        let path=target(&link.read()?,source)?;
        let mut batch=Batch::default();
        let mut pages=None;
        let options=self.options;
        batch.stage(source,&self.stamp,&path,None,|dest|{
            pages=Some(art::comic::write(source,dest,&self.image,options.prepend,options.renumber,job)?.total);
            Ok(())
        })?;
        batch.outputs[0].pages=pages;
        check(source,&self.stamp)?;
        link.publish_with_access(root,batch,job,Some(edit),|tx|{
            self.draft.verify(tx,source)?;
            check(source,&self.stamp)?;
            let stamp=identity(&path)?.context("변환한 CBZ가 없습니다.")?;
            let mut row=minimal(&path,&Value::Null,&stamp)?;
            let source_row=&self.draft.state.row;
            for name in ["title","series","number","volume","publisher","writer","genre","tags","rating","book_type",
                "summary","language","page_count","publish_date","has_metadata"] {
                if !source_row[name].is_null() {row[name]=source_row[name].clone();}
            }
            row["page_count"]=json!(pages);
            cover.update(&mut row);
            record::store(tx,&row,&Value::Null)
        })?;
        cover.commit();
        Ok(Saved{path,backup:None,linked:None})
    }

    pub fn save(mut self,link:&Shared,root:&Path,job:&Job)->Result<Saved> {
        let path=&self.path;
        let stamp=&self.stamp;
        let options=self.options;
        let method=options.method(path);
        ensure!(!job.stopped(),"작업 중단");
        let edit = ReaderEdit::cover(root, path)?;
        ensure!(identity(path)?.as_ref() == Some(stamp), "{}",
            crate::interface::tr("편집 중 원본 파일이 변경되었습니다. 파일을 목록에서 제거한 뒤 다시 추가해 주세요."));
        crate::files::engine::check_parent(path)?;
        ensure!(![root,&link.0.source,&link.0.backup].iter().any(|base|snapshot::key(path).starts_with(snapshot::key(base))),
            "앱 데이터 폴더의 파일은 변경할 수 없습니다.");
        let draft=&mut self.draft;
        ensure!(draft.media==Media::of(path),"파일 형식을 다시 확인하세요.");
        draft.verify(&link.read()?,path)?;
        draft.change=Change::Set(self.image.clone());
        let cover=if method==Method::Linked {Cover::local(link,&self.image)?} else {Cover::prepare(link,draft,path)?};
        if method==Method::Convert {return self.convert(link,root,cover,job,edit);}
        let related=if let Some(hash)=&draft.hash {
            ensure!(text::digest(path,stamp,job)?==*hash,"TXT 내용이 변경되었습니다.");
            text::related(&link.read()?,path,hash,job)?
        } else {Vec::new()};
        let mut epub=None;
        let mut comic=None;
        let mut stage=if matches!(method,Method::Linked|Method::Text) {None} else {
            Some(Replacement::prepare(path,stamp,options.backup,|src,dest|{
                match draft.media {
                    Media::Book=>epub=Some(art::epub::write(src,dest,&self.image,options.prepend)?),
                    Media::Comic=>comic=Some(art::comic::write(src,dest,&self.image,options.prepend,options.renumber,job)?),
                    Media::Audio=>art::audio(src,dest,&self.image)?,
                    _=>anyhow::bail!("표지 저장 방법을 확인하세요."),
                }
                Ok(())
            })?)
        };
        let backup = match &mut stage {
            Some(file) => file.cover_backup()?,
            None => None,
        };
        let result=link.write_checked(Some(&edit),None,|tx,local|{
            draft.verify(tx,path)?;
            check(path,stamp)?;
            ensure!(!job.stopped(),"작업 중단");
            let next=if let Some(file)=&mut stage {file.install()?} else {stamp.clone()};
            let mut row=minimal(path,&draft.state.row,&next)?;
            cover.update(&mut row);
            if let Some(map)=&comic {row["page_count"]=json!(map.total);}
            if let Some(hash)=&draft.hash {
                text::save(tx,draft,hash,None,&mut row,&related,cover.path.as_deref())?;
            }
            record::store(tx,&row,&draft.state.row)?;
            if let Some(map)=epub {positions::update(tx,local,path,Pages::Epub(map))?;}
            if let Some(map)=&comic {positions::update(tx,local,path,Pages::Comic(map))?;}
            check(path,&next)
        });
        if let Err(e)=result {
            if let Some(file)=&mut stage {file.restore()?;}
            return Err(e);
        }
        if let Some(file)=stage {file.complete();}
        Ok(Saved{path:self.path,backup,linked:cover.commit()})
    }
}
