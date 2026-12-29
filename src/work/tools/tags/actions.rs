use super::*;

impl Desk {
    pub(in crate::work::tools) fn tag_intake(&mut self,launch:Launch,w:&mut Window,cx:&mut Context<Self>) {
        let add=launch.tool==Tool::AddTags;
        self.work.tools.current=launch.tool;
        let t=&mut self.work.tools.tags;
        let selected=t.libraries.iter().filter(|r|r.checked).map(|r|&r.path).collect::<HashSet<_>>();
        t.libraries=self.lib.registrations.iter().map(|r|{
            let mut row=Target::new(r.path.clone(),Some(r.title()));
            row.checked=selected.contains(&r.path);
            row
        }).collect();
        let rescan=t.add!=add && t.scan.is_some();
        if t.add!=add {
            t.add=add;
            t.auto=false;
            t.filter=0;
            t.query.update(cx, |v, cx| v.set("", w, cx));
            t.pending_visible = false;
            t.invalidate();
        }
        t.filter_paths();
        if launch.paths.is_empty() {
            if rescan && t.checked()>0 {self.scan_cbz(w,cx);}
            cx.notify();
            return;
        }
        let replace=launch.replace;
        self.intake_job("폴더·CBZ 경로 확인",w,cx,move|p|{
            let mut paths=Vec::new();
            let total=launch.paths.len();
            ensure!(total<=100_000,"추가할 항목이 10만 개를 넘습니다. 나누어 추가하세요.");
            for (n,path) in launch.paths.into_iter().enumerate() {
                ensure!(!p.stopped(),"중단");
                if n%64==0 {p.mark("추가할 경로 확인",&engine::label(&path),n,total);}
                if batch::direct(&path) {paths.push(path);}
            }
            ensure!(!paths.is_empty(),"실제 폴더 또는 CBZ를 선택하세요. 숨김·백업·링크와 다른 형식은 제외합니다.");
            Ok((total-paths.len(),paths))
        },move|s,(skipped,paths),w,cx|{
            let t=&mut s.work.tools.tags;
            t.update_targets(paths,replace);
            t.search.update(cx,|v,cx|v.set("",w,cx));
            if t.checked() > 0 { s.scan_cbz(w,cx); }
            if skipped!=0 {s.message(crate::interface::translated!("지원하지 않는 경로 {}개를 제외했습니다.",number(skipped)),cx);}
        });
    }

    pub(super) fn scan_cbz(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=&mut self.work.tools.tags;
        let (library,add)=(t.library,t.add);
        let paths=t.rows().iter().filter(|r|r.checked).map(|r|r.path.clone()).collect::<Vec<_>>();
        if paths.is_empty() {self.message("검사할 대상을 체크하세요.",cx);return;}
        t.invalidate();
        let link=self.lib.shared.clone();
        let root = profile::root();
        self.intake_job("CBZ 장르·태그 검사", w, cx, move |p| {
            let scan = batch::Scan::read(link.as_ref(), &paths, library, add, &p)?;
            Ok((scan, batch::pending(&root)?))
        }, |s, (scan, pending), _, _| {
            let t = &mut s.work.tools.tags;
            t.scan = Some(scan);
            t.pending_visible = true;
            t.recovery = pending;
            t.recovery_page = 0;
        });
    }

    pub(super) fn preview_cbz(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=&mut self.work.tools.tags;
        if t.add { t.commit_labels(w, cx); }
        let Some(scan)=t.scan.clone() else {self.message("작업 대상을 먼저 검사하세요.",cx);return;};
        let backup=t.backup;
        let input=t.input(cx);
        if !t.can_preview(cx) { return; }
        t.plan=None;
        self.run_job("태그 변경 미리보기",w,cx,move|p|scan.preview(input,backup,&p),|s,plan,w,cx|{
            let t=&mut s.work.tools.tags;
            t.plan=Some(plan);
            t.samples = ScrollHandle::new();
            t.body.scroll_to_top_of_item(1 + usize::from(t.pending_visible));
            t.preview_focus.focus(w, cx);
        });
    }

