//! The byte hash always describes the original file, including any BOM.
//! Edits are UTF-8/LF and are only installed after a second identity check.
use super::*;
use crate::{
    import::{identity,Identity},files::engine::{check_parent,move_exclusive},
    publication::{extension,replace::{check,Replacement}},shared::Shared,work::Progress,
};
use encoding_rs::{EUC_KR,SHIFT_JIS,UTF_16BE,UTF_16LE};
use sha2::{Sha256,Digest};
use crate::shared::metadata::hex_digest;
use std::{fs::File,io::{Read,Write}};

const SOURCE_CHANGED: &str = "파일을 연 뒤 원본이 변경되었습니다. 다시 열어 확인해 주세요.";
const BOM:&[u8]=b"\xef\xbb\xbf";

fn score(text:&str)->f64 {
    let (mut errors,mut korean,mut visible)=(0u64,0u64,0u64);
    for v in text.encode_utf16() {
        errors+=match v {0xfffd=>120,0..=8|11|12|14..=31=>80,_=>0};
        korean+=u64::from((0xac00..=0xd7a3).contains(&v));
        visible+=u64::from(!matches!(v,32|9..=13|160|0xfeff));
    }
    errors as f64-korean as f64/visible.max(1) as f64*30.
}

fn decode(bytes:Vec<u8>)->(String,&'static str) {
    if bytes.starts_with(BOM) {return (String::from_utf8_lossy(&bytes[3..]).into_owned(),"UTF-8 BOM");}
    for (bom,encoding,label) in [([255,254],UTF_16LE,"UTF-16 LE"),([254,255],UTF_16BE,"UTF-16 BE")] {
        if bytes.starts_with(&bom) {return (encoding.decode_without_bom_handling(&bytes[2..]).0.into_owned(),label);}
    }
    let data=match String::from_utf8(bytes) {Ok(s)=>return (s,"UTF-8"),Err(e)=>e.into_bytes()};
    let sample=&data[..data.len().min(512<<10)];
    let kr=score(&EUC_KR.decode_without_bom_handling(sample).0);
    let jis=score(&SHIFT_JIS.decode_without_bom_handling(sample).0);
    let (encoding,label)=if kr<=jis {(EUC_KR,"EUC-KR")}else{(SHIFT_JIS,"Shift-JIS")};
    (encoding.decode_without_bom_handling(&data).0.into_owned(),label)
}

fn read(path:&Path,stamp:&Identity)->Result<Vec<u8>> {
    let mut data=Vec::with_capacity(stamp.size.min(MAX_INPUT as u64) as usize);
    File::open(path)?.take(stamp.size+1).read_to_end(&mut data)?;
    ensure!(data.len() as u64==stamp.size,"읽는 동안 파일 크기가 달라졌습니다.");
    check(path,stamp)?;
    Ok(data)
}

#[derive(Clone)]
pub(crate) struct Source {
    pub path:PathBuf,
    pub stamp:Identity,
    pub encoding:&'static str,
    pub hash:String,
}

pub(crate) struct Saved {
    pub source:Source,
    pub backup:Option<PathBuf>,
    pub rotated:Option<PathBuf>,
}

struct Rotation {
    path:PathBuf,
    old:Option<PathBuf>,
}

impl Rotation {
    fn begin(original:&Path)->Result<Self> {
        let path=original.with_extension("bak.txt");
        let mut result=Self{path,old:None};
        if identity(&result.path)?.is_none() {return Ok(result);}
        let time=chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        for i in 0..1000 {
            let end=if i==0 {String::new()}else{format!("-{i}")};
            let rotated=result.path.with_extension(format!("{time}{end}.txt"));
            if rotated.try_exists()? || rotated.is_symlink() {continue;}
            move_exclusive(&result.path,&rotated).context("기존 백업을 보관할 수 없습니다.")?;
            result.old=Some(rotated);
            return Ok(result);
        }
        anyhow::bail!("기존 백업의 보관 이름을 찾지 못했습니다.")
    }

    fn restore(&mut self)->Result<()> {
        if let Some(old)=self.old.take() {
            move_exclusive(&old,&self.path).with_context(||format!("이전 백업을 다음 경로에 보관했습니다. {}",old.display()))?;
        }
        Ok(())
    }
}

impl Drop for Rotation {
    fn drop(&mut self) {let _=self.restore();}
}

