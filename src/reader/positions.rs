//! The shared catalog uses JavaScript character offsets. Native anchors stay
//! byte based, because the shaper and selection use UTF-8 byte ranges.
use super::*;
use leaf::Positions;

pub(super) fn portable(meta:&Meta,positions:&Positions,page:usize)->Option<Value> {
    let offset=*positions.utf16.get(page)?;
    // A text locator cannot select an empty page before the next one at
    // the same offset. Keep its native anchor and the shared page ratio.
    if positions.utf16.get(page+1)==Some(&offset) && (positions.paths.is_empty()
        || meta.locators.get(page+1)?.0==meta.locators.get(page)?.0) {
        return None;
    }
    let mut loc=json!({"sourceOffset":offset});
    if positions.paths.is_empty() {
        loc["kind"]=json!("text-offset");
    } else {
        let section=meta.locators.get(page)?.0;
        let name=positions.paths.get(section)?;
        if name.is_empty() || name.encode_utf16().count()>2048 || name.contains('\0') {return None;}
        // Keep the chapter start exact and never advance into another leaf.
        if offset>0 && let Some(&inside)=positions.interior.get(page)
            && let Some(point)=offset.checked_add(u32::from(inside))
            && (meta.locators.get(page+1).is_none_or(|next|next.0!=section)
                || positions.utf16.get(page+1).is_some_and(|&next|point<next)) {
            loc["sourceOffset"]=json!(point);
        }
        loc["kind"]=json!("epub-text");
        loc["sectionHref"]=json!(name);
    }
    Some(loc)
}

fn entry(positions:&Positions,target:&str)->Option<usize> {
    if target.is_empty() || target.len()>8192 {return None;}
    positions.paths.iter().position(|p|p==target).or_else(||{
        let name=target.nfc().collect::<String>();
        positions.paths.iter().position(|p|p.nfc().eq(name.chars()))
    })
}

pub(super) fn pages(meta:&Meta,part:usize)->std::ops::Range<usize> {
    let start=meta.locators.partition_point(|loc|loc.0<part);
    let end=meta.locators.partition_point(|loc|loc.0<=part);
    start..end
}

pub(super) fn section(meta:&Meta,positions:&Positions,name:Option<&str>,index:Option<usize>)->Option<usize> {
    // The archived reader prefers a matching spine path over the old index.
    // A cover inserted by the native reader shifts numerical indices only.
    name.and_then(|k|entry(positions,k)).filter(|&id|!pages(meta,id).is_empty())
        .or_else(||index.filter(|&id|id<1_000_000).map(|id|id+usize::from(meta.added_cover)))
}

pub(super) fn resolve(meta:&Meta,positions:&Positions,v:&Value)->Option<usize> {
    let offset=usize::try_from(v["sourceOffset"].as_u64()?).ok()?;
    if meta.sizes.len()!=positions.utf16.len() || meta.sizes.is_empty() {return None;}
    let kind=v["kind"].as_str()?;
    let range=if kind=="epub-text" {
        pages(meta,entry(positions,v["sectionHref"].as_str()?)?)
    } else if kind=="text-offset" && positions.paths.is_empty() {
        0..meta.sizes.len()
    } else {return None;};
    let values=positions.utf16.get(range.clone()).filter(|v|!v.is_empty())?;
    // The archived resolver consumes empty pages at an exact boundary
    // and clamps an offset at the end of the chapter to its final page.
    let past=values.partition_point(|&v|(v as usize)<=offset);
    Some(range.start+past.saturating_sub(1))
}

pub(super) fn ratio(v:&Value)->Option<f64> {
    v["locator"]["normalizedPosition"].as_f64().filter(|f|f.is_finite()).map(|v|v.clamp(0.,1.))
}

pub(super) fn has_page(state:&Value)->bool {
    state["pageCount"].as_u64().is_some_and(|c|c>0)
        && state["pageIndex"].as_u64().is_some() && state["completed"]!=true
}

pub(super) fn scroll(state:&Value,reflowable:bool)->Option<f64> {
    let percent=state["scrollPercent"].as_f64().map(|p|(p/100.).clamp(0.,1.));
    if state["legacyPosition"]==true {
        return percent.or_else(||if reflowable {ratio(state)} else {None});
    }
    ratio(state).or(percent)
}

