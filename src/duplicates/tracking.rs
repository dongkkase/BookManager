use super::*;

#[derive(Default)]
pub struct Tracking {
    enabled:bool,
    job:Option<Arc<Progress>>,
    request:Option<(usize,u64)>,
    pub(super) last:Option<Arc<Report>>,
    pub(super) stored:bool,
    pub(super) roots:Vec<(PathBuf,bool)>,
}

impl Tracking {
    fn cancel(&mut self) {
        if let Some(flag)=self.job.take() {flag.cancelled.store(true,Relaxed);}
    }

    pub fn invalidate(&mut self) {
        self.cancel();
        self.last=None;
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
        self.tracking.cancel();
        self.tracking.last=Some(found);
        self.tracking.roots=roots;
        self.tracking.stored=stored;
        if self.browser.sort==Sort::Column(3) {self.browser.update_stats(&self.lib);}
        self.tracking.request=Some((self.generation,self.browser.revision));
    }

    pub(crate) fn stop_matching(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.tracking=Tracking::default();
        self.duplicates=None;
        self.lib.duplicate_counts.clear();
        if self.browser.sort==Sort::Column(3) {self.browser.update_stats(&self.lib);}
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
        if self.tracking.enabled {self.stop_matching(w,cx);}
        else {self.tracking.enabled=true;self.tracking.request=None;self.listing_matches(cx);cx.notify();}
    }

    pub fn checking_matches(&self)->bool {self.tracking.job.is_some()}

    pub fn match_toggle(&self,compact:bool,cx:&Context<Self>)->Stateful<Div> {
        let c=self.c;
        let enabled=self.tracking.enabled;
        let text=if self.tracking.job.is_some() {"비교 중"} else if enabled {"검사 해제"} else {"중복 검사"};
        let ink=if enabled {c.accent} else {c.muted};
        button(row().h(px(28.)).rounded(px(6.)).px(px(6.)).gap(px(5.)).when(enabled,|n|n.bg(rgb(c.tint)))
            .child(icon(if enabled {"Check"} else {"FolderSearch"},14.,ink))
            .when(!compact,|n|n.child(label(text,11.5,610.,ink))),"match-watch",c,cx,Self::auto_matches)
    }
}
