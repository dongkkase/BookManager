//! Only the release list chooses a version. Installation requires fresh
//! metadata, explicit consent, a native asset and a publisher signature.
use super::Progress;
use format::{Platform,Version};
use std::{fs,path::{Path,PathBuf}};
use serde_json::Value;
use std::sync::LazyLock;

mod format;
mod package;
mod transfer;
mod handoff;

pub(crate) use handoff::{Pending,worker};

type Result<T>=std::result::Result<T,Issue>;
const ROOT:&str="https://github.com/dongkkase/BookManager/releases/download/";

#[derive(Clone,Copy,Debug,Eq,PartialEq,serde::Serialize,serde::Deserialize)]
pub(crate) enum Issue {
    Unsupported,Development,Missing,Address,Target,Write,Network,Size,Signature,NoKey,Archive,
    Identity,Launch,Stale,Unsaved,Cancelled,External,
}

impl Issue {
    pub fn message(self)->&'static str {
        match self {
            Self::External=>"외부 링크를 열 수 없습니다.",
            Self::Unsupported=>"이 운영체제나 프로세서에서는 직접 설치를 지원하지 않습니다.",
            Self::Development=>"개발 실행 환경에서는 설치할 수 없습니다. 설치된 BookManager에서 다시 확인하세요.",
            Self::Missing=>"이 버전에 맞는 Rust 앱 패키지와 서명이 없습니다. GitHub에서 배포 내용을 확인하세요.",
            Self::Address=>"공식 배포 파일의 주소와 일치하지 않아 다운로드를 중지했습니다.",
            Self::Target=>"설치된 앱의 위치를 확인할 수 없습니다. 앱을 원래 이름과 위치에서 다시 실행하세요.",
            Self::Write=>"앱 폴더에 쓸 수 없습니다. 쓰기 권한과 디스크 여유 공간을 확인하세요.",
            Self::Network=>"업데이트 파일을 받지 못했습니다. 네트워크 연결을 확인한 뒤 다시 시도하세요.",
            Self::Size=>"배포 파일의 크기가 다르거나 지원 범위를 초과했습니다.",
            Self::Signature=>"배포 파일의 서명이나 내용이 일치하지 않습니다. 새 목록을 조회하세요.",
            Self::NoKey=>"이 빌드에는 배포 서명을 확인할 공개 키가 없습니다. GitHub에서 배포 내용을 확인하세요.",
            Self::Archive=>"압축을 해제하지 못했거나 패키지에 앱이 없습니다.",
            Self::Identity=>"BookManager의 앱 식별자나 버전, 프로세서 종류가 일치하지 않습니다.",
            Self::Launch=>"교체 절차를 시작하지 못했습니다. 현재 앱을 유지합니다.",
            Self::Stale=>"업데이트 정보가 바뀌었습니다. 최신 목록에서 다시 확인하세요.",
            Self::Unsaved=>"저장하지 않은 메타데이터가 있습니다. 편집을 마친 뒤 업데이트를 다시 확인하세요.",
            Self::Cancelled=>"업데이트 준비를 취소했습니다.",
        }
    }
}

impl Version {
    pub(super) fn parse(source:&str)->Option<Self> {
        static PARTS:LazyLock<regex::Regex>=LazyLock::new(||regex::Regex::new(r"([0-9]+)\.([0-9]+)(?:\.([0-9]+))?").unwrap());
        let cap=PARTS.captures(source)?;
        let patch=cap.get(3).map_or("0",|m|m.as_str());
        Some(Self([cap[1].parse().ok()?,cap[2].parse().ok()?,patch.parse().ok()?]))
    }
}

#[derive(Clone,Debug,Eq,PartialEq)]
pub(super) struct Offer {
    pub version:Version,
    pub tag:String,
    pub release:String,
    package:Result<Package>,
}

#[derive(Clone,Debug,Eq,PartialEq)]
struct Package {
    name:&'static str,
    archive:String,
    signature:String,
    size:u64,
    digest:String,
}

