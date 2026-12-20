//! List dates are not interchangeable with the last modification of a file.
use super::*;
use chrono::Utc;

pub const DAY: i64 = 86_400_000;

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
            Self::Added | Self::Author(_) => "추가일",
            Self::Updated => "업데이트일",
            _ => "최근 활동",
        }
    }

    pub fn date(self, lib: &Library, id: usize) -> i64 {
        if matches!(self,Self::Author(_)) {
            return lib.activity.added_at.get(id).copied().filter(|t|*t>0)
                .unwrap_or_else(||lib.books[id].created.max(0).saturating_mul(1000));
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
                let time = if slot == 1 && b.created > 0 { b.created } else { b.modified }.saturating_mul(1000);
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
        self.find.option = None;
        self.refresh(w,cx);
        self.message("이 목록의 검색과 필터를 초기화했습니다.",cx);
    }

    pub fn period_buttons(&self, cx: &Context<Self>) -> Div {
        let b = &self.browser;
        let c = self.c;
        let mut bar = row().flex_none().gap(px(3.))
            .child(label(b.route.activity_label(),11.5,620.,c.muted).mr(px(5.)));
        for day in [0u8,1,3,7,14] {
            if day == 0 && b.route != Route::Recent { continue; }
            let selected = day == b.period;
            let text = if day == 0 { interface::tr("전체").to_owned() } else { crate::interface::translated!("{}일", day) };
            let node = center().h(px(24.)).px(px(8.)).rounded(px(6.))
                .when(selected,|n| n.bg(rgb(c.tint)))
                .child(label(text,11.5,if selected {680.} else {540.},if selected {c.accent} else {c.ink}));
            bar = bar.child(button(node,("period",day as usize),c,cx,move|s,w,cx| {
                s.browser.period = day;
                s.refresh(w,cx);
            }));
        }
        let n = b.route.size(&self.lib);
        let count = b.export_rows().len();
        let total = if n == 1000 || n == 50 && b.route == Route::Recent { crate::interface::translated!("최근 {}개",number(n)) } else { crate::interface::translated!("{}개",number(n)) };
        bar.child(button(chip("RotateCcw","초기화",c).ml(px(5.)).h(px(24.)),"clear-list",c,cx,Self::reset_list))
            .child(label(crate::interface::translated!("{} 중 {}개 표시", total,number(count)),11.,530.,c.muted).ml(px(8.)))
    }
}

#[cfg(test)]
mod tests {
    use super::{Browser,DAY,Entry,Library,Route,Sort,Utc};
    use std::fs;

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
