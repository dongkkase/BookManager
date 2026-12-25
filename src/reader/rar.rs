//! Read one ordinary, self-contained RAR. A CBR can also contain ZIP data.
//! Archive paths are labels only. Never unpack a member onto a path it names.
use anyhow::{Context, Result, ensure};
use rars::{Archive, ArchiveReader, ArchiveReadOptions, ReadCancellation};
use std::{
    fs::File,
    io::{BufReader,Read,Seek},
    path::Path,
    sync::mpsc,
    thread,
    time::Duration,
};

pub struct Member {
    pub index:usize,
    pub name:String,
    pub size:u64,
    pub packed:u64,
    pub directory:bool,
}

pub struct Reader {
    archive:Archive,
    pub members:Vec<Member>,
}

pub fn signature(file:&mut (impl Read+Seek))->Result<bool> {
    let mut sig=[0;4];
    let count=file.read(&mut sig)?;
    file.rewind()?;
    Ok(count==4 && matches!(&sig,b"Rar!"|b"RE~^"))
}

fn limits<'a>()->ArchiveReadOptions<'a> {
    ArchiveReadOptions::new()
        .with_max_header_count(65_540)
        .with_max_header_bytes(32<<20)
        .with_max_reader_workspace_bytes(192<<20)
        .with_max_rar50_dictionary_bytes(96<<20)
        .with_max_rar50_buffered_member_bytes(192<<20)
        .with_max_member_output_bytes(192<<20)
        .with_max_total_output_bytes(12<<30)
}

// The caller owns a non-Send stop predicate (possibly shared by a pool
// permit). Keep polling it on that thread until the decoder has stopped.
fn cancellable<T:Send>(stop:&dyn Fn()->bool,decode:impl FnOnce(&ReadCancellation)->Result<T>+Send)->Result<T> {
    ensure!(!stop(),"읽기가 중단됐습니다.");
    let token=ReadCancellation::new();
    thread::scope(|scope|{
        let (tx,rx)=mpsc::sync_channel(1);
        let signal=&token;
        let worker=thread::Builder::new().name("comic-rar".into()).spawn_scoped(scope,move ||{
            let answer=decode(signal);
            let _=tx.send(());
            answer
        })?;
        while let Err(mpsc::RecvTimeoutError::Timeout)=rx.recv_timeout(Duration::from_millis(8)) {
            if stop() {token.cancel();break;}
        }
        let result=worker.join().map_err(|_|anyhow::anyhow!("RAR 압축 해제가 중단됐습니다."))?;
        ensure!(!token.is_cancelled() && !stop(),"읽기가 중단됐습니다.");
        result
    })
}

impl Reader {
    pub fn open(path:&Path)->Result<Self> {
        Self::from_file(File::open(path)?)
    }

    pub fn from_file(file:File)->Result<Self> {
        Self::parse(file,limits())
    }

    pub(crate) fn open_while(file:File,stop:&dyn Fn()->bool)->Result<Self> {
        cancellable(stop,move |token|Self::parse(file,limits().with_cancellation(token)))
    }

    fn parse(file:File,options:ArchiveReadOptions<'_>)->Result<Self> {
        let archive=ArchiveReader::read_reader_with_options(BufReader::new(file),options)
            .context("RAR 파일 손상 또는 암호 설정을 확인하세요.")?;
        let encoding=archive.detect_legacy_name_encoding();
        let mut total=0u64;
        let mut members=Vec::new();
        for (index,item) in archive.members().enumerate() {
            ensure!(!options.cancellation.is_some_and(ReadCancellation::is_cancelled),"읽기가 중단됐습니다.");
            let m=&item.meta;
            ensure!(!m.is_encrypted && !m.is_redirection && !m.is_split_after && !m.is_split_before,
                "분할·암호화·링크 RAR는 지원하지 않습니다.");
            total=total.saturating_add(m.unpacked_size);
            ensure!(total<=12<<30 && index<65_536,"RAR 해제 크기 또는 항목 수가 한도를 넘었습니다.");
            let name=String::from_utf8(item.decoded_name(encoding)?.into_owned())
                .context("RAR 파일 이름의 문자 인코딩을 확인하세요.")?;
            ensure!(name.len()<=4096 && !name.contains('\0'),"RAR 경로를 확인하세요.");
            members.push(Member {index,name,size:m.unpacked_size,packed:m.packed_size,directory:m.is_directory});
        }
        Ok(Self {archive,members})
    }

    pub fn read(&self,index:usize,limit:u64)->Result<Vec<u8>> {
        self.member(index,limit,limits())
    }

