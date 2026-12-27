use super::*;
use std::ops::Range;

#[derive(Clone)]
pub(crate) struct Attachment {
    root:Arc<Node>,
    pub selection:Range<usize>,
    pub current:Option<Value>,
    pub excerpt:String,
    pub warning: Option<&'static str>,
}

fn selected(text:&str,range:&Range<usize>,start:usize)->Option<Range<usize>> {
    let a=range.start.saturating_sub(start);
    let b=range.end.saturating_sub(start).min(text.len());
    (a<b).then_some(a..b)
}

impl Flow {
    pub fn audio_attachment(&self,root:&Arc<Node>,r:Range<usize>)->Result<Attachment> {
        let link = self.audio_snapshot(root, r)?;
        if let Some(message) = link.warning { bail!(message); }
        Ok(link)
    }

    pub fn audio_snapshot(&self, root: &Arc<Node>, r: Range<usize>) -> Result<Attachment> {
        ensure!(r.start<=r.end && r.end<=self.text.len_bytes(),"텍스트 범위를 다시 선택하세요.");
        let mut active=None;
        let mut plain=false;
        let mut restricted=false;
        let mut overlap=false;
        let mut excerpt=String::new();
        if r.is_empty() {
            active=self.marked(r.start,"audioRange").map(|(m,_)|m.attrs);
        } else {
            let mut last=0;
            for row in &self.rows[self.selected_rows(&r)] {
                let mut offset=row.start;
                for run in &row.node.content {
                    let text=run.inline_str();
                    if matches!(run.kind.as_str(),"text"|"hardBreak") && let Some(chunk)=selected(text,&r,offset) {
                        restricted|=row.node.kind=="codeBlock" || run.marks.iter().any(|m|m.kind=="code");
                        if let Some(m)=run.marks.iter().find(|m|m.kind=="audioRange") {
                            if let Some(attrs)=&active {overlap|=attrs!=&m.attrs;}
                            else {active=Some(m.attrs.clone());}
                        } else {plain=true;}
                        if !excerpt.is_empty() && last!=offset+chunk.start {excerpt.push('\n');}
                        last=offset+chunk.end;
                        excerpt.push_str(&text[chunk]);
                    }
                    offset+=text.len();
                }
            }
        }
        overlap |= plain && active.is_some();
        if overlap { active = None; }
        let warning = if restricted { Some("코드가 없는 본문 텍스트를 선택하세요. 여러 문단을 함께 연결할 수 있습니다.") }
            else if overlap { Some("선택에 기존 오디오 범위가 섞여 있습니다. 기존 범위 안에 커서를 놓아 수정하거나 연결을 해제한 뒤 다시 선택하세요.") }
            else if active.is_none() && excerpt.trim().is_empty() { Some("오디오를 연결할 텍스트를 먼저 드래그하여 선택하세요.") }
            else { None };
        if let Some(attrs)=active.as_ref() {
            excerpt.clear();
            let mut previous=None;
            for row in &self.rows {
                let mut offset=row.start;
                for run in &row.node.content {
                    if run.marks.iter().any(|m|m.kind=="audioRange" && m.attrs["id"]==attrs["id"]) {
                        if previous.is_some_and(|pos|pos!=offset) {excerpt.push('\n');}
                        excerpt.push_str(run.inline_str());
                        previous=Some(offset+run.inline_str().len());
                    }
                    offset+=run.inline_str().len();
                }
            }
        }
        Ok(Attachment{root:root.clone(),selection:r,current:active,excerpt,warning})
    }

    pub fn media(&self,root:&mut Arc<Node>,r:Range<usize>,url:&str,title:&str,edit:bool)->Result<Range<usize>> {
        let url=media::video(url).context("지원하는 YouTube 또는 Vimeo 주소를 입력하세요.")?;
        ensure!(title.encode_utf16().count()<=2000,"제목은 2,000자까지 입력하세요.");
        let row=self.row(r.start);
        if edit {
            ensure!(row.node.kind=="media","미디어 위치가 변경됐습니다.");
            let n=Node::edit(root,&row.path)?;
            n.attrs["url"]=json!(url);
            n.attrs["title"]=json!(title);
            return Ok(row.start..row.end);
        }
        ensure!(row.node.kind!="codeBlock","코드 블록에서는 주소를 텍스트로 붙여넣으세요.");
        let item=Node::leaf("media",json!({"id":uid("n"),"url":url,"title":title}));
        if r.is_empty() {self.insert_blocks(root,r.start,vec![item])}
        else {self.replace_fragment(root,r,&Node::doc(vec![item]),false)}
    }
}

