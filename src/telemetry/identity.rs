//! Native usage identifiers are private to the Rust profile. Shared settings
//! never contain one. An error-only session never allocates one.
use serde::{Deserialize,Serialize};
use std::{fs,io::{Read,Write},path::{Path,PathBuf}};
use uuid::Uuid;

#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    #[serde(rename="installationId")]
    id:String,
}

fn read(path:&Path)->Option<Uuid>{
    let metadata=path.symlink_metadata().ok()?;
    if !metadata.is_file() || metadata.len()>512{return None;}
    let mut bytes=Vec::new();
    fs::File::open(path).ok()?.take(513).read_to_end(&mut bytes).ok()?;
    let state:Stored=serde_json::from_slice(&bytes).ok()?;
    let id=Uuid::parse_str(&state.id).ok()?;
    (id.get_version_num()==4 && id.get_variant()==uuid::Variant::RFC4122).then_some(id)
}

fn save(path:&Path,id:Uuid)->Option<()>{
    let mut file=tempfile::NamedTempFile::new_in(path.parent()?).ok()?;
    serde_json::to_writer(&mut file,&Stored{id:id.to_string()}).ok()?;
    file.flush().ok()?;
    file.persist_noclobber(path).ok()?;
    Some(())
}

pub(super) struct Identity {
    path:PathBuf,
    applied:Option<(u64,bool)>,
    pub id:Option<Uuid>,
}

impl Identity {
    pub fn new(root:&Path)->Self{
        Self{path:root.join("telemetry-state.json"),applied:None,id:None}
    }

    pub fn sync(&mut self,epoch:u64,enabled:bool,reset:bool){
        if self.applied==Some((epoch,enabled)){return;}
        self.applied=Some((epoch,enabled));
        let mut stored=read(&self.path);
        if (reset || !enabled) && stored.take().is_some(){let _=fs::remove_file(&self.path);}
        self.id=enabled.then(||stored.unwrap_or_else(||{
            let id=Uuid::new_v4();
            let _=save(&self.path,id);
            id
        }));
    }
}
