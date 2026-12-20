use super::*;
use crate::publication::packed::epub::Archive;
use std::{fs::File,io::Write};
use zip::{ZipWriter,write::SimpleFileOptions,CompressionMethod};
use sha2::{Sha256,Digest};
use chrono::{Utc,SecondsFormat};

struct Container {
    zip:ZipWriter<File>,
    entries:Vec<(String,[u8;32])>,
    size:usize,
}

impl Container {
    fn file(&mut self,name:&str,bytes:&[u8],store:bool)->Result<()> {
        self.size+=bytes.len();
        ensure!(self.size<=DOCUMENT+ASSETS,"생성된 EPUB 문서와 자료가 512 MiB를 넘습니다.");
        let method=if store {CompressionMethod::Stored} else {CompressionMethod::Deflated};
        self.zip.start_file(name,SimpleFileOptions::default().compression_method(method))?;
        self.zip.write_all(bytes)?;
        self.entries.push((name.to_string(),Sha256::digest(bytes).into()));
        Ok(())
    }

    fn xml(&mut self,name:&str,source:&str)->Result<()> {
        valid_xml(source)?;
        self.file(name,source.as_bytes(),false)
    }

    fn finish(self,path:&Path,p:&Progress)->Result<()> {
        let Self{zip,entries,..}=self;
        zip.finish()?.sync_all()?;
        let mut published=Archive::open(path)?;
        ensure!(published.standard && published.entries.len()==entries.len(),"EPUB 파일 구성 검증에 실패했습니다.");
        for (i,(name,hash)) in entries.iter().enumerate() {
            check(&||p.stopped())?;
            p.mark("출력 검증",name,i,entries.len());
            let data=published.read(i,128<<20)?;
            ensure!(published.entries[i].name==*name && Sha256::digest(&data)[..]==hash[..],"출력 내용을 다시 읽지 못했습니다.");
        }
        Ok(())
    }
}

impl Book {
    fn write_epub(&self,path:&Path,p:&Progress,modified:&str)->Result<()> {
        let project=&self.project;
        let edition=Edition::new(project)?;
        let mut out=Container{zip:ZipWriter::new(File::create(path)?),entries:vec![],size:0};
        out.file("mimetype",b"application/epub+zip",true)?;
        out.xml("META-INF/container.xml",manifest::CONTAINER)?;
        out.xml("EPUB/package.opf",&manifest::package(project,modified)?)?;
        out.xml("EPUB/nav.xhtml",&manifest::nav(project)?)?;
        out.file("EPUB/styles/book.css",styles::book(project).as_bytes(),false)?;
        for ch in project.chapters.iter().filter(|ch|!ch.css.is_empty()) {
            out.file(&format!("EPUB/styles/{}.css",ch.id),ch.css.as_bytes(),false)?;
        }
        let total=project.chapters.len()+project.assets.len();
        for (i,ch) in project.chapters.iter().enumerate() {
            check(&||p.stopped())?;
            p.mark("장 XHTML 생성",ch.name(),i,total);
            out.xml(&format!("EPUB/text/{}.xhtml",ch.id),&edition.chapter(ch)?)
                .with_context(||format!("{}장 XHTML을 확인하세요.",i+1))?;
        }
        if project.cover["mode"]=="design" {out.xml("EPUB/cover.svg",&manifest::svg(project)?)?;}
        if project.cover["mode"]!="none" {out.xml("EPUB/cover.xhtml",&edition.cover()?)?;}
        for (i,a) in project.assets.iter().enumerate() {
            check(&||p.stopped())?;
            p.mark("자료 추가",&a.name,i+project.chapters.len(),total);
            let data=self.resources.get(&a.id).context("자료를 찾지 못했습니다.")?;
            out.file(&format!("EPUB/assets/{}",a.filename()),data,true)?;
        }
        out.finish(path,p)
    }

    pub fn export(&self,target:&Target,p:&Progress)->Result<()> {
        ensure!(extension(&target.path)=="epub","EPUB 확장자를 확인하세요.");
        let report=self.inspect(p)?;
        if let Some(issue)=report.issues.iter().find(|v|v.error) {bail!("출력 오류 {}건 · {}",report.errors,issue.message);}
        let modified=Utc::now().to_rfc3339_opts(SecondsFormat::Secs,true);
        target.install(p,|path|self.write_epub(path,p,&modified))?;
        Ok(())
    }
}

impl Book {
    pub fn proof(&self,p:&Progress)->Result<std::result::Result<leaf::BookBytes,Report>> {
        let report=self.inspect(p)?;
        if report.errors!=0 {return Ok(Err(report));}
        let dir=tempfile::tempdir_in(std::env::temp_dir().canonicalize()?)?;
        let path=dir.path().join("proof.epub");
        self.write_epub(&path,p,&Utc::now().to_rfc3339_opts(SecondsFormat::Secs,true))?;
        check(&||p.stopped())?;
        let owned=leaf::load_book(&path)?;
        dir.close()?;
        Ok(Ok(owned))
    }
}