impl Attachment {
    pub fn apply(&self,flow:&Flow,root:&mut Arc<Node>,settings:Option<Value>,source:Option<usize>)->Result<Range<usize>> {
        if let Some(message) = self.warning { bail!(message); }
        ensure!(Arc::ptr_eq(root,&self.root),"선택 후 본문이 변경됐습니다. 범위를 다시 선택하세요.");
        let mut start=self.selection.clone();
        let mut next=root.clone();
        let mark=settings.map(|mut attrs|{
            attrs["id"]=self.current.as_ref().map(|v|v["id"].clone()).unwrap_or_else(||json!(uid("ar")));
            Mark::new("audioRange",attrs)
        });
        if let Some(old)=self.current.as_ref() {
            for row in &flow.rows {
                for (i,run) in row.node.content.iter().enumerate() {
                    if let Some(index)=run.marks.iter().position(|m|m.kind=="audioRange" && m.attrs["id"]==old["id"]) {
                        let n=Arc::make_mut(&mut Node::edit(&mut next,&row.path)?.content[i]);
                        if let Some(mark)=&mark {n.marks[index]=mark.clone();} else {n.marks.remove(index);}
                    }
                }
            }
        } else {
            let mark=mark.context("해제할 연결이 없습니다.")?;
            flow.change_marks(&mut next,start.clone(),|marks|marks.push(mark.clone()))?;
        }
        if let Some(i)=source {
            let row=flow.rows.get(i).filter(|r|r.node.kind=="audio").context("원래 오디오 위치가 변경됐습니다.")?;
            flow.change_element(&mut next,row.start,elements::Change::Remove)?;
            let end=Flow::new(&next).text.len_bytes();
            let removed=flow.text.len_bytes().saturating_sub(end);
            let shift=|v:usize|v.saturating_sub(removed.min(v.saturating_sub(row.start))).min(end);
            start=shift(start.start)..shift(start.end);
        }
        *root=next;
        Ok(start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_rejects_overlaps_and_updates_a_whole_group_across_paragraphs()->Result<()> {
        let p=Node::group("paragraph",Value::Null,vec![Node::run("abc",vec![Mark::new("bold",Value::Null)]),Node::run("de",vec![])]);
        let mut doc=Node::doc(vec![p,Node::paragraph("fgh"),Node::leaf("audio",json!({"assetId":"a_test","kind":"effect","loop":false}))]);
        let f=Flow::new(&doc);
        let audio=f.audio_attachment(&doc,1..8)?;
        let attrs=json!({"title":"바람","assetId":"a_test","kind":"effect","loop":false,"controls":false,"volume":0.6});
        let updated=audio.apply(&f,&mut doc,Some(attrs.clone()),Some(2))?;
        assert_eq!(updated,1..8);
        assert_eq!(doc.content.len(),2);
        let flow=Flow::new(&doc);
        assert!(flow.audio_attachment(&doc,0..3).is_err());
        let overlap = flow.audio_snapshot(&doc, 0..3)?;
        assert_eq!(overlap.excerpt, "abc");
        assert!(overlap.current.is_none() && overlap.warning.is_some());
        assert!(overlap.apply(&flow, &mut doc, Some(attrs.clone()), None).is_err());
        assert!(flow.audio_snapshot(&doc, 0..0)?.warning.is_some());
        assert!(audio.apply(&f,&mut doc,Some(attrs.clone()),None).is_err());
        let old=flow.audio_attachment(&doc,6..6)?;
        assert_eq!(old.excerpt,"bcde\nfg");
        let mut replacement=attrs.clone();
        replacement["loop"]=json!(true);
        old.apply(&flow,&mut doc,Some(replacement),None)?;
        let new=Flow::new(&doc);
        for offset in [2,4,7] {
            let mark=new.marked(offset,"audioRange").unwrap().0;
            assert_eq!(mark.attrs["loop"],true);
            assert_eq!(mark.attrs["id"],old.current.as_ref().unwrap()["id"]);
        }
        new.audio_attachment(&doc,2..3)?.apply(&new,&mut doc,None,None)?;
        assert!(Flow::new(&doc).marked(7,"audioRange").is_none());
        assert_eq!(doc.content[0].content[0].marks[0].kind,"bold");
        assert_eq!(Flow::new(&doc).text,"abcde\nfgh");
        Ok(())
    }

    #[test]
    fn vimeo_and_timestamp_paste_reject_unrelated_urls()->Result<()> {
        let root=Node::doc(vec![Node::paragraph("label")]);
        let project=Book::new("blank","ko");
        let data=selection::Fragment::read(None,"https://youtu.be/dQw4w9WgXcQ?t=2m3s").unwrap().prepare(&project,"c_a")?;
        assert_eq!(data.content[0].attr("url"),"https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=123");
        assert_eq!(media::video("https://player.vimeo.com/video/123456?h=38b3ffb4df").as_deref(),Some("https://vimeo.com/123456/38b3ffb4df"));
        assert!(media::video("앞에 있는 텍스트 https://vimeo.com/123").is_none());
        assert!(media::video("https://player.vimeo.com.example.com/video/123").is_none());
        let mut next=root.clone();
        Flow::new(&root).media(&mut next,2..2,"https://vimeo.com/345","영상",false)?;
        assert_eq!(next.content[1].kind,"media");
        Ok(())
    }
}