fn asset<'a>(rows:&'a [Value],tag:&str,name:&str)->Result<(&'a Value,String)>{
    let mut matches=rows.iter().filter(|v|v["name"].as_str()==Some(name));
    let value=matches.next().ok_or(Issue::Missing)?;
    if matches.next().is_some(){return Err(Issue::Missing);}
    let url=format!("{ROOT}{tag}/{name}");
    if tag.is_empty() || tag.len()>100 || tag.starts_with('.') || tag.contains("..")
        || !tag.bytes().all(|b|b.is_ascii_alphanumeric() || b".-_".contains(&b))
        || value["browser_download_url"].as_str().or_else(||value["downloadUrl"].as_str())!=Some(&url)
    {return Err(Issue::Address);}
    Ok((value,url))
}

impl Package {
    fn read(platform:Platform,tag:&str,list:&Value)->Result<Self>{
        let name=platform.name().ok_or(Issue::Unsupported)?;
        let rows=list.as_array().ok_or(Issue::Missing)?;
        let (zip,archive)=asset(rows,tag,name)?;
        let (sig,signature)=asset(rows,tag,&format!("{name}.sig"))?;
        let size=zip["size"].as_u64().filter(|s| (1..=format::MAX_ZIP).contains(s)).ok_or(Issue::Size)?;
        if sig["size"].as_u64()!=Some(64){return Err(Issue::Size);}
        let digest=zip["digest"].as_str().and_then(|d|d.strip_prefix("sha256:"))
            .filter(|d|d.len()==64 && d.bytes().all(|b|b.is_ascii_hexdigit()))
            .map(str::to_ascii_lowercase).ok_or(Issue::Signature)?;
        Ok(Self{name,archive,signature,size,digest})
    }
}

impl Offer {
    pub fn read(row:&Value,tag:&str,title:&str,id:&str)->Option<Self>{
        if row["draft"].as_bool()==Some(true) || row["prerelease"].as_bool()==Some(true){return None;}
        let version=Version::parse(if tag.is_empty(){title}else{tag})?;
        if version<=Version::current(){return None;}
        let package=Platform::current().ok_or(Issue::Unsupported).and_then(|p|Package::read(p,tag,&row["assets"]));
        Some(Self{version,release:id.to_owned(),tag:tag.chars().take(100).collect(),package})
    }
}

pub(crate) fn release_identity()->Option<String>{
    if cfg!(feature="visual-checks") || cfg!(debug_assertions) {return None;}
    let name=Platform::current()?.name()?;
    let identity=format!("{}{}\n",format::manifest(Version::current(),name),format::hex(&format::public_key()?));
    #[cfg(bookmanager_windows_bundle)]
    {
        // The Mac packager reads the same complete identity from the PE image
        // without attempting to execute a foreign program or trusting a sidecar.
        const BUNDLED:&str=concat!("com.bookmanager.native\n",env!("CARGO_PKG_VERSION"),
            "\nBookManager-native-win-x64.zip\n",env!("BOOKMANAGER_UPDATE_PUBLIC_KEY"),"\n");
        if identity!=BUNDLED {return None;}
    }
    Some(identity)
}

fn checkpoint(signal:&Progress)->Result<()> {
    if signal.stopped(){Err(Issue::Cancelled)}else{Ok(())}
}

pub(super) fn prepare(offer:Offer,progress:Progress)->Result<Pending>{
    progress.mark("설치 위치 확인","",0,0);
    let platform=Platform::current().ok_or(Issue::Unsupported)?;
    if cfg!(feature="visual-checks") || cfg!(debug_assertions){return Err(Issue::Development);}
    let target=package::installed(platform,&std::env::current_exe().map_err(|_|Issue::Target)?)?;
    let parent=target.parent().ok_or(Issue::Target)?;
    let package=offer.package?;
    let key=format::public_key().ok_or(Issue::NoKey)?;
    checkpoint(&progress)?;
    let stage=tempfile::Builder::new().prefix(handoff::PREFIX).tempdir_in(parent).map_err(|_|Issue::Write)?;
    let proof=transfer::download(&package,offer.version,&key,stage.path(),&progress)?;
    checkpoint(&progress)?;
    handoff::prepare(stage,target,proof,&progress)
}

#[cfg(test)]
mod tests;
