//! Read one ordinary, self-contained RAR. A CBR can also contain ZIP data.
//! Archive paths are labels only. Never unpack a member onto a path it names.
use anyhow::{Context, Result, ensure};
use rars::{Archive, ArchiveReader, ArchiveReadOptions};
use std::{
    fs::File,
    io::{BufReader,Read,Seek},
    path::Path,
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

fn limits()->ArchiveReadOptions<'static> {
    ArchiveReadOptions::new()
        .with_max_header_count(65_540)
        .with_max_header_bytes(32<<20)
        .with_max_reader_workspace_bytes(192<<20)
        .with_max_rar50_dictionary_bytes(96<<20)
        .with_max_rar50_buffered_member_bytes(192<<20)
        .with_max_member_output_bytes(192<<20)
        .with_max_total_output_bytes(12<<30)
}

impl Reader {
    pub fn open(path:&Path)->Result<Self> {
        Self::from_file(File::open(path)?)
    }

    pub fn from_file(file:File)->Result<Self> {
        let archive=ArchiveReader::read_reader_with_options(BufReader::new(file),limits())
            .context("RAR 파일 손상 또는 암호 설정을 확인하세요.")?;
        let encoding=archive.detect_legacy_name_encoding();
        let mut total=0u64;
        let mut members=Vec::new();
        for (index,item) in archive.members().enumerate() {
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
        let m=self.members.get(index).context("존재하지 않는 RAR 항목입니다.")?;
        ensure!(!m.directory && m.size<=limit.min(192<<20),"읽을 수 없는 RAR 항목입니다.");
        let bytes=self.archive.read_member_at_with_options(index,limits())?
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
        assert!(reader.read(0,10).is_err() && reader.read(1,100).is_err());
        assert_eq!(reader.comment()?.unwrap(),b"My comment");
        assert!(matches!(crate::comic::Document::open_book(&path)?,crate::comic::Content::Text(_)));
        Ok(())
    }
}
