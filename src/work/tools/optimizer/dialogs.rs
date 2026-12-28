use super::*;

impl Desk {
    pub(in crate::work) fn optimizer_log_report(&mut self, errors: bool) -> Option<Report> {
        let t = &mut self.work.tools.optimizer;
        if errors {
            let entries = t.list.errors.iter().map(|(path, note)| {
                LogEntry::line(path, Outcome::Error, format!("{}\n{note}", path.display()))
            }).collect();
            return Some(Report::new("검사하지 못한 경로", entries));
        }
        t.undo_notice.take().or_else(|| t.report.clone())
    }
}
