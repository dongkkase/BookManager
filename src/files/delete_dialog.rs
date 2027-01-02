use super::*;
use removal::{Action,Batch};

const PERMANENT_DETAIL: &str = "NAS·네트워크 드라이브 등에서는 휴지통 이동을 지원하지 않을 수 있습니다. 영구 삭제하면 폴더 내부의 모든 항목도 삭제되며, 운영체제의 휴지통에서 복원할 수 없습니다. 아래 대상과 오류를 확인하세요.";

impl Batch {
    fn prompt_text(&self) -> (&'static str, String) {
        let n = self.items.len();
        let folders = self.items.iter().filter(|item| item.version.folder).count();
        if self.action == Action::Permanent {
            ("휴지통으로 이동할 수 없음", interface::translated!("휴지통으로 옮기지 못한 {}개 항목을 영구 삭제하시겠습니까?", n))
        } else if self.folder_context && folders == 1 && n == 1 {
            ("폴더 삭제", interface::translated!("'{}' 폴더와 내부의 모든 파일을 삭제하시겠습니까?", engine::label(&self.items[0].path)))
        } else if folders != 0 {
            ("경고", interface::translated!("선택한 폴더 {}개와 파일 {}개를 삭제하시겠습니까? 폴더 내부의 모든 항목도 삭제됩니다.", folders, n-folders))
        } else {
            ("경고", interface::translated!("선택한 {}개의 파일을 정말 삭제하시겠습니까?", n))
        }
    }

    fn permanent_detail(&self) -> Option<String> {
        let mut detail = interface::tr(PERMANENT_DETAIL).to_owned();
        for (item, reason) in self.items.iter().zip(&self.failures) {
            detail.push_str(&format!("\n\n{}\n{}", item.path.display(), interface::tr(reason)));
            // Keep the scrollable file list when the platform alert cannot show all paths.
            if detail.len() > 4096 || detail.lines().count() > 18 { return None; }
        }
        (self.items.len() == self.failures.len()).then_some(detail)
    }
}

impl Desk {
    pub fn delete_key(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        // Tree rows use their context menu for file actions. A shortcut
        // here must not delete the focused folder or the list selection.
        if self.tree_focus.is_focused(w) {return;}
        let b=&self.browser;
        let Some(&entry)=b.selection.active.and_then(|i|b.entries.get(i)) else {return;};
        // The origin of a folder determines Back/Up, not the operation on its contents.
        match b.route {
            Route::Favorites=>self.remove_favorites(cx),
            Route::Recent => self.forget_recent(entry, w, cx),
            Route::Collections=>{
                if let Entry::Collection(id)=entry {self.prompt_collection_delete(id, w, cx);}
            }
            Route::Want=>self.save_wishes(entry,false,w,cx),
            Route::Collection(id)=>self.exclude_members(id,entry,w,cx),
            Route::Folder(_)|Route::All=>self.delete_target(Some(entry),w,cx),
            _=>{}
        }
    }

    pub fn reconcile_deletions(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.delete_target(None,w,cx);
    }

    pub fn delete_target(&mut self,target:Option<Entry>,w:&mut Window,cx:&mut Context<Self>) {
        self.confirm_delete(target, self.tree_focus.is_focused(w), w, cx);
    }

    pub(crate) fn can_trash_folder(&self, id: usize, single: bool) -> bool {
        self.lib.folders[id].path.file_name().is_some() && (!self.contains_library(id)
            || !single && self.browser.route == Route::Favorites && self.lib.shared.is_some()
                && self.lib.roots.contains(&id) && self.lib.favorites.contains(&id))
    }

