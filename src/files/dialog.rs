use super::*;
use preview::State;

impl Desk {
    pub(crate) fn filename_input(&self, w: &Window, cx: &Context<Self>) -> Div {
        let dialog = &self.files;
        let folder = dialog.sources[0].version.as_ref().is_some_and(|v| v.folder);
        let (title, message) = if folder {
            ("폴더 이름 변경", "새 폴더 이름을 입력하세요:")
        } else {
            ("파일 이름 변경", "새로운 파일 이름을 입력하세요 (확장자 포함):")
        };
        self.folder_input(title, message, &dialog.inputs[1], dialog.error.as_deref(), w, cx)
    }

    pub(crate) fn submit_filename(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.menu != Menu::Rename || !self.files.single_name()
            || self.files.inputs[1].read(cx).marked_range.is_some() { return; }
        self.preview_names(cx);
        if self.files.pending {
            self.files.submit = w.window_handle().downcast();
            return;
        }
        if self.files.error.is_some() { self.files.inputs[1].focus_handle(cx).focus(w, cx); return; }
        let state = self.files.preview.rows.first().map_or(State::Unavailable, |r| r.state);
        let folder = self.files.sources[0].version.as_ref().is_some_and(|v| v.folder);
        if self.files.inputs[1].read(cx).content.trim().is_empty() || state == State::Same && !folder {
            self.close_folder_dialog(w, cx);
        } else if state == State::Ready && self.lib.shared.is_some() {
            self.change_names(w, cx);
        } else {
            let problem = match state {
                State::Invalid => "사용할 수 없는 파일 이름입니다.",
                State::Same | State::Conflict => "이미 같은 이름이 있습니다.",
                _ => "파일 위치를 확인할 수 없습니다. 저장소 연결과 파일명을 확인하세요.",
            };
            self.files.error = Some(interface::tr(problem).to_owned());
            self.files.inputs[1].focus_handle(cx).focus(w, cx);
        }
        cx.notify();
    }

    pub(super) fn regex_toggle(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let previous=self.files.current(cx);
        let (old,new)=if previous.regex {
            if let Some((old,new,converted,replace))=&self.files.original
                && previous.old==*converted && previous.new==*replace {
                (old.clone(),new.clone())
            } else {
                let mut n=0;
                let pattern=regex::Regex::new(r"\(\.\*\??\)|\(\\d\+\)").unwrap();
                let old=pattern.replace_all(&previous.old,|_:&regex::Captures|{
                    n+=1;
                    format!("%{n}")
                }).into_owned();
                let new=regex::Regex::new(r"\\([0-9]+)").unwrap().replace_all(&previous.new,"%$1").into_owned();
                (old,new)
            }
        } else {
            let (old,new)=previous.as_regex();
            self.files.original=Some((previous.old,previous.new,old.clone(),new.clone()));
            (old,new)
        };
        if let Some(before) = self.files.before_folder.take() {
            self.files.before_folder = Some(if previous.regex {
                regex::Regex::new(r"\\([0-9]+)").unwrap().replace_all(&before, "%$1").into_owned()
            } else {
                Rule { old: self.files.inputs[0].read(cx).content.to_string(), new: before, ..Rule::default() }.as_regex().1
            });
        }
        self.files.mode.regex = !previous.regex;
        self.files.inputs[0].update(cx,|t,cx|t.set(&old,w,cx));
        self.files.inputs[1].update(cx,|t,cx|t.set(&new,w,cx));
        self.preview_names(cx);
    }


    pub(super) fn rename_preset(&mut self, preset: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(inferred) = self.files.inferred.as_deref() else { return };
        let (old, new) = if preset == 1 { ("%1 %2", "%2 %1") } else { (inferred, inferred) };
        for (input, value) in self.files.inputs.iter().zip([old, new, "1", "3", if preset == 0 { "2" } else { "3" }]) {
            input.update(cx, |field, cx| field.set(value, w, cx));
        }
        self.files.mode = Rule { sequence: preset == 0, ..Rule::default() };
        self.files.original = None;
        self.files.before_folder = None;
        self.files.position_open = None;
        self.preview_names(cx);
    }

    pub(super) fn rename_option(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let d = &mut self.files;
        match index {
            0 => d.mode.case = !d.mode.case,
            1 => return self.regex_toggle(w, cx),
            2 => {
                let value = if let Some(original) = d.before_folder.take() { original } else {
                    let parent = d.sources[0].parent();
                    if parent.is_empty() { return; }
                    let rule = d.current(cx);
                    let next = rule.use_parent(&parent);
                    d.before_folder = Some(rule.new);
                    next
                };
                d.inputs[1].update(cx, |field,cx| field.set(&value, w, cx));
            }
            3 => d.mode.pad = !d.mode.pad,
            _ => d.mode.sequence = !d.mode.sequence,
        }
        self.preview_names(cx);
    }

    pub(super) fn rename_position(&mut self, before: bool, cx: &mut Context<Self>) {
        self.files.mode.before = before;
        self.files.position_open = None;
        self.preview_names(cx);
        cx.notify();
    }

    pub(crate) fn rename_control_key(&mut self, key: &str, position: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.files.multi() || self.files.inputs.iter().any(|field| field.read(cx).marked_range.is_some()) { return false; }
        if let Some(before) = self.files.position_open {
            match key {
                "escape" => self.files.position_open = None,
                "tab" => { self.rename_position(before, cx); return false; }
                "enter" | "space" => self.rename_position(before, cx),
                "up" | "home" => self.files.position_open = Some(true),
                "down" | "end" => self.files.position_open = Some(false),
                _ => {}
            }
            return true;
        }
        if !matches!(key, "up" | "down") { return false; }
        if position {
            self.rename_position(key == "up", cx);
            return true;
        }
        for (index, min, max) in [(2, 0, 99_999), (3, 1, 4), (4, 1, 10)] {
            let input = &self.files.inputs[index];
            if input.focus_handle(cx).is_focused(w) {
                input.update(cx, |field,cx| {
                    let n = field.content.parse::<i32>().unwrap_or_default();
                    let value = n.saturating_add(if key == "up" { 1 } else { -1 }).clamp(min, max);
                    field.set(&value.to_string(), w, cx);
                });
                self.preview_names(cx);
                return true;
            }
        }
        false
    }

    pub fn rename_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.files.inputs.iter().any(|t| t.read(cx).marked_range.is_some()) { return; }
        match key {
            "escape" => self.close_folder_dialog(w, cx),
            "enter" if self.files.single_name() => self.submit_filename(w, cx),
            "enter" if self.files.inputs[1].focus_handle(cx).is_focused(w) => self.change_names(w, cx),
            _ => return,
        }
        cx.notify();
    }
}
