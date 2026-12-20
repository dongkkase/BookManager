//! Browser-facing routes. The desktop reader and all workspaces stay in GPUI.
mod assets;
mod audio;
mod epub;
mod books;
mod viewer;
use super::{Session,catalog,opds,wire::{self,Params,Query,Reply}};
use anyhow::{Context,Result,ensure};
use serde_json::json;
use std::{io::{self,Read},path::Path};

pub(super) struct Client {
    assets:assets::Assets,
    sessions:viewer::Sessions,
    archives:tokio::sync::Semaphore,
}

impl Client {
    pub(super) fn load()->Result<Self> {
        Ok(Self{assets:assets::Assets::open()?,sessions:Default::default(),archives:tokio::sync::Semaphore::new(1)})
    }
}

#[derive(Clone,Copy)]
struct Media {
    mime:&'static str,
    kind:&'static str,
    viewable:bool,
}

fn format(path:&Path)->Option<Media> {
    let ext=catalog::ext(path);
    let (mime,kind)=match ext.as_str() {
        "aif"|"aiff"=>("audio/aiff","audio"),"3gp"=>("audio/3gpp","audio"),"amr"=>("audio/amr","audio"),
        "caf"=>("audio/x-caf","audio"),"oga"|"ogg"|"opus"=>("audio/ogg","audio"),"webm"=>("audio/webm","audio"),
        "aac"=>("audio/aac","audio"),"wav"|"wave"=>("audio/wav","audio"),
        "log"|"md"=>("text/plain","text"),
        _=>{
            let (mime,category)=catalog::book_type(path)?;
            let kind=match category {
                "Archive"=>"comic","EPUB"=>"epub","PDF"=>"pdf","Audiobook"=>"audio",_=>"text",
            };
            (mime,kind)
        }
    };
    Some(Media{mime,kind,viewable:!matches!(ext.as_str(),"tar"|"gz")})
}

fn error(code:u16,message:&str)->Reply {wire::json(code,json!({"error":message}))}

fn zip_folder(service:&Session,client:&Client,req:&Query,q:&Params,path:&Path)->Result<Reply> {
    let Ok(_lock)=client.archives.try_acquire() else{return Ok(error(429,"다른 폴더를 준비하고 있습니다."));};
    let scope=&service.scope;
    let (i,dir,_)=scope.path(path)?;
    ensure!(dir!=scope.roots[i].path);
    let (dirs,files)=books::paths(scope,&dir)?;
    ensure!(dirs.is_empty() && !files.is_empty());
    if files.len()>10_000 {return Ok(error(413,"파일이 너무 많습니다."));}
    let mut zip=zip::ZipWriter::new(tempfile::tempfile()?);
    let mut size=0_u64;
    let method=zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for book in &files {
        let (checked,file)=scope.open(book)?;
        ensure!(checked.parent()==Some(dir.as_path()) && format(&checked).is_some());
        let before=file.metadata()?;
        size=size.saturating_add(before.len());
        if size>4_u64<<30 {return Ok(error(413,"총 용량이 4 GiB를 넘습니다."));}
        let name=checked.file_name().and_then(|v|v.to_str()).context("파일명")?;
        ensure!(!name.contains(['/',':','\\']));
        zip.start_file(name,method.large_file(before.len()>=u64::from(u32::MAX)))?;
        let count=io::copy(&mut (&file).take(before.len()+1),&mut zip)?;
        let after=file.metadata()?;
        ensure!(count==before.len() && before.modified()?==after.modified()? && service.current()?);
    }
    let name=q.get("name").filter(|s|!s.trim().is_empty()).map(str::to_owned).unwrap_or_else(||catalog::name(&dir));
    let clean=name.chars().filter(|ch|!ch.is_control() && !r#"/\:*?"<>|"#.contains(*ch)).take(150).collect::<String>();
    let clean=clean.trim_matches([' ','.']);
    let label=format!("{}.zip",if clean.is_empty() {"folder"}else{clean});
    Ok(wire::file(req,Path::new(&label),zip.finish()?,"application/zip",true))
}

fn handle(service:&Session,client:&Client,req:&Query)->Result<Reply> {
    let route=req.uri().path();
    if let Some(res)=client.assets.get(route) {return Ok(res);}
    let Some(q)=Params::new(req) else{return Ok(error(400,"잘못된 요청입니다."));};
    if let Some(operation)=route.strip_prefix("/api/viewer/") {
        return viewer::handle(service,&client.sessions,req,&q,operation);
    }
    match route {
        "/api/list"|"/api/search"=>{
            let Ok(_guard)=service.searches.try_acquire() else{return Ok(error(429,"잠시 뒤 다시 시도하세요."));};
            Ok(wire::json(200,books::list(service,&q,route=="/api/search")?))
        }
        "/api/file-meta"|"/api/file_meta"=>Ok(wire::json(200,books::detail(service,q.path("file").context("파일")?,false)?)),
        "/api/folder-meta"|"/api/folder_meta"=>Ok(wire::json(200,books::detail(service,q.path("dir").context("폴더")?,true)?)),
        "/api/download"=>{
            let (path,handle)=service.scope.open(q.path("file").context("파일")?)?;
            let media=format(&path).context("도서 형식")?;
            Ok(wire::file(req,&path,handle,media.mime,true))
        }
        "/api/folder-zip"=>zip_folder(service,client,req,&q,q.path("dir").context("폴더")?),
        "/api/thumbnail"=>opds::preview(service,q.path("file").context("파일")?),
        _=>Ok(error(404,"Not found")),
    }
}

pub(super) fn serve(service:&Session,req:&Query)->Reply {
    if !matches!(req.method().as_str(),"GET"|"HEAD") {return error(405,"읽기 전용입니다.");}
    let Some(client)=&service.client else{return error(503,"웹 클라이언트를 확인하세요.");};
    handle(service,client,req).unwrap_or_else(|_|error(404,"도서나 폴더를 찾을 수 없습니다."))
}
