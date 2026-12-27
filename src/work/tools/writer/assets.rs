use super::*;
use crate::{art::Picture,writer::{Asset,Insertion},audio::cues::preview::{Action,AudioSample,Sample}};
use std::collections::VecDeque;
use unicode_normalization::UnicodeNormalization;
mod panel;
mod guide;
#[cfg(feature="visual-checks")]
mod probe;
mod preview;

pub(super) const FILTERS:[(&str,&str);4]=[("","전체"),("image","이미지"),("audio","오디오"),("font","글꼴")];

pub(super) struct Library {
    pub query:Entity<TextInput>,
    pub(super) filter:usize,
    preview:Option<preview::Preview>,
    serial:u64,
    rejected:Vec<(String,String)>,
    thumbs:VecDeque<(String,Option<Picture>)>,
    pending:Option<(String,String)>,
}

impl Library {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let query=cx.new(|cx|TextInput::new("자료 이름 검색",cx));
        cx.observe(&query, |_, _, cx| cx.notify()).detach();
        Self{query,filter:0,preview:None,serial:0,rejected:Vec::new(),thumbs:VecDeque::new(),pending:None}
    }

    pub fn close(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.serial+=1;
        if let Some(v)=self.preview.take() && let Some(pic)=v.picture {cx.drop_image(pic,Some(w));}
    }

    pub fn clear(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.close(w,cx);
        self.pending=None;
        self.rejected.clear();
        self.filter=0;
        self.query.update(cx,|f,cx|f.set("",w,cx));
        for (_,img) in self.thumbs.drain(..) {
            if let Some(img)=img {cx.drop_image(img,Some(w));}
        }
    }

    fn results(&self,p:&Project,cx:&App)->Vec<usize> {
        let needle=self.query.read(cx).content.trim().nfc().collect::<String>().to_lowercase();
        let kind=FILTERS[self.filter].0;
        p.assets.iter().enumerate().filter_map(|(i,a)|{
            ((kind.is_empty() || kind==a.kind) && (needle.is_empty() || a.name.nfc().collect::<String>().to_lowercase().contains(&needle))).then_some(i)
        }).collect()
    }
}

fn picture(bytes:&[u8],width:u32,height:u32)->Result<(Picture,u32,u32)> {
    let raster=crate::work::bitmap::decode(bytes)?;
    let (w,h)=(raster.width(),raster.height());
    let image=raster.thumbnail(w.min(width),h.min(height));
    Ok((crate::art::texture(image.into_rgba8()),w,h))
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum AssetUse { Library, Image, Images, Cover, Font, Audio }

impl AssetUse {
    fn kind(self) -> Option<&'static str> {
        match self {
            Self::Library => None,
            Self::Image | Self::Images | Self::Cover => Some("image"),
            Self::Font => Some("font"),
            Self::Audio => Some("audio"),
        }
    }
}

#[derive(Clone)]
struct Item {owner:String,id:String,name:String,c:Colors}

impl Render for Item {
    fn render(&mut self,_:&mut Window,_:&mut Context<Self>)->impl IntoElement {
        card(self.c).w(px(174.)).p(px(9.)).child(line(self.name.clone(),12.,610.,self.c.ink))
    }
}

impl Session {
    pub(super) fn place(&mut self,at:usize,blocks:Vec<Arc<Node>>)->Result<()> {
        let mut root=self.current().content.clone();
        let next=self.flow.insert_blocks(&mut root,at,blocks)?;
        self.edited(root,next)
    }

    pub(super) fn insert_assets(&mut self,at:impl Into<Insertion>,ids:&[String])->Result<()> {
        let mut blocks=vec![];
        for id in ids {
            let file=self.project().asset(id).context("등록한 자료를 찾을 수 없습니다.")?;
            let key=crate::writer::uid("n");
            match file.kind.as_str() {
                "image"=>blocks.push(Node::leaf("image",json!({"id":key,"assetId":id,"align":"center","width":100,
                    "widthUnit":"%","textWrap":"none","alt":"","caption":"","decorative":false}))),
                "audio"=>blocks.push(Node::leaf("audio",json!({"id":key,"assetId":id,"kind":"effect","volume":1,
                    "loop":false,"controls":true,"title":file.name}))),
                _=>{}
            }
        }
        if blocks.is_empty() {bail!("글꼴은 책 서식에서 선택하세요.");}
        let mut root=self.current().content.clone();
        let next=self.flow.insert_at(&mut root,at.into(),blocks)?;
        self.edited(root,next)
    }
}

