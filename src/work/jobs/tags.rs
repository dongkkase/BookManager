use super::*;

#[derive(Clone, Copy)]
pub(in crate::work) enum TagJob {
    Collect,
    Scan,
    Preview,
    Add,
    Remove,
    Recover,
}

pub(in crate::work) struct TagProgress {
    pub message: String,
    pub stage: &'static str,
    pub current: String,
    pub cancellable: bool,
    pub stopped: bool,
}

impl TagJob {
    pub(super) fn cancellable(self) -> bool {
        matches!(self, Self::Scan | Self::Add | Self::Remove)
    }

    pub(super) fn message(self, n: &Notice) -> String {
        let lang = interface::current();
        if n.stopped {
            return [
                "중단 요청 중… 원본을 보존하며 현재 단계를 마무리합니다.",
                "Cancelling… finishing the current step while preserving originals.",
                "中止しています…元のファイルを保持して現在の工程を終了します。",
            ][lang].to_owned();
        }
        match self {
            Self::Collect => ["검사 대상 추가 중…", "Adding inspection targets…", "検査対象を追加中…"][lang].to_owned(),
            Self::Remove | Self::Add => {
                let label = if matches!(self, Self::Add) {
                    ["추가 중 · ", "Adding · ", "追加中・"]
                } else {
                    ["제거 중 · ", "Removing · ", "削除中・"]
                };
                format!("{}{} / {}", label[lang], n.done, n.total)
            }
            Self::Scan | Self::Preview | Self::Recover => match lang {
                1 => format!("Inspecting · {} checked", n.done),
                2 => format!("検査中・{}件確認", n.done),
                _ => format!("검사 중 · {}개 확인", n.done),
            },
        }
    }

    pub(super) fn progress(self, n: &Notice) -> TagProgress {
        let stage = match n.phase.as_str() {
            "저장 전 확인" => ["원본 검사", "Verifying original", "元ファイルを検証"][interface::current()],
            "복구 기록 준비" | "저장 준비" => ["저장 준비", "Preparing save", "保存の準備"][interface::current()],
            "백업 후 추가 저장" => ["원본 백업", "Backing up original", "元ファイルをバックアップ"][interface::current()],
            "추가 저장" | "메타데이터 추가 저장" => ["메타데이터 추가 저장", "Appending metadata", "メタデータを追記"][interface::current()],
            "수정 결과 검증" => ["수정 결과 검증", "Verifying edited file", "編集結果を検証"][interface::current()],
            "서재 갱신" => interface::tr("서재 갱신"),
            "원본 무결성 확인" => interface::tr("원본 무결성 확인"),
            "백업 검사" => interface::tr("백업 검사"),
            "추가된 데이터 확인" => interface::tr("추가된 데이터 확인"),
            _ => "",
        };
        TagProgress {
            message: self.message(n), stage, current: n.current.clone(),
            cancellable: self.cancellable(), stopped: n.stopped,
        }
    }
}

impl Progress {
    pub(crate) fn tag_file(&self, phase: &str, path: &Path, done: usize, total: usize) {
        let mut state = self.notice.lock().unwrap_or_else(|e| e.into_inner());
        state.phase.clear();
        state.phase.push_str(phase);
        state.current.clear();
        state.current.push_str(&path.to_string_lossy());
        state.done = done;
        state.total = total;
    }

    pub(crate) fn tag_stage(&self, phase: &str) {
        let mut state = self.notice.lock().unwrap_or_else(|e| e.into_inner());
        state.phase.clear();
        state.phase.push_str(phase);
    }

    pub(in crate::work) fn tag_progress(&self, task: TagJob) -> TagProgress {
        task.progress(&self.snapshot())
    }
}

impl Desk {
    pub(in crate::work) fn tag_job<T: Send + 'static>(&mut self, task: TagJob, w: &mut Window, cx: &mut Context<Self>,
        operation: impl FnOnce(Progress) -> anyhow::Result<T> + Send + 'static,
        done: impl FnOnce(&mut Desk, T, &mut Window, &mut Context<Self>) + 'static) {
        if self.work_busy() { return; }
        self.start_job(view::Kind::Tags(task), w, cx, true, operation, done);
        if matches!(task, TagJob::Collect | TagJob::Scan) && let Some(job) = &mut self.work.job {
            job.accepts_more = true;
        }
    }

    pub(in crate::work) fn active_tag_progress(&self, cx: &App) -> Option<TagProgress> {
        self.work.job.as_ref()?.panel.read(cx).tag_progress()
    }
}
