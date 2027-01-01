//! Change names and order directly in classic ZIP records. Compressed bytes,
//! per-entry comments and the complete archive trailer survive this operation.
use super::*;
use std::collections::HashSet;
use unicode_normalization::UnicodeNormalization;

#[derive(Clone,Debug)]
pub(crate) struct Slot {
    pub index:usize,
    pub name:String,
}

fn set16(header:&mut [u8],at:usize,value:usize)->Result<()> {
    header[at..at+2].copy_from_slice(&u16::try_from(value)?.to_le_bytes());
    Ok(())
}

fn additional(bytes:&[u8])->Result<Vec<u8>> {
    let mut rest=bytes;
    let mut clean=Vec::new();
    while !rest.is_empty() {
        ensure!(rest.len()>=4,"압축 파일의 확장 정보가 잘렸습니다.");
        let len=4+word(rest,2);
        ensure!(len<=rest.len(),"압축 파일의 확장 크기가 다릅니다.");
        // The Info-ZIP Unicode Path field includes the previous filename.
        if word(rest,0)!=0x7075 {clean.extend_from_slice(&rest[..len]);}
        rest=&rest[len..];
    }
    Ok(clean)
}

fn rename(mut header:Vec<u8>,central:bool,name:&[u8])->Result<Vec<u8>> {
    let (base,flag,field)=if central {(46,8,28)} else {(30,6,26)};
    let extra=base+word(&header,field);
    let end=extra+word(&header,field+2);
    let data=additional(&header[extra..end])?;
    let comment=header.split_off(end);
    header.truncate(base);
    header[flag+1]|=8;
    set16(&mut header,field,name.len())?;
    set16(&mut header,field+2,data.len())?;
    header.extend_from_slice(name);
    header.extend_from_slice(&data);
    header.extend_from_slice(&comment);
    Ok(header)
}

fn check_name(name:&str)->Result<String> {
    let normalized=name.replace('\\',"/");
    ensure!(normalized.len()<=4096 && !normalized.contains(['\0',':'])
        && !normalized.trim_end_matches('/').split('/').any(|s|matches!(s,""|"."|"..")),
        "올바르지 않은 압축 내부 경로입니다.");
    Ok(normalized.trim_end_matches('/').nfc().collect::<String>().to_lowercase())
}

pub(crate) fn copy_exact(input:&mut impl Read,output:&mut impl Write,len:u64,
    cancel:&impl Fn()->bool)->Result<()> {
    let mut left=len;
    let mut buf=[0;64*1024];
    while left>0 {
        ensure!(!cancel(),"작업을 중단했습니다.");
        let n=input.read(&mut buf[..left.min(65536) as usize])?;
        ensure!(n!=0,"원본 압축 항목이 잘렸습니다.");
        output.write_all(&buf[..n])?;
        left-=n as u64;
    }
    Ok(())
}

pub(crate) fn reorder(source:&Path,path:&Path,plan:&[Slot],compression:&str,cancel:impl Fn()->bool,
    replacement:impl FnMut(usize,&mut ZipArchive<File>)->Result<Option<Vec<u8>>>)->Result<()> {
    let mut zip = ZipArchive::new(File::open(source)?)?;
    Directory::open(source, &mut zip)?.write(&mut zip, path, plan, compression, cancel, replacement)
}

// The reader stays with one input throughout a split. Only original offsets
// and headers are shared. Each output still gets its own headers and CRC check.
pub(crate) struct Directory {
    source: std::path::PathBuf,
    input: File,
    entries: Vec<Record>,
    tail: Vec<u8>,
}

impl Directory {
    pub(crate) fn open(source: &Path, zip: &mut ZipArchive<File>) -> Result<Self> {
        let mut input = File::open(source)?;
        let (entries, tail) = directory(&mut input, zip)?;
        Ok(Self { source: source.to_owned(), input, entries, tail })
    }

