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
        Action::Infer(k) => {
            let mut count = 0;
            for &j in tree.group(i) {
                let target = &mut q.files[j];
                if target.media().kind() != media.kind() { continue; }
                rules::complete(target, Some(k), false);
                count += 1;
            }
            return count;
        }
        Action::Field(_)|Action::ApplySeries|Action::Reset=>{
            let mut bulk=file.values(true).clone();
            let keys=if let Action::Field(k)=action {
                let keys=if matches!(k,"genre"|"tags") && media!=Media::Comic {vec!["genre","tags"]} else {vec![k]};
                if keys.iter().all(|&k|get(&bulk,k).trim().is_empty()) {
                    rules::apply(&mut bulk,&file.fields,keys.iter().copied(),true);
                }
                keys
            } else {media.keys().collect()};
            let tags_only = matches!(action, Action::Field(key) if keywords::is_tag(key));
            if action==Action::ApplySeries && !empty && !keys.iter().any(|&k|!get(&bulk,k).trim().is_empty()) {return 0;}
            let mut n=0;
            for &j in tree.group(i) {
                let target=&mut q.files[j];
                let other=target.media();
                if media.kind()!=other.kind() {continue;}
                n+=1;
                if action==Action::Reset {
                    target.fields.clone_from(&target.meta.as_ref().unwrap().original);
                    if other == Media::Text {
                        let draft = target.meta.as_mut().unwrap();
                        draft.change = Change::Keep;
                        draft.cover_label.clear();
                    }
                    continue;
                }
                if tags_only {
                    keywords::copy(&bulk, &mut target.fields, keys[0], media != Media::Comic, true);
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
        self.finish_metadata_input(w, cx);
        if self.work.metadata.editing.is_some() { return; }
        if action == Action::Reset { self.focus.focus(w,cx); }
        let state=&mut self.work.metadata;
        state.lookup.cancel();
        let n=apply(&mut self.work.queues[2],&state.tree,action,state.apply_empty);
        let covers=if action==Action::ApplySeries {self.series_artwork()} else {0};
        if action==Action::Reset {self.refresh_artwork(w,cx);}
        self.menu=Menu::None;
        if n==0 && covers>0 {self.message(crate::interface::translated!("같은 그룹 TXT {}권의 표지를 변경했습니다. 저장 전에 확인하세요.", covers),cx);return;}
        if n == 0 { self.message("복사할 일괄 편집 데이터가 없습니다.", cx); return; }
        let note = match action {
            Action::CopyToBatch => { cx.notify(); return; }
            Action::Reset => "시리즈 데이터가 초기화되었습니다.",
            Action::ApplyCurrent | Action::Field(_) => "입력된 값이 시리즈에 일괄 적용되었습니다.",
            Action::ApplySeries => "일괄 편집 결과가 시리즈에 일괄 적용되었습니다.",
            Action::Infer("volume") => "시리즈의 자동 권수가 입력되었습니다.",
            Action::Infer("number") => "시리즈의 자동 화가 입력되었습니다.",
            Action::Infer("page_count") => "시리즈의 자동 페이지 수가 입력되었습니다.",
            Action::Infer(_) => "시리즈의 자동 제목 및 권/화가 입력되었습니다.",
        };
        self.notice(crate::notice::Tone::Success, note, cx);
    }

    pub(super) fn metadata_copy(&mut self,k:Key,to_bulk:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.finish_metadata_input(w, cx);
        if self.work.metadata.editing.is_some() { return; }
        let q=&mut self.work.queues[2];
        let Some(i)=q.active else {return;};
        let file=&mut q.files[i];
        let values=file.values(!to_bulk).clone();
        let combined=matches!(k,"genre"|"tags") && file.media()!=Media::Comic;
        let fields=file.values_mut(to_bulk);
        let empty=to_bulk || self.work.metadata.apply_empty;
        if keywords::is_tag(k) { keywords::copy(&values, fields, k, combined, empty); }
        else {rules::apply(fields,&values,std::iter::once(k),empty);}
        cx.notify();
    }

    pub(super) fn metadata_step(&mut self,k:Key,bulk:bool,up:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.finish_metadata_input(w, cx);
        if self.work.metadata.editing.is_some() { return; }
        let q=&mut self.work.queues[2];
        let Some(i)=q.active else {return;};
        let file=&mut q.files[i];
        if let Some(value)=rules::step(file.media(),k,get(file.values(bulk),k),up) {
            file.values_mut(bulk).insert(k,value);
            cx.notify();
        } else {self.message("숫자로 된 값만 증감할 수 있습니다.",cx);}
    }
}
