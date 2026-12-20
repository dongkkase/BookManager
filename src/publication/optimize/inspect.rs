use super::*;
use super::references::{Graph,encoding,xml};

pub(super) fn infer(name:&str)->&'static str {
    match extension(Path::new(name)).as_str() {
        "jpeg"|"jpg"=>"image/jpeg","png"=>"image/png","gif"=>"image/gif","webp"=>"image/webp","bmp"=>"image/bmp",
        "avif"=>"image/avif","svg"=>"image/svg+xml","ttf"=>"font/ttf","otf"=>"font/otf","woff"=>"font/woff",
        "woff2"=>"font/woff2","css"=>"text/css","js"|"mjs"=>"text/javascript","xhtml"=>"application/xhtml+xml",
        "html"|"htm"=>"text/html","xml"=>"application/xml","opf"=>"application/oebps-package+xml",
        "ncx"=>"application/x-dtbncx+xml","smil"=>"application/smil+xml","mp3"=>"audio/mpeg","m4a"|"m4b"=>"audio/mp4",
        "aac"=>"audio/aac","ogg"|"oga"|"opus"=>"audio/ogg","wav"=>"audio/wav","flac"=>"audio/flac",
        "mp4"=>"video/mp4","webm"=>"video/webm","txt"=>"text/plain",_=>"application/octet-stream",
    }
}

fn scan(graph:&mut Graph,archive:&mut Archive,p:&Progress)->Result<()> {
    let mut bytes=0;
    let mut order=(0..archive.entries.len()).collect::<Vec<_>>();
    order.sort_by_key(|&i|!graph.covers.contains(&archive.entries[i].name));
    for i in order {
        ensure!(!p.stopped(),"작업 중단");
        let entry=&archive.entries[i];
        let name=entry.name.clone();
        if entry.directory || graph.packages.contains(&name) || graph.encrypted.contains(&name)
            || matches!(name.as_str(),"mimetype"|"META-INF/container.xml"|"META-INF/encryption.xml") {continue;}
        let fallback=infer(&name);
        let media=graph.media.get(&name).map_or(fallback,String::as_str);
        let css=media=="text/css" || fallback=="text/css";
        let markup=|m:&str|m.contains("xml") || m.contains("html") || m.contains("ncx");
        if [media,fallback].iter().any(|m|m.contains("script")) || media.contains("svgz")
            || ["playlist","mpegurl","scpls","xspf"].iter().any(|s|media.contains(s))
            || matches!(extension(Path::new(&name)).as_str(),"cjs"|"m3u"|"m3u8"|"xspf"|"pls"|"svgz") {
            graph.uncertain=true;
            continue;
        }
        if !css && !markup(media) && !markup(fallback) {
            if media!="text/plain" && !media.starts_with("video/") &&
                matches!(Kind::classify(media,&name),Kind::Text|Kind::Other) {graph.uncertain=true;}
            continue;
        }
        bytes+=entry.size;
        if entry.size>TEXT || entry.packed>TEXT || bytes>64<<20 {
            graph.uncertain=true;
            continue;
        }
        let data=archive.read(i,TEXT)?;
        let Some(text)=std::str::from_utf8(&data).ok().filter(|v|encoding(v)) else {
            graph.uncertain=true;
            continue;
        };
        if css {graph.css(&name,text,0,None);}
        else if let Ok(doc)=xml(text) {graph.markup(&name,text,&doc,false);}
        else {graph.uncertain=true;}
    }
    Ok(())
}

