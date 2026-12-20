use super::*;
use crate::sharing::{Options,scope::Scope};

impl Shared {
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
    pub(crate) fn shared_cover(&self,requested:&Path)->Result<fs::File> {
        self.verify_paths()?;
        let folder=self.0.source.join("thumbnails");
        let path=folder.join(requested);
        let images=Scope::new(&serde_json::json!({"libraries":[folder]}),&[]);
        Ok(images.open(&path)?.1)
    }
}
