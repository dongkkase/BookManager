use super::*;
use lofty::{prelude::AudioFile,config::ParseOptions,mpeg::{Layer,MpegFile},mp4::{Mp4File,Mp4Codec}};
use regex::Regex;
use std::io::Cursor;

pub(super) fn kind(ext:&str)->Option<(&'static str,&'static str)> {
    Some(match ext {
        "jpg"=>("image","image/jpeg"),"webp"=>("image","image/webp"),"png"=>("image","image/png"),
        "mp3"=>("audio","audio/mpeg"),"m4a"=>("audio","audio/mp4"),
        "ttf"=>("font","font/ttf"),"otf"=>("font","font/otf"),"woff"=>("font","font/woff"),
        "woff2"=>("font","font/woff2"),
        _=>return None,
    })
}

fn identify(bytes:&[u8])->Result<&'static str> {
    ensure!((12..=SINGLE).contains(&bytes.len()),"자료 하나의 크기는 20 MiB 이하여야 합니다.");
    if let Some(ext)=match &bytes[..4] {
        b"OTTO"=>Some("otf"),b"wOFF"=>Some("woff"),b"wOF2"=>Some("woff2"),b"\0\x01\0\0"=>Some("ttf"),
        _=>None,
    } {return Ok(ext);}
    let image=if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {Some("png")}
        else if bytes.starts_with(&[255,216,255]) {Some("jpg")}
        else if &bytes[0..4]==b"RIFF" && &bytes[8..12]==b"WEBP" {
            ensure!(u32::from_le_bytes(bytes[4..8].try_into()?) as usize+8==bytes.len(),"WebP 길이가 올바르지 않습니다.");
            Some("webp")
        } else {None};
    if let Some(ext)=image {
        let (w,h)=image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?.into_dimensions()?;
        ensure!(w>0 && h>0 && u64::from(w)*u64::from(h)<=100_000_000,"이미지 크기를 확인하세요.");
        return Ok(ext);
    }
    let opt=ParseOptions::new().read_tags(false).read_cover_art(false);
    let reader=&mut Cursor::new(bytes);
    if bytes.starts_with(b"ID3") || bytes[0]==255 && bytes[1]&0xe0==0xe0 && bytes[1]&6!=0 {
        let audio=MpegFile::read_from(reader,opt)?;
        let p=audio.properties();
        ensure!(p.sample_rate()>0 && matches!(p.layer(),Layer::Layer3),"MP3 오디오를 확인하세요.");
        return Ok("mp3");
    }
    if &bytes[4..8]==b"ftyp" && matches!(&bytes[8..12],b"M4A "|b"isom"|b"mp41"|b"mp42") {
        let audio=Mp4File::read_from(reader,opt)?;
        let p=audio.properties();
        ensure!(matches!(p.codec(),Some(Mp4Codec::AAC)) && p.sample_rate().unwrap_or_default()>0 &&
            !bytes.windows(16).any(|w|&w[..4]==b"hdlr" && &w[12..]==b"vide"),"동영상이 없는 AAC 방식의 M4A를 사용하세요.");
        return Ok("m4a");
    }
    bail!("지원하지 않는 이미지, 글꼴 또는 오디오입니다.")
}

impl Asset {
    pub fn verify(&self,bytes:&[u8])->Result<()> {
        ensure!(bytes.len()==self.size && identify(bytes)?==self.extension,"등록된 자료와 파일이 다릅니다.");
        Ok(())
    }
}

impl Book {
    pub fn add(&mut self,name:&str,bytes:Vec<u8>)->Result<String> {
        ensure!(self.project.assets.len()<1000 && name.encode_utf16().count()<=2000,"자료 개수 또는 파일명을 확인하세요.");
        ensure!(self.project.assets.iter().map(|a|a.size).sum::<usize>()+bytes.len()<=ASSETS,"전체 자료 크기는 128 MiB까지입니다.");
        let ext=identify(&bytes)?;
        let (kind,mime)=kind(ext).context("자료 형식을 확인하세요.")?;
        let id=uid("a");
        self.project.assets.push(Asset{id:id.clone(),name:name.into(),kind:kind.into(),mime:mime.into(),
            extension:ext.into(),size:bytes.len(),extra:Default::default()});
        self.resources.insert(id.clone(),bytes.into());
        Ok(id)
    }
}

