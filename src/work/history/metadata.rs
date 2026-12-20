use super::*;
use crate::{
    import::Identity,
    publication::{artwork::Change,info::Fields,metadata::{Media,get}},
    shared::metadata::Draft,
};

pub(super) struct Changes {
    media:Media,
    before:Fields,
    after:Option<Fields>,
    cover:Option<&'static str>,
}

impl Record {
    pub fn metadata(path:&Path,options:&Options,draft:&Draft,stamp:&Identity,p:&Progress)->Self {
        let opts=Options{strip:false,optimize:false,webp:false,compression:"auto".into(),..options.clone()};
        let mut log=Self::start("메타데이터 저장",path,vec![path.to_owned()],&opts,p,&Default::default());
        let cover=match draft.change {
            Change::Keep=>None,
            Change::Remove=>Some("제거"),
            Change::Set(_)=>Some("교체"),
        };
        log.fields=Some(Changes{media:draft.media,before:draft.recorded_fields(stamp),after:None,cover});
        log
    }

    pub fn after_metadata(&mut self,draft:&Draft,stamp:&Identity){
        if let Some(change)=&mut self.fields {change.after=Some(draft.recorded_fields(stamp));}
    }
}

fn multiline(text:&str)->bool {
    text.contains(['\n','\r','\u{2028}','\u{2029}']) || text.encode_utf16().take(101).count()>100
}

impl Changes {
    pub(super) fn write(&self,out:&mut String,detail:bool) {
        let Some(after)=self.after.as_ref() else {return;};
        for key in self.media.keys(){
            let old=get(&self.before,key);
            let new=get(after,key);
            if old==new {continue;}
            let name=self.media.label(key);
            if detail {
                let quoted=|v:&str|clean(&serde_json::to_string(v).unwrap_or_default());
                let _=writeln!(out,"- {name} ({key}): {} → {}",quoted(old),quoted(new));
            }else if multiline(old) || multiline(new) {
                let _=writeln!(out,"- {name}: 내용 변경");
            }else{
                let shown=|v:&str|if v.is_empty() {"(없음)".into()}else{clean(v)};
                let _=writeln!(out,"- {name}: {} → {}",shown(old),shown(new));
            }
        }
        if let Some(cover)=self.cover {
            let _=writeln!(out,"- 표지: {}",if detail {cover}else{"변경"});
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_committed_fields_are_disclosed_at_the_selected_detail_level(){
        let mut change=Changes{media:Media::Text,before:Fields::from([("title","옛 제목".into()),("writer","그대로".into())]),
            after:None,cover:Some("교체")};
        let mut log=String::new();
        change.write(&mut log,true);
        assert!(log.is_empty());
        let mut fields=change.before.clone();
        fields.insert("title","새 제목".into());
        fields.insert("summary","긴 글\n[별도 기록]".into());
        fields.insert("api_key","secret".into());
        change.after=Some(fields);
        change.write(&mut log,false);
        assert!(log.contains("옛 제목 → 새 제목") && log.contains("내용 변경") && log.contains("표지: 변경"));
        assert!(!log.contains("그대로") && !log.contains("긴 글") && !log.contains("secret"));
        log.clear();
        change.write(&mut log,true);
        assert!(log.contains("긴 글\\n[별도 기록]") && log.contains("표지: 교체"));
        assert!(!log.contains("\n[") && !log.contains("secret"));
        assert!(!multiline(&"가".repeat(100)) && multiline(&"가".repeat(101)));
    }
}
