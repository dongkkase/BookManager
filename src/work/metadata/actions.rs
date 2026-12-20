use super::*;

pub(super) fn apply(q:&mut Queue,tree:&tree::Tree,action:Action,empty:bool)->usize {
    let Some(i)=q.active else {return 0;};
    let file=&mut q.files[i];
    let media=file.media();
    match action {
        Action::CopyToBatch=>{
            let draft=file.meta.as_mut().unwrap();
            rules::apply(&mut draft.bulk,&file.fields,media.keys(),true);
        }
        Action::ApplyCurrent=>rules::apply(&mut file.fields,&file.meta.as_ref().unwrap().bulk,media.keys(),empty),
        Action::Infer(k)=>rules::complete(file,Some(k),false),
        Action::Field(_)|Action::ApplySeries|Action::Reset=>{
            let mut bulk=file.values(true).clone();
            let keys=if let Action::Field(k)=action {
                let keys=if matches!(k,"genre"|"tags") && media!=Media::Comic {vec!["genre","tags"]} else {vec![k]};
                if keys.iter().all(|&k|get(&bulk,k).trim().is_empty()) {
                    rules::apply(&mut bulk,&file.fields,keys.iter().copied(),true);
                }
                keys
            } else {media.keys().collect()};
            if action==Action::ApplySeries && !empty && !keys.iter().any(|&k|!get(&bulk,k).trim().is_empty()) {return 0;}
            let mut n=0;
            for &j in tree.group(i) {
                let target=&mut q.files[j];
                let other=target.media();
                if media.kind()!=other.kind() {continue;}
                n+=1;
                if action==Action::Reset {
                    target.fields.clone_from(&target.meta.as_ref().unwrap().original);
                    target.meta.as_mut().unwrap().change=Change::Keep;
                    continue;
                }
                let preserve_number=action==Action::ApplySeries && other==Media::Text;
                rules::apply(&mut target.fields,&bulk,keys.iter().copied().filter(|&k|
                    (!preserve_number || k!="number") && other.keys().any(|v|k==v)),empty);
                if action==Action::ApplySeries {rules::complete(target,None,false);}
            }
            return n;
        }
    }
    1
}

impl Desk {
    pub(super) fn metadata_action(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>) {
        self.flush_metadata(cx);
        self.focus.focus(w,cx);
        let state=&mut self.work.metadata;
        state.editing=None;
        state.lookup.cancel();
        let n=apply(&mut self.work.queues[2],&state.tree,action,state.apply_empty);
        let covers=if action==Action::ApplySeries {self.series_artwork()} else {0};
        if action==Action::Reset {self.refresh_artwork(w,cx);}
        self.menu=Menu::None;
        if n==0 && covers>0 {self.message(crate::interface::translated!("같은 그룹 TXT {}권의 표지를 변경했습니다. 저장 전에 확인하세요.", covers),cx);return;}
        if n==0 {self.message("일괄 편집란에 적용할 값을 입력하세요.",cx);return;}
        let note=match action {
            Action::CopyToBatch=>"원본 값을 일괄 편집란에 복사했습니다.".into(),
            Action::ApplyCurrent=>"현재 책에 적용했습니다.".into(),
            Action::Reset=>crate::interface::translated!("시리즈 {}권을 처음 읽은 값으로 되돌렸습니다.",number(n)),
            Action::Field(_)|Action::ApplySeries=>crate::interface::translated!("시리즈 {}권에 적용했습니다. 변경 사항을 저장하세요.",number(n)),
            Action::Infer(_)=>"파일명과 파일 정보에서 자동으로 입력했습니다.".into(),
        };
        self.message(note,cx);
    }

    pub(super) fn metadata_copy(&mut self,k:Key,to_bulk:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.flush_metadata(cx);
        self.focus.focus(w,cx);
        self.work.metadata.editing=None;
        let q=&mut self.work.queues[2];
        let Some(i)=q.active else {return;};
        let file=&mut q.files[i];
        let values=file.values(!to_bulk).clone();
        let combined=matches!(k,"genre"|"tags") && file.media()!=Media::Comic;
        let fields=file.values_mut(to_bulk);
        let empty=to_bulk || self.work.metadata.apply_empty;
        if combined {rules::apply(fields,&values,["genre","tags"].into_iter(),empty);}
        else {rules::apply(fields,&values,std::iter::once(k),empty);}
        cx.notify();
    }

    pub(super) fn metadata_step(&mut self,k:Key,bulk:bool,up:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.flush_metadata(cx);
        self.focus.focus(w,cx);
        self.work.metadata.editing=None;
        let q=&mut self.work.queues[2];
        let Some(i)=q.active else {return;};
        let file=&mut q.files[i];
        if let Some(value)=rules::step(file.media(),k,get(file.values(bulk),k),up) {
            file.values_mut(bulk).insert(k,value);
            cx.notify();
        } else {self.message("숫자로 된 값만 증감할 수 있습니다.",cx);}
    }
}
