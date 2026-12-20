use super::*;
use crate::publication::artwork::{self,Change};
use std::io::Write;
use image::ImageFormat;

pub(super) struct Cover {
    file:Option<tempfile::TempPath>,
    pub path:Option<PathBuf>,
    thumbnail:Option<String>,
}

fn stage(folder:&Path,prefix:&str,ext:&str,bytes:&[u8])->Result<tempfile::TempPath> {
    ensure!(!folder.is_symlink(),"표지 폴더가 링크입니다.");
    fs::create_dir_all(folder)?;
    let mut file=tempfile::Builder::new().prefix(prefix).suffix(ext).tempfile_in(folder)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    Ok(file.into_temp_path())
}

impl Cover {
    pub(super) fn local(link:&Shared,pic:&artwork::Candidate,book:&Path,p:&Job)->Result<Self> {
        let ext=artwork::extension(pic.format());
        let prefix=format!("local-cover-override-{}",uuid::Uuid::new_v4());
        let data=pic.bytes()?;
        let file=stage(&link.0.source.join("thumbnails"),&prefix,&format!(".{ext}"),&data)?;
        let (w,h)=pic.dimensions();
        p.preview(book,(w<=540 && h<=720).then_some(data));
        let path=key(&file)?;
        Ok(Self{path:Some(PathBuf::from(&path)),thumbnail:Some(path),file:Some(file)})
    }

    pub(super) fn prepare(link:&Shared,draft:&Draft,book:&Path,p:&Job)->Result<Self> {
        let mut cover=Self{file:None,path:draft.cover.clone(),thumbnail:None};
        let data=&link.0.source;
        match &draft.change {
            Change::Keep=>return Ok(cover),
            Change::Remove=>{
                ensure!(matches!(draft.media,Media::Text|Media::Audio),"표지 제거를 지원하지 않는 파일입니다.");
                cover.path=None;
                cover.thumbnail=Some(String::new());
                if draft.media==Media::Audio && let Ok(bytes)=artwork::embedded_audio(book) {
                    cover.picture(&data.join("thumbnails"),&bytes,book,p)?;
                }
            }
            Change::Set(image) if draft.media==Media::Text=>{
                let hash=draft.hash.as_deref().context("TXT 식별자가 없습니다.")?;
                ensure!(image.size()<=16<<20,"TXT 표지는 최대 16 MiB입니다.");
                let raw=image.render(ImageFormat::WebP)?;
                ensure!(raw.len()<=16<<20,"TXT 표지를 16 MiB 이하로 줄여 주세요.");
                let prefix=format!("{hash}-{}",uuid::Uuid::new_v4());
                let file=stage(&data.join("text-thumbnails"),&prefix,".webp",&raw)?;
                let (w,h)=image.dimensions();
                p.preview(book,(w<=540 && h<=720).then_some(raw));
                cover.path=Some(file.to_path_buf());
                cover.thumbnail=Some(key(&file)?);
                cover.file=Some(file);
            }
            Change::Set(image)=>{
                ensure!(matches!(draft.media,Media::Book|Media::Audio|Media::Comic),"이 형식은 표지 도구에서 변경하세요.");
                cover.path=None;
                cover.picture(&data.join("thumbnails"),&image.bytes()?,book,p)?;
            }
        }
        Ok(cover)
    }

    fn picture(&mut self,folder:&Path,bytes:&[u8],book:&Path,p:&Job)->Result<()> {
        let image=crate::work::bitmap::decode(bytes)?;
        let small=image.thumbnail(image.width().min(360),image.height().min(540));
        let data=artwork::encode(small,ImageFormat::Jpeg,89)?;
        let file=stage(folder,"bm-cover-",".jpg",&data)?;
        p.preview(book,Some(data));
        self.thumbnail=Some(key(&file)?);
        self.file=Some(file);
        Ok(())
    }

    pub(super) fn update(&self,row:&mut Value) {
        if let Some(thumb)=&self.thumbnail {
            row["thumb_path"]=json!(thumb);
            row["cover_override_path"]=json!(self.path.as_deref().and_then(Path::to_str).unwrap_or_default());
        }
    }

    pub(super) fn commit(self)->Option<PathBuf> {
        if let Some(file)=self.file {let _=file.keep();}
        self.path
    }
}
