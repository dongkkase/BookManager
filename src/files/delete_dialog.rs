use super::*;
use removal::{Action,Batch};

impl Desk {
    pub fn delete_key(&mut self,key:&str,w:&mut Window,cx:&mut Context<Self>) {
        // Tree rows use their context menu for file actions. A shortcut
        // here must not delete the focused folder or the list selection.
        if self.tree_focus.is_focused(w) {return;}
        let b=&self.browser;
        let Some(&entry)=b.selection.active.and_then(|i|b.entries.get(i)) else {
            if key=="backspace" {self.history(false,w,cx);}
            return;
        };
        match self.list_origin().unwrap_or(b.route) {
            Route::Favorites=>self.remove_favorites(cx),
            Route::Recent if self.lib.shared.is_some()=>{
                self.progress_targets=catalog::Picker::selected(entry,b,&self.lib).into_iter()
                    .filter_map(|e|e.book(&self.lib)).collect();
                if !self.progress_targets.is_empty() {self.pop(Menu::ForgetReading,w,cx);}
            }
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

    pub(crate) fn confirm_delete(&mut self, target: Option<Entry>, single: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(link)=self.lib.shared.clone() else {
            self.message("읽기 전용 서재에서는 파일을 삭제할 수 없습니다.",cx);
            return;
        };
        if self.opening_book || self.tracking_reader || self.audio.is_some() {
            self.message("열어 둔 책과 오디오 플레이어를 닫아 주세요.",cx);
            return;
        }
        let selection=self.browser.selection.active;
        let mut paths=Vec::new();
        if let Some(entry)=target {
            let entries=if single {vec![entry]}
                else {catalog::Picker::selected(entry,&self.browser,&self.lib)};
            for e in entries {
                match e {
                    Entry::Book(i) if i<self.lib.registered().len()=>{
                        if let Some(path)=self.lib.path(i) {paths.push(path);}
                    }
                    Entry::Folder(i) if !self.lib.folders[i].transient && !self.lib.roots.contains(&i)=>paths.push(self.lib.folders[i].path.clone()),
                    _=>{self.message("등록 루트와 서재 밖 항목은 제외하고 선택하세요.",cx);return;}
                }
            }
        }
        self.run_job("삭제 대상 확인",w,cx,move|progress|{
            if let Some(batch)=link.pending_removals(&profile::root())? {return Ok(batch);}
            anyhow::ensure!(target.is_some(),"정리할 삭제 기록이 없습니다.");
            let mut batch=Batch::prepare(paths,&progress)?;
            batch.selection=selection;
            Ok(batch)
        },|s,batch,w,cx|s.present_delete(batch,w,cx));
    }

    fn present_delete(&mut self,batch:Batch,w:&mut Window,cx:&mut Context<Self>) {
        self.files.deletion=Some(batch);
        self.pop(Menu::DeleteFiles,w,cx);
    }

    pub(super) fn apply_deletion(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(link)=self.lib.shared.clone() else {return;};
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
            link.remove_paths(&root,batch,&progress,|item|{
                if test {
                    let bucket=root.join("mock-trash");
                    profile::ensure_private(&bucket)?;
                    if item.path.extension().is_some_and(|ext|ext=="pdf") {
                        anyhow::bail!("시험용 휴지통 실패");
                    }
                    return engine::move_exclusive(&item.path,&bucket.join(item.path.file_name().unwrap()));
                }
                trash::send(&item.path)
            })
        },move|s,(batch,gone),w,cx|{
            if batch.count>earlier {
                s.work.prune(&gone);
                s.workspace.favorites.retain(|p,_|!gone.includes(p));
                s.workspace.wishes.retain(|p,_|!gone.includes(p));
                if let Some(paths)=&mut s.workspace.path_history {paths.retain(|p|!gone.includes(p));}
                s.workspace.changed=true;
                s.files.deleted=Some(batch);
                s.rescan(w,cx);
            } else {s.present_delete(batch,w,cx);}
        });
    }

    pub fn after_file_deletion(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(batch)=self.files.deleted.take() else {return;};
        if self.browser.selection.indices.is_empty() && let Some(index)=batch.selection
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
            Some(Action::Trash)=>"휴지통으로 이동할까요?",
            Some(Action::Permanent)=>"휴지통 이동 실패 · 영구 삭제 확인",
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
            Action::Trash=>("실제 파일을 휴지통으로 이동합니다. 두 앱의 서재와 목록, 최근 읽음에서 제거합니다.","휴지통으로 이동"),
            Action::Permanent=>("아래에서 휴지통으로 이동하지 못한 항목만 영구 삭제합니다. 되돌릴 수 없습니다.","영구 삭제"),
            Action::Reconcile=>("디스크에서 이미 사라진 경로만 서재에서 정리합니다. 추가로 삭제하는 파일은 없습니다.","기록 정리"),
            Action::Report=>("완료된 항목만 서재에 반영했습니다. 접근 권한과 파일 상태를 확인하세요.",""),
        };
        let mut panel=col().p(px(12.)).w_full().gap(px(12.)).flex_none()
            .child(row().gap(px(7.)).child(icon("Trash2",17.,warning))
                .child(label(summary,14.,660.,if permanent {warning} else {c.ink})))
            .child(label(body,12.5,550.,if permanent {warning} else {c.muted}).whitespace_normal());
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
                        .child(row().id(("delete-path",i)).w_full().overflow_x_scroll()
                            .child(label(item.path.to_string_lossy().nfc().collect::<String>(),11.,520.,c.muted).flex_none()));
                } else {
                    row_view=row_view.child(line(batch.errors.get(i-n)?.clone(),12.,550.,warning));
                }
                Some(row_view)
            }).collect::<Vec<_>>()
        })).h(px((rows as f32*58.).clamp(58.,280.))).w_full();
        panel=panel.child(div().flex_none().w_full().bg(rgb(c.soft)).rounded(px(7.)).overflow_hidden().child(list));
        let mut actions=row().w_full().gap(px(8.)).child(grow())
            .child(button(outline(c).child(label(if report {"닫기"} else {"취소"},12.,630.,c.accent)),"delete-cancel",c,cx,
                |s,w,cx|{s.menu=Menu::None;s.focus.focus(w,cx);}));
        if !report && n>0 {
            actions=actions.child(button(outline(c).child(label(action,12.,620.,warning)),"delete-apply",c,cx,Self::apply_deletion));
        }
        panel.child(actions)
    }
}
