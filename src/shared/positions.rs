//! The physical spine and a viewer's virtual cover are separate. Page
//! estimates follow the old viewer, while locations retain the same section
//! and byte even when the user reflows the book after the edit.
use super::*;
use crate::publication::artwork::Adjustment;
use serde_json::json;

fn anchor(value:&mut Value,virtual_cover:bool,change:Adjustment) {
    let Some(pair)=value.as_array_mut().filter(|v|v.len()==2) else {return;};
    let Some(mut part)=pair[0].as_u64() else {return;};
    if virtual_cover {
        if part==0 {pair[1]=json!(0);return;}
        part-=1;
    }
    let next=match change.previous_section.map(|v|v as u64) {
        Some(i) if i==part=>0,
        Some(i) if i<part=>part,
        _=>part.saturating_add(1),
    };
    pair[0]=json!(next);
}

fn previous(state:&Value)->bool {
    state["nativeAddedCover"].as_bool().unwrap_or(false)
}

fn bump(value:&mut Value,delta:u64) {
    if let Some(n)=value.as_u64() {*value=json!(n.saturating_add(delta));}
}

fn locator(v:&mut Value,total:u64,change:Adjustment) {
    if !v.is_object() {return;}
    let added=previous(v);
    if let Some(loc)=v.get_mut("nativeAnchor") {anchor(loc,added,change);}
    if added {v["nativeAddedCover"]=json!(false);}
    let delta=change.page_offset.unwrap_or_default() as u64;
    if delta==0 {return;}
    for k in ["pageIndex","pageCount","coverEditPageIndex"] {
        if let Some(n)=v.get_mut(k) {bump(n,delta);}
    }
    if total>1 && let Some(pos)=v["normalizedPosition"].as_f64() {
        v["normalizedPosition"]=json!((pos.clamp(0.,1.)*(total-1) as f64+delta as f64)/((total-1)+delta) as f64);
    }
}

#[derive(Clone,Copy)]
pub(super) enum Pages<'a> {
    Epub(Adjustment),
    Comic(&'a crate::publication::artwork::comic::Map),
}

impl Pages<'_> {
    fn page(self,old:u64)->u64 {
        match self {
            Self::Epub(v)=>old.saturating_add(v.page_offset.unwrap_or_default() as u64),
            Self::Comic(v)=>v.pages.get(old as usize).or_else(||v.pages.last()).copied().unwrap_or(0) as u64,
        }
    }

    fn total(self,old:u64)->u64 {
        match self {
            Self::Epub(_)=>self.page(old),
            Self::Comic(v)=>v.total as u64,
        }
    }

    fn percent(self,old:f64,page:u64,total:u64)->f64 {
        if old>=100. {return old;}
        match self {
            Self::Epub(v)=>{
                let delta=v.page_offset.unwrap_or_default() as u64;
                if total<=1 || delta==0 {old}
                else {(old*(total-1) as f64+100.*delta as f64)/(total-1+delta) as f64}
            }
            Self::Comic(v)=>100.*self.page(page) as f64/v.total.saturating_sub(1).max(1) as f64,
        }
    }

    fn shift(self,v:&mut Value,total:u64) {
        if let Self::Epub(change)=self {return locator(v,total,change);}
        if !v.is_object() {return;}
        if let Some(index)=v["pageIndex"].as_u64() && let Some(old)=v["scrollPercent"].as_f64() {
            v["scrollPercent"]=json!(self.percent(old,index,total));
        }
        for k in ["pageIndex","coverEditPageIndex"] {
            if let Some(n)=v[k].as_u64() {v[k]=json!(self.page(n));}
        }
        if v.get("pageCount").is_some() {v["pageCount"]=json!(self.total(total));}
        if let Some(child)=v.get_mut("comicScrollPosition") && let Some(n)=child["pageIndex"].as_u64() {
            child["pageIndex"]=json!(self.page(n));
        }
    }
}

