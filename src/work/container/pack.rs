use super::*;
use sevenz_rust2::{ArchiveEntry,ArchiveWriter,EncoderConfiguration,EncoderMethod,encoder_options::Lzma2Options};
use zip::{ZipWriter,CompressionMethod,write::SimpleFileOptions};

pub struct Item {
    pub name:String,
    pub file:Option<PathBuf>,
}

impl Item {
    fn input(&self)->Result<File> {
        Ok(File::open(self.file.as_ref().context("압축 파일 본문을 확인하세요.")?)?)
    }
}

struct Cancel<'a>(&'a Progress,File);

impl Read for Cancel<'_> {
    fn read(&mut self,buf:&mut [u8])->io::Result<usize> {
        if self.0.stopped() {return Err(io::Error::other("작업 중단"));}
        self.1.read(buf)
    }
}

impl Write for Cancel<'_> {
    fn write(&mut self,buf:&[u8])->io::Result<usize> {
        if self.0.stopped() {return Err(io::Error::other("작업 중단"));}
        self.1.write(buf)
    }
    fn flush(&mut self)->io::Result<()> {self.1.flush()}
}

fn zip_output(dest:&Path,items:&[Item],comment:&[u8],best:bool,p:&Progress)->Result<()> {
    let mut writer=ZipWriter::new(File::create(dest)?);
    ensure!(comment.len()<=65535,"ZIP 주석의 크기가 한도를 넘었습니다.");
    writer.set_raw_comment(comment.to_vec().into_boxed_slice());
    let options=if best {
        SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).compression_level(Some(9))
    } else {SimpleFileOptions::default().compression_method(CompressionMethod::Stored)};
    for item in items {
        ensure!(!p.stopped(),"작업 중단");
        if item.file.is_none() {writer.add_directory(&item.name,options)?;continue;}
        let mut source=item.input()?;
        writer.start_file(&item.name,options.large_file(source.metadata()?.len()>=u32::MAX as u64))?;
        transfer(&mut source,&mut writer,p)?;
    }
    writer.finish()?.sync_all()?;
    Ok(())
}

fn seven_output(dest:&Path,items:&[Item],best:bool,p:&Progress)->Result<()> {
    let mut writer=ArchiveWriter::new(File::create(dest)?)?;
    let method=if best {
        let mut options=Lzma2Options::from_level(7);
        options.set_dictionary_size(16<<20);
        options.into()
    } else {EncoderConfiguration::new(EncoderMethod::COPY)};
    writer.set_content_methods(vec![method]);
    for item in items {
        ensure!(!p.stopped(),"작업 중단");
        if item.file.is_none() {
            let entry=ArchiveEntry::new_directory(item.name.trim_end_matches('/'));
            writer.push_archive_entry(entry,None::<io::Empty>)?;
        } else {
            writer.push_archive_entry(ArchiveEntry::new_file(&item.name),Some(Cancel(p,item.input()?)))?;
        }
    }
    writer.finish()?.sync_all()?;
    Ok(())
}

fn rar_output(dest:&Path,items:&[Item],comment:&[u8],best:bool,p:&Progress)->Result<()> {
    use rars::{ArchiveVersion,Builder,EntrySource,WriterResources};
    let mut builder=Builder::new(ArchiveVersion::Rar50).store(!best).dictionary_size(Some(4<<20));
    if !comment.is_empty() {builder=builder.comment(Some(comment.to_vec()));}
    for item in items {
        ensure!(!p.stopped(),"작업 중단");
        let name=item.name.trim_end_matches('/').as_bytes().to_vec();
        if let Some(path)=&item.file {builder.add_source(name,EntrySource::from_path(path),None,None)?;}
        else {builder.add_directory(name,None,None)?;}
    }
    let mut out=Cancel(p,File::create(dest)?);
    let resources=WriterResources::new(128<<20).with_max_memory_bytes(192<<20);
    builder.write_to(&mut out,&resources,None)?;
    out.1.sync_all()?;
    Ok(())
}

pub fn pack(kind:Kind,dest:&Path,items:&[Item],comment:&[u8],best:bool,p:&Progress)->Result<()> {
    ensure!(!items.is_empty() && items.len()<=65_535,"저장할 항목 수를 확인하세요.");
    let mut lookup=HashMap::new();
    for item in items {
        ensure!(lookup.insert(check_name(&item.name)?,item).is_none(),"압축 내부 경로가 중복됩니다.");
    }
    match kind {
        Kind::Zip=>zip_output(dest,items,comment,best,p)?,
        Kind::Seven=>seven_output(dest,items,best,p)?,
        Kind::Rar=>rar_output(dest,items,comment,best,p)?,
    }
    ensure!(Kind::detect(dest)?==kind,"압축 형식이 일치하지 않습니다.");
    let mut verify=Archive::open(dest,p)?;
    ensure!(verify.entries.len()==items.len(),"저장된 항목 수가 일치하지 않습니다.");
    if kind!=Kind::Seven {ensure!(verify.comment()?==comment,"저장된 주석이 다릅니다.");}
    let order=verify.entries.iter().map(|e|{
        let item=lookup.get(&check_name(&e.name)?).context("저장된 경로가 다릅니다.")?;
        let expected=item.name.trim_end_matches('/').replace('\\',"/");
        ensure!(e.directory==item.file.is_none() && e.name.trim_end_matches(['/','\\']).replace('\\',"/")==expected,
            "저장된 항목 설정이 다릅니다.");
        Ok(*item)
    }).collect::<Result<Vec<_>>>()?;
    let mut before=vec![0;64<<10];
    let mut after=vec![0;before.len()];
    verify.visit(p,|i,stream|{
        let mut input=order[i].input()?;
        loop {
            ensure!(!p.stopped(),"작업 중단");
            let n=stream.read(&mut after)?;
            if n==0 {break;}
            input.read_exact(&mut before[..n])?;
            ensure!(before[..n]==after[..n],"저장된 파일 내용이 다릅니다.");
        }
        ensure!(input.read(&mut [0])?==0,"저장된 파일이 잘렸습니다.");
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_all_containers_without_using_entry_names_as_paths()->Result<()> {
        let tmp=tempfile::tempdir()?;
        let input=tmp.path().join("original");
        std::fs::write(&input,b"a test payload".repeat(200))?;
        let mut items=[
            Item{name:"chap/".into(),file:None},
            Item{name:"chap/page 2.png".into(),file:Some(input.clone())},
            Item{name:"앞표지.jpg".into(),file:Some(input.clone())},
        ];
        let p=Progress::default();
        for kind in [Kind::Zip,Kind::Rar,Kind::Seven] {
            let out=tmp.path().join("data");
            for best in [false,true] {
                pack(kind,&out,&items,b"My notes",best,&p).with_context(||format!("{kind:?}, {best}"))?;
                let mut zip=Archive::open(&out,&p)?;
                let i=zip.entries.iter().position(|e|e.name=="앞표지.jpg").unwrap();
                assert_eq!(zip.read(i,8192)?,std::fs::read(&input)?);
                let expanded=zip.unpack(&p)?;
                assert_eq!(std::fs::read(expanded.path(i).unwrap())?,std::fs::read(&input)?);
                assert!(!expanded._root.path().join("chap").exists());
            }
            items[0].name="../unsafe/".into();
            assert!(pack(kind,&out,&items,b"",false,&p).is_err());
            items[0].name="chap/".into();
        }
        Ok(())
    }
}
