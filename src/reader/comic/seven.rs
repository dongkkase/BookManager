//! Decode only the requested 7z block. A solid block can have a very
//! large prefix, so check the last subscriber while discarding it too.
use super::*;
use sevenz_rust2::{Archive as Index,BlockDecoder,Password};
use std::io::{self,Seek,SeekFrom};

const MEMORY_KB:usize=128*1024;
const CHUNK:usize=64*1024;

pub(super) struct Reader {
    input:Input,
    index:Index,
}

struct Checked<'a> {
    input:&'a mut Input,
    stop:&'a dyn Fn()->bool,
}

fn check(stop:&dyn Fn()->bool)->io::Result<()> {
    if stop() {return Err(io::Error::other("읽기가 중단됐습니다."));}
    Ok(())
}

impl Read for Checked<'_> {
    fn read(&mut self,data:&mut [u8])->io::Result<usize> {
        check(self.stop)?;
        let n=data.len().min(CHUNK);
        self.input.read(&mut data[..n])
    }
}

impl Seek for Checked<'_> {
    fn seek(&mut self,position:SeekFrom)->io::Result<u64> {
        check(self.stop)?;
        self.input.seek(position)
    }
}

impl Reader {
    pub(super) fn open(mut input:Input,stop:&dyn Fn()->bool)->Result<Self> {
        let index=Index::read_with_memory_limit(&mut Checked{input:&mut input,stop},&Password::empty(),MEMORY_KB)
            .context("7z 목록을 열 수 없습니다. 파일 손상과 암호 설정을 확인하세요.")?;
        Ok(Self{input,index})
    }

    pub(super) fn archive(&self)->&Index {&self.index}

    pub(super) fn read(&mut self,id:usize,limit:u64,stop:&dyn Fn()->bool)->Result<Vec<u8>> {
        check(stop)?;
        let target=self.index.files.get(id).context("존재하지 않는 7z 항목입니다.")?;
        let size=target.size();
        ensure!(target.has_stream() && !target.is_directory() && !target.is_anti_item() && (1..=limit.min(MAX_ENTRY)).contains(&size),
            "읽을 수 없는 7z 항목입니다.");
        let block=self.index.stream_map.file_block_index.get(id).copied().flatten()
            .filter(|&i|i<self.index.blocks.len()).context("7z 압축 위치를 확인하세요.")?;
        let mut source=Checked{input:&mut self.input,stop};
        let mut data=Vec::with_capacity(size.min(1024*1024) as usize);
        let mut buf=[0u8;CHUNK];
        BlockDecoder::new_with_memory_limit(1,MEMORY_KB,block,&self.index,&Password::empty(),&mut source)
            .for_each_entries(&mut |item,stream|{
                let wanted=std::ptr::eq(item,target);
                loop {
                    check(stop)?;
                    let n=stream.read(&mut buf)?;
                    if n==0 {break;}
                    if wanted {
                        if (data.len()+n) as u64>size {
                            return Err(io::Error::other("7z 항목의 크기가 맞지 않습니다.").into());
                        }
                        data.extend_from_slice(&buf[..n]);
                    }
                }
                Ok(!wanted)
            })?;
        check(stop)?;
        ensure!(data.len() as u64==size,"그림 데이터가 손상됐습니다.");
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sevenz_rust2::{ArchiveEntry,ArchiveWriter,SourceReader};
    use std::cell::Cell;

    #[test]
    fn cancel_during_solid_prefix_and_resume_without_stale_bytes()->Result<()> {
        let dir=tempfile::tempdir()?;
        let path=dir.path().join("그림.cb7");
        let mut writer=ArchiveWriter::create(&path)?;
        let pages=[vec![17;CHUNK*24],vec![31;CHUNK*2+5],vec![73;CHUNK]];
        let names=["03.png","01.png","02.png"].map(ArchiveEntry::new_file);
        writer.push_archive_entries(names.into(),pages.iter().map(|p|SourceReader::new(p.as_slice())).collect())?;
        writer.finish()?;
        assert!(Document::open_book_while(&path,&||true).is_err());
        let mut doc=Document::open(&path)?;
        assert_eq!(doc.pages[0].id,1);
        let reads=Cell::new(0);
        let stop=||{
            reads.set(reads.get()+1);
            reads.get()>=12
        };
        assert!(!doc.prepare_image(0,Priority::Thumbnail,&stop)?);
        assert!(doc.pinned.is_none() && reads.get()>=12);
        assert!(doc.prepare_image(0,Priority::Visible,&||false)?);
        assert_eq!(&*doc.page_bytes(0)?,&pages[1]);
        doc.release_image();
        assert_eq!(&*doc.page_bytes(1)?,&pages[2]);
        assert_eq!(&*doc.page_bytes(2)?,&pages[0]);
        assert_eq!(std::fs::read_dir(dir.path())?.count(),1);
        Ok(())
    }
}
