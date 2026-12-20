use super::*;

impl Desk {
    pub(super) fn rename_one(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        let tool=&mut self.work.tools.optimizer;
        let Some(row)=tool.list.rows.get(i) else {return;};
        if tool.modified() {return;}
        tool.active=Some(i);
        let field=tool.edit.clone();
        let text=row.next.clone();
        self.pop(Menu::OptimizeEdit(i),w,cx);
        field.update(cx,|t,cx|t.select_name(&text,false,w,cx));
        field.focus_handle(cx).focus(w,cx);
    }

    pub(super) fn optimizer_edit_ok(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        let tool=&self.work.tools.optimizer;
        if self.menu!=Menu::OptimizeEdit(i) || tool.modified() {return;}
        let Some(mut row)=tool.list.rows.get(i).cloned() else {return;};
        row.next=tool.edit.read(cx).content.to_string();
        if !names::valid(&row.name,&row.next) {
            self.message("확장자를 유지하고 파일명과 길이를 확인하세요.",cx);
            return;
        }
        self.run_atomic("변경할 이름을 확인하고 있습니다",w,cx,move ||{
            row.state=row.examine();
            row.checked=row.state==State::Ready;
            Ok(row)
        },move |s,row,_,_|{
            let tool=&mut s.work.tools.optimizer;
            tool.list.rows[i]=row;
            tool.rebuild();
        });
    }

    pub(super) fn confirm_optimize(&mut self,undo:bool,w:&mut Window,cx:&mut Context<Self>) {
        let t=&self.work.tools.optimizer;
        if undo && t.undo.is_none() || !undo && (t.modified() || t.checked==0) {return;}
        let paths=if self.automated {t.list.rows.iter().filter(|r|r.checked).map(|r|r.path.clone()).collect()} else {Vec::new()};
        if !self.work_output_allowed(paths.iter(),cx) {return;}
        self.pop(Menu::OptimizeConfirm(undo),w,cx);
    }

    pub(super) fn run_optimizer(&mut self,undo:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu!=Menu::OptimizeConfirm(undo) {return;}
        let tool=&self.work.tools.optimizer;
        if !undo && (tool.modified() || tool.checked==0) {return;}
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
                logs.push((item.to.clone(),format!("{}  →  {}",filename(&item.from),filename(&item.to)),true));
                ignored.remove(&item.from);
            }
            let saved=result.saved.len();
            let failures=result.errors.len();
            logs.extend(result.errors.into_iter().map(|(path,message)|(path,message,false)));
            if result.map.cleanup_warning {logs.push((root.clone(),crate::interface::tr("남은 복구 기록을 확인하세요.").into(),false));}
            let report=Report{title:crate::interface::translated!("{}  ·  완료 {}개  ·  실패 {}개",crate::interface::tr(title),number(saved),number(failures)),
                logs,stopped:result.stopped};
            let next_id=if saved==0 {expected} else {result.id};
            p.mark("검사 목록 갱신","",0,0);
            let fresh=Listing::scan(&roots,&rules,&ignored,previous,&Progress::default());
            Ok((next_id,report,result.map,versions,saved,roots,fresh))
        },move |s,(id,report,map,versions,saved,roots,fresh),w,cx|{
            if saved>0 {
                s.reconnect_paths(map,&versions,w,cx);
                s.work_sound();
            }
            let tool=&mut s.work.tools.optimizer;
            tool.paths=roots;
            tool.undo=id;
            tool.report=Some(report);
            if let Ok(list)=fresh {
                tool.list=list;
                tool.stale=false;
                tool.active=None;
                tool.layout();
            } else {tool.stale=true;}
            s.pop(Menu::OptimizeLog(false),w,cx);
        });
    }

    pub(in crate::work::tools) fn optimizer_key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let tool=&mut self.work.tools.optimizer;
        let key=e.keystroke.key.as_str();
        let mods=e.keystroke.modifiers;
        let cmd=mods.platform || mods.control;
        if matches!(self.menu,Menu::OptimizeEdit(_)|Menu::OptimizeConfirm(_)|Menu::OptimizeClear|Menu::OptimizeLog(_)) {
            if let Menu::OptimizeEdit(_)=self.menu && tool.edit.read(cx).marked_range.is_some() {return true;}
            if key=="escape" {self.dismiss_tool_menu(w,cx);}
            else if key=="enter" && !e.is_held {
                match self.menu {
                    Menu::OptimizeEdit(i)=>self.optimizer_edit_ok(i,w,cx),
                    Menu::OptimizeConfirm(undo)=>self.run_optimizer(undo,w,cx),
                    Menu::OptimizeClear=>self.clear_optimizer(w,cx),
                    _=>self.dismiss_tool_menu(w,cx),
                }
            } else if matches!(self.menu,Menu::OptimizeEdit(_)) {return true;}
        } else if self.menu!=Menu::None {return false;}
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
                "escape" if !e.is_held=>self.tool_back(w,cx),
                "z" if cmd && !e.is_held=>self.confirm_optimize(true,w,cx),
                "s" if cmd && !e.is_held=>self.confirm_optimize(false,w,cx),
                "f5" if !e.is_held=>self.start_name_scan(vec![],false,w,cx),
                _ if tool.modified()=>{},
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
                        tool.page=n/PAGE;
                        tool.scroll.scroll_to_item(n%PAGE,ScrollStrategy::Nearest);
                    }
                }
                _=>{}
            }
        }
        cx.notify();
        cx.stop_propagation();
        true
    }

    pub(super) fn clear_optimizer(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.work.tools.optimizer.clear();
        self.dismiss_tool_menu(w,cx);
    }
}