    pub(crate) fn confirm_delete(&mut self, target: Option<Entry>, single: bool, w: &mut Window, cx: &mut Context<Self>) {
        if !self.writable_files() {
            self.message("읽기 전용 서재에서는 파일을 삭제할 수 없습니다.",cx);
            return;
        }
        let link = self.lib.shared.clone();
        if self.opening_book || self.tracking_reader || self.audio.is_some() {
            self.message("열어 둔 책과 오디오 플레이어를 닫아 주세요.",cx);
            return;
        }
        let selection=self.browser.selection.active;
        let mut paths=Vec::new();
        let mut favorite_roots = std::collections::HashSet::new();
        let mut browsed = std::collections::HashSet::new();
        if let Some(entry)=target {
            let entries=if single {vec![entry]}
                else {catalog::Picker::selected(entry,&self.browser,&self.lib)};
            for e in entries {
                match e {
                    Entry::Book(i) if i < self.lib.registered().len() || !self.browser.route.reading_list()=>{
                        if let Some(path) = self.lib.path(i) {
                            if i >= self.lib.registered().len() { browsed.insert(path.clone()); }
                            paths.push(path);
                        }
                    }
                    Entry::Folder(i) if self.can_trash_folder(i, single) => {
                        let path = self.lib.folders[i].path.clone();
                        if self.lib.roots.contains(&i) { favorite_roots.insert(path.clone()); }
                        if self.lib.folders[i].transient { browsed.insert(path.clone()); }
                        paths.push(path);
                    }
                    _=>{self.message("등록 루트와 상위 폴더를 제외하고 선택하세요.",cx);return;}
                }
            }
        }
        self.run_job("삭제 대상 확인",w,cx,move|progress|{
            if let Some(batch) = match &link {
                Some(link) => link.pending_removals(&profile::root())?,
                None => shared::pending_local_removals(&profile::root())?,
            } { return Ok(batch); }
            anyhow::ensure!(target.is_some(),"정리할 삭제 기록이 없습니다.");
            let mut batch=Batch::prepare(paths,&progress)?;
            for item in &mut batch.items {
                item.favorite_root = favorite_roots.contains(&item.path);
                item.browsed = browsed.contains(&item.path);
            }
            batch.selection=selection;
            batch.folder_context = single && matches!(target, Some(Entry::Folder(_)));
            Ok(batch)
        },|s,batch,w,cx|s.present_delete(batch,w,cx));
    }

    fn present_delete(&mut self,batch:Batch,w:&mut Window,cx:&mut Context<Self>) {
        self.files.deletion = Some(batch);
        self.pop(Menu::DeleteFiles,w,cx);
        if self.automated || self.files.confirming || self.menu != Menu::DeleteFiles { return; }
        let Some(batch) = &self.files.deletion else { return };
        if !matches!(batch.action, Action::Trash | Action::Permanent) || !batch.errors.is_empty() { return; }
        let (title, message) = batch.prompt_text();
        let (detail, buttons) = if batch.action == Action::Permanent {
            let Some(detail) = batch.permanent_detail() else { return };
            (Some(detail), ["취소", "영구 삭제"])
        } else { (None, ["아니오", "예"]) };
        let Some(reply) = popup::question(w, interface::tr(title), &message, detail.as_deref(), buttons, cx) else { return };
        let generation = self.generation;
        let pending = self.files.deletion.take();
        self.files.confirming = true;
        cx.spawn_in(w, async move |desk, cx| {
            let approved = reply.await;
            let _ = desk.update_in(cx, |s,w,cx| {
                s.files.confirming = false;
                cx.notify();
                if s.menu != Menu::DeleteFiles { return; }
                if approved && generation == s.generation && !s.opening_book && !s.tracking_reader && s.audio.is_none() {
                    s.files.deletion = pending;
                    s.apply_deletion(w,cx);
                } else { s.close_folder_dialog(w,cx); }
            });
        }).detach();
    }