fn notes(db:&Connection,path:&Path,change:Pages<'_>)->Result<()> {
    let book=path.to_string_lossy().nfd().collect::<String>();
    let mut added=false;
    for key in ["state","bookmarks","highlights"] {
        let raw:Option<String>=db.query_row("SELECT json FROM reader.storage WHERE book=?1 AND field=?2",
            [&book,key],|r|r.get(0)).optional()?;
        let Some(raw)=raw else {continue;};
        let mut v:Value=serde_json::from_str(&raw).context("기존 독서 기록을 해석하지 못했습니다.")?;
        if key=="state" {
            added=previous(&v);
            let total=v["pageCount"].as_u64().unwrap_or(0);
            change.shift(&mut v,total);
            for k in ["locator","readiveLocator"] {
                if let Some(item)=v.get_mut(k) {change.shift(item,total);}
            }
        } else {
            let items=v.as_array_mut().context("저장된 주석을 확인하세요.")?;
            for item in items {
                if let Pages::Epub(v)=change && let Some(loc)=item.get_mut("loc") {anchor(loc,added,v);}
                if let Some(n)=item["pageIndex"].as_u64() {
                    let next=change.page(n);
                    item["pageIndex"]=json!(next);
                    if matches!(change,Pages::Comic(_)) && let Some(text)=item["label"].as_str()
                        && let Some(suffix)=text.strip_prefix(&format!("{}p",n.saturating_add(1))) && suffix.trim_start().starts_with('-') {
                        item["label"]=json!(format!("{}p{suffix}",next+1));
                    }
                }
            }
        }
        let next=v.to_string();
        if raw!=next {
            db.execute("UPDATE reader.storage SET json=?1 WHERE book=?2 AND field=?3",params![next,book,key])?;
        }
    }
    Ok(())
}

pub(super) fn update(db:&Connection,local:bool,path:&Path,change:Pages<'_>)->Result<()> {
    if local {notes(db,path,change)?;}
    let Some(file)=progress::state_path(db,path)? else {return Ok(());};
    let row=db.query_row("SELECT page_index,page_count,locator_json,scroll_percent FROM reading_states
        WHERE file_path=?1 AND deleted_at='' AND status<>'unread'",[&file],
        |r|Ok((r.get::<_,u64>(0)?,r.get::<_,u64>(1)?,r.get::<_,String>(2)?,r.get::<_,f64>(3)?))).optional()?;
    let Some((index,total,raw,percent))=row else {return Ok(());};
    let mut v:Value=serde_json::from_str(&raw).context("기존 쪽 위치를 해석하지 못했습니다.")?;
    let old=v.clone();
    change.shift(&mut v,total);
    if old==v && change.page(index)==index && change.total(total)==total {return Ok(());}
    let ratio=change.percent(percent,index,total);
    db.execute("UPDATE reading_states SET page_index=?1,page_count=?2,locator_json=?3,scroll_percent=?4,
        updated_at=?5,revision=revision+1 WHERE file_path=?6",
        params![change.page(index),change.total(total),v.to_string(),ratio,now(),file])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_physical_and_reordered_chapters_preserve_the_text_anchor() {
        let mut old=json!({"nativeAddedCover":true,"nativeAnchor":[2,77],"normalizedPosition":0.42});
        locator(&mut old,60,Adjustment{page_offset:Some(0),previous_section:None});
        assert_eq!(old,json!({"nativeAddedCover":false,"nativeAnchor":[2,77],"normalizedPosition":0.42}));
        locator(&mut old,51,Adjustment{page_offset:Some(1),previous_section:None});
        assert_eq!(old["nativeAnchor"],json!([3,77]));
        assert_eq!(old["normalizedPosition"],json!(22./51.));
        for (i,expected) in [1,2,0,3].into_iter().enumerate() {
            let mut loc=json!([i,12]);
            anchor(&mut loc,false,Adjustment{page_offset:None,previous_section:Some(2)});
            assert_eq!(loc,json!([expected,12]));
        }
    }
}
