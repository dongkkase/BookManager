//! Compact EPUBs using their existing package, reading order and embedded resources.
mod font;
mod picture;
mod references;
mod inspect;
mod save;
pub(crate) use save::Outcome;
use crate::{import::{identity,Identity},work::Progress};
use super::{extension,packed::epub::{Archive,REPACK,Payload},replace::check};
use anyhow::{Context,Result,ensure,bail};
use sha2::{Digest,Sha256};
use std::{collections::{HashMap,HashSet,BTreeSet},path::{Path,PathBuf},fs::File,io::{Read,Write}};
use unicode_normalization::UnicodeNormalization;
mod policy;
pub(crate) use policy::*;

const TEXT:u64=16<<20;
const ASSET:u64=32<<20;

pub(crate) struct Resource {
    pub name:String,
    pub kind:Kind,
    pub media:String,
    pub size:u64,
    pub packed:u64,
    pub dimensions:Option<(u32,u32)>,
    pub reason:String,
    pub protection:&'static str,
    pub cover:bool,
    pub encrypted:bool,
    index:usize,
}

impl Resource {
    pub fn repackable(&self)->bool {
        self.name!="mimetype" && !self.encrypted && self.size<=REPACK && self.packed<=REPACK
    }
    pub fn removable(&self)->bool {
        !self.cover && !self.encrypted && self.protection.is_empty() &&
            matches!(self.kind,Kind::Image|Kind::Font|Kind::Audio) && !self.name.starts_with("META-INF/")
    }
}

pub(crate) struct Analysis {
    pub path:PathBuf,
    target:PathBuf,
    pub stamp:Identity,
    pub fixed:bool,
    pub resources:Vec<Resource>,
    pub warnings:Vec<String>,
    pub missing:Vec<String>,
    pub version:String,
    hash:[u8;32],
}

fn digest(path:&Path,p:&Progress)->Result<[u8;32]> {
    let mut file=File::open(path)?;
    let mut buf=vec![0;1<<20];
    let mut hash=Sha256::new();
    loop {
        ensure!(!p.stopped(),"작업을 중단했습니다.");
        let len=file.read(&mut buf)?;
        if len==0 {break;}
        hash.update(&buf[..len]);
    }
    Ok(hash.finalize().into())
}