fn inspect_asset(r:&mut Resource,graph:&Graph,archive:&mut Archive)->Result<()> {
    ensure!(!r.encrypted,"난독화된 폰트는 유지합니다.");
    ensure!(r.size<=ASSET && r.packed<=ASSET,"32 MiB 초과 자료입니다.");
    match r.kind {
        Kind::Image=>{
            ensure!(matches!(r.media.as_str(),"image/jpeg"|"image/png"),"JPEG·PNG 이외의 이미지는 유지합니다.");
            r.dimensions=Some(picture::dimensions(&archive.read(r.index,ASSET)?,&r.media)?);
        }
        Kind::Font=>{
            ensure!(!r.media.contains("woff") && !infer(&r.name).contains("woff"),"이미 압축된 폰트입니다.");
            ensure!(graph.version.starts_with('3'),"EPUB 2의 폰트는 유지합니다.");
            ensure!(!graph.uncertain && !graph.skip_fonts.contains(&r.name) && graph.media.contains_key(&r.name),
                "폰트 참조를 확인할 수 없습니다.");
            font::inspect(&archive.read(r.index,ASSET)?)?;
        }
        _=>{}
    }
    Ok(())
}

pub(super) fn load(path:&Path,p:&Progress)->Result<(Analysis,Graph,Archive)> {
    ensure!(path.is_absolute() && extension(path)=="epub","EPUB 파일을 선택해 주세요.");
    let target=std::fs::canonicalize(path)?;
    ensure!(extension(&target)=="epub","링크가 가리키는 원본 EPUB을 확인하세요.");
    let stamp=identity(&target)?.context("파일이 없습니다.")?;
    let mut archive=Archive::open(&target)?;
    let hash=digest(&target,p)?;
    let mut graph=Graph::new(&archive);
    graph.container(&mut archive,p)?;
    scan(&mut graph,&mut archive,p)?;
    let mut warnings=Vec::new();
    if graph.uncertain {warnings.push("참조가 불명확해 삭제와 폰트 변환을 제외합니다.".into());}
    if !archive.standard {warnings.push("저장 시 mimetype을 표준 형식으로 정리합니다.".into());}
    if !graph.encrypted.is_empty() {warnings.push("난독화된 폰트는 원본을 유지합니다.".into());}
    let missing=graph.missing.iter().cloned().collect::<Vec<_>>();
    if !missing.is_empty() {warnings.push(format!("기존에 누락된 보조 자료 {}개는 그대로 둡니다.",missing.len()));}
    let mut resources=Vec::with_capacity(archive.entries.len());
    for i in 0..archive.entries.len() {
        ensure!(!p.stopped(),"작업 중단");
        let entry=&archive.entries[i];
        if entry.directory {continue;}
        let name=entry.name.clone();
        let media=graph.media.get(&name).cloned().unwrap_or_else(||infer(&name).into());
        let kind=Kind::classify(&media,&name);
        let cover=graph.covers.contains(&name);
        let encrypted=graph.encrypted.contains(&name);
        let protection=if encrypted {"난독화된 폰트"} else if cover {"표지"}
            else if name.starts_with("META-INF/") || !matches!(kind,Kind::Image|Kind::Font|Kind::Audio) {"구조·기타 자료"}
            else if graph.used.contains(&name) {"참조됨"} else if graph.uncertain {"참조 확인 필요"} else {""};
        let mut r=Resource{name,media,kind,cover,encrypted,protection,index:i,reason:String::new(),
            packed:entry.packed,size:entry.size,dimensions:None};
        if let Err(e)=inspect_asset(&mut r,&graph,&mut archive) {r.reason=e.to_string();}
        resources.push(r);
    }
    check(&target,&stamp)?;
    let book=Analysis{path:path.into(),target,stamp,hash,version:graph.version.clone(),fixed:graph.fixed,resources,warnings,missing};
    Ok((book,graph,archive))
}

impl Analysis {
    pub fn read(path:&Path,p:&Progress)->Result<Self> {Ok(load(path,p)?.0)}

    pub fn cover(&self)->Option<Vec<u8>> {
        let r=self.resources.iter().find(|r|r.cover && r.kind==Kind::Image && r.dimensions.is_some())
            .or_else(||self.resources.iter().find(|r|r.kind==Kind::Image && r.dimensions.is_some()))?;
        check(&self.target,&self.stamp).ok()?;
        Archive::open(&self.target).ok()?.read(r.index,ASSET).ok()
    }
}
