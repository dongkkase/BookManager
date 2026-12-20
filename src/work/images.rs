//! Bounded extraction of internal images. Recheck the book before opening
//! and after decoding a page of thumbnails. One bad image affects one cell.
use super::*;
use crate::{import::Identity,publication::{artwork::{self,Candidate},metadata::Media,replace::check}};
use anyhow::{Result,Context as _,ensure};
use image::GenericImageView;

pub(super) mod web;
const PAGE:usize=12;

fn internal(name:&str)->bool {
    supported(name) || name.to_ascii_lowercase().ends_with(".svg")
        && !name.split(['\\','/']).any(|part|part.starts_with('.') || part=="__MACOSX")
}

fn raster(name:&str,data:Vec<u8>)->Result<Vec<u8>> {
    if !name.to_ascii_lowercase().ends_with(".svg") {return Ok(data);}
    let original=leaf::epub::svg_size(&data).context("SVG 이미지를 확인하세요.")?;
    let ratio=(2048./original.w.max(original.h)).min(1.);
    let (w,h)=((original.w*ratio).round().max(1.) as u32,(original.h*ratio).round().max(1.) as u32);
    let bytes=leaf::epub::svg_pixels(&data,w,h,false).context("SVG 이미지를 그릴 수 없습니다.")?;
    let image=image::RgbaImage::from_raw(w,h,bytes).context("SVG 이미지 크기를 확인하세요.")?;
    artwork::encode(image.into(),image::ImageFormat::Png,92)
}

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
                let picked=archive.entries.iter().enumerate().filter(|(_,e)|internal(&e.name) && !e.directory)
                    .min_by(|(_,a),(_,b)|{
                        if Media::of(path)==Media::Comic {
                            return leaf::comic::order(&leaf::comic::order_key(&a.name),&leaf::comic::order_key(&b.name));
                        }
                        let priority=|s:&str|if declared.as_deref()==Some(s) {0}
                            else if s.to_lowercase().contains("cover") {1} else {2};
                        priority(&a.name).cmp(&priority(&b.name)).then_with(||leaf::comic::natural(&a.name,&b.name))
                    });
                if let Some((index,entry))=picked {
                    let name=entry.name.clone();
                    data=Some(raster(&name,archive.read(index,artwork::LIMIT)?)?);
                }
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
        let bytes=raster(expected,archive.read(index,artwork::LIMIT)?)?;
        self.check()?;
        Candidate::new(&bytes)
    }

    pub fn slice(&self,at:usize,job:&Progress)->Result<Gallery> {
        self.check()?;
        let mut archive=container::Archive::open(&self.path,job)?;
        let list=archive.entries.iter().enumerate()
            .filter(|(_,entry)|!entry.directory && internal(&entry.name))
            .map(|(index,e)|(index,e.name.clone())).collect::<Vec<_>>();
        let mut list=list.into_iter().map(|item|(leaf::comic::order_key(&item.1),item)).collect::<Vec<_>>();
        list.sort_by(|a,b|leaf::comic::order(&a.0,&b.0));
        let total=list.len();
        let start=at.min((total.saturating_sub(1))/PAGE)*PAGE;
        let cover=if Media::of(&self.path)==Media::Book {declared(&self.path)}
            else {list.first().map(|(_,(_,name))|name.clone())};
        let mut items=Vec::new();
        for (_,(index,name)) in list.into_iter().skip(start).take(PAGE) {
            ensure!(!job.stopped(),"내부 이미지 불러오기를 중단했습니다.");
            let preview=archive.read(index,artwork::LIMIT).and_then(|data|raster(&name,data)).and_then(|data|bitmap::decode(&data)).ok().map(|img|{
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

pub(super) enum Input {Bytes(Vec<u8>),Path(PathBuf),Address(String)}

impl Input {
    pub fn load(self)->Result<Candidate> {
        match self {
            Self::Bytes(data)=>Candidate::new(&data),
            Self::Path(p)=>Candidate::local(&p),
            Self::Address(url)=>Candidate::new(&web::bytes(&url)?),
        }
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
                Err(e)=>s.message(crate::interface::translated!("표지 내보내기 실패 · {}", crate::interface::tr(&e.to_string())),cx),
            });
        }).detach();
    }
}

type Select=fn(&mut Desk,usize,&mut Window,&mut Context<Desk>);

impl Desk {
    pub(super) fn image_grid(&self,grid:&Gallery,cursor:usize,loading:bool,page_to:Select,accept:Select,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut body=col().w_full().gap(px(9.)).p(px(9.));
        let cell=((self.height-286.)/3.).clamp(94.,154.);
        let mut title=row().gap(px(6.)).child(label(crate::interface::translated!("내부 이미지 {}개",number(grid.total)),13.,650.,c.ink)).child(grow());
        for i in 0..2usize {
            if i==1 {title=title.child(label(format!("{} / {}",grid.page+1,grid.pages()),12.5,590.,c.muted));}
            let button_node=square(if i==0 {"ChevronLeft"} else {"ChevronRight"},c);
            if i==0 && grid.page>0 || i==1 && grid.page+1<grid.pages() {
                let page=if i==0 {grid.page-1} else {grid.page+1};
                title=title.child(button(button_node,("meta-art-page",i),c,cx,move|s,w,cx|page_to(s,page,w,cx)));
            } else {title=title.child(button_node.opacity(0.38));}
        }
        body=body.child(title);
        if loading || grid.items.is_empty() {
            return body.child(center().h(px(180.)).child(label(if loading {"이미지를 확인하고 있습니다…"} else {"선택할 수 있는 이미지가 없습니다."},13.,570.,c.muted)));
        }
        for (r,items) in grid.items.chunks(4).enumerate() {
            let mut cells=row().w_full().gap(px(8.)).h(px(cell)).flex_none();
            for (col,e) in items.iter().enumerate() {
                let i=r*4+col;
                let active=i==cursor;
                let node=div().flex().flex_col().items_center().gap(px(4.)).rounded(px(8.)).h(px(cell)).min_w_0().flex_1()
                    .border_1().border_color(rgb(if active {c.accent} else {c.line})).p(px(7.)).bg(rgb(if active {c.tint} else {c.card}));
                if let Some((preview,x,y))=&e.preview {
                    let node=node.child(img(preview.clone()).h(px(cell-56.)).w_full().object_fit(ObjectFit::Contain))
                        .child(line(e.name.clone(),12.,600.,c.ink).w_full().text_center())
                        .child(line(format!("{}{x} × {y}",if e.current {"현재 표지   ·   "} else {""}),11.,560.,if e.current {c.accent} else {c.muted}));
                    cells=cells.child(button(node,("meta-picture",i),c,cx,move |s,w,cx|accept(s,i,w,cx)));
                } else {
                    cells=cells.child(node.justify_center().child(icon("FileImage",22.,c.muted))
                        .child(line("이미지를 읽지 못했습니다.",11.,560.,c.muted)));
                }
            }
            for _ in items.len()..4 {cells=cells.child(div().flex_1());}
            body=body.child(cells);
        }
        body.child(row().gap(px(7.)).child(line("방향키로 이동하고 Enter로 선택하세요.",12.,530.,c.muted)).child(grow())
            .child(button(chip("Check","표지 선택",c),"meta-art-accept",c,cx,move |s,w,cx|accept(s,cursor,w,cx))))
    }
}