    pub(super) fn apply_cbz(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=&mut self.work.tools.tags;
        let Some(plan)=t.plan.take() else {return;};
        if t.backup!=plan.backup || t.input(cx).checked().ok().as_ref()!=Some(&plan.input) || plan.len()==0 {
            self.message("변경 내용을 다시 확인하세요.",cx);
            return;
        }
        if !self.work_output_allowed(plan.paths(),cx) {return;}
        let Some(link)=self.lib.shared.clone() else {return;};
        let root=profile::root();
        self.work.tools.tags.pending_visible = false;
        self.run_job("장르·태그 일괄 저장",w,cx,move|p|plan.apply(&link,&root,&p),Self::cbz_result);
    }

    pub(super) fn cbz_pending(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let root=profile::root();
        self.run_atomic("중단된 태그 작업 확인",w,cx,move||batch::pending(&root),|s,items,_,_|{
            let t=&mut s.work.tools.tags;
            t.recovery_page=0;
            t.recovery=items;
            t.pending_visible = true;
            t.body.set_offset(Point::default());
        });
    }

    pub(super) fn resolve_cbz(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu != Menu::None || self.work.tools.tags.recovery.len() <= i { return; }
        let task=self.work.tools.tags.recovery.remove(i);
        if !self.work_output_allowed(std::iter::once(&task.path),cx) {return;}
        let Some(link)=self.lib.shared.clone() else {return;};
        self.work.tools.tags.invalidate();
        let root=profile::root();
        self.run_job("중단 상태 확인 및 복구",w,cx,move |p|batch::resolve(&root,&link,&task,&p),Self::cbz_result);
    }

    fn cbz_result(&mut self,report:batch::Report,w:&mut Window,cx:&mut Context<Self>) {
        let mut summary=Summary{lines:Vec::new(),saved:report.saved.len(),errors:report.errors.len(),
            skipped:report.skipped,warnings:0,blocked:report.blocked};
        let q=&mut self.work.queues[2];
        let positions=q.files.iter().enumerate().map(|(i,v)|(snapshot::key(&v.path),i)).collect::<HashMap<_,_>>();
        for update in report.saved {
            let mut note=if update.appended {tag_label("저장 완료").to_string()} else {crate::interface::tr("원본 상태 확인").to_string()};
            if let Some(e)=&update.db_error {
                note.push_str(&crate::interface::translated!(" · 서재 갱신 실패  {}", crate::interface::tr(&e.to_string())));
                summary.warnings+=1;
            }
            if let Some(&i)=positions.get(&snapshot::key(&update.path)) {
                let file=&mut q.files[i];
                if !update.sync(&mut file.stamp,&mut file.fields,file.meta.as_deref_mut()) {
                    note.push(' ');
                    note.push_str(interface::tr("· 편집 중이던 값이나 기존 파일 상태를 확인하세요."));
                    summary.warnings+=1;
                }
            }
            if update.backup.is_none() {
                note.push_str(" · ");
                note.push_str(tag_label("원본 백업 없음"));
            }
            summary.lines.push(Log{path:update.path,journal:Some(update.journal),note,backup:update.backup,ok:update.db_error.is_none()});
        }
        for (path,note) in report.errors {summary.lines.push(Log{path,note,ok:false,journal:None,backup:None});}
        q.revision+=1;
        self.work.metadata.changed();
        let t=&mut self.work.tools.tags;
        t.invalidate();
        let changed=summary.saved>0;
        t.result=Some(summary);
        if changed {self.rescan(w,cx);self.work_sound();}
        cx.notify();
    }

    pub(super) fn choose_label(&mut self,i:usize,value:&str,w:&mut Window,cx:&mut Context<Self>) {
        let t=&mut self.work.tools.tags;
        t.plan=None;
        if t.add {
            t.commit_labels(w, cx);
            t.raw[i] = batch::merge(&t.raw[i], value);
            t.additions[i].scroll_to_bottom();
        } else if !t.selection[i].remove(value) {t.selection[i].insert(value.into());}
        cx.notify();
    }

