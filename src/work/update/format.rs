//! The publisher and the desktop verifier must sign the exact same bytes.
//! Keep the native packages separate from the legacy Electron updater.
use std::{env::consts::{ARCH,OS},fmt};

pub(crate) const MANIFEST:&str="bookmanager-native.txt";
pub(crate) const MAC:&str="BookManager.app";
pub(crate) const EXE:&str="BookManager.exe";
pub(crate) const BINARY:&str="Contents/MacOS/BookManager";
pub(crate) const MARKER:&str="Contents/Resources/bookmanager-build";
pub(crate) const ID:&str="com.bookmanager.native";
pub(crate) const MAX_ZIP:u64=384<<20;
pub(crate) const MAX_SIZE:u64=768<<20;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum Platform {Mac,Windows}

impl Platform {
    pub fn current()->Option<Self>{
        match OS {"macos"=>Some(Self::Mac),"windows"=>Some(Self::Windows),_=>None}
    }

    pub fn entry(self)->&'static str{
        match self {Self::Mac=>MAC,Self::Windows=>EXE}
    }

    pub fn universal(self)->bool{
        self==Self::Mac && option_env!("BOOKMANAGER_MAC_UNIVERSAL")==Some("1")
    }

    pub fn name(self)->Option<&'static str>{
        self.name_for_arch(if self.universal(){"universal"}else{ARCH})
    }

    pub fn name_for_arch(self,arch:&str)->Option<&'static str>{
        match (self,arch){
            (Self::Mac,"universal")=>Some("BookManager-native-mac-universal.zip"),
            (Self::Mac,"aarch64")=>Some("BookManager-native-mac-arm64.zip"),
            (Self::Mac,"x86_64")=>Some("BookManager-native-mac-x64.zip"),
            (Self::Windows,"x86_64")=>Some("BookManager-native-win-x64.zip"),
            (Self::Windows,"aarch64")=>Some("BookManager-native-win-arm64.zip"),
            _=>None,
        }
    }

    pub fn accepts(self,name:&str)->bool {
        if self==Self::Windows {return name==EXE;}
        let Some(path)=name.strip_prefix("BookManager.app/") else{return false;};
        // The stapled notary ticket and the code-signature resource seal are separate files.
        matches!(path,BINARY | MARKER | "Contents/Info.plist" | "Contents/_CodeSignature/CodeResources"
            | "Contents/CodeResources"
            | "Contents/Resources/BookManager.icns" | "Contents/Resources/bookmanager-web-client.zip"
            | "Contents/Resources/THIRD_PARTY_NOTICES.md" | "Contents/Resources/LICENSE"
            | "Contents/Resources/third_party/README.md"
            | "Contents/Resources/third_party/gpui_platform_apple/LICENSE-APACHE"
            | "Contents/Resources/third_party/gpui_renderer_d3d11/LICENSE-APACHE")
            || path.strip_prefix("Contents/Resources/assets/").is_some_and(|file|{
                file.len()<=120 && file.ends_with(".txt") && !file.starts_with('.') && !file.contains("..")
                    && file.bytes().all(|c|c.is_ascii_alphanumeric() || b"._-".contains(&c))
            })
    }
}

#[derive(Clone,Copy,Debug,Eq,PartialEq,Ord,PartialOrd)]
pub(crate) struct Version(pub [u32;3]);

impl Version {
    pub fn current()->Self {
        let parts=[env!("CARGO_PKG_VERSION_MAJOR"),env!("CARGO_PKG_VERSION_MINOR"),env!("CARGO_PKG_VERSION_PATCH")];
        Self(parts.map(|s|s.parse().expect("numeric package version")))
    }
}

impl fmt::Display for Version{
    fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {
        let [a,b,c]=self.0;
        write!(f,"{a}.{b}.{c}")
    }
}

pub(crate) fn hex(bytes:&[u8])->String{
    const DIGITS:&[u8;16]=b"0123456789abcdef";
    let mut result=String::with_capacity(bytes.len()*2);
    for n in bytes {result.push(DIGITS[(n>>4) as usize] as char);result.push(DIGITS[(n&15) as usize] as char);}
    result
}

pub(crate) fn public_key()->Option<[u8;32]>{
    let hex=option_env!("BOOKMANAGER_UPDATE_PUBLIC_KEY")?;
    if hex.len()!=64 || !hex.bytes().all(|c|c.is_ascii_hexdigit()){return None;}
    let mut key=[0;32];
    for (i,k) in key.iter_mut().enumerate(){*k=u8::from_str_radix(&hex[i*2..i*2+2],16).ok()?;}
    Some(key)
}

pub(crate) fn manifest(version:Version,name:&str)->String{
    format!("{ID}\n{version}\n{name}\n")
}

pub(crate) fn message(version:Version,name:&str,size:u64,digest:&str)->String{
    format!("BookManager/native/update/v1\n{version}\n{name}\n{size}\n{digest}\n")
}
