use super::*;
use crate::sharing::{Options,scope::Scope,direct::OverviewSettings};

impl Shared {
    pub(crate) fn readive_home(&self)->Result<PathBuf> {
        self.verify_paths()?;
        let root=if cfg!(test) || std::env::var_os("BM_NATIVE_PROFILE").is_some() ||
            std::env::var_os("BM_LEGACY_DATA").is_some() {
            self.0.source.clone()
        } else {profile::legacy_user_data().context("기존 앱 데이터 폴더를 확인하세요.")?};
        Ok(root.join("readive-link"))
    }

    pub(crate) fn transfer_scope(&self,roots:&[PathBuf])->Result<Scope> {
        self.verify_paths()?;
        let mut private=vec![self.0.source.clone(),profile::root()];
        private.extend(profile::legacy_user_data());
        private.extend(profile::previous());
        Ok(Scope::new(&serde_json::json!({"libraries":roots}),&private))
    }

    pub(crate) fn readive_text_info(&self,hash:&str)->Result<Option<(Value,PathBuf)>> {
        let db=self.read()?;
        if !paths::has(&db,"text_metadata","content_hash")? {return Ok(None);}
        let Some((raw,cover))=db.query_row("SELECT metadata_json,coalesce(cover_path,'') FROM text_metadata WHERE content_hash=?1",
            [hash],|row|Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?))).optional()? else{return Ok(None);};
        ensure!(raw.len()<=256*1024,"텍스트 책 정보가 너무 큽니다.");
        let value:Value=serde_json::from_str(&raw)?;
        ensure!(value.is_object(),"텍스트 책 정보를 확인하세요.");
        let path=PathBuf::from(cover);
        let cover=if path.as_os_str().is_empty() || !path.try_exists()? {PathBuf::new()}else{
            ensure!(path.parent()==Some(self.0.source.join("text-thumbnails").as_path()),"텍스트 표지 경로를 확인하세요.");
            path
        };
        Ok(Some((value,cover)))
    }

    pub(crate) fn readive_folders(&self)->Result<(Scope,Vec<PathBuf>)> {
        let configured={
            let settings=self.settings()?;
            let v=&settings.value;
            if v["library_entries"].is_array(){v["library_entries"].clone()}else{v["libraries"].clone()}
        };
        let entries=configured.as_array().map_or(&[][..],Vec::as_slice);
        ensure!(entries.len()<=500,"라이브러리 폴더가 너무 많습니다.");
        let paths=entries.iter().filter_map(|v|v.as_str().or_else(||v["path"].as_str()))
            .map(PathBuf::from).filter(|p|p.is_absolute()).collect();
        let mut private=vec![self.0.source.clone(),profile::root()];
        private.extend(profile::legacy_user_data());
        private.extend(profile::previous());
        Ok((Scope::new(&serde_json::json!({"libraries":configured}),&private),paths))
    }

    pub(crate) fn readive_options(&self)->Result<OverviewSettings> {
        Ok(OverviewSettings::read(&self.settings()?.value))
    }

    pub(crate) fn save_readive(&self,old:&OverviewSettings,address:std::net::Ipv4Addr,port:u16)->Result<()> {
        let latest=self.readive_options()?;
        let new=OverviewSettings{address:address.to_string(),port};
        if latest==new {return Ok(());}
        self.patch(|v|{
            let saved=OverviewSettings::read(v);
            ensure!(saved==*old || saved==new,"다른 앱에서 Readive 설정을 바꿨습니다. 다시 확인하세요.");
            v["readive_address"]=Value::from(new.address);
            v["readive_port"]=Value::from(port);
            Ok(())
        })
    }

    pub(crate) fn sharing_options(&self)->Result<Options> {
        Ok(Options::read(&self.settings()?.value))
    }

    pub(crate) fn save_sharing(&self,old:&Options,next:&Options)->Result<Options> {
        let mut settings=self.settings()?;
        let result=next.merge(old,&mut settings.value)?;
        settings.commit(||Ok(result))
    }

    pub(crate) fn sharing_version(&self)->Result<import::Identity> {
        identity(&self.0.source.join("config.json"))?.context("공유 설정이 없습니다.")
    }

    pub(crate) fn sharing_scope(&self)->Result<(Scope,Options,import::Identity)> {
        let (mut settings,version)={
            let before=self.sharing_version()?;
            let settings=self.settings()?;
            ensure!(self.sharing_version()?==before,"공유 설정이 변경되었습니다.");
            (settings.value.clone(),before)
        };
        let options=Options::read(&settings);
        settings.as_object_mut().context("서재 설정이 올바르지 않습니다.")?
            .retain(|key,_|matches!(key.as_str(),"libraries"|"dup_check_folders"|"library_entries"));
        let mut private=vec![self.0.source.clone(),profile::root()];
        private.extend(profile::legacy_user_data());
        private.extend(profile::previous());
        let scope=Scope::new(&settings,&private);
        Ok((scope,options,version))
    }
}

impl Shared {
    pub(crate) fn readive_thumbnail(&self,requested:&Path)->Result<(PathBuf,fs::File)> {
        self.verify_paths()?;
        let name=requested.parent().and_then(Path::file_name).and_then(|s|s.to_str());
        ensure!(matches!(name,Some("thumbnails"|"text-thumbnails")));
        let folder=self.0.source.join(name.unwrap_or_default());
        let path=folder.join(requested.file_name().context("표지를 확인하세요.")?);
        let images=Scope::new(&serde_json::json!({"libraries":[folder]}),&[]);
        images.open(&path)
    }

    pub(crate) fn shared_cover(&self,requested:&Path)->Result<fs::File> {
        self.verify_paths()?;
        let folder=self.0.source.join("thumbnails");
        let path=folder.join(requested);
        let images=Scope::new(&serde_json::json!({"libraries":[folder]}),&[]);
        Ok(images.open(&path)?.1)
    }
}
