//! List dates are not interchangeable with the last modification of a file.
use super::*;
use chrono::Utc;

mod toolbar;
pub(crate) use toolbar::{Selector, ToolbarLayout};

pub const DAY: i64 = 86_400_000;

pub(crate) fn reading_time(timestamp: i64, now: i64) -> Option<String> {
    if timestamp == 0 { return None; }
    let seconds = now.saturating_sub(timestamp).max(0) / 1000;
    Some(match seconds {
        0..60 => interface::tr("방금 전").to_owned(),
        60..3600 => interface::translated!("{}분 전", seconds / 60),
        3600..86400 => interface::translated!("{}시간 전", seconds / 3600),
        86400..604800 => interface::translated!("{}일 전", seconds / 86400),
        _ => {
            let local = chrono::DateTime::from_timestamp_millis(timestamp)?.with_timezone(&chrono::Local);
            local.format(match interface::current() {
                1 => "%b %-d, %Y",
                2 => "%Y年%-m月%-d日",
                _ => "%Y년 %-m월 %-d일",
            }).to_string()
        }
    })
}

impl Route {
    pub fn recent(self) -> Option<usize> {
        match self {
            Self::Recent => Some(0),
            Self::Added => Some(1),
            Self::Updated => Some(2),
            _ => None,
        }
    }

    pub fn independent_sort(self)->bool {
        self.recent().is_some() || matches!(self,Self::Authors|Self::Author(_))
    }

    pub fn activity_sort(self)->bool {
        self.recent().is_some() || matches!(self,Self::Author(_))
    }

    pub fn default_period(self) -> u8 {
        if matches!(self,Self::Updated | Self::Added) {14} else {0}
    }

    pub fn activity_label(self) -> &'static str {
        match self {
            Self::Recent => "읽은 날짜",
            Self::Added => "추가 날짜",
            Self::Author(_) => "추가일",
            Self::Updated => "업데이트 날짜",
            _ => "최근 활동",
        }
    }

    pub fn date(self, lib: &Library, id: usize) -> i64 {
        if matches!(self,Self::Author(_)) {
            return lib.activity.added_at.get(id).copied().filter(|t|*t>0)
                .unwrap_or_else(||lib.books[id].created_ms.max(0));
        }
        self.recent().and_then(|slot| lib.activity.dates[slot].get(&id)).copied().unwrap_or_default()
    }

    pub fn size(self, lib: &Library) -> usize {
        match self {
            Self::Recent => lib.recent.len().min(50),
            Self::Added => lib.added.len(),
            Self::Updated => lib.updated.len(),
            _ => 0,
        }
    }
}

impl Library {
    pub fn local_dates(&mut self) {
        let cutoff = Utc::now().timestamp_millis() - DAY * 14;
        for slot in [1,2] {
            let mut items: Vec<_> = self.registered().iter().enumerate().filter_map(|(id,b)| {
                let time = if slot == 1 && b.created_ms > 0 { b.created_ms } else { b.modified_ms };
                (time >= cutoff).then_some((id,time))
            }).collect();
            items.sort_unstable_by_key(|&(id,time)|(std::cmp::Reverse(time),id));
            items.truncate(1000);
            let list = if slot == 1 { &mut self.added } else { &mut self.updated };
            *list = items.iter().map(|t|t.0).collect();
            self.activity.dates[slot] = items.into_iter().collect();
        }
    }
}

impl Browser {
    pub fn base_sort(&self) -> (Sort,bool) { self.folder_sort.unwrap_or((self.sort,self.descending)) }

    pub fn sort_label(&self) -> &'static str {
        if self.sort == Sort::Activity { self.route.activity_label() } else { self.sort.text() }
    }

    pub fn list_defaults(&mut self) {
        self.period = self.route.default_period();
        if self.route.recent().is_some() {
            self.sort = Sort::Activity;
            self.descending = true;
        } else if matches!(self.route,Route::Authors|Route::Author(_)) {
            self.sort=Sort::Title;
            self.descending=false;
        }
    }

    pub fn period_cutoff(&self, now: i64) -> Option<i64> {
        (self.route.recent().is_some() && self.period > 0).then(||now - i64::from(self.period)*DAY)
    }

    pub fn sort_by_activity(&self, entries: &mut [Entry], lib: &Library) {
        let date = |e: Entry| e.book(lib).map(|id|self.route.date(lib,id)).unwrap_or_default();
        entries.sort_by(|&a,&b| {
            let (a,b) = (date(a),date(b));
            if (a == 0) != (b == 0) { return (a == 0).cmp(&(b == 0)); }
            if self.descending { b.cmp(&a) } else { a.cmp(&b) }
        });
    }
}

