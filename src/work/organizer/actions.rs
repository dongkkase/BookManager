use super::*;
use unicode_normalization::UnicodeNormalization;

// Output paths have already been resolved as .cbr. Consume the container
// override once, without changing the saved extension or preferences.
pub(super) fn run_options(opts: &renamer::Options, legacy_cbr: &mut bool) -> renamer::Options {
    let mut current = opts.clone();
    if std::mem::take(legacy_cbr) && current.format == "cbr" { current.format = "zip".into(); }
    current
}

impl Desk {
    pub(crate) fn organizer_rule_menu(&mut self,menu:Menu,group:Option<usize>,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu == menu && self.work.organizer.group == group { return; }
        self.work.organizer.group=group;
        self.pop(menu,w,cx);
    }

    pub(super) fn organizer_rule(&mut self,i:usize,cx:&mut Context<Self>) {
        let state=&mut self.work.organizer;
        let q=&mut self.work.queues[0];
        if i < 3 {
            state.layout.path_rule(q, state.group, i);
            state.suggest_titles(q);
        } else if i == dialogs::PREVIOUS_TITLE {
            let mut applied = 0;
            if let Some(titles) = &state.titles {
                for index in state.layout.targets(q, state.group) {
                    applied += titles.apply(&mut q.files[index].org, true);
                }
            }
            if applied == 0 {
                self.message("이 폴더에 저장한 이전 책 제목이 없습니다.", cx);
                return;
            }
        } else {
            state.layout.action(q, state.group, i-3);
        }
        state.invalidate();
        cx.notify();
    }

    pub(crate) fn edit_organizer_path(&mut self, group: usize, w: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.work.organizer;
        let Some(item) = state.layout.groups.get(group) else { return; };
        let files = &self.work.queues[0].files;
        let target = &files[item.files[0]].org.target;
        let mixed = item.files.iter().any(|&i| files[i].org.target != *target);
        let value = if mixed { String::new() } else { target.to_string_lossy().into_owned() };
        state.input.update(cx, |input,cx| {
            input.placeholder = if mixed { interface::tr("저장 경로가 서로 다릅니다") } else { "" }.into();
            input.replace_selection(&value,w,cx);
        });
        state.path_edit = Some((group,value));
        state.input.focus_handle(cx).focus(w,cx);
        cx.notify();
    }

    pub(super) fn open_organizer_folder(&mut self, group: usize, w: &mut Window, cx: &mut Context<Self>) {
        let files = &self.work.queues[0].files;
        let Some(item) = self.work.organizer.layout.groups.get(group) else { return; };
        let target = &files[item.files[0]].org.target;
        if target.as_os_str().is_empty() || item.files.iter().any(|&i| files[i].org.target != *target) { return; }
        if self.automated {
            #[cfg(feature = "visual-checks")]
            { self.work.organizer.directory_requested = Some(target.clone()); }
            return;
        }
        self.open_explorer_directory(target.clone(), false, w, cx);
    }

    pub(super) fn organizer_clip(&mut self,group:usize,search:bool,cx:&mut Context<Self>) {
        let q=&self.work.queues[0];
        let files=&self.work.organizer.layout.groups[group].files;
        let target=&q.files[files[0]].org.target;
        if files.iter().any(|&i|q.files[i].org.target!=*target) {
            self.message("저장 경로가 여러 개입니다. 먼저 경로를 하나로 맞춰 주세요.",cx);
            return;
        }
        let Some(folder) = names::action_folder_name(target) else { self.message("검색할 폴더명이 없습니다.", cx); return; };
        let name = folder.nfc().collect::<String>();
        if search {
            let automated = self.automated;
            let task = cx.background_spawn(async move { !automated && crate::launch::search_everything(&name) });
            cx.spawn(async move |desk, cx| {
                if !task.await {
                    let _ = desk.update(cx, |s, cx| {
                        s.message("Everything 검색을 열지 못했습니다. Everything 설치 및 연결 설정을 확인해주세요.", cx);
                    });
                }
            }).detach();
        } else {
            if !self.automated { cx.write_to_clipboard(ClipboardItem::new_string(name.clone())); }
            let copied = !self.automated && cx.read_from_clipboard().and_then(|item| item.text()).as_ref() == Some(&name);
            self.message(if copied { "폴더명이 복사되었습니다." } else { "폴더명을 복사하지 못했습니다." }, cx);
        }
    }