// Preserve only navigation data. Local Storage can also contain book text,
// file paths, URLs, and arbitrary preferences from unrelated app features.
pub(super) fn archive(value:&Value)->Option<Value> {
    let updated=value["updatedAt"].as_i64().or_else(||{
        chrono::DateTime::parse_from_rfc3339(value["updatedAt"].as_str()?).ok().map(|v|v.timestamp_millis())
    })?;
    if updated<=0 || updated>chrono::Utc::now().timestamp_millis()+300_000 {return None;}
    let count=value["pageCount"].as_u64().unwrap_or(0).min(10_000_000);
    let page=value["pageIndex"].as_u64()?.min(10_000_000);
    let mut j=json!({"legacyPosition":true,"pageIndex":page,"pageCount":count,"updatedAt":updated});
    if let Some(percent)=value["scrollPercent"].as_f64() {j["scrollPercent"]=json!(percent.clamp(0.,100.));}
    let p=&value["epubPosition"];
    if p.is_object() {
        let name=p["entryName"].as_str().filter(|v|v.len()<=8192);
        let quote=p["textQuote"].as_str().map(|s|s.chars().take(200).collect::<String>());
        j["epubPosition"]=json!({"entryName":name,"chapterIndex":p["chapterIndex"].as_u64(),
            "chapterProgress":p["chapterProgress"].as_f64(),"textQuote":quote});
    }
    let comic=&value["comicScrollPosition"];
    if let Some(f)=comic["offsetRatio"].as_f64() {
        j["nativeScrollFraction"]=json!(f.clamp(0.,1.));
        j["pageIndex"]=json!(comic["pageIndex"].as_u64().unwrap_or(page).min(10_000_000));
    }
    if count>1 {
        j["locator"]=json!({"kind":"normalized","normalizedPosition":(page as f64/(count-1) as f64).clamp(0.,1.)});
    }
    Some(j)
}

pub(super) fn merge(state:&mut Value,old:Value,allow_missing:bool) {
    let Some(local)=old["updatedAt"].as_i64() else {return;};
    if state.is_null() && !allow_missing {return;}
    let latest=state["updatedAt"].as_i64().unwrap_or_default();
    if local>latest {
        *state=old;
    } else if state["nativeAnchor"].is_null() && state["locator"]["kind"]=="normalized"
        && latest-local<=2500 && state["pageCount"]==old["pageCount"] && state["pageIndex"]==old["pageIndex"] {
        // The local quote is captured just before the catalog write.
        state["epubPosition"]=old["epubPosition"].clone();
        state["nativeScrollFraction"]=old["nativeScrollFraction"].clone();
    }
}

