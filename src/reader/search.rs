//! The viewer uses literal, case-sensitive matches. The library's global
//! search has its own tokenizer. Keep the original UTF-8 offsets so drawing
//! and copying a result do not depend on whitespace in the preview.
use super::*;

pub(super) const LIMIT:usize=200;

pub(super) fn hits(page:usize,value:&str,query:&str,room:usize)->Vec<Hit> {
    let query=query.trim();
    if query.is_empty() || room==0 {return vec![];}
    let mut normalized=String::new();
    let mut skipped=vec![];
    if query.contains(' ') {
        let mut blank=false;
        for (i,c) in value.char_indices() {
            if c.is_whitespace() {
                if !blank {normalized.push(' ');}
                blank=true;
            }else{
                if blank && i>normalized.len() && skipped.last().is_none_or(|&(_,n)|n!=i-normalized.len()) {
                    skipped.push((normalized.len(),i-normalized.len()));
                }
                normalized.push(c);
                blank=false;
            }
        }
    }
    let source=if normalized.is_empty() {value}else{&normalized};
    let original=|n:usize|{
        let count=skipped.partition_point(|&(i,_)|i<=n);
        n+if count==0 {0}else{skipped[count-1].1}
    };
    source.match_indices(query).take(room.min(LIMIT)).map(|(at,_)|{
        let start=original(at);
        let end=original(at+query.len());
        let left=value[..start].char_indices().rev().nth(29).map_or(0,|x|x.0);
        let right=value[end..].char_indices().nth(30).map_or(value.len(),|x|end+x.0);
        let content=value[left..right].split_whitespace().collect::<Vec<_>>().join(" ");
        let prefix=if left>0 {"…"}else{""};
        let suffix=if right<value.len() {"…"}else{""};
        let summary=if content.chars().take(201).count()>200 {
            format!("{prefix}{}…",content.chars().take(200).collect::<String>())
        }else{format!("{prefix}{content}{suffix}")};
        Hit{page,start,end,summary}
    }).collect()
}

impl Reader {
    pub(super) fn schedule_find(&mut self,resume:bool) {
        self.query_id+=1;
        if !resume {
            self.found=None;
            self.panel_scroll=ScrollHandle::new();
        }
        self.follow_hit=None;
        self.results.clear();
        self.finding= !self.submitted.is_empty();
        if self.finding || !resume {
            let _=self.sender.send(Task::Find(self.query_id,self.submitted.clone()));
        }
    }

    pub(super) fn choose_result(&mut self,index:usize,w:&mut Window,cx:&mut Context<Self>) {
        let Some(hit)=self.results.get(index) else {return;};
        let page=hit.page;
        self.found=Some(index);
        self.jump(page,w,cx);
        self.follow_hit=Some(page);
        self.reveal_hit(page,w,cx);
    }

    pub(super) fn reveal_hit(&mut self,page:usize,w:&mut Window,cx:&mut Context<Self>) {
        if self.follow_hit!=Some(page) {return;}
        let Some(text)=self.text_at(page) else {return;};
        self.follow_hit=None;
        let Some(hit)=self.found.and_then(|i|self.results.get(i)).filter(|h|h.page==page) else {return;};
        let Some(area)=text.boxes(hit.start,hit.end).into_iter().next() else {return;};
        let Some(size)=self.meta.sizes.get(page) else {return;};
        let target=self.page_size(page);
        let stage=self.stage();
        let left=(area.x+area.w*0.5)/size.w.max(1.);
        let top=area.y/size.h.max(1.);
        if self.scrolling() {
            let local=(top-stage.h*0.28/target.h.max(1.)).clamp(0.,1.);
            self.jump_at(page,local,w,cx);
        }
        if let Some(place)=self.places(self.page).into_iter().find(|p|p.index==page) {
            let x=place.rect.x+left*place.rect.w;
            let y=place.rect.y+top*place.rect.h;
            let dx=if target.w>stage.w && (x<24. || x>stage.w-24.) {stage.w*0.5-x}else{0.};
            let dy=if !self.scrolling() && target.h>stage.h && (y<12. || y>stage.h-32.) {stage.h*0.3-y}else{0.};
            if dx!=0. || dy!=0. {self.pan_by(dx,dy);}
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_context_and_source_offsets_survive_collapsed_spaces() {
        let v="  첫째  \n차례    A B. 바다\t풍경. 바다 \r\n\n풍경 끝";
        let pair=hits(9,v,"바다 풍경",LIMIT);
        assert_eq!(pair.len(),2);
        assert_eq!(&v[pair[0].start..pair[0].end],"바다\t풍경");
        assert_eq!(&v[pair[1].start..pair[1].end],"바다 \r\n\n풍경");
        assert_eq!(pair[1].summary,"첫째 차례 A B. 바다 풍경. 바다 풍경 끝");
        assert_eq!(hits(0,v,"a b",LIMIT).len(),0);
        assert_eq!(hits(0,v,"바다",1).len(),1);
        assert_eq!(hits(0,"","",LIMIT).len(),0);
        assert_eq!(hits(0,&"A".repeat(500),"A",LIMIT).len(),200);
    }
}