    pub(super) fn apply_deletion(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if !self.writable_files() { return; }
        let link = self.lib.shared.clone();
        let folders = self.lib.connections();
        let Some(batch)=self.files.deletion.take() else {return;};
        let title=match batch.action {
            Action::Report=>return,
            Action::Trash=>"휴지통으로 이동",
            Action::Permanent=>"영구 삭제",
            Action::Reconcile=>"삭제된 경로 정리",
        };
        let test=self.automated;
        if test {
            let root=profile::root().parent().unwrap().join("books");
            if !runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false)
                || batch.action!=Action::Trash || batch.items.iter().any(|m|!m.path.starts_with(&root)) {
                self.menu=Menu::None;
                return;
            }
        }
        let earlier=batch.count;
        self.run_job(title,w,cx,move|progress|{
            let root=profile::root();
            let recycle = |item: &removal::Item| {
                if test {
                    let bucket=root.join("mock-trash");
                    profile::ensure_private(&bucket)?;
                    if item.path.extension().is_some_and(|ext|ext=="pdf") {
                        anyhow::bail!("시험용 휴지통 실패");
                    }
                    return engine::move_exclusive(&item.path,&bucket.join(item.path.file_name().unwrap()));
                }
                trash::send(&item.path)
            };
            match &link {
                Some(link) => link.remove_paths(&root, batch, &progress, recycle),
                None => shared::remove_local_paths(&folders, &root, batch, &progress, recycle),
            }
        },move|s,(batch,gone),w,cx|{
            if batch.count>earlier {
                s.work.prune(&gone);
                s.workspace.favorites.retain(|p,_|!gone.includes(p));
                s.workspace.wishes.retain(|p,_|!gone.includes(p));
                if let Some(paths)=&mut s.workspace.path_history {paths.retain(|p|!gone.includes(p));}
                s.workspace.changed=true;
                if let Route::Folder(id) = s.browser.route {
                    let path = &s.lib.folders[id].path;
                    if gone.includes(path) {
                        let parent = path.ancestors().skip(1).find(|p| !gone.includes(p));
                        s.files.path_result = Some(PathResult { move_origin: parent.map(|p| p.to_owned()), ..Default::default() });
                    }
                }
                s.files.deleted=Some(batch);
                s.reload_after_file_action(w,cx);
            } else {s.present_delete(batch,w,cx);}
        });
    }

    pub fn after_file_deletion(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(batch)=self.files.deleted.take() else {return;};
        if let Some((_, fallback)) = &mut self.navigation.restore_disk {
            *fallback = batch.selection;
        } else if self.browser.selection.indices.is_empty() && let Some(index)=batch.selection
            && let Some(last)=self.browser.entries.len().checked_sub(1) {
            self.choose(index.min(last),false,false,w,cx);
            self.reveal(index.min(last),ScrollStrategy::Nearest);
        }
        if batch.action==Action::Report && batch.errors.is_empty() && batch.skipped==0 {
            self.message(crate::interface::translated!("삭제한 항목 {}개를 서재에서 정리했습니다.",number(batch.count)),cx);
        } else {self.present_delete(batch,w,cx);}
    }

    pub fn delete_title(&self)->&'static str {
        match self.files.deletion.as_ref().map(|b|b.action) {
            Some(Action::Trash | Action::Permanent) => self.files.deletion.as_ref().unwrap().prompt_text().0,
            Some(Action::Reconcile)=>"완료되지 않은 삭제 기록 정리",
            _=>"삭제 결과",
        }
    }

    pub fn delete_view(&self,cx:&Context<Self>)->Div {
        let Some(batch)=&self.files.deletion else {return div();};
        let c=self.c;
        let warning=if c.dark {0xff9289} else {0xbb2929};
        let n=batch.items.len();
        let folders=batch.items.iter().filter(|item|item.version.folder).count();
        let permanent=batch.action==Action::Permanent;
        let report=batch.action==Action::Report;
        let summary=if report {crate::interface::translated!("삭제 {}개  ·  실패 {}개  ·  건너뜀 {}개",
            number(batch.count),number(batch.errors.len()),number(batch.skipped))}
            else {crate::interface::translated!("파일 {}개 · 폴더 {}개{}",number(n-folders),number(folders),
                if folders>0 {"  ·  폴더 안의 모든 항목 포함"} else {""})};
        let (body,action)=match batch.action {
            Action::Trash=>("","예"),
            Action::Permanent=>(PERMANENT_DETAIL,"영구 삭제"),
            Action::Reconcile=>("디스크에서 이미 사라진 경로만 서재에서 정리합니다. 추가로 삭제하는 파일은 없습니다.","기록 정리"),
            Action::Report=>("완료된 항목만 서재에 반영했습니다. 접근 권한과 파일 상태를 확인하세요.",""),
        };
        let mut panel=col().p(px(12.)).w_full().gap(px(12.)).flex_none()
            .child(row().gap(px(7.)).child(icon("Trash2",17.,warning))
                .child(label(summary,14.,660.,if permanent {warning} else {c.ink})))
            .when(matches!(batch.action, Action::Trash | Action::Permanent), |n| n.child(
                label(batch.prompt_text().1,12.5,600.,if permanent {warning} else {c.ink}).whitespace_normal()))
            .when(!body.is_empty(), |n| n.child(label(body,12.5,550.,if permanent {warning} else {c.muted}).whitespace_normal()));
        if permanent {
            panel=panel.child(label(crate::interface::translated!("이미 이동한 항목 {}개는 서재에 반영했습니다.",number(batch.count)),12.,560.,c.muted));
        }
        let rows=n+batch.errors.len();
        let list=uniform_list("deletion-items",rows,cx.processor(move|s,range:std::ops::Range<usize>,_,_|{
            range.filter_map(|i|{
                let batch=s.files.deletion.as_ref()?;
                let mut row_view=col().w_full().h(px(58.)).justify_center().px(px(10.)).gap(px(2.))
                    .border_b_1().border_color(rgb(c.line));
                if let Some(item)=batch.items.get(i) {
                    row_view=row_view.child(row().w_full().gap(px(6.))
                        .child(icon(if item.version.folder {"Folder"} else {"File"},13.,c.muted))
                        .child(line(engine::label(&item.path),12.,630.,c.ink).flex_1())
                        .when_some(batch.failures.get(i),|v,why|v.child(line(why.clone(),11.5,540.,warning).max_w(px(255.)))))
                        .child(crate::style::scroll::Area(row().id(("delete-path",i)).w_full().overflow_x_scroll()
                            .child(label(item.path.to_string_lossy().nfc().collect::<String>(),11.,520.,c.muted).flex_none())));
                } else {
                    row_view=row_view.child(line(batch.errors.get(i-n)?.clone(),12.,550.,warning));
                }
                Some(row_view)
            }).collect::<Vec<_>>()
        })).h(px((rows as f32*58.).clamp(58.,280.))).w_full();
        panel=panel.child(div().flex_none().w_full().bg(rgb(c.soft)).rounded(px(7.)).overflow_hidden().child(list));
        let mut actions=row().w_full().gap(px(8.)).child(grow())
            .child(button(outline(c).child(label(if report {"닫기"} else if batch.action == Action::Trash { "아니오" } else {"취소"},12.,630.,c.accent)),"delete-cancel",c,cx,
                |s,w,cx|{s.menu=Menu::None;s.focus.focus(w,cx);}));
        if !report && n>0 {
            actions=actions.child(button(outline(c).child(label(action,12.,620.,warning)),"delete-apply",c,cx,Self::apply_deletion));
        }
        panel.child(actions)
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Batch, interface, removal};

    #[test]
    fn file_deletion_uses_the_list_warning_in_each_language() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let batch = Batch {
            items: vec![removal::Item::capture(file.path().canonicalize().unwrap()).unwrap()],
            ..Batch::default()
        };
        for (lang, (title, message)) in [
            ("경고", "선택한 1개의 파일을 정말 삭제하시겠습니까?"),
            ("Warning", "Are you sure you want to delete 1 files?"),
            ("警告", "選択した1個のファイルを本当に削除しますか？"),
        ].into_iter().enumerate() {
            interface::with_language(lang, || {
                let (label, text) = batch.prompt_text();
                assert_eq!((interface::tr(label), text.as_str()), (title, message));
            });
        }
    }

    #[test]
    fn folder_deletion_names_the_tree_target_and_counts_list_entries() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().canonicalize().unwrap().join("Series");
        std::fs::create_dir(&folder).unwrap();
        let mut batch = Batch {
            items: vec![removal::Item::capture(folder).unwrap()],
            ..Batch::default()
        };
        let (title, message) = batch.prompt_text();
        assert_eq!(title, "경고");
        assert_eq!(message, "선택한 폴더 1개와 파일 0개를 삭제하시겠습니까? 폴더 내부의 모든 항목도 삭제됩니다.");
        batch.folder_context = true;
        let (title, message) = batch.prompt_text();
        assert_eq!(title, "폴더 삭제");
        assert_eq!(message, "'Series' 폴더와 내부의 모든 파일을 삭제하시겠습니까?");
        batch.action = Action::Permanent;
        assert_eq!(batch.prompt_text().0, "휴지통으로 이동할 수 없음");
    }
}
