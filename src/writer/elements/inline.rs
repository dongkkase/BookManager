use super::*;

impl Flow {
    pub fn marked(&self,at:usize,kind:&str)->Option<(Mark,Range<usize>)> {
        let row=self.row(at);
        let offset=at.saturating_sub(row.start);
        let mut start=0;
        let mut previous=None;
        for (i,node) in row.node.content.iter().enumerate() {
            let end=start+node.inline_str().len();
            if start<=offset && offset<=end && let Some(mark)=node.marks.iter().find(|m|m.kind==kind) {
                let yes=|n:&&Arc<Node>|n.marks.contains(mark);
                let before:usize=row.node.content[..i].iter().rev().take_while(yes).map(|n|n.inline_str().len()).sum();
                let after:usize=row.node.content[i+1..].iter().take_while(yes).map(|n|n.inline_str().len()).sum();
                previous=Some((mark.clone(),row.start+start-before..row.start+end+after));
                if offset<end {break;}
            }
            if start>offset {break;}
            start=end;
        }
        previous
    }

    pub fn note(&self,at:usize)->Option<(&Node,Range<usize>)> {
        let row=self.row(at);
        let mut offset=row.start;
        for child in &row.node.content {
            let end=offset+child.inline_str().len();
            if child.kind=="footnote" && offset<=at && at<=end {return Some((child,offset..end));}
            offset=end;
        }
        None
    }

    pub fn footnote(&self,root:&mut Arc<Node>,r:Range<usize>,text:Option<&str>)->Result<Range<usize>> {
        let row=self.row(r.start);
        ensure!(matches!(row.node.kind.as_str(),"paragraph"|"heading"),"문단이나 제목에 각주를 삽입하세요.");
        let note=self.note(r.start);
        ensure!(note.is_some() || text.is_some(),"삭제할 각주를 먼저 선택하세요.");
        let mut range=r.end..r.end;
        let mut id=uid("fn");
        if let Some((current,span))=note {
            range=span;
            id=current.attr("id").to_owned();
        }
        let last=self.row(range.end);
        ensure!(matches!(last.node.kind.as_str(),"paragraph"|"heading"),"각주를 넣을 문단을 확인하세요.");
        let mut content=inline_range(&last.node,0..range.start-last.start);
        let mut end=range.start;
        if let Some(text)=text {
            ensure!(text.encode_utf16().count()<=20000 && !text.trim().is_empty(),"각주는 1~20,000자로 입력하세요.");
            content.push(Node::leaf("footnote",json!({"id":id,"text":text.trim()})));
            end+=flow::OBJECT.len();
        }
        for n in inline_range(&last.node,range.end-last.start..usize::MAX) {flow::append(&mut content,n);}
        Node::edit(root,&last.path)?.content=content;
        Ok(range.start..end)
    }

    pub fn link(&self,root:&mut Arc<Node>,r:Range<usize>,address:&str,display:&str)->Result<Range<usize>> {
        let address=address.trim();
        ensure!(address.is_empty() || address.len()<=4096 && validation::link(address),
            "웹 주소나 이메일 링크 또는 책 안의 위치를 선택하세요.");
        let mut r=r;
        if r.is_empty() && let Some((_,active))=self.marked(r.start,"link") {r=active;}
        if r.is_empty() {
            ensure!(!address.is_empty(),"먼저 링크를 선택하세요.");
            let text=if display.trim().is_empty() {address} else {display.trim()};
            ensure!(!text.contains(['\r','\n']) && text.len()<=16384,"링크의 표시 문구를 확인하세요.");
            let row=self.row(r.start);
            ensure!(matches!(row.node.kind.as_str(),"paragraph"|"heading"),"본문에 링크를 삽입하세요.");
            let mut style=row.marks(r.start);
            style.retain(|m|!matches!(m.kind.as_str(),"link"|"audioRange"|"tts"));
            style.push(Mark::new("link",json!({"href":address})));
            self.apply_text(root,r.clone(),text,Some(&style))?;
            r.end+=text.len();
        } else {
            self.change_marks(root,r.clone(),|marks|{
                marks.retain(|m|m.kind!="link");
                if !address.is_empty() {marks.push(Mark::new("link",json!({"href":address})));}
            })?;
        }
        Ok(r)
    }
}

impl Project {
    pub fn heading_target(&mut self,i:usize,path:&[usize])->Result<String> {
        let chapter=Arc::make_mut(self.chapters.get_mut(i).context("연결할 장을 선택하세요.")?);
        let mut address=format!("epub:{}",chapter.id);
        if !path.is_empty() {
            let n=Node::edit(&mut chapter.content,path)?;
            ensure!(n.kind=="heading","연결할 제목을 다시 선택하세요.");
            if n.attr("id").is_empty() {n.attrs["id"]=json!(uid("n"));}
            address.push('#');address.push_str(n.attr("id"));
        }
        Ok(address)
    }
}