impl Desk {
    pub(super) fn register_writer_assets(&mut self,paths:Vec<PathBuf>,at:Option<Insertion>,w:&mut Window,cx:&mut Context<Self>) {
        self.register_writer_files(paths, at, AssetUse::Library, w, cx);
    }

    pub(super) fn register_writer_files(&mut self, paths: Vec<PathBuf>, at: Option<Insertion>, usage: AssetUse,
        w: &mut Window, cx: &mut Context<Self>) {
        let Some(s)=&self.studio().session else {return;};
        let mut book=s.work.book.clone();
        let revision=s.project().revision;
        let owner=s.work.id.clone();
        let chapter=s.current().id.clone();
        self.run_job("원고에 사용할 자료를 확인하고 있습니다",w,cx,move|p|{
            ensure!((1..=100).contains(&paths.len()),"자료는 한 번에 100개까지 선택할 수 있습니다.");
            let mut seen=HashSet::new();
            let mut ids=vec![];
            let mut errors=vec![];
            for (i,path) in paths.iter().enumerate() {
                if !seen.insert(path) {continue;}
                let name=crate::files::engine::label(path);
                p.mark("자료 등록",&name,i,paths.len());
                ensure!(!p.stopped(),"중단했습니다.");
                let original_count = book.project.assets.len();
                match book.register(path) {
                    Ok(id) => {
                        if let Some(kind) = usage.kind()
                            && !book.project.asset(&id).is_some_and(|a| a.kind == kind) {
                            if book.project.assets.len() > original_count { book.discard_asset(&id)?; }
                            let reason = match kind {
                                "font" => "TTF·OTF·WOFF·WOFF2 글꼴을 선택하세요.",
                                "audio" => "MP3 또는 AAC M4A 파일을 가져오세요.",
                                _ => "PNG·JPEG·WebP 이미지를 선택하세요.",
                            };
                            errors.push((name, reason.to_owned()));
                            continue;
                        }
                        ids.push(id);
                    }
                    Err(e)=>errors.push((name,e.to_string())),
                }
            }
            Ok((book,ids,errors))
        },move|d,(book,ids,errors),w,cx|{
            let t=d.studio_mut();
            let Some(s)=&mut t.session else {return;};
            if owner!=s.work.id || revision!=s.project().revision || (at.is_some() && s.current().id!=chapter) {d.message("원고가 바뀌었습니다. 자료를 다시 추가하세요.",cx);return;}
            let count=book.project.assets.len().saturating_sub(s.project().assets.len());
            s.work.book=book;
            let cover = usage == AssetUse::Cover && !ids.is_empty();
            if cover {
                let info = &mut s.work.book.project.cover;
                info["mode"] = json!("image");
                info["assetId"] = json!(ids[0]);
            }
            if count > 0 || cover { s.bump(); }
            let mut status=crate::interface::translated!("자료 {}개 추가 · {}개 재사용",count,ids.len()-count);
            if let Some(at)=at && ids.iter().any(|id|s.project().asset(id).is_some_and(|a|a.kind!="font"))
                && let Err(e)=s.insert_assets(at,&ids) {status.push_str(&format!("  ·  {e}"));}
            t.resources.rejected=errors;
            if !ids.is_empty() {t.changed();}
            t.status=status;
            t.focus=false;
            t.last_left = Panel::Assets;
            if !t.compact || t.right.is_none() { t.left = Some(Panel::Assets); }
            d.writer_sync(w,cx);
            cx.notify();
        });
    }

