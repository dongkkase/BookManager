//! Map author pronunciation instructions onto the exact UTF-8 bytes of each
//! reflowed page. Searching, marking and copying still use the original text.
use scraper::ElementRef;
use std::{ops::Range,sync::Arc};

#[derive(Clone,Debug,PartialEq,Eq)]
pub enum Reading {
    Read,
    Skip,
    Replace{key:Arc<str>,text:Arc<str>},
}

#[derive(Clone,Debug)]
pub struct Passage {
    pub range:Range<usize>,
    pub reading:Reading,
}

#[derive(Default,Clone)]
pub(super) struct Voice {
    direct:Option<Reading>,
    mapped:Option<(Arc<[Passage]>,usize)>,
}

fn instruction(section:usize,element:ElementRef<'_>,mode:&str,id:&str,text:&str,n:usize)->Option<Reading> {
    match mode {
        "read"=>Some(Reading::Read),
        "skip"=>Some(Reading::Skip),
        "replace" if text.len()<=16384 && id.len()<=1024=>{
            let key=if id.is_empty() {format!("{section}:at:{:?}:{n}",element.id())} else {format!("{section}:id:{id}")};
            Some(Reading::Replace{key:key.into(),text:text.into()})
        }
        _=>None
    }
}

fn edits(section:usize,el:ElementRef<'_>,raw:&str)->Option<Arc<[Passage]>> {
    if raw.len()>256*1024 {return None;}
    let data:serde_json::Value=serde_json::from_str(raw).ok()?;
    let list=data.as_array()?;
    if list.len()>4096 {return None;}
    let mut output=vec![];
    let mut last=0;
    for (i,row) in list.iter().enumerate() {
        let start=usize::try_from(row["start"].as_u64()?).ok()?;
        let end=usize::try_from(row["end"].as_u64()?).ok()?;
        if start<last || start>=end {continue;}
        let Some(reading)=instruction(section,el,row["mode"].as_str()?,
            row["id"].as_str().unwrap_or_default(),row["text"].as_str().unwrap_or_default(),i) else {continue;};
        output.push(Passage{range:start..end,reading});
        last=end;
    }
    (!output.is_empty()).then(||output.into())
}

impl Voice {
    pub fn enter(&mut self,section:usize,el:ElementRef<'_>)->Option<Self> {
        if self.direct.is_some() {return None;}
        let direct=el.attr("data-bm-tts").and_then(|mode|instruction(section,el,mode,
            el.attr("data-bm-tts-id").unwrap_or_default(),el.attr("data-bm-tts-text").unwrap_or_default(),0));
        let mapped=el.attr("data-bm-tts-edits").and_then(|raw|edits(section,el,raw)).map(|v|(v,0));
        if direct.is_none() && mapped.is_none() {return None;}
        let previous=self.clone();
        self.direct=direct;
        if mapped.is_some() {self.mapped=mapped;}
        Some(previous)
    }

    pub fn exit(&mut self,mut previous:Self) {
        if let Some((a,before))=&mut previous.mapped && let Some((b,after))=&self.mapped && Arc::ptr_eq(a,b) {
            *before = *after;
        }
        *self=previous;
    }

    pub fn record(&mut self,output:&mut Vec<Passage>,text:&str,base:usize) {
        if self.direct.is_none() && self.mapped.is_none() {return;}
        if let Some(reading)=&self.direct && !text.trim().is_empty() {
            let start=base+text.len()-text.trim_start().len();
            let end=base+text.trim_end().len();
            append(output,start..end,reading);
        }
        let Some((edits,offset))=&mut self.mapped else {return;};
        // Block-level imports count UTF-16 code units after removing whitespace.
        let initial=*offset;
        let sliced=|v:&Passage|if matches!(v.reading,Reading::Replace{..}) && v.range.start<initial {Reading::Skip} else {v.reading.clone()};
        let mut index=edits.partition_point(|e|e.range.end<=*offset);
        let mut from=None;
        let mut until=0;
        for (at,c) in text.char_indices().filter(|(_,c)|!c.is_whitespace() && *c!='\u{feff}') {
            let start=*offset;
            *offset+=c.len_utf16();
            let Some(edit)=edits.get(index) else {continue;};
            if edit.range.start<*offset && edit.range.end>start && self.direct.is_none() {
                from.get_or_insert(base+at);
                until=base+at+c.len_utf8();
            }
            if *offset>=edit.range.end {
                if let Some(a)=from.take() {append(output,a..until,&sliced(edit));}
                index=edits.partition_point(|e|e.range.end<=*offset);
            }
        }
        if let Some(a)=from && let Some(edit)=edits.get(index) {
            append(output,a..until,&sliced(edit));
        }
    }
}

fn append(output:&mut Vec<Passage>,range:Range<usize>,reading:&Reading) {
    if range.is_empty() {return;}
    if let Some(last)=output.last_mut() && last.range.end==range.start && &last.reading==reading {
        last.range.end=range.end;
    } else {output.push(Passage{range,reading:reading.clone()});}
}

pub(super) fn transfer(output:&mut Vec<Passage>,input:&[Passage],range:Range<usize>,offset:usize) {
    let first=input.partition_point(|v|v.range.end<=range.start);
    for mark in &input[first..] {
        if mark.range.start>=range.end {break;}
        let start=mark.range.start.max(range.start)-range.start;
        let end=mark.range.end.min(range.end)-range.start;
        append(output,offset+start..offset+end,&mark.reading);
    }
}
