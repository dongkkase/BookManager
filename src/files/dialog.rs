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
        } else if !folder && state == State::Conflict {
            self.close_folder_dialog(w, cx);
            self.message(interface::tr("동일한 이름의 파일이 이미 존재합니다."), cx);
        } else if state == State::WrongExtension || folder && matches!(state, State::Same | State::Conflict) {
            self.close_folder_dialog(w, cx);
            let (level, title, heading) = if folder {
                (gpui::PromptLevel::Critical, "오류", "폴더 이름을 변경할 수 없습니다:")
            } else {
                (gpui::PromptLevel::Warning, "파일 이름 변경", "이름 변경 실패:")
            };
            let message = format!("{}\n{}", interface::tr(heading), interface::tr("동일한 이름의 파일이 이미 존재합니다."));
            if self.automated {
                self.notice(notice::Tone::Error, message, cx);
            } else {
                drop(w.prompt(level, interface::tr(title), Some(&message), &[interface::tr("확인")], cx));
            }
        } else if state == State::Ready && self.lib.shared.is_some() {
            self.change_names(w, cx);
        } else {
            let problem = match state {
                State::Invalid => "사용할 수 없는 파일 이름입니다.",
                _ => "파일 위치를 확인할 수 없습니다. 저장소 연결과 파일명을 확인하세요.",
            };
            self.files.error = Some(interface::tr(problem).to_owned());
            self.files.inputs[1].focus_handle(cx).focus(w, cx);
        }
        cx.notify();
    }

    pub(super) fn regex_toggle(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let d = &mut self.files;
        let previous = d.current(cx);
        let (old, new) = previous.switch_mode(&mut d.original, &mut d.before_folder);
        d.mode.regex = !previous.regex;
        d.inputs[0].update(cx, |t, cx| t.set(&old, w, cx));
        d.inputs[1].update(cx, |t, cx| t.set(&new, w, cx));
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
        self.files.selector = None;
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
        self.preview_names(cx);
        cx.notify();
    }

    pub(crate) fn rename_control_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.files.multi() || self.files.inputs.iter().any(|field| field.read(cx).marked_range.is_some()) { return false; }
        if !matches!(key, "up" | "down") { return false; }
        let Some(index) = self.files.inputs.iter().position(|input| input.focus_handle(cx).is_focused(w)) else {
            return false;
        };
        self.step_rename_number(index, key == "up", w, cx)
    }

    pub(super) fn step_rename_number(&mut self, index: usize, up: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.menu != Menu::Rename || !self.files.multi() { return false; }
        let (min, max) = match index {
            2 if self.files.mode.sequence => (0., 99_999.),
            3 if self.files.mode.pad => (1., 4.),
            4 if self.files.mode.sequence => (1., 10.),
            _ => return false,
        };
        let input = &self.files.inputs[index];
        input.update(cx, |field, cx| {
            if field.marked_range.is_some() { return; }
            let current = field.content.parse::<f64>().ok().filter(|n| n.is_finite());
            if current.is_some_and(|n| if up { n >= max } else { n <= min }) { return; }
            let value = current.unwrap_or_default();
            let next = if up { value.floor() + 1. } else { value.ceil() - 1. };
            field.set_step(&next.clamp(min, max).to_string(), w, cx);
        });
        true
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
