use super::*;
use crate::providers::{Access,Policy,Changes};

impl Shared {
    pub fn same_catalog(&self,other:&Self)->bool {Arc::ptr_eq(&self.0,&other.0)}

    pub fn provider_policy(&self)->Result<Policy> {
        Ok(Policy::read(&self.settings()?.value))
    }

    // Release the shared config lock before any catalogue or image request.
    pub fn provider_access(&self)->Result<Access> {
        let mut access=Access::read(&self.settings()?.value);
        access.scope=self.profile_scope();
        Ok(access)
    }

    pub fn save_providers(&self,old:&Policy,new:&Policy,edits:Changes)->Result<Policy> {
        let mut settings=self.settings()?;
        let result=new.merge(old,edits,&mut settings.value)?;
        settings.commit(||Ok(result))
    }
}
