//! Cover insertion respects viewer order. All non-page entries survive, and
//! the map below drives both ComicInfo and the reader's saved positions.
use super::*;
use crate::{publication::markup,work::{Progress,container::{self,Archive,Entry,Kind,Slot}}};
use std::collections::{HashMap,HashSet};
mod xml;
pub(crate) use xml::remap;

#[derive(Debug,PartialEq)]
pub struct Map {
    pub pages:Vec<usize>,
    pub total:usize,
}

struct Plan {
    order:Vec<Slot>,
    mapping:Map,
    cover:usize,
}

pub(crate) use leaf::comic::page_name;

pub(crate) fn numbered(index: usize, total: usize, suffix: &str) -> String {
    let width = 4.max(total.to_string().len());
    let dot = if suffix.is_empty() { "" } else { "." };
    format!("{index:0width$}{dot}{suffix}")
}

fn plan(entries:&[Entry],ext:&str,append:bool,renumber:bool)->Result<Plan> {
    let mut pages=Vec::new();
    let mut names=HashSet::new();
    let mut order=Vec::with_capacity(entries.len()+2);
    for (index,e) in entries.iter().enumerate() {
        if !e.directory && page_name(&e.name) {pages.push(index);}
        else {
            names.insert(container::check_name(&e.name)?);
            order.push(Slot{index,name:e.name.clone()});
        }
    }
    if pages.is_empty() {
        // Adding the first picture to a text archive would hide its text
        // in the reader. Only a bare comic metadata record is eligible.
        let mut visible = entries.iter().filter(|e| !e.directory && leaf::comic::visible(e.name.as_bytes()));
        ensure!(visible.next().is_some_and(|e| e.name.eq_ignore_ascii_case("ComicInfo.xml")) && visible.next().is_none(),
            "표지를 적용할 만화 이미지가 없습니다.");
        ensure!(append, "교체할 이미지가 없습니다. 표지를 앞에 추가하세요.");
    }
    let mut keys=pages.iter().map(|&i|(i,leaf::comic::order_key(&entries[i].name))).collect::<Vec<_>>();
    keys.sort_by(|a,b|leaf::comic::order(&a.1,&b.1));
    pages=keys.iter().map(|e|e.0).collect();
    let selected = if append { 0 } else { leaf::comic::cover_index(keys.iter().map(|v| v.1.as_str())) };
    let cover = if append { entries.len() } else { pages[selected] };
    let total=pages.len()+usize::from(append);
    let mut arranged=Vec::with_capacity(total);
    for (i,&index) in pages.iter().enumerate() {
        let old=&entries[index].name;
        let (stem,suffix)=old.rsplit_once('.').context("그림 확장자를 확인하세요.")?;
        let suffix=if index==cover {ext} else {suffix};
        let ordinal = if index == cover { 0 } else { i + usize::from(append || i < selected) };
        let name = if renumber {
            numbered(ordinal, total, suffix)
        } else if index == cover && selected > 0 {
            let start = stem.rfind(['/', '\\']).map_or(0, |i| i + 1);
            format!("{}!{}.{suffix}", &stem[..start], &stem[start..])
        } else { format!("{stem}.{suffix}") };
        ensure!(names.insert(container::check_name(&name)?),"변경할 이미지 이름이 다른 항목과 겹칩니다.");
        arranged.push((leaf::comic::order_key(&name),Slot{index,name}));
    }
    if append {
        let name=if renumber {numbered(0, total, ext)} else {
            (0..512).map(|i|format!("!{}0000-cover.{ext}"," ".repeat(i)))
                .find(|s|!names.contains(s) && keys.first().is_none_or(|first| leaf::comic::order(s,&first.1).is_lt()))
                .context("첫 쪽에 넣으려면 연속 번호를 켜세요.")?
        };
        ensure!(!names.contains(&name),"표지 파일의 이름이 다른 항목과 겹칩니다.");
        arranged.push((leaf::comic::order_key(&name),Slot{index:cover,name}));
    }
    arranged.sort_by(|a,b|leaf::comic::order(&a.0,&b.0));
    ensure!(arranged[0].1.index==cover,"앞표지가 첫 쪽이 되도록 연속 번호를 켜세요.");
    let index=arranged.iter().enumerate().map(|(i,v)|(v.1.index,i)).collect::<HashMap<_,_>>();
    let mapping=Map{pages:pages.into_iter().map(|id|index[&id]).collect(),total};
    order.extend(arranged.into_iter().map(|v|v.1));
    Ok(Plan{order,mapping,cover})
}

pub fn write(source:&Path,dest:&Path,cover:&Candidate,prepend:bool,renumber:bool,p:&Progress)->Result<Map> {
    let mut archive=Archive::open(source,p)?;
    let mut plan=plan(&archive.entries,extension(cover.format()),prepend,renumber)?;
    let data=cover.bytes()?;
    let name=markup::comic_name(archive.entries.iter().filter(|e|!e.directory).map(|e|e.name.as_str()))?;
    let (info,raw)=if let Some(name)=name {
        let i=archive.entries.iter().position(|e|e.name==name).context("기존 만화 정보 항목을 찾지 못했습니다.")?;
        (i,String::from_utf8(archive.read(i,8<<20)?).context("ComicInfo.xml이 UTF-8이 아닙니다.")?)
    } else {
        let index=archive.entries.len()+usize::from(prepend);
        plan.order.push(Slot{index,name:"ComicInfo.xml".into()});
        (index,markup::EMPTY_COMIC.to_owned())
    };
    let header=raw.trim_start_matches('\u{feff}').trim_start();
    if header.starts_with("<?xml") {
        let decl=header.split_once("?>").context("ComicInfo.xml의 선언을 확인하세요.")?.0.to_ascii_lowercase();
        ensure!(!decl.contains("encoding") || decl.contains("utf-8") || decl.contains("utf8"),"ComicInfo.xml이 UTF-8이 아닙니다.");
    }
    let updated=xml::update(&raw,&plan.mapping,data.len())?;
    let changes=HashMap::from([(info,updated),(plan.cover,data)]);
    let target=if Kind::detect(source)?==Kind::Seven {Kind::Seven} else {Kind::Zip};
    container::rewrite(source,dest,target,&plan.order,changes,p)?;
    Ok(plan.mapping)
}

#[cfg(test)]
mod tests;
