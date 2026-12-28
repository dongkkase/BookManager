use super::*;

impl Desk {
    pub(super) fn rename_one(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        self.commit_name_edit(cx);
        let tool = &mut self.work.tools.optimizer;
        let Some(row) = tool.list.rows.get(i) else { return; };
        if tool.modified() { return; }
        let text = row.next.clone();
        let field = tool.edit.clone();
        tool.editing = Some(i);
        tool.active = Some(i);
        let focus = field.focus_handle(cx);
        field.update(cx, |t, cx| t.set(&text, w, cx));
        focus.focus(w, cx);
        cx.notify();
    }

    pub(super) fn commit_name_edit(&mut self, cx: &mut Context<Self>) {
        let tool = &mut self.work.tools.optimizer;
        let Some(i) = tool.editing.take() else { return; };
        cx.notify();
        if tool.modified() { return; }
        let Some(row) = tool.list.rows.get_mut(i) else { return; };
        let value = tool.edit.read(cx).content.as_ref();
        if value == row.next { return; }
        row.next = value.into();
        row.checked = false;
        if !names::valid(&row.name, value) || row.name == value {
            row.state = if row.name == value { State::Unchanged } else { State::Invalid };
            tool.rebuild();
            return;
        }
        // A second edit or a new scan can supersede the disk check.
        tool.revision = tool.revision.wrapping_add(1);
        let token = State::Checking(tool.revision);
        row.state = token;
        let target = row.clone();
        tool.rebuild();
        cx.spawn(async move |view, cx| {
            let state = cx.background_spawn(async move { target.examine() }).await;
            let _ = view.update(cx, |s, cx| {
                let t = &mut s.work.tools.optimizer;
                let Some(row) = t.list.rows.iter_mut().find(|r| r.state == token) else { return; };
                row.state = state;
                row.checked = state == State::Ready;
                t.rebuild();
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn run_optimizer(&mut self, undo: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.commit_name_edit(cx);
        let tool = &self.work.tools.optimizer;
        if tool.checking || self.menu != Menu::None || self.work_busy() { return; }
        if undo && tool.undo.is_none() || !undo && (tool.modified() || tool.checked == 0) { return; }
        let paths = if self.automated { tool.list.rows.iter().filter(|r| r.checked).map(|r| r.path.clone()).collect() } else { Vec::new() };
        if !self.work_output_allowed(paths.iter(), cx) { return; }
        let tool = &self.work.tools.optimizer;
        let expected=tool.undo.clone();
        let roots=tool.paths.clone();
        let mut ignored=tool.ignored.clone();
        let previous=tool.list.rows.clone();
        let rules=tool.previous.clone().unwrap_or_else(||tool.rules.clone());
        let Some(link)=self.lib.shared.clone() else {return;};
        let root=profile::root();
        let automated=self.automated;
        let title=if undo {"파일명 복원"} else {"파일명 변경"};
        self.run_job(title,w,cx,move |p|{
            let (changes,id)=if undo {
                let (id,rows)=link.undo_paths(&root)?;
                ensure!(expected.as_ref()==Some(&id),"다른 이름 변경이나 이동이 기록되어 이 작업을 취소할 수 없습니다.");
                (rows,Some(id))
            } else {
                (previous.iter().filter(|v|v.checked && v.valid()).map(scan::Row::change).collect(),None)
            };
            if automated {
                let allowed=root.parent().context("테스트 경로 오류")?.join("books");
                ensure!(runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>())? &&
                    changes.iter().all(|r|r.from.starts_with(&allowed) && r.to.starts_with(&allowed)),"테스트 서재를 확인하세요.");
            }
            let plan=Plan::new(changes);
            let result=link.optimize_names(&root,&plan,id.as_deref(),&p)?;
            let mut logs=Vec::new();
            let mut versions=HashMap::new();
            let mut roots=roots;
            for path in &mut roots {result.map.update(path);}
            for item in &result.saved {
                if let Ok(Some(version))=import::identity(&item.to) {versions.insert(snapshot::key(&item.to),version);}
                logs.push(LogEntry::line(&item.to, Outcome::Saved, format!("{} → {}", item.from.display(), item.to.display())));
                ignored.remove(&item.from);
            }
            let saved=result.saved.len();
            let failures=result.errors.len();
            for (path, message) in result.errors {
                logs.push(LogEntry::line(&path, Outcome::Error, format!("{}\n{message}", path.display())));
            }
            if result.map.cleanup_warning {
                logs.push(LogEntry::new(&root, Outcome::Error, interface::tr("남은 복구 기록을 확인하세요.")));
            }
            for change in plan.rows.iter().skip(plan.rows.len() - result.stopped) {
                logs.push(LogEntry::line(&change.from, Outcome::Skipped,
                    format!("{}\n{}", change.from.display(), interface::tr("작업 중단"))));
            }
            let mut report = Report::new("파일명 작업 결과", logs);
            let counts = interface::translated!("{}  ·  완료 {}개  ·  실패 {}개",interface::tr(title),number(saved),number(failures));
            report.summary = interface::translated!("{}  ·  중단 {}개", counts, number(result.stopped));
            report.cancelled = result.stopped > 0;
            let next_id=if saved==0 {expected} else {result.id};
            p.mark("검사 목록 갱신","",0,0);
            let fresh=Listing::scan(&roots,&rules,&ignored,previous,&Progress::default());
            Ok((next_id,report,result.map,versions,saved,roots,fresh))
        },move |s,(id,report,map,versions,saved,roots,fresh),w,cx|{
            if saved>0 {
                s.reconnect_paths(map,&versions,w,cx);
                if !undo && !report.cancelled { s.work_sound(); }
            }
            let tool=&mut s.work.tools.optimizer;
            tool.paths=roots;
            tool.undo=id;
            let restored = undo && tool.undo.is_none() && report.entries.iter().all(|e| e.kind == Outcome::Saved);
            if !undo {
                tool.report = Some(report);
            } else if !restored {
                tool.undo_notice = Some(report);
            }
            if let Ok(list)=fresh {
                tool.list=list;
                tool.stale=false;
                tool.active=None;
                tool.layout();
            } else {tool.stale=true;}
            if restored {
                s.message("이름 변경이 취소되었습니다.", cx);
            } else {
                s.pop(Menu::OptimizeLog(false),w,cx);
            }
        });
    }

    pub(in crate::work::tools) fn optimizer_key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let tool=&mut self.work.tools.optimizer;
        let key=e.keystroke.key.as_str();
        let mods=e.keystroke.modifiers;
        let cmd=mods.platform || mods.control;
        if self.menu != Menu::None { return false; }
        if tool.table_focus.is_focused(w) && !cmd && layout::scroll_key(&tool.scroll, key) {
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        if let Some(i) = tool.editing && tool.edit.focus_handle(cx).is_focused(w) {
            if tool.edit.read(cx).marked_range.is_some() || !matches!(key, "escape" | "enter") { return true; }
            if !e.is_held {
                if key == "escape" { tool.editing = None; } else { self.commit_name_edit(cx); }
                self.focus.focus(w, cx);
                self.restore_name_button(i, w, cx);
            }
        }
        else if tool.custom.focus_handle(cx).is_focused(w) {
            if tool.custom.read(cx).marked_range.is_some() {return true;}
            match key {
                "escape"=>self.focus.focus(w,cx),
                "enter" if !e.is_held=>self.start_name_scan(vec![],false,w,cx),
                _=>return true,
            }
        } else {
            match key {
                "k" if cmd=>return false,
                "o" if cmd=>self.choose_work_files(false,w,cx),
                "escape" if !e.is_held=>self.focus.focus(w,cx),
                "f5" if !e.is_held=>self.start_name_scan(vec![],false,w,cx),
                _ if tool.modified() || tool.checking => {},
                "a" if cmd && !e.is_held=>tool.select(None),
                "space" if !e.is_held=>if let Some(i)=tool.active {tool.select(Some(Line::Item(i)));},
                "backspace"|"delete" if !e.is_held=>tool.exclude(None),
                "enter" if !e.is_held=>if let Some(i)=tool.active {self.rename_one(i,w,cx);},
                "pagedown"=>tool.show(tool.page+1),
                "pageup"=>tool.show(tool.page.saturating_sub(1)),
                "up"|"down"|"home"|"end"=>{
                    let lines=&tool.lines;
                    let reverse=matches!(key,"up"|"end");
                    let mut index=tool.active.and_then(|active|lines.iter().position(|v|matches!(v,Line::Item(i) if *i==active)));
                    if key=="home" || key=="end" {index=None;}
                    let next=if reverse {(0..index.unwrap_or(lines.len())).rev().find(|n|matches!(lines[*n],Line::Item(_)))}
                        else {(index.map_or(0,|i|i+1)..lines.len()).find(|n|matches!(lines[*n],Line::Item(_)))};
                    if let Some(n)=next && let Line::Item(i)=lines[n] {
                        tool.active=Some(i);
                        tool.page = tool.pages.partition_point(|start| *start <= n) - 1;
                        tool.scroll.scroll_to_item(n - tool.pages[tool.page]);
                    }
                }
                _=>{}
            }
        }
        cx.notify();
        cx.stop_propagation();
        true
    }
}
