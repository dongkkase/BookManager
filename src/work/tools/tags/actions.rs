use super::*;

impl Desk {
    pub(in crate::work::tools) fn tag_intake(&mut self,launch:Launch,w:&mut Window,cx:&mut Context<Self>) {
        let add=launch.tool==Tool::AddTags;
        self.work.tools.current=launch.tool;
        let t=&mut self.work.tools.tags;
        let selected=t.libraries.iter().filter(|r|r.checked).map(|r|&r.path).collect::<HashSet<_>>();
        t.libraries=self.lib.registrations.iter().map(|r|{
            Target::new(r.path.clone(), selected.contains(&r.path))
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
        self.tag_job(TagJob::Collect, w, cx, move|p|{
            let mut paths=Vec::new();
            let total=launch.paths.len();
            ensure!(total<=100_000,"추가할 항목이 10만 개를 넘습니다. 나누어 추가하세요.");
            for (n,path) in launch.paths.into_iter().enumerate() {
                ensure!(!p.stopped(),"중단");
                if n%64==0 {p.tag_file("추가할 경로 확인", &path, n, total);}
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
        self.tag_job(TagJob::Scan, w, cx, move |p| {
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
        self.tag_job(TagJob::Preview, w, cx, move|p|scan.preview(input,backup,&p),|s,plan,w,cx|{
            let t=&mut s.work.tools.tags;
            t.plan=Some(plan);
            t.samples = ScrollHandle::new();
            let index = 1 + usize::from(t.pending_visible);
            s.focus_tool_control("tag-preview".into(), w, cx);
            s.work.tools.tags.body.scroll_to_top_of_item(index);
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
        let t = &mut self.work.tools.tags;
        let task = if t.add { TagJob::Add } else { TagJob::Remove };
        let offset = t.body.offset();
        // Keep the selection in place as the recovery banner gives way to
        // progress. Leave the top alone when the banner itself is visible.
        let banner = if t.pending_visible {
            t.body.bounds_for_item(0).map_or(px(0.), |b| b.size.height + px(7.))
        } else { px(0.) };
        let anchor = (offset.y < px(0.) && -offset.y >= banner).then_some(offset.y + banner);
        t.save_anchor = anchor;
        t.saving = plan.displayed();
        t.pending_visible = false;
        self.tag_job(task, w, cx, move |p| {
            let report = plan.apply(&link, &root, &p)?;
            Ok((report, p.tag_progress(task)))
        }, move |s, (report, progress), w, cx| {
            let mut end = offset;
            if let Some(anchor) = anchor {
                let (_, height) = s.tag_status(&progress, w);
                end.y = anchor - px(height + 14.);
            }
            s.cbz_result(report, Some((end, progress.stopped)), w, cx);
        });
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
        // Leave the record visible if the user cancels or the file fails verification.
        let task = self.work.tools.tags.recovery[i].clone();
        if !self.work_output_allowed(std::iter::once(&task.path),cx) {return;}
        let Some(link)=self.lib.shared.clone() else {return;};
        self.work.tools.tags.invalidate();
        let root=profile::root();
        self.tag_job(TagJob::Recover, w, cx, move |p| batch::resolve(&root, &link, &task, &p),
            |s, report, w, cx| s.cbz_result(report, None, w, cx));
    }

    fn cbz_result(&mut self, report: batch::Report, save_offset: Option<(Point<Pixels>, bool)>, w: &mut Window, cx: &mut Context<Self>) {
        let mut summary=Summary{lines:Vec::new(),saved:report.saved.len(),errors:report.errors.len(),
            skipped:report.skipped,warnings:0,blocked:report.blocked,
            cancelled: report.skipped > 0 && save_offset.is_some_and(|(_, stopped)| stopped)};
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
        if let Some((offset, _)) = save_offset {
            t.body.set_offset(offset);
            t.result = Some(summary);
        } else {
            if summary.warnings > 0 && let Some(item) = summary.lines.first() {
                self.message(item.note.clone(), cx);
            }
            self.cbz_pending(w, cx);
        }
        if changed {self.rescan(w,cx);self.work_sound();}
        if self.menu == Menu::None && let Some(index) = crate::work::ORDER.iter().position(|tab| *tab == self.work.tab) {
            self.focus_header_tab(index, w, cx);
        }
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

    fn scroll_tags(&self, key: &str, shift: bool, w: &Window) -> bool {
        let t = &self.work.tools.tags;
        let targets = t.targets_focus.is_focused(w);
        let samples = t.plan.is_some() && t.samples_focus.is_focused(w);
        let key = if key == "space" && (targets || samples) {
            if shift { "pageup" } else { "pagedown" }
        } else { key };
        if targets { return Self::scroll_area_key(&t.targets, key); }
        if samples { return Self::scroll_area_key(&t.samples, key); }
        let id = self.keys.page_focus(w);
        let (name, field) = match &id {
            Some(ElementId::NamedInteger(name, i)) => (name.as_ref(), *i as usize % 2),
            Some(ElementId::Name(name)) => (name.as_ref(), 0),
            _ => return false,
        };
        let nested = |region: &ScrollHandle| region.max_offset().y > px(0.)
            && region.bounds().top() < t.body.bounds().bottom() && region.bounds().bottom() > t.body.bounds().top();
        let area = match name {
            "tag-path" | "tag-remove" => &t.targets,
            "tag-existing" if nested(&t.existing[field]) => &t.existing[field],
            "tag-token" if nested(&t.additions[field]) => &t.additions[field],
            "tag-apply" => return false,
            _ if name.starts_with("tag-scope") => &t.scope,
            _ if name.starts_with("tag-") => &t.body,
            _ => return false,
        };
        Self::scroll_area_key(area, key)
    }

    pub(in crate::work::tools) fn cbz_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = e.keystroke.key.as_str();
        let cmd = e.keystroke.modifiers.platform || e.keystroke.modifiers.control;
        if self.menu != Menu::None || cmd && key == "k" { return false; }
        let t = &self.work.tools.tags;
        let focus = [&t.search, &t.query, &t.values[0], &t.values[1]].iter().position(|f| f.focus_handle(cx).is_focused(w));
        if self.tag_composing(cx) { return true; }
        if focus.is_none() && !cmd && !e.keystroke.modifiers.alt && self.scroll_tags(key, e.keystroke.modifiers.shift, w) {
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        if e.is_held || t.samples_focus.is_focused(w) && key != "f" { return true; }
        if matches!(key, "enter" | "backspace" | "delete")
            && (t.targets_focus.is_focused(w) || self.toolbar_target(w).is_some_and(|(name, _)|
                matches!(name, "tag-path" | "tag-backup" | "tag-auto"))) { return true; }
        let t = &mut self.work.tools.tags;
        if key == "escape" && let Some(i @ 0..=1) = focus {
            let field = if i == 0 { &t.search } else { &t.query };
            if !field.read(cx).content.is_empty() { field.update(cx, |input, cx| input.reset(w, cx)); }
        } else if let Some(i @ 2..=3) = focus {
            let slot = i - 2;
            match key {
                "enter" | "," | "comma" => t.commit_field(slot, w, cx),
                "backspace" if t.values[slot].read(cx).content.is_empty() => t.pop_label(slot),
                _ => return true,
            }
        } else {
            match key {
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
