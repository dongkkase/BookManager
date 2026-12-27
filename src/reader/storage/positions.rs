//! Apply local reading changes once per list, including during profile restore.
use super::*;
use std::collections::HashMap;

enum State {
    Hidden,
    Unread,
    Reading(Position, bool),
}

fn parse(v: &Value) -> Option<State> {
    if v["hiddenRecent"] == true { return Some(State::Hidden); }
    if v["unread"] == true { return Some(State::Unread); }
    let completed = v["completed"] == true;
    if let Some(elapsed) = v["positionSeconds"].as_f64() {
        let duration = v["durationSeconds"].as_f64().unwrap_or_default();
        return Some(State::Reading(Position::Audio { elapsed, duration }, completed));
    }
    let count = v["pageCount"].as_u64().unwrap_or_default().min(u64::from(u32::MAX)) as u32;
    if count == 0 { return completed.then_some(State::Reading(Position::Normalized(100.), true)); }
    let index = v["pageIndex"].as_u64().unwrap_or_default().min(u64::from(count - 1)) as u32;
    let scroll = v["scrollPercent"].as_f64().unwrap_or_default();
    let done = completed || (v["completed"].is_null() && index + 1 == count);
    Some(State::Reading(Position::Pages { index, count, scroll }, done))
}

#[derive(Default)]
pub(crate) struct Changes {
    states: HashMap<usize, (i64, State)>,
    order: Vec<usize>,
    pub(super) completed: Option<(String, usize)>,
}

impl Changes {
    pub(super) fn record(&mut self, id: usize, updated: i64, value: &Value) {
        if let Some(state) = parse(value)
            && self.states.insert(id, (updated, state)).is_none() {
            self.order.push(id);
        }
    }

    pub(super) fn hide(&mut self, id: usize) {
        self.states.insert(id, (0, State::Hidden));
    }

    pub(crate) fn clear(lib: &mut Library) {
        for &id in lib.activity.dates[0].keys() {
            lib.books[id].percent = 0;
        }
        lib.recent.clear();
        lib.reading.clear();
        lib.finished.clear();
        lib.activity.dates[0].clear();
        lib.activity.positions.clear();
        lib.activity.resume = None;
    }

    pub(crate) fn apply(self, lib: &mut Library) {
        if let Some((day, count)) = self.completed {
            *lib.activity.local_completed.entry(day).or_default() += count;
        }
        if self.states.is_empty() { return; }
        for list in [&mut lib.recent, &mut lib.reading, &mut lib.finished] {
            list.retain(|id| !self.states.contains_key(id));
        }
        for (&id, &(updated, ref state)) in &self.states {
            let book = &mut lib.books[id];
            if let State::Reading(position, done) = *state {
                book.percent = if done { 100 } else { position.percent().clamp(1, 99) };
                if let Position::Pages { count, .. } = position { book.pages = count; }
                lib.activity.positions.insert(id, position);
            } else {
                book.percent = 0;
                lib.activity.positions.remove(&id);
            }
            if matches!(state, State::Hidden) {
                lib.activity.dates[0].remove(&id);
            } else {
                lib.activity.dates[0].insert(id, updated);
            }
        }
        for id in self.order.into_iter().rev() {
            if matches!(self.states[&id].1, State::Hidden) { continue; }
            lib.recent.push(id);
            match lib.books[id].percent {
                0 => {}
                100 => lib.finished.push(id),
                _ => lib.reading.push(id),
            }
        }
        let dates = &lib.activity.dates[0];
        for list in [&mut lib.recent, &mut lib.reading, &mut lib.finished] {
            list.sort_by_key(|id| std::cmp::Reverse(dates.get(id).copied()));
        }
        lib.activity.resume = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn merge_changes_once_keeps_unrelated_entries_and_last_read_order() {
        let mut lib = Library::default();
        lib.books.resize_with(6, Default::default);
        lib.recent = vec![0, 1, 2, 3];
        lib.reading = vec![0, 1, 2];
        lib.finished = vec![3];
        lib.activity.dates[0].extend([(0, 60), (1, 50), (2, 40), (3, 10)]);
        lib.books[2].percent = 34;
        let mut batch = Changes::default();
        batch.record(4, 20, &json!({"positionSeconds": 4, "durationSeconds": 10}));
        batch.record(1, 50, &json!({"pageIndex": 12, "pageCount": 13}));
        batch.record(3, 10, &json!({"unread": true}));
        batch.record(5, 70, &json!({"completed": true}));
        batch.record(2, 40, &json!({"pageCount": 0}));
        batch.hide(0);
        batch.apply(&mut lib);
        assert_eq!(lib.recent, [5, 1, 2, 4, 3]);
        assert_eq!(lib.reading, [2, 4]);
        assert_eq!(lib.finished, [5, 1]);
        assert_eq!(lib.books[2].percent, 34);
        assert_eq!(lib.books[4].percent, 40);
        assert_eq!(lib.books[1].pages, 13);
        assert!(!lib.activity.dates[0].contains_key(&0));
        assert!(!lib.activity.positions.contains_key(&3));
        Changes::clear(&mut lib);
        assert!(lib.recent.is_empty() && lib.finished.is_empty() && lib.reading.is_empty());
        assert!(lib.books.iter().all(|b| b.percent == 0));
    }
}