    pub(super) fn organizer_names(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let state=&self.work.organizer;
        let q=&self.work.queues[0];
        let targets=state.layout.selected_volumes().map(|(i,j)|{
                let org=&q.files[i].org;
                let volume=&org.volumes[j];
                let suffix=volume.extension(&self.work.rename.opts.format);
                ((i,j),org.target.join(format!("{}.{suffix}",names::safe(&volume.name))))
            }).collect::<Vec<_>>();
        if targets.is_empty() {self.message("이름을 바꿀 하위 항목을 선택하세요.",cx);return;}
        self.rename_drafts(targets,w,cx);
    }

    pub(crate) fn apply_organizer_preview(&mut self,items:Vec<((usize,usize),String)>,w:&mut Window,cx:&mut Context<Self>) {
        if self.work.tab!=Tab::Organizer {return;}
        let q=&mut self.work.queues[0];
        let mut count=0;
        for ((i,j),text) in items {
            let path=Path::new(&text);
            let name=if intake::archive(&intake::ext(path)) {names::stem(path)} else {text};
            if crate::files::engine::valid(name.trim_end_matches('.'))
                && let Some(v)=q.files.get_mut(i).and_then(|f|f.org.volumes.get_mut(j)) {
                if v.name != name {
                    v.name = name;
                    v.naming = plan::Naming::Edited;
                }
                count+=1;
            }
        }
        self.work.organizer.layout.clear_selection();
        self.work.organizer.invalidate();
        self.close_folder_dialog(w, cx);
        self.message(crate::interface::translated!("{}개 출력 예정 이름을 변경했습니다.",number(count)),cx);
    }

    pub(super) fn run_organizer(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let state=&self.work.organizer;
        if !state.ready() || self.work_busy() {return;}
        let q=&self.work.queues[0];
        if q.checked==0 || q.revision!=state.seen || self.work.rename.opts.format!=state.format
            || self.work.rename.opts.flatten != state.flatten {return;}
        let mut items=vec![];
        for (i,file) in q.files.iter().enumerate().filter(|(_,file)|file.checked) {
            let Some(paths)=(0..file.org.volumes.len())
                .map(|j|state.outputs.get(&(i,j)).map(|v|v.path.clone())).collect::<Option<Vec<_>>>() else {return;};
            items.push(engine::Input{file:file.clone(),paths});
        }
        if !self.work_output_allowed(items.iter().flat_map(|v|std::iter::once(&v.file.path).chain(&v.paths)),cx) {return;}
        let opts = run_options(&self.work.rename.opts, &mut self.work.organizer.legacy_cbr);
        let link=self.lib.shared.clone().unwrap();
        self.work.organizer.result=None;
        self.work.organizer.invalidate();
        let wait = self.retire_previews(w,cx);
        let sources = items.iter().map(|item| item.file.path.clone()).collect::<Vec<_>>();
        self.run_reported_job("압축 평탄화", w, cx,
            move |p| {
                use crate::telemetry::{Activity, Fault, Feature, Outcome};
                let activity = Activity::start(Feature::Organizer, None);
                let result = wait(&p).and_then(|_| engine::run(items, &opts, &link, &profile::root(), &p));
                if result.as_ref().is_ok_and(|r| !r.failed.is_empty()) {
                    activity.end(Outcome::Failed, Some(Fault::Operation));
                    result
                } else {
                    activity.result(result, p.stopped())
                }
            },
            move |s, mut result, cancelled, w, cx| {
                if let Ok(saved) = &mut result {
                    if let Some(titles) = &mut saved.title_changes {
                        s.work.organizer.titles.get_or_insert_default().merge(std::mem::take(titles));
                    }
                    // Keep failed rows editable. Only committed changes invalidate other queues.
                    if saved.outputs.len() > saved.unchanged.len() {
                        s.reset_other_tasks(Tab::Organizer, cx);
                        s.files.completed = Some(saved.map.clone());
                        s.rescan(w, cx);
                    }
                }
                let report = dialogs::report(result, &sources, cancelled);
                if !report.cancelled && !report.entries.is_empty() { s.work_sound(); }
                s.work.organizer.result = Some(report);
                s.pop(Menu::OrgDone, w, cx);
            });
    }
}
