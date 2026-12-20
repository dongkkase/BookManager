use super::{IDS,NAMES};
use crate::{Desk,Library,columns::export};
use anyhow::Result;
use gpui::{Window,Context};
use serde::Serialize;
use std::io::Write;

#[derive(Serialize)]
#[serde(rename_all="camelCase")]
struct Record {
    title: String,
    author: String,
    text: String,
    color: Option<&'static str>,
    style: &'static str,
    page: u32,
    created_at: Option<String>,
}

impl Record {
    fn new(lib: &Library, ix: usize) -> Self {
        let (id,note)=&lib.notes[ix];
        let book=&lib.books[*id];
        let iso = note.time().and_then(chrono::DateTime::from_timestamp_millis)
            .map(|date|date.to_rfc3339_opts(chrono::SecondsFormat::Millis,true));
        Self {
            title:book.title.clone(),author:book.author.clone(),text:note.text.clone(),
            color:(!note.bookmark).then(||IDS[note.marker()]),
            style:["highlight","underline","strikethrough","bookmark"][note.style()],
            page:note.page,created_at:iso,
        }
    }
}

fn markdown(text: &str) -> String {
    let mut output=String::new();
    for c in text.chars() {
        if "\\`*_{}[]<>#!|".contains(c) { output.push('\\'); }
        output.push(if matches!(c,'\n'|'\r') { ' ' } else { c });
    }
    output
}

fn encode(entries: &[Record], kind: usize) -> Result<Vec<u8>> {
    let mut data=Vec::new();
    if kind==2 {
        let format=serde_json::ser::PrettyFormatter::with_indent(b"    ");
        entries.serialize(&mut serde_json::Serializer::with_formatter(&mut data,format))?;
        data.push(b'\n');
        return Ok(data);
    }
    let headers=["도서","저자","인용문","색상","표시 방식","페이지","날짜"];
    fn csv(data: &mut Vec<u8>, row: [&str;7]) -> std::io::Result<()> {
        for (i,value) in row.into_iter().enumerate() {
            if i>0 {data.push(b',');}
            export::cell(data,value)?;
        }
        data.extend_from_slice(b"\r\n");
        Ok(())
    }
    if kind==1 {csv(&mut data,headers)?;} else {writeln!(&mut data,"# 주석")?;}
    for (i,r) in entries.iter().enumerate() {
        let color=r.color.map_or("",|id|NAMES[super::marker(id)]);
        let style=match r.style {
            "underline"=>"밑줄","strikethrough"=>"취소선","bookmark"=>"책갈피",_=>"하이라이트",
        };
        let page=r.page.to_string();
        let fields=[r.title.as_str(),&r.author,&r.text,color,style,&page,r.created_at.as_deref().unwrap_or_default()];
        if kind==1 { csv(&mut data,fields)?; continue; }
        if i!=0 { writeln!(&mut data,"\n---")?; }
        writeln!(&mut data,"\n## {}\n",markdown(&r.title))?;
        for j in [1,3,4,5,6] {
            let value=if j==6 && r.created_at.is_none() { "미상" } else {fields[j]};
            writeln!(&mut data,"- {}: {}",headers[j],markdown(value))?;
        }
        writeln!(&mut data)?;
        for line in r.text.replace("\r\n","\n").replace('\r',"\n").split('\n') {
            writeln!(&mut data,"> {line}")?;
        }
    }
    Ok(data)
}

impl Desk {
    pub fn export_notes(&mut self, kind: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(&ext)=["md","csv","json"].get(kind) else {return};
        if self.table.exporting {return;}
        self.notebook.refresh(&self.lib);
        let records=self.notebook.catalog.indices.iter().map(|&i|Record::new(&self.lib,i)).collect::<Vec<_>>();
        if records.is_empty() { self.message("내보낼 주석이 없습니다.",cx); return; }
        let home=std::env::home_dir().unwrap_or_else(std::env::temp_dir);
        let choice=cx.prompt_for_new_path(&home,Some(&format!("BookManager_주석.{ext}")));
        self.table.exporting=true;
        cx.spawn_in(w,async move |desk,cx| {
            let result=async {
                let Some(path)=choice.await?? else {return Ok::<_,anyhow::Error>(None)};
                cx.background_executor().spawn(async move {
                    export::write_report(&path,ext,&encode(&records,kind)?)?;
                    Ok(Some(records.len()))
                }).await
            }.await;
            let _=desk.update(cx,|s,cx|{
                s.table.exporting=false;
                match result {
                    Ok(Some(count))=>s.message(crate::interface::translated!("주석 {}개를 저장했습니다.", count),cx),
                    Err(e)=>s.message(crate::interface::translated!("주석 저장 실패 · {}", crate::interface::tr(&e.to_string())),cx),
                    Ok(None)=>{}
                }
                cx.notify();
            });
        }).detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{Record,encode};

    #[test]
    fn exports_include_the_entire_quote_and_escape_formula_cells_without_leaking_paths() {
        let list=[Record {title:"*이야기*".into(),author:"작가".into(),text:"=1+1\n다음 줄".into(),
            color:Some("red"),style:"underline",page:7,created_at:None}];
        let csv=String::from_utf8(encode(&list,1).unwrap()).unwrap();
        assert!(csv.contains("\"'=1+1\n다음 줄\",\"빨강\",\"밑줄\""));
        let md=String::from_utf8(encode(&list,0).unwrap()).unwrap();
        assert!(md.contains("## \\*이야기\\*") && md.ends_with("> =1+1\n> 다음 줄\n"));
        let json:serde_json::Value=serde_json::from_slice(&encode(&list,2).unwrap()).unwrap();
        assert_eq!(json[0]["page"],7);
        assert_eq!(json[0]["style"],"underline");
        assert_eq!(json[0]["text"],list[0].text);
        assert!(json[0].get("path").is_none());
    }
}