impl Source {
    pub fn open(path:&Path)->Result<(Self,String)> {
        ensure!(path.is_absolute() && extension(path)=="txt","TXT 파일만 선택할 수 있습니다.");
        ensure!(!path.is_symlink(),"심볼릭 링크 파일은 정리할 수 없습니다.");
        let stamp = identity(path)?.with_context(|| format!("ENOENT: no such file or directory, lstat '{}'", path.display()))?;
        ensure!(stamp.size <= MAX_INPUT as u64, "처리할 수 있는 파일 크기를 초과했습니다.");
        let data=read(path,&stamp)?;
        let hash=hex_digest(&Sha256::digest(&data));
        let (mut text,encoding)=decode(data);
        if text.contains('\r') {text=text.replace("\r\n","\n").replace('\r',"\n");}
        Ok((Self{path:path.into(),stamp,encoding,hash},text))
    }

    pub fn save(&self,text:&ropey::Rope,backup:bool,link:&Shared,p:&Progress)->Result<Saved> {
        ensure!(text.len_bytes()<=MAX_OUTPUT,"처리할 수 있는 파일 크기를 초과했습니다.");
        let path=&self.path;
        check_parent(path)?;
        ensure!(identity(path)?.as_ref() == Some(&self.stamp), SOURCE_CHANGED);
        let mut hash=Sha256::new();
        let mut rotation=None;
        let mut file=Replacement::prepare(path,&self.stamp,false,|src,dest|{
            ensure!(crate::shared::metadata::text_digest(src,&self.stamp,p)?==self.hash,SOURCE_CHANGED);
            let mut out=std::io::BufWriter::new(File::create(dest)?);
            out.write_all(BOM)?;
            hash.update(BOM);
            for chunk in text.chunks() {
                ensure!(!p.stopped(),"작업 중단");
                out.write_all(chunk.as_bytes())?;
                hash.update(chunk.as_bytes());
            }
            out.flush()?;
            out.get_ref().sync_all()?;
            Ok(())
        })?;
        let new=hex_digest(&hash.finalize());
        let copy=file.rollback_path()?;
        let copy_stamp=identity(copy)?.context("원본 임시 복구본이 없습니다.")?;
        ensure!(crate::shared::metadata::text_digest(copy,&copy_stamp,p)?==self.hash,"임시 복구본이 원본과 다릅니다.");
        ensure!(crate::shared::metadata::text_digest(path,&self.stamp,p)?==self.hash,SOURCE_CHANGED);
        ensure!(p.finish(),"작업 중단");
        if backup {
            let mut backup=Rotation::begin(path)?;
            if let Err(error)=file.keep_backup_at(&backup.path) {backup.restore()?;return Err(error);}
            rotation=Some(backup);
        }
        let stamp=match link.install_cleaned(path,&mut file,p,&self.hash,&new) {
            Ok(stamp)=>stamp,
            Err(e)=>{
                drop(file);
                if let Some(mut r)=rotation {r.restore()?;}
                return Err(e);
            }
        };
        file.complete();
        let backup=rotation.as_ref().map(|v|v.path.clone());
        let rotated=rotation.as_mut().and_then(|v|v.old.take());
        Ok(Saved{backup,rotated,source:Self{path:path.clone(),stamp,encoding:"UTF-8 BOM",hash:new}})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_bom_korean_and_japanese_and_keeps_the_original_byte_identity()->Result<()> {
        let tmp=tempfile::tempdir()?;
        let p=tmp.path().join("input.TXT");
        for (data,encoding,s) in [
            (b"\xef\xbb\xbfA\r\nB\rC".to_vec(),"UTF-8 BOM","A\nB\nC"),
            (b"abc".to_vec(),"UTF-8","abc"),
            (vec![255,254,65,0],"UTF-16 LE","A"),(vec![254,255,0,65],"UTF-16 BE","A"),
            (EUC_KR.encode("한글 자료").0.to_vec(),"EUC-KR","한글 자료"),
            (SHIFT_JIS.encode("日本語の小説").0.to_vec(),"Shift-JIS","日本語の小説"),
        ] {
            std::fs::write(&p,&data)?;
            let (source,text)=Source::open(&p)?;
            assert_eq!(text,s);
            assert_eq!(source.encoding,encoding);
            assert_eq!(source.hash,hex_digest(&Sha256::digest(data)));
        }
        File::create(&p)?.set_len((MAX_INPUT+1) as u64)?;
        assert!(Source::open(&p).is_err());
        Ok(())
    }
}