    pub(crate) fn read_while(&self,index:usize,limit:u64,stop:&dyn Fn()->bool)->Result<Vec<u8>> {
        cancellable(stop,|token|self.member(index,limit,limits().with_cancellation(token)))
    }

    fn member(&self,index:usize,limit:u64,options:ArchiveReadOptions<'_>)->Result<Vec<u8>> {
        let m=self.members.get(index).context("존재하지 않는 RAR 항목입니다.")?;
        ensure!(!m.directory && m.size<=limit.min(192<<20),"읽을 수 없는 RAR 항목입니다.");
        let bytes=self.archive.read_member_at_with_options(index,options)?
            .context("RAR 데이터를 읽지 못했습니다.")?;
        ensure!(bytes.len() as u64==m.size,"RAR 데이터가 손상됐습니다.");
        Ok(bytes)
    }

    pub fn comment(&self)->Result<Option<Vec<u8>>> {
        Ok(self.archive.comment(None)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rars::{ArchiveVersion,Builder,EntrySource,WriterResources};

    #[test]
    fn cancellation_interrupts_a_real_member_then_a_new_read_starts_clean()->Result<()> {
        use std::{
            io::{self,SeekFrom},
            sync::{Arc,Mutex,atomic::{AtomicBool,Ordering}},
            time::Instant,
        };
        #[derive(Default)]
        struct Gate {
            signal:Mutex<Option<ReadCancellation>>,
            reading:AtomicBool,
        }
        struct Input(File,Arc<Gate>);
        impl Seek for Input {
            fn seek(&mut self,from:SeekFrom)->io::Result<u64> {self.0.seek(from)}
        }
        impl Read for Input {
            fn read(&mut self,bytes:&mut [u8])->io::Result<usize> {
                let n=self.0.read(bytes)?;
                if let Some(signal)=self.1.signal.lock().unwrap().take() {
                    self.1.reading.store(true,Ordering::Release);
                    let start=Instant::now();
                    while !signal.is_cancelled() {
                        assert!(start.elapsed()<Duration::from_secs(3));
                        thread::yield_now();
                    }
                }
                Ok(n)
            }
        }
        let dir=tempfile::tempdir()?;
        let path=dir.path().join("comic.rar");
        let original=vec![36u8;1024*1024];
        let mut builder=Builder::new(ArchiveVersion::Rar50).store(true);
        builder.add_source(b"01.png".to_vec(),EntrySource::from_bytes(original.clone()),None,None)?;
        builder.write_to(&mut File::create(&path)?,&WriterResources::new(96<<20),None)?;
        let gate=Arc::new(Gate::default());
        let archive=ArchiveReader::read_reader_with_options(Input(File::open(path)?,gate.clone()),limits())?;
        let stopped=AtomicBool::new(false);
        let result=cancellable(&||gate.reading.load(Ordering::Acquire),|token|{
            *gate.signal.lock().unwrap()=Some(token.clone());
            let result=archive.read_member_at_with_options(0,limits().with_cancellation(token));
            stopped.store(result.is_err() && token.is_cancelled(),Ordering::Release);
            Ok(result?)
        });
        assert!(result.is_err() && stopped.load(Ordering::Acquire));
        assert_eq!(archive.read_member_at_with_options(0,limits())?,Some(original));
        Ok(())
    }

    #[test]
    fn indexed_comic_respects_bounds_and_reads_original_comment()->Result<()> {
        let tmp=tempfile::tempdir()?;
        let path=tmp.path().join("test.cbr");
        let mut writer=Builder::new(ArchiveVersion::Rar50).store(true).comment(Some(b"My comment".to_vec()));
        writer.add_source("한글/01.txt".as_bytes().to_vec(),EntrySource::from_bytes(b"Chapter one".to_vec()),None,None)?;
        writer.write_to(&mut File::create(&path)?,&WriterResources::new(96<<20),None)?;
        assert!(signature(&mut File::open(&path)?)?);
        let reader=Reader::open(&path)?;
        assert_eq!(reader.members[0].name.replace('\\',"/"),"한글/01.txt");
        assert_eq!(reader.read(0,12)?,b"Chapter one");
        let token=ReadCancellation::new();
        token.cancel();
        assert!(reader.member(0,12,limits().with_cancellation(&token)).is_err());
        assert!(reader.read_while(0,12,&||true).is_err());
        assert_eq!(reader.read_while(0,12,&||false)?,b"Chapter one");
        assert!(reader.read(0,10).is_err() && reader.read(1,100).is_err());
        assert_eq!(reader.comment()?.unwrap(),b"My comment");
        assert!(matches!(crate::comic::Document::open_book(&path)?,crate::comic::Content::Text(_)));
        Ok(())
    }
}
