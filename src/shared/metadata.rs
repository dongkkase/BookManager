//! Save one publication at a time. Each commit compares both the input file
//! and its catalogue row. A failed catalogue update restores that file only.
use super::*;
use crate::{
    import::Identity,
    publication::{extension,info::Fields,metadata::{self,Media,Key,get},replace::{Replacement,check}},
    work::Progress as Job,
};
use serde_json::json;
mod text;
pub(crate) use text::{text_digest,hex_digest};
mod cover;
pub(crate) mod artwork;
pub(crate) mod tags;
use crate::publication::artwork::Change;
mod record;

impl Shared {
    pub(crate) fn install_optimized(&self,path:&Path,target:&Path,file:&mut Replacement,p:&Job)->Result<Identity> {
        self.install_book(path,target,file,p,|_,_|Ok(()))
    }

    pub(crate) fn install_cleaned(&self,path:&Path,file:&mut Replacement,p:&Job,previous:&str,current:&str)->Result<Identity> {
        let target=path.canonicalize()?;
        self.install_book(path,&target,file,p,|tx,after|text::reconnect(tx,path,after,previous,current))
    }

    fn install_book(&self,path:&Path,target:&Path,file:&mut Replacement,p:&Job,
        update:impl FnOnce(&Transaction,&Identity)->Result<()>)->Result<Identity> {
        let result=self.write(|tx|{
            ensure!(path.canonicalize()?==target && !p.stopped(),"작업이 중단되었거나 원본 경로가 달라졌습니다.");
            let after=file.install()?;
            let mut seen=std::collections::HashSet::new();
            for location in [path,target] {
                let Some(key)=file_key(tx,location)? else {continue;};
                if !seen.insert(key.clone()) {continue;}
                ensure!(tx.execute("UPDATE files SET size=?1,mtime=?2 WHERE path=?3",
                    params![after.size,after.modified_time(),key])?==1,"서재의 파일 정보가 달라졌습니다.");
                if paths::has(tx,"dup_target_index","full_path")? {
                    tx.execute("UPDATE dup_target_index SET size=?1,mtime=?2 WHERE full_path IN (?3,?4,?5)",
                        params![after.size,after.modified_time()*1000.,key,key.nfc().collect::<String>(),key.nfd().collect::<String>()])?;
                }
                mark_metadata(tx,&key)?;
            }
            update(tx,&after)?;
            check(target,&after)?;
            Ok(after)
        });
        if result.is_err() {file.restore()?;}
        result
    }
}

pub(crate) fn catalog(db:&Connection,path:&Path,media:Media)->Result<Fields> {
    let mut fields=Fields::new();
    let row=record::row(db,path)?;
    record::fill(media,&row,false,&mut fields);
    if let Some(v)=["cover_override_path","thumb_path"].iter().filter_map(|k|row[k].as_str()).find(|t|!t.is_empty()) {
        fields.insert("_thumbnail",v.to_string());
    }
    Ok(fields)
}

#[derive(Clone,Debug,Default,PartialEq)]
struct State {
    row:Value,
    text:Option<text::Record>,
    linked:Option<String>,
}

impl State {
    fn fill_text(&self,hash:Option<&String>,stamp:&Identity,fields:&mut Fields){
        let media=Media::Text;
        let catalog=&self.row;
        if let Some(rec)=&self.text {
            record::fill(media,&rec.record,true,fields);
            for k in media.keys() {
                if let Some(v)=record::display(&rec.metadata[media.legacy(k)]) {fields.insert(k,v);}
            }
        } else if self.linked.as_ref().is_none_or(|id|Some(id)==hash)
            && catalog["size"].as_u64()==Some(stamp.size)
            && catalog["mtime"].as_f64().is_some_and(|s|(s-stamp.modified_time()).abs()<0.001) {
            record::fill(media,catalog,false,fields);
        }
    }

    fn read(db:&Connection,path:&Path,hash:Option<&str>)->Result<Self> {
        let row=record::row(db,path)?;
        let Some(hash)=hash else {return Ok(Self{row,..Default::default()});};
        let text=text::read(db,hash)?;
        let linked=text::link(db,path)?;
        Ok(Self{row,text,linked})
    }
}

#[derive(Clone,Default)]
pub(crate) struct Draft {
    pub media:Media,
    pub original:Fields,
    pub saved:Fields,
    pub bulk:Fields,
    pub embedded:Fields,
    pub cover:Option<PathBuf>,
    pub change:Change,
    pub cover_label:String,
    hash:Option<String>,
    state:State,
    loaded:bool,
}

impl Draft {
    pub fn load(db:Option<&Connection>,path:&Path,stamp:&Identity,embedded:Fields,
        inferred:Fields,p:&Job)->Result<Self> {
        let media=Media::of(path);
        let hash=(media==Media::Text).then(||text::digest(path,stamp,p)).transpose()?;
        let state=db.map(|db|State::read(db,path,hash.as_deref())).transpose()?.unwrap_or_default();
        let mut fields=inferred;
        let catalog=&state.row;
        let override_metadata=catalog["metadata_override"].as_i64()==Some(1);
        match media {
            Media::Text=>{
                state.fill_text(hash.as_ref(),stamp,&mut fields);
            }
            Media::Audio=>{
                fields.extend(embedded.clone());
                if override_metadata {record::fill(media,catalog,true,&mut fields);}
            }
            _=>{
                if media!=Media::Comic || embedded.is_empty() {record::fill(media,catalog,false,&mut fields);}
                fields.extend(embedded.clone());
            }
        }
        if let Some(score)=record::display(&catalog["rating_override"]).filter(|s|!s.is_empty()) {
            fields.insert("rating",score);
        }
        let cover=state.text.as_ref().map(|r|r.cover.as_str()).or_else(||catalog["cover_override_path"].as_str())
            .filter(|v|!v.is_empty()).map(PathBuf::from);
        check(path,stamp)?;
        Ok(Self{media,original:fields.clone(),saved:fields,bulk:Fields::new(),embedded,hash,state,cover,change:Change::Keep,cover_label:String::new(),loaded:db.is_some()})
    }