impl Desk {
    pub fn expire_periods(&mut self, cx: &mut Context<Self>) {
        let now = Utc::now().timestamp_millis();
        let old = (self.lib.added.len(),self.lib.updated.len());
        for (slot,list) in [(1,&mut self.lib.added),(2,&mut self.lib.updated)] {
            let dates = &self.lib.activity.dates[slot];
            list.retain(|id|dates.get(id).is_some_and(|date| *date >= now - 14*DAY));
        }
        let changed = old != (self.lib.added.len(),self.lib.updated.len());
        if self.browser.route.recent().is_some()
            && (changed || self.browser.period_cutoff(now).is_some_and(|cutoff| {
                self.browser.export_rows().iter().any(|entry|entry.book(&self.lib)
                    .is_some_and(|id|self.browser.route.date(&self.lib,id)<cutoff))
            })) {
            self.remember_visit(cx);
            self.browser.rebuild(&self.lib);
            self.restore_search_selection();
            cx.notify();
        } else if changed { cx.notify(); }
    }

    pub fn reset_list(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.browser.reset_filters();
        self.browser.folded.clear();
        self.search.update(cx,|input,cx|input.reset(w,cx));
        self.refresh(w,cx);
        self.message("검색어와 필터, 정렬을 초기화했습니다.",cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{Browser,DAY,Entry,Library,Route,Sort,Utc};
    use std::fs;

    #[test]
    fn recently_read_time_uses_elapsed_days_then_the_local_calendar() {
        use chrono::TimeZone;
        let then = chrono::Local.with_ymd_and_hms(2026, 8, 2, 12, 0, 0).unwrap().timestamp_millis();
        assert_eq!(super::reading_time(0, then), None);
        for (language, expected) in [
            (0, ["방금 전", "1분 전", "1시간 전", "6일 전", "2026년 8월 2일"]),
            (1, ["Just now", "1m ago", "1h ago", "6d ago", "Aug 2, 2026"]),
            (2, ["たった今", "1分前", "1時間前", "6日前", "2026年8月2日"]),
        ] {
            crate::interface::with_language(language, || {
                for (age, label) in [-1, 60_000, 3_600_000, 7 * DAY - 1, 7 * DAY].into_iter().zip(expected) {
                    assert_eq!(super::reading_time(then, then + age).as_deref(), Some(label));
                }
            });
        }
        assert_eq!(super::reading_time(i64::MIN, then), None);
    }

    #[test]
    fn equal_values_keep_activity_order_and_selected_format_survives_a_refresh() -> anyhow::Result<()> {
        let tmp = tempfile::tempdir()?;
        for name in ["a.pdf", "b.pdf", "c.pdf"] { fs::write(tmp.path().join(name), b"sample")?; }
        let mut lib = Library::local(vec![tmp.path().to_owned()])?;
        lib.recent = vec![1, 2, 0];
        let mut browser = Browser::default();
        browser.visit(Route::Recent, &lib, true);
        for sort in [Sort::Format, Sort::Progress, Sort::Size, Sort::Column(7)] {
            for descending in [false, true] {
                browser.sort = sort;
                browser.descending = descending;
                browser.rebuild(&lib);
                assert_eq!(browser.entries, [Entry::Book(1), Entry::Book(2), Entry::Book(0)]);
            }
        }
        browser.formats.insert("PDF".to_owned());
        lib.recent.clear();
        browser.rebuild(&lib);
        assert!(browser.entries.is_empty());
        assert_eq!(browser.format_choices, [("PDF".to_owned(), 0)]);
        Ok(())
    }

    #[test]
    fn list_date_order_and_filter_do_not_replace_folder_order() -> anyhow::Result<()> {
        let tmp = tempfile::tempdir()?;
        for name in ["a.pdf","b.pdf","c.epub"] { fs::write(tmp.path().join(name),b"sample")?; }
        let mut lib = Library::local(vec![tmp.path().to_path_buf()])?;
        let now = Utc::now().timestamp_millis();
        lib.recent = vec![2,0,1];
        lib.activity.dates[0] = [(2,now),(0,now-2*DAY),(1,now-8*DAY)].into_iter().collect();
        let mut browser = Browser {sort:Sort::Title,descending:false,..Default::default()};
        browser.visit(Route::Recent,&lib,true);
        assert_eq!(browser.base_sort(),(Sort::Title,false));
        assert_eq!(browser.entries,[Entry::Book(2),Entry::Book(0),Entry::Book(1)]);
        browser.period = 3;
        browser.descending = false;
        browser.rebuild(&lib);
        assert_eq!(browser.entries,[Entry::Book(0),Entry::Book(2)]);
        browser.formats.insert("PDF".to_owned());
        browser.rebuild(&lib);
        assert_eq!(browser.entries,[Entry::Book(0)]);
        browser.visit(Route::Updated,&lib,true);
        assert_eq!(browser.period,14);
        assert!(!browser.filter_on());
        browser.visit(Route::All,&lib,true);
        assert_eq!((browser.sort,browser.descending,browser.period),(Sort::Title,false,0));
        Ok(())
    }
}