pub(super) fn chapter(meta:&Meta,positions:&Positions,position:&Value)->Option<usize> {
    let index=position["chapterIndex"].as_u64().and_then(|v|usize::try_from(v).ok());
    let part=section(meta,positions,position["entryName"].as_str(),index)?;
    let range=pages(meta,part);
    if range.is_empty() {return None;}
    let percent=position["chapterProgress"].as_f64().unwrap_or(0.).clamp(0.,1.);
    Some(range.start+(percent*(range.len()-1) as f64).round() as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages(locators:&[(usize,usize)])->Meta {
        Meta{sizes:vec![Size{w:320.,h:480.};locators.len()].into(),locators:locators.into(),added_cover:false,toc:Arc::from([])}
    }

    #[test]
    fn a_reset_or_a_newer_remote_position_wins_over_local_storage() {
        let old=archive(&json!({"updatedAt":1234,"pageIndex":1,"pageCount":5,
            "epubPosition":{"chapterIndex":1,"textQuote":"새벽"}})).unwrap();
        let mut state=Value::Null;
        merge(&mut state,old.clone(),false);
        assert_eq!(state,Value::Null);
        merge(&mut state,old.clone(),true);
        assert_eq!(ratio(&state),Some(0.25));
        assert!(has_page(&state));
        assert!(scroll(&state,false).is_none());
        state["scrollPercent"]=json!(41.);
        assert_eq!(scroll(&state,true),Some(0.41));
        let mut remote=json!({"updatedAt":5999,"pageIndex":3});
        merge(&mut remote,old.clone(),true);
        assert_eq!(remote["pageIndex"],3);
        let mut concurrent=json!({"updatedAt":1240,"pageIndex":1,"pageCount":5,"locator":{"kind":"normalized"}});
        merge(&mut concurrent,old,true);
        assert_eq!(concurrent["epubPosition"]["textQuote"],"새벽");
    }

    #[test]
    fn shared_offsets_skip_empty_pages_but_do_not_cross_chapters() {
        let meta=pages(&[(0,0),(0,1),(0,2),(0,3),(1,0),(1,1),(2,0)]);
        let pos=Positions{paths:vec!["a".into(),"b".into(),"c".into()],utf16:vec![0,3,3,3,0,0,0],..Default::default()};
        for page in [0,3,5,6] {
            let state=portable(&meta,&pos,page).unwrap();
            assert_eq!(resolve(&meta,&pos,&state),Some(page));
        }
        for page in [1,2,4] {assert!(portable(&meta,&pos,page).is_none());}
        let locator=json!({"kind":"epub-text","sectionHref":"a","sourceOffset":2});
        assert_eq!(resolve(&meta,&pos,&locator),Some(0));
        let text=Positions{paths:vec![],utf16:vec![0,3,3,3,4,4,5],..Default::default()};
        let locator=json!({"kind":"text-offset","sourceOffset":3});
        assert_eq!(resolve(&meta,&text,&locator),Some(3));
        assert!(portable(&meta,&text,2).is_none());
    }

    #[test]
    fn an_interior_epub_location_is_only_used_inside_its_own_leaf() {
        let meta=pages(&[(0,0),(0,20),(0,23),(0,25),(1,0)]);
        let mut pos=Positions{paths:vec!["a".into(),"b".into()],utf16:vec![0,10,10,13,0],
            interior:vec![2,2,1,4,4]};
        assert_eq!(portable(&meta,&pos,0).unwrap()["sourceOffset"],0);
        assert!(portable(&meta,&pos,1).is_none());
        for (page,offset) in [(2,11),(3,17),(4,0)] {
            let state=portable(&meta,&pos,page).unwrap();
            assert_eq!(state["sourceOffset"],offset);
            assert_eq!(resolve(&meta,&pos,&state),Some(page));
        }
        pos.interior[2]=3;
        assert_eq!(portable(&meta,&pos,2).unwrap()["sourceOffset"],10);
        pos.interior.clear();
        assert_eq!(portable(&meta,&pos,3).unwrap()["sourceOffset"],13);
    }

    #[test]
    fn another_layout_can_restore_the_same_chapter_at_a_utf16_boundary() {
        let meta=pages(&[(0,0),(1,0),(1,3),(1,8),(2,0)]);
        let pos=Positions{paths:vec!["a".into(),"OPS/장.xhtml".into(),"b".into()],utf16:vec![0,0,1,4,0],..Default::default()};
        let mut state=portable(&meta,&pos,3).unwrap();
        assert_eq!(state["sourceOffset"],4);
        assert_eq!(state["kind"],"epub-text");
        state["sectionHref"]=json!("OPS/장.xhtml".nfd().collect::<String>());
        assert_eq!(resolve(&meta,&pos,&state),Some(3));
        state["sourceOffset"]=json!(3);
        assert_eq!(resolve(&meta,&pos,&state),Some(2));
        state["sourceOffset"]=json!(999);
        assert_eq!(resolve(&meta,&pos,&state),Some(3));
        state["sectionHref"]=json!("missing.xhtml");
        assert_eq!(resolve(&meta,&pos,&state),None);
        let text=Positions{paths:vec![],utf16:vec![0,1,4,5,10],..Default::default()};
        assert_eq!(resolve(&meta,&text,&state),None);
        let state=portable(&meta,&text,2).unwrap();
        assert_eq!(state["kind"],"text-offset");
        assert_eq!(resolve(&meta,&text,&state),Some(2));
    }
}
