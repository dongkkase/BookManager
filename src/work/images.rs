//! Bounded extraction of internal images. Recheck the book before opening
//! and after decoding a page of thumbnails. One bad image affects one cell.
use super::*;
use crate::{import::Identity,publication::{artwork::{self,Candidate},metadata::Media,replace::check}};
use anyhow::{Result,Context as _,ensure};
use image::GenericImageView;

const PAGE:usize=12;

#[derive(Clone,PartialEq)]
pub(super) struct Book {
    pub path:PathBuf,
    pub version:Identity,
}

impl Book {
    pub fn new(source:&Source)->Self {Self{path:source.path.clone(),version:source.stamp.clone()}}
    pub fn check(&self)->Result<()> {check(&self.path,&self.version)}

    pub fn embedded(&self)->Result<Option<Candidate>> {
        self.check()?;
        let path=&self.path;
        let mut data=None;
        match Media::of(path) {
            Media::Audio=>{data=artwork::embedded_audio(path).ok();}
            Media::Book|Media::Comic=>{
                let mut archive=container::Archive::open(path,&Progress::default())?;
                let declared=if Media::of(path)==Media::Book {declared(path)} else {None};
                let picked=archive.entries.iter().enumerate().filter(|(_,e)|supported(&e.name) && !e.directory)
                    .min_by(|(_,a),(_,b)|{
                        let priority=|s:&str|if declared.as_deref()==Some(s) {0}
                            else if s.to_lowercase().contains("cover") {1} else {2};
                        priority(&a.name).cmp(&priority(&b.name)).then_with(||leaf::comic::natural(&a.name,&b.name))
                    });
                if let Some((index,_))=picked {data=Some(archive.read(index,artwork::LIMIT)?);}
            }
            _=>()
        }
        self.check()?;
        data.as_deref().map(Candidate::new).transpose()
    }

    pub fn image(&self,index:usize,expected:&str)->Result<Candidate> {
        self.check()?;
        let mut archive=container::Archive::open(&self.path,&Progress::default())?;
        ensure!(archive.entries.get(index).is_some_and(|e|e.name==expected && !e.directory),"내부 이미지 순서가 바뀌었습니다.");
        let bytes=archive.read(index,artwork::LIMIT)?;
        self.check()?;
        Candidate::new(&bytes)
    }

    pub fn slice(&self,at:usize,job:&Progress)->Result<Gallery> {
        self.check()?;
        let mut archive=container::Archive::open(&self.path,job)?;
        let mut list=archive.entries.iter().enumerate()
            .filter(|(_,entry)|!entry.directory && supported(&entry.name))
            .map(|(index,e)|(index,e.name.clone())).collect::<Vec<_>>();
        list.sort_by(|a,b|leaf::comic::natural(&a.1,&b.1));
        let total=list.len();
        let start=at.min((total.saturating_sub(1))/PAGE)*PAGE;
        let cover=if Media::of(&self.path)==Media::Book {declared(&self.path)} else {None};
        let mut items=Vec::new();
        for (index,name) in list.into_iter().skip(start).take(PAGE) {
            ensure!(!job.stopped(),"내부 이미지 불러오기를 중단했습니다.");
            let preview=archive.read(index,artwork::LIMIT).and_then(|data|bitmap::decode(&data)).ok().map(|img|{
                let (x,y)=img.dimensions();
                (art::texture(img.thumbnail(x.min(204),y.min(280)).into_rgba8()),x,y)
            });
            items.push(Entry{index,current:cover.as_ref()==Some(&name),name,preview});
        }
        self.check()?;
        Ok(Gallery{items,page:start/PAGE,total})
    }
}

pub(super) fn supported(s:&str)->bool {
    !s.split(['\\','/']).any(|part|part.starts_with('.') || part=="__MACOSX")
        && matches!(intake::ext(Path::new(s)).as_str(),"jpg"|"jpeg"|"png"|"webp"|"bmp"|"gif")
}

fn declared(path:&Path)->Option<String> {
    leaf::epub::declared_cover(&mut zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?)
}

#[derive(Default)]
pub(super) struct Gallery {
    pub items:Vec<Entry>,
    pub page:usize,
    pub total:usize,
}

pub(super) struct Entry {
    pub index:usize,
    pub current:bool,
    pub name:String,
    pub preview:Option<(Picture,u32,u32)>,
}

impl Gallery {
    pub fn release(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        for entry in self.items.drain(..) {
            if let Some((img,_,_))=entry.preview {cx.drop_image(img,Some(w));}
        }
        self.total=0;
        self.page=0;
    }

    pub fn pages(&self)->usize {self.total.div_ceil(PAGE).max(1)}
}

pub(super) enum Input {Bytes(Vec<u8>),Path(PathBuf)}

impl Input {
    pub fn load(self)->Result<Candidate> {
        match self {Self::Bytes(data)=>Candidate::new(&data),Self::Path(p)=>Candidate::local(&p)}
    }
}

pub(super) fn paste(cx:&App)->Result<Input> {
    let item=cx.read_from_clipboard().context("클립보드에 이미지가 없습니다.")?;
    for entry in item.entries() {
        match entry {
            ClipboardEntry::Image(img)=>{
                ensure!(img.bytes.len() as u64<=artwork::LIMIT,"이미지 크기는 32 MiB 이하만 지원합니다.");
                return Ok(Input::Bytes(img.bytes.clone()));
            }
            ClipboardEntry::ExternalPaths(paths) if paths.paths().len()==1=>{
                let path=&paths.paths()[0];
                ensure!(supported(&path.to_string_lossy()),"이미지 파일 한 개를 복사하세요.");
                return Ok(Input::Path(path.clone()));
            }
            _=>()
        }
    }
    anyhow::bail!("클립보드에서 이미지를 찾을 수 없습니다.")
}

impl Desk {
    pub(super) fn export_artwork(&mut self,asset:Candidate,w:&mut Window,cx:&mut Context<Self>) {
        let ext=artwork::extension(asset.format());
        let home=std::env::home_dir().unwrap_or_else(std::env::temp_dir);
        let prompt=cx.prompt_for_new_path(&home,Some(&format!("cover.{ext}")));
        cx.spawn_in(w,async move |view,cx|{
            let Ok(Ok(Some(chosen)))=prompt.await else {return;};
            let result=cx.background_executor().spawn(async move {
                crate::columns::export::write_report(&chosen,ext,&asset.bytes()?)
            }).await;
            let _=view.update(cx,|s,cx|match result {
                Ok(())=>s.message("표지 이미지를 저장했습니다.",cx),
                Err(e)=>s.message(format!("표지 내보내기 실패 · {e}"),cx),
            });
        }).detach();
    }
}