    // The editor also contains suggestions inferred from the filename.
    // Include only the verified file or catalog values in the operation log.
    pub(crate) fn recorded_fields(&self,stamp:&Identity)->Fields {
        let mut fields=Fields::new();
        if self.media==Media::Text {self.state.fill_text(self.hash.as_ref(),stamp,&mut fields);}
        else {
            fields.clone_from(&self.embedded);
            if self.media==Media::Audio && self.state.row["metadata_override"].as_i64()==Some(1) {
                record::fill(self.media,&self.state.row,true,&mut fields);
            }
        }
        if let Some(score)=record::display(&self.state.row["rating_override"]).filter(|s|!s.is_empty()) {
            fields.insert("rating",score);
        }
        fields
    }

    pub fn dirty(&self,fields:&Fields)->bool {
        self.change.changed() || self.media.keys().any(|k|get(&self.saved,k)!=get(fields,k))
    }

    pub fn allow_auto_cover(&self)->bool {
        self.media==Media::Text && self.cover.is_none() && !self.change.changed() && self.state.text.is_none()
            && self.state.row["has_metadata"].as_i64()!=Some(1) && self.state.row["metadata_override"].as_i64()!=Some(1)
    }

    pub fn text_hash(&self)->Option<&str> {self.hash.as_deref()}

    pub fn path_changed(&mut self) {self.loaded=false;}

    fn verify(&self,db:&Connection,path:&Path)->Result<()> {
        ensure!(self.loaded && self.state==State::read(db,path,self.hash.as_deref())?,
            "다른 창에서 도서 정보 또는 경로가 바뀌었습니다. 다시 불러오세요.");
        Ok(())
    }

    pub fn save(&mut self,link:&Shared,path:&Path,stamp:&Identity,fields:&mut Fields,(backup,root):(bool,&Path),p:&Job)->Result<Identity> {
        ensure!(!p.stopped(),"작업 중단");
        check(path,stamp)?;
        crate::files::engine::check_parent(path)?;
        ensure!(self.media==Media::of(path),"변경된 파일 형식을 다시 확인하세요.");
        if let Some(reason)=metadata::supported(path,stamp.size) {anyhow::bail!(reason);}
        self.verify(&link.read()?,path)?;
        let mut data=fields.clone();
        for value in data.values_mut() {*value=value.trim().to_string();}
        let cover=cover::Cover::prepare(link,self,path)?;
        let image=if let Change::Set(pic)=&self.change {Some(pic)} else {None};
        let mut embedded=self.embedded.clone();
        let mut adjustment=None;
        let mut stage=if self.media!=Media::Text {
            Some(Replacement::prepare(path,stamp,backup,|src,dest|{
                (embedded,adjustment)=metadata::write(src,dest,&data,&self.embedded,image)?;
                Ok(())
            })?)
        } else {None};
        if let Some(file) = &mut stage { file.metadata_backup()?; }
        let related=if let Some(hash)=&self.hash {
            ensure!(text::digest(path,stamp,p)?==*hash,"TXT 내용이 변경되었습니다.");
            text::related(&link.read()?,path,hash,p)?
        } else {vec![]};
        if self.media!=Media::Text {
            for k in self.media.keys().chain(["added","modified","pdf_metadata","publish_date"]) {
                if let Some(v)=embedded.get(k) {data.insert(k,v.clone());}
            }
        }
        let result=link.write_linked(adjustment.map(|_|root),|tx,local|{
            self.verify(tx,path)?;
            ensure!(!p.stopped(),"작업 중단");
            check(path,stamp)?;
            let next=if let Some(stage)=&mut stage {stage.install()?} else {stamp.clone()};
            let previous=&self.state.row;
            let rating_changed=get(&data,"rating")!=get(&self.saved,"rating");
            let mut row=record::build(self.media,&data,&next,path,rating_changed)?;
            cover.update(&mut row);
            if let Some(hash)=&self.hash {
                text::save(tx,self,hash,Some(&data),&mut row,&related,cover.path.as_deref())?;
            }
            record::store(tx,&row,previous)?;
            if let Some(mapping)=adjustment {positions::update(tx,local,path,positions::Pages::Epub(mapping))?;}
            check(path,&next)?;
            let state=State::read(tx,path,self.hash.as_deref())?;
            Ok((next,state))
        });
        let (stamp,state)=match result {
            Ok(saved)=>saved,
            Err(error)=>{
                if let Some(stage)=&mut stage {stage.restore()?;}
                return Err(error);
            }
        };
        if let Some(stage)=stage {stage.complete();}
        self.cover=cover.commit();
        self.change=Change::Keep;
        self.cover_label.clear();
        self.embedded=embedded;
        self.state=state;
        self.saved.clone_from(&data);
        *fields=data;
        Ok(stamp)
    }
}