/// Return only a normalized external link. No player or remote content is
/// loaded by the editor or embedded in the exported XHTML.
pub(crate) fn video(raw:&str)->Option<String> {
    static YOUTUBE:LazyLock<Regex>=LazyLock::new(||Regex::new(r"^[A-Za-z0-9_-]{11}$").unwrap());
    static VIMEO:LazyLock<Regex>=LazyLock::new(||Regex::new(r"^/(?:video/)?([0-9]{1,12})(?:/([a-f0-9]{10}))?/?$").unwrap());
    static TIME:LazyLock<Regex>=LazyLock::new(||Regex::new(r"^(?:([0-9]{1,3})h)?(?:([0-9]{1,3})m)?(?:([0-9]{1,3})s)?$").unwrap());
    let s=raw.trim();
    if s.len()>2048 || s.contains(|c:char|c.is_whitespace() || c.is_control() || "<>\"'\\".contains(c)) {return None;}
    let u=url::Url::parse(s).ok()?;
    if !matches!(u.scheme(),"https"|"http") || u.port().is_some() || !u.username().is_empty() || u.password().is_some() {return None;}
    let get=|key:&str|u.query_pairs().find(|(k,_)|k==key).map(|(_,v)|v.into_owned());
    let id=match u.host_str()? {
        "youtu.be"=>u.path().strip_prefix('/')?.to_owned(),
        "youtube.com"|"www.youtube.com"|"m.youtube.com"|"www.youtube-nocookie.com"=>{
            let path=u.path();
            if path=="/watch" {get("v")?}
            else {["/embed/","/shorts/","/live/"].iter().find_map(|s|path.strip_prefix(s))?.trim_end_matches('/').to_owned()}
        }
        "vimeo.com"|"www.vimeo.com"|"player.vimeo.com"=>{
            let m=VIMEO.captures(u.path())?;
            let hash=m.get(2).map(|s|s.as_str().to_owned()).or_else(||get("h")).unwrap_or_default();
            if !hash.is_empty() && (hash.len()!=10 || !hash.bytes().all(|b|b.is_ascii_hexdigit() && !b.is_ascii_uppercase())) {return None;}
            let url=format!("https://vimeo.com/{}", &m[1]);
            return Some(if hash.is_empty() {url} else {format!("{url}/{hash}")});
        }
        _=>return None,
    };
    if !YOUTUBE.is_match(&id) {return None;}
    let offset=get("start").or_else(||get("t")).unwrap_or_default();
    let start=if offset.len()<=6 && offset.bytes().all(|b|b.is_ascii_digit()) {offset.parse().unwrap_or(0u32)}
        else if let Some(m)=TIME.captures(&offset) {
            let part=|i|m.get(i).and_then(|s|s.as_str().parse::<u32>().ok()).unwrap_or_default();
            part(1)*3600+part(2)*60+part(3)
        } else {0};
    let url=format!("https://www.youtube.com/watch?v={id}");
    Some(if start==0 {url} else {format!("{url}&t={start}")})
}

impl Book {
    pub fn register(&mut self,path:&Path)->Result<String> {
        let (data,_)=super::recovery::read(path,SINGLE)?;
        let name=path.file_name().and_then(|s|s.to_str()).context("파일명을 확인하세요.")?;
        if let Some(id)=self.resources.iter().find_map(|(id,bytes)|(bytes.as_ref()==data.as_slice()).then_some(id)) {
            return Ok(id.clone());
        }
        self.add(name,data)
    }

    pub fn discard_asset(&mut self,id:&str)->Result<()> {
        let project=&mut self.project;
        ensure!(project.asset(id).is_some(),"자료가 없습니다.");
        let mut used=project.cover["assetId"]==id || project.style.to_string().contains(id) || project.common_css.contains(id);
        for chapter in &project.chapters {
            used|=chapter.css.contains(id);
            chapter.content.visit(&mut |n|{
                used|=n.attr("assetId")==id || n.attr("fontFamily").contains(id)
                    || n.marks.iter().any(|m|m.attrs["assetId"]==id || m.attrs["fontFamily"].as_str().is_some_and(|s|s.contains(id)));
            });
        }
        ensure!(!used,"이 자료를 사용하는 본문이나 표지, 서식을 먼저 변경하세요.");
        project.assets.retain(|asset|asset.id!=id);
        self.resources.remove(id);
        Ok(())
    }
}
