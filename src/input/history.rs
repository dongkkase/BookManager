//! Undo belongs to a single edit field. A marked IME sequence is one edit,
//! regardless of how many intermediate syllables the platform sends.
use gpui::SharedString;
use std::{collections::VecDeque, ops::Range, time::{Duration, Instant}};

const STEPS: usize = 64;
const BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Value {
    pub content: SharedString,
    pub selection: Range<usize>,
    pub reversed: bool,
}

#[derive(Default)]
struct Stack {
    records: VecDeque<Value>,
    bytes: usize,
}

impl Stack {
    fn push(&mut self, value: Value) {
        self.bytes += value.content.len();
        self.records.push_back(value);
        while self.bytes > BYTES || self.records.len() > STEPS {
            if let Some(old) = self.records.pop_front() {
                self.bytes -= old.content.len();
            }
        }
    }

    fn pop(&mut self) -> Option<Value> {
        let value = self.records.pop_back()?;
        self.bytes -= value.content.len();
        Some(value)
    }
}

#[derive(Default)]
pub(super) struct History {
    undo: Stack,
    redo: Stack,
    marked: Option<Value>,
    typing: Option<(usize, Instant)>,
    private: bool,
}

impl History {
    pub fn reset(&mut self) {
        *self = Self { private: self.private, ..Self::default() };
    }

    pub fn protect(&mut self) {
        self.private = true;
        self.reset();
    }

    pub fn break_typing(&mut self) {
        self.typing = None;
    }

    pub fn begin_mark(&mut self, before: Value) {
        self.break_typing();
        if before.content.len() > BYTES {
            self.reset();
        } else if !self.private && self.marked.is_none() {
            self.marked = Some(before);
        }
    }

    pub fn finish_mark(&mut self, text: &str) {
        if let Some(before) = self.marked.take() {
            self.record(before, text, None);
        }
    }

    pub fn record(&mut self, before: Value, text: &str, typed_until: Option<usize>) {
        if self.private || &*before.content == text {
            return;
        }
        if before.content.len() > BYTES || text.len() > BYTES {
            self.reset();
            return;
        }
        let join = typed_until.is_some() && before.selection.is_empty()
            && self.typing.is_some_and(|(at, time)| {
                at == before.selection.start && time.elapsed() <= Duration::from_millis(800)
            });
        if !join {
            self.undo.push(before);
        }
        self.typing = typed_until.map(|at| (at, Instant::now()));
        self.redo = Stack::default();
    }

    pub fn step(&mut self, current: Value, redo: bool) -> Option<Value> {
        if self.private || self.marked.is_some() {
            return None;
        }
        self.break_typing();
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        let value = from.pop()?;
        to.push(current);
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end(text: &str) -> Value {
        Value { content: text.to_owned().into(), selection: text.len()..text.len(), reversed: false }
    }

    #[test]
    fn hangul_composition_restores_the_selection_and_cancel_does_not_erase_redo() {
        let mut history = History::default();
        let mut before = end("시작 한국어");
        before.selection = "시작 ".len()..before.content.len();
        before.reversed = true;
        history.begin_mark(before.clone());
        history.begin_mark(end("시작 ㅎ"));
        history.begin_mark(end("시작 하"));
        assert!(history.step(end("시작 하"), false).is_none());
        let after = end("시작 한");
        history.finish_mark(&after.content);
        assert_eq!(history.step(after.clone(), false), Some(before.clone()));
        history.begin_mark(before.clone());
        history.finish_mark(&before.content);
        assert_eq!(history.step(before, true), Some(after));
    }

    #[test]
    fn typing_coalesces_until_navigation_or_a_new_branch() {
        let mut history = History::default();
        history.record(end(""), "a", Some(1));
        history.record(end("a"), "ab", Some(2));
        history.break_typing();
        history.record(end("ab"), "abc", Some(3));
        assert_eq!(history.step(end("abc"), false), Some(end("ab")));
        assert_eq!(history.step(end("ab"), false), Some(end("")));
        history.record(end(""), "새 글", None);
        assert!(history.step(end("새 글"), true).is_none());
        history.reset();
        assert!(history.step(end("다른 책"), false).is_none());
    }

    #[test]
    fn snapshots_are_bounded_and_private_inputs_never_keep_history() {
        let mut history = History::default();
        for i in 0..(STEPS + 4) {
            history.record(end(&i.to_string()), "다음", None);
        }
        assert_eq!(history.undo.records.len(), STEPS);
        let large = "가".repeat(BYTES / 5);
        history.record(end(&large), "한 글", None);
        history.record(end(&large), "다른 글", None);
        assert!(history.undo.bytes <= BYTES);
        history.begin_mark(end(&"a".repeat(BYTES + 1)));
        assert!(history.undo.records.is_empty());
        assert!(history.marked.is_none());
        history.protect();
        history.reset();
        history.record(end(""), "비공개", None);
        history.begin_mark(end("입력"));
        assert!(history.marked.is_none());
        assert!(history.step(end("비공개"), false).is_none());
    }
}