    pub(in crate::work::tools) fn cbz_tick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let t = &mut self.work.tools.tags;
        if !t.add { return; }
        for i in 0..2 {
            if !t.values[i].focus_handle(cx).is_focused(w) && !t.values[i].read(cx).content.is_empty() {
                t.commit_field(i, w, cx);
            }
            let placeholder = if t.raw[i].is_empty() { INPUT_HINT } else { "" };
            if t.values[i].read(cx).placeholder.as_ref() != placeholder {
                t.values[i].update(cx, |input, cx| {
                    input.placeholder = placeholder.into();
                    cx.notify();
                });
            }
        }
    }

    pub(in crate::work::tools) fn cbz_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = e.keystroke.key.as_str();
        let cmd = e.keystroke.modifiers.platform || e.keystroke.modifiers.control;
        if self.menu != Menu::None || cmd && key == "k" { return false; }
        let t = &self.work.tools.tags;
        let focus = [&t.search, &t.query, &t.values[0], &t.values[1]].iter().position(|f| f.focus_handle(cx).is_focused(w));
        if t.targets_focus.is_focused(w) && !cmd {
            let scroll = if key == "space" { if e.keystroke.modifiers.shift { "pageup" } else { "pagedown" } } else { key };
            if layout::scroll_key(&t.targets, scroll) {
                cx.stop_propagation();
                cx.notify();
                return true;
            }
        }
        if self.tag_composing(cx) || e.is_held && !t.samples_focus.is_focused(w) { return true; }
        let t = &mut self.work.tools.tags;
        if t.plan.is_some() && t.samples_focus.is_focused(w) {
            if layout::scroll_key(&t.samples, key) {
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            if !matches!(key, "escape" | "f") { return true; }
        }
        if let Some(i @ 2..=3) = focus {
            let slot = i - 2;
            match key {
                "enter" | "," | "comma" => t.commit_field(slot, w, cx),
                "backspace" if t.values[slot].read(cx).content.is_empty() => t.pop_label(slot),
                "escape" => self.focus.focus(w, cx),
                _ => return true,
            }
        } else {
            match key {
                "escape" => self.focus.focus(w, cx),
                "f" if cmd && !t.add && t.scan.is_some() => t.query.focus_handle(cx).focus(w, cx),
                "f" if cmd && !t.folded => t.search.focus_handle(cx).focus(w, cx),
                _ if focus.is_some() => return true,
                "a" if cmd => t.select(None, false),
                "enter" if t.checked() > 0 && t.scan.is_none() && t.result.is_none() => self.scan_cbz(w, cx),
                "enter" if t.plan.is_none() && t.can_preview(cx) => self.preview_cbz(w, cx),
                "backspace" | "delete" if !t.library => t.select(None, true),
                _ => return true,
            }
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}

impl Editor {
    pub(super) fn can_preview(&self, cx: &Context<Desk>) -> bool {
        let Some(scan) = &self.scan else { return false; };
        if !self.add { return self.selected() > 0; }
        scan.count() > 0 && (self.auto || self.raw.iter().any(|v| !v.is_empty())
            || self.values.iter().any(|f| !f.read(cx).content.trim().is_empty()))
    }

    fn commit_field(&mut self, i: usize, w: &mut Window, cx: &mut Context<Desk>) {
        let draft = self.values[i].read(cx);
        if draft.content.is_empty() || draft.marked_range.is_some() { return; }
        self.raw[i] = batch::merge(&self.raw[i], &draft.content);
        self.values[i].update(cx, |field, cx| field.set("", w, cx));
        self.additions[i].scroll_to_bottom();
        self.plan = None;
        cx.notify();
    }

    fn commit_labels(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        for i in 0..2 { self.commit_field(i, w, cx); }
    }

    pub(super) fn pop_label(&mut self, i: usize) {
        let end = self.raw[i].rfind(", ").unwrap_or_default();
        self.raw[i].truncate(end);
        self.plan = None;
    }
}
