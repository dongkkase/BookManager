//! An optional, immutable client bundle is read only by the HTTP server.
//! No web engine or browser code is initialized by the GPUI application.
use super::super::wire::*;
use anyhow::{Result,ensure};
#[cfg(not(bookmanager_windows_bundle))]
use anyhow::Context;
use std::{io::Read,sync::Mutex};
#[cfg(not(bookmanager_windows_bundle))]
use std::{fs::File,path::{Path,PathBuf}};
use zip::ZipArchive;

#[cfg(not(bookmanager_windows_bundle))]
const BUNDLE:&str="bookmanager-web-client.zip";

#[cfg(not(bookmanager_windows_bundle))]
type Source=File;
#[cfg(bookmanager_windows_bundle)]
type Source=std::io::Cursor<&'static [u8]>;

pub(super) struct Assets(Mutex<ZipArchive<Source>>);

#[cfg(not(bookmanager_windows_bundle))]
fn candidates(exe:&Path)->Vec<PathBuf> {
    let Some(bin)=exe.parent() else{return vec![];};
    let mut list=vec![bin.join(BUNDLE)];
    if let Some(parent)=bin.parent() {
        if bin.ends_with("MacOS") {list.push(parent.join("Resources").join(BUNDLE));}
        if parent.ends_with("target") && let Some(project)=parent.parent() && project.join("Cargo.toml").is_file() {
            list.push(project.join("dist").join(BUNDLE));
        }
    }
    list
}

fn mime(name:&str)->&'static str {
    match name.rsplit('.').next().unwrap_or_default() {
        "html"=>"text/html; charset=utf-8","css"=>"text/css; charset=utf-8",
        "mjs"|"js"=>"application/javascript; charset=utf-8","json"=>"application/json",
        "svg"=>"image/svg+xml","png"=>"image/png","gif"=>"image/gif","webp"=>"image/webp","ico"=>"image/x-icon",
        "woff"=>"font/woff","woff2"=>"font/woff2","ttf"=>"font/ttf","otf"=>"font/otf",
        "txt"=>"text/plain; charset=utf-8","wasm"=>"application/wasm",_=>"application/octet-stream",
    }
}

impl Assets {
    #[cfg(bookmanager_windows_bundle)]
    pub fn open()->Result<Self> {
        // Portable installs and updates replace just BookManager.exe.
        Self::load(std::io::Cursor::new(include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
            "/dist/bookmanager-web-client.zip")).as_slice()))
    }

    #[cfg(not(bookmanager_windows_bundle))]
    pub fn open()->Result<Self> {
        let file=candidates(&std::env::current_exe()?).into_iter()
            .find(|p|p.symlink_metadata().is_ok_and(|m|m.is_file() && m.len()<=96<<20))
            .context("웹 클라이언트를 찾을 수 없습니다. npm run web:build 후 다시 시작하세요.")?;
        Self::load(File::open(file)?)
    }

    fn load(file:Source)->Result<Self> {
        let archive=ZipArchive::new(file)?;
        ensure!(archive.len()<4096);
        for name in ["library.html","index.html","assets/web-library.css","assets/web-library.js","licenses.txt"] {
            ensure!(archive.index_for_name(name).is_some(),"웹 클라이언트가 올바르지 않습니다.");
        }
        Ok(Self(Mutex::new(archive)))
    }

    pub fn get(&self,route:&str)->Option<Reply> {
        let decoded=percent_encoding::percent_decode_str(route).decode_utf8().ok()?;
        let name=match decoded.as_ref() {
            "/"|"/index.html"=>"library.html",
            "/favicon.ico"=>"favicon.ico",
            "/viewer"|"/viewer/"|"/viewer/index.html"=>"index.html",
            "/licenses.txt"=>"licenses.txt",
            route if route.starts_with("/assets/") && !route.contains(['\\','%']) &&
                route[1..].split('/').all(|s|!s.is_empty() && !s.starts_with('.'))=>&route[1..],
            _=>return None,
        };
        let mut data=Vec::new();
        {
            let mut client=self.0.lock().ok()?;
            let f=client.by_name(name).ok()?;
            let size=f.size();
            if !f.is_file() || f.is_symlink() || size>32<<20 {return None;}
            f.take(size+1).read_to_end(&mut data).ok()?;
            if data.len() as u64!=size {return None;}
        }
        let mut res=reply(200,mime(name),data);
        if name.ends_with(".html") {
            set(&mut res,"content-security-policy",concat!("default-src 'self'; script-src 'self'; ",
                "style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' data: blob:; ",
                "font-src 'self' data: blob:; worker-src 'self' blob:; frame-src 'self' data: blob:; ",
                "object-src 'none'; base-uri 'none'; connect-src 'self' data: blob:; frame-ancestors 'none'"));
        }else{set(&mut res,"cache-control","private, max-age=3600");}
        Some(res)
    }
}