    pub(crate) fn write(&mut self, zip: &mut ZipArchive<File>, path: &Path, plan: &[Slot], compression: &str,
        cancel: impl Fn() -> bool, mut replacement: impl FnMut(usize, &mut ZipArchive<File>) -> Result<Option<Vec<u8>>>) -> Result<()> {
        ensure!(self.source != path && !plan.is_empty(), "내보낼 항목을 확인하세요.");
        let input = &mut self.input;
        let mut tail = self.tail.clone();
        let mut seen=HashSet::new();
        let mut ids=HashSet::new();
        let mut headers=Vec::with_capacity(plan.len());
        let mut output=File::create(path)?;
        let mut expanded=0u64;
        for step in plan {
            ensure!(!cancel(),"작업을 중단했습니다.");
            let name=&step.name;
            let i=step.index;
            ensure!(ids.insert(i) && seen.insert(check_name(name)?),"내부 파일 이름이 중복됩니다.");
            let Some(item)=self.entries.get(i) else {
                let data=replacement(i,zip)?.context("추가할 파일의 내용이 없습니다.")?;
                headers.push(write_data(&mut output,name,&data,None)?);
                continue;
            };
            {
                let entry=zip.by_index_raw(i)?;
                ensure!(!entry.is_symlink() && entry.is_dir()==name.ends_with(['/','\\']),"압축 내부 링크와 폴더를 확인하세요.");
                expanded=expanded.checked_add(entry.size()).context("압축 크기를 확인하세요.")?;
                ensure!(expanded<=32<<30 && entry.size()<=4<<30,"압축을 푼 크기가 안전 한도를 초과합니다.");
            }
            if let Some(data)=replacement(i,zip)? {
                let level=match compression {"maximum"=>Some(Compression::best()),"fast"=>None,_=>Some(Compression::fast())};
                headers.push(encode_data(&mut output,name,&data,Some(&item.header),level)?);
                continue;
            }
            let mut header=item.header.clone();
            put(&mut header,42,output.stream_position()?)?;
            input.seek(SeekFrom::Start(item.local))?;
            if *name!=item.name {
                let mut local=vec![0;30];
                input.read_exact(&mut local)?;
                let len=30+word(&local,26)+word(&local,28);
                local.resize(len,0);
                input.read_exact(&mut local[30..])?;
                output.write_all(&rename(local,false,name.as_bytes())?)?;
                header=rename(header,true,name.as_bytes())?;
            }
            let length=item.end.checked_sub(input.stream_position()?).context("압축 범위를 확인하세요.")?;
            copy_exact(input,&mut output,length,&cancel)?;
            headers.push(header);
        }
        let cd=output.stream_position()?;
        for header in &headers {output.write_all(header)?;}
        set16(&mut tail,8,headers.len())?;
        set16(&mut tail,10,headers.len())?;
        put(&mut tail,12,output.stream_position()?-cd)?;
        put(&mut tail,16,cd)?;
        output.write_all(&tail)?;
        output.sync_all()?;
        drop(output);
        let mut result=ZipArchive::new(File::open(path)?)?;
        let (records,footer)=directory(&mut File::open(path)?,&mut result)?;
        ensure!(records.len()==plan.len() && footer==tail,"ZIP 주석 또는 항목이 변경되었습니다.");
        for (i,item) in records.into_iter().enumerate() {
            ensure!(plan[i].name==item.name && item.header==headers[i],"압축 항목을 확인하지 못했습니다.");
            let mut reader=result.by_index(i)?;
            let size=reader.size();
            copy_exact(&mut reader,&mut io::sink(),size,&cancel)?;
            ensure!(reader.read(&mut [0])?==0,"저장된 항목의 크기가 다릅니다.");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::{ZipWriter,write::SimpleFileOptions};

    #[test]
    fn raw_copy_changes_structure_and_retains_comment_crc_and_trailer()->Result<()> {
        let tmp=tempfile::tempdir()?;
        let path=tmp.path().join("input.cbz");
        let out=tmp.path().join("processed.cbz");
        let mut zip=ZipWriter::new(File::create(&path)?);
        zip.set_comment("주석");
        for name in ["one.jpg","two.jpg","ComicInfo.xml","remove.jpg"] {
            zip.start_file(name,SimpleFileOptions::default())?;
            zip.write_all(name.repeat(80).as_bytes())?;
        }
        zip.finish()?.write_all(b"after-central-directory")?;
        let plan=[(1,"001.jpg"),(0,"가/002.jpg"),(2,"ComicInfo.xml")].map(|(index,name)|Slot{index,name:name.into()});
        let raw=|path:&Path,i:usize|->Result<Vec<u8>>{
            let mut z=ZipArchive::new(File::open(path)?)?;
            let mut data=Vec::new();
            z.by_index_raw(i)?.read_to_end(&mut data)?;
            Ok(data)
        };
        reorder(&path,&out,&plan,"auto",||false,|i,_|Ok((i==2).then(||b"<ComicInfo/>".to_vec())))?;
        assert_eq!(raw(&path,1)?,raw(&out,0)?);
        assert_eq!(raw(&path,0)?,raw(&out,1)?);
        assert!(std::fs::read(&out)?.ends_with(b"after-central-directory"));
        let mut check=ZipArchive::new(File::open(&out)?)?;
        assert_eq!(check.len(),3);
        assert_eq!(read_text(&mut check,"ComicInfo.xml")?,"<ComicInfo/>");
        let mut bad=plan.clone();
        bad[0].name="../unsafe.jpg".into();
        assert!(reorder(&path,&out,&bad,"auto",||false,|_,_|Ok(None)).is_err());
        assert!(reorder(&path,&out,&plan,"auto",||true,|_,_|Ok(None)).is_err());
        assert!(reorder(&path,&out,&[plan[1].clone(),plan[1].clone()],"auto",||false,|_,_|Ok(None)).is_err());
        Ok(())
    }
}