    pub(super) fn pick_writer_asset(&mut self,usage:AssetUse,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated {return;}
        let t=self.studio();
        let Some(s)=&t.session else {return;};
        let owner=s.work.id.clone();
        let revision=s.project().revision;
        let at = matches!(usage, AssetUse::Image | AssetUse::Audio).then(|| Insertion::Caret(t.body.read(cx).range().start));
        let chapter=s.current().id.clone();
        let label = interface::tr(match usage {
            AssetUse::Cover | AssetUse::Image => "이미지 삽입", AssetUse::Images => "이미지 가져오기",
            AssetUse::Font => "폰트 가져오기", AssetUse::Audio => "오디오 삽입", AssetUse::Library => "자료 등록",
        });
        let choose=cx.prompt_for_paths(PathPromptOptions{files:true,directories:false,multiple:usage==AssetUse::Images,prompt:Some(label.into())});
        cx.spawn_in(w,async move|view,cx|{
            if let Ok(Ok(Some(paths)))=choose.await {
                let _=view.update_in(cx,|s,w,cx|{
                    if s.studio().session.as_ref().is_none_or(|session|session.work.id!=owner || session.project().revision!=revision || (at.is_some() && session.current().id!=chapter)) || s.menu!=Menu::None {return;}
                    s.register_writer_files(paths, at, usage, w, cx);
                });
            }
        }).detach();
    }

    fn discard_writer_asset(&mut self,id:&str,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&mut t.session else {return;};
        if s.history.needs_asset(id) {
            self.message("본문 또는 실행 취소 기록에서 사용 중입니다. 본문에서 제거하고 원고를 다시 연 뒤 삭제하세요.",cx);
            return;
        }
        if let Err(e)=s.work.book.discard_asset(id) {self.message(e.to_string(),cx);return;}
        if let Some(i)=t.resources.thumbs.iter().position(|(key,_)|key==id)
            && let Some((_,Some(pic)))=t.resources.thumbs.remove(i) {cx.drop_image(pic,Some(w));}
        s.bump();
        t.changed();
        cx.notify();
    }

    pub(super) fn writer_drop(&self,cx:&Context<Self>)->Stateful<Div> {
        let c=self.c;
        div().id("writer-page").relative().size_full().child(self.studio().body.clone()).children(self.image_caption(cx))
            .drag_over::<Item>(move|d,_,_,_|d.bg(rgb(mix(c.tint,c.card,0.88))))
            .on_drag_move::<Item>(cx.listener(|d,e:&DragMoveEvent<Item>,_,cx|{
                if d.studio().session.as_ref().is_some_and(|s|s.work.id==e.drag(cx).owner) {
                    d.registered_asset_move(e.event.position,cx);
                }
            }))
            .on_drop(cx.listener(|s,element:&Item,w,cx|{
                cx.stop_propagation();
                if s.studio().session.as_ref().is_some_and(|session|session.work.id==element.owner)
                    && let Some(at)=s.draft_insertion(w.mouse_position(),cx) {
                    s.writer_edit(w,cx,|s,_|s.insert_assets(at,std::slice::from_ref(&element.id)));
                }
            }))
    }

    pub(super) fn filter_assets(&mut self,index:usize,cx:&mut Context<Self>) {
        let library=&mut self.studio_mut().resources;
        library.filter=index.min(FILTERS.len()-1);
        cx.notify();
    }

    fn asset_thumbnails(&mut self,visible:&[usize],w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&t.session else {return;};
        let r=&mut t.resources;
        if r.pending.is_some() {return;}
        let Some(a)=visible.iter().take(32).filter_map(|&i|s.project().assets.get(i))
            .find(|a|a.kind=="image" && !r.thumbs.iter().any(|(id,_)|*id==a.id)) else {return;};
        let source=s.work.book.resources.get(&a.id).cloned();
        let key=(s.work.id.clone(),a.id.clone());
        r.pending=Some(key.clone());
        let job=cx.background_spawn(async move {picture(&source?,80,80).ok().map(|v|v.0)});
        cx.spawn_in(w,async move|view,cx|{
            let result=job.await;
            let _=view.update_in(cx,|d,w,cx|{
                let t=d.studio_mut();
                let r=&mut t.resources;
                if r.pending.as_ref()!=Some(&key) {return;}
                r.pending=None;
                if t.session.as_ref().is_none_or(|s|s.work.id!=key.0 || s.project().asset(&key.1).is_none()) {return;}
                r.thumbs.push_back((key.1,result));
                if r.thumbs.len()>32 && let Some((_,Some(old)))=r.thumbs.pop_front() {cx.drop_image(old,Some(w));}
                cx.notify();
            });
        }).detach();
    }
}
