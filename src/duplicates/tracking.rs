use super::*;

#[derive(Default)]
pub struct Tracking {
    enabled:bool,
    job:Option<Arc<Progress>>,
    request:Option<(usize,u64)>,
    pub(super) last:Option<Arc<Report>>,
    rows: HashMap<usize, usize>,
    pub(super) stored:bool,
    pub(super) roots:Vec<(PathBuf,bool)>,
}

impl Tracking {
    fn cancel(&mut self) {
        if let Some(flag)=self.job.take() {flag.cancelled.store(true,Relaxed);}
    }

    pub(crate) fn matches(&self, id: usize) -> impl Iterator<Item = (&Path, u64, u16)> {
        self.last.as_ref().zip(self.rows.get(&id)).into_iter().flat_map(|(report, &row)| {
            report.matches(&report.subjects[row]).map(|(file, score)| (file.path.as_path(), file.size, score))
        })
    }

    pub(crate) fn summary(&self, id: usize) -> Option<(u16, impl Fn() -> String + use<>)> {
        let report = self.last.clone()?;
        let row = *self.rows.get(&id)?;
        let (_, score) = report.matches(&report.subjects[row]).next()?;
        Some((score, move || report.matches(&report.subjects[row]).map(|(file, score)| {
            let name = file.path.file_name().unwrap_or_default().to_string_lossy();
            format!("{name} ({}%)", percentage(score))
        }).collect::<Vec<_>>().join("\n")))
    }

    pub fn invalidate(&mut self) {
        self.cancel();
        self.last=None;
        self.rows.clear();
        self.request=None;
        self.roots.clear();
        self.stored=false;
    }
}

impl Drop for Tracking {
    fn drop(&mut self) {self.cancel();}
}

impl Desk {
    pub(super) fn apply_matches(&mut self,found:Arc<Report>,roots:Vec<(PathBuf,bool)>,stored:bool) {
        let mut counts:HashMap<usize,usize>=found.verified.iter().map(|(id,_)|(*id,0)).collect();
        for item in &found.subjects {counts.insert(item.id,found.matches(item).count());}
        self.lib.duplicate_counts=counts;
        self.tracking.rows = found.subjects.iter().enumerate().map(|(row, item)| (item.id, row)).collect();
        self.tracking.cancel();
        self.tracking.last=Some(found);
        self.tracking.roots=roots;
        self.tracking.stored=stored;
        if self.browser.sort==Sort::Column(3) {self.browser.update_stats(&self.lib);}
        self.tracking.request=Some((self.generation,self.browser.revision));
    }

    pub(crate) fn invalidate_match_counts(&mut self) {
        self.tracking=Tracking::default();
        self.lib.duplicate_counts.clear();
        if self.browser.sort==Sort::Column(3) {self.browser.update_stats(&self.lib);}
    }

    pub(crate) fn stop_matching(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.invalidate_match_counts();
        self.duplicates=None;
        self.menu=Menu::None;
        self.focus.focus(w,cx);
        cx.notify();
    }

    pub fn listing_matches(&mut self,cx:&mut Context<Self>) {
        if !self.tracking.enabled || self.menu!=Menu::None || self.pending || !self.work.folder() || self.work_busy()
            || self.browser.needs_results(&self.lib) {return;}
        let request=(self.generation,self.browser.revision);
        if self.tracking.request==Some(request) {return;}
        self.tracking.invalidate();
        self.tracking.request=Some(request);
        self.lib.duplicate_counts.clear();
        if !self.lib.local || self.browser.route==Route::Dashboard || self.browser.entries.is_empty() {return;}
        let job=Arc::new(Progress::default());
        self.tracking.job=Some(job.clone());
        cx.spawn(async move|view,cx|{
            cx.background_executor().timer(Duration::from_millis(280)).await;
            if job.cancelled.load(Relaxed) {return;}
            let Ok(Some((targets,roots)))=view.update(cx,|s,_|{
                if (s.generation,s.browser.revision)!=request {return None;}
                let mut seen=HashSet::new();
                let targets=s.browser.entries.iter().filter_map(|e|{
                    let id=e.book(&s.lib)?;
                    if !seen.insert(id) {return None;}
                    Some((id,s.lib.path(id)?))
                }).collect::<Vec<_>>();
                Some((targets,s.lib.connections()))
            }) else {
                let _=view.update(cx,|s,cx|if s.tracking.job.as_ref().is_some_and(|j|Arc::ptr_eq(&job,j)) {
                    s.tracking.job=None;
                    cx.notify();
                });
                return;
            };
            let flag=job.clone();
            let scan_roots=roots.clone();
            let result=cx.background_spawn(async move{scan::check(targets,scan_roots,&flag).map(Arc::new)}).await;
            let _=view.update(cx,|s,cx|{
                if !s.tracking.job.as_ref().is_some_and(|active|Arc::ptr_eq(active,&job)) {return;}
                s.tracking.job=None;
                if s.tracking.request!=Some(request) || (s.generation,s.browser.revision)!=request {cx.notify();return;}
                if let Some(report)=result {s.apply_matches(report,roots.into_iter().map(|p|(p,true)).collect(),false);}
                cx.notify();
            });
        }).detach();
    }

    pub fn auto_matches(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.browser.selection = Selection::default();
        if self.tracking.enabled {self.stop_matching(w,cx);}
        else {self.tracking.enabled=true;self.tracking.request=None;self.listing_matches(cx);cx.notify();}
    }

    pub fn checking_matches(&self)->bool {self.tracking.job.is_some()}

    pub(crate) fn matching_enabled(&self) -> bool {
        self.tracking.enabled
    }
}
