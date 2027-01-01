use super::*;
use super::filters::Form;

impl Desk {
    pub(crate) fn metadata_preferences(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.work.metadata.explorer;
        if d.saving || d.session.as_ref().is_some_and(|v|v.assist.running.is_some()) {return;}
        d.back=self.menu==Menu::MetaSearch || d.session.is_some();
        if d.session.is_none() { self.work.metadata.lookup.cancel(); }
        d.form=None;
        if !d.back {d.catalog=None;}
        self.pop(Menu::MetaFilters,w,cx);
    }

    pub(super) fn configure_if_ready(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let d=&self.work.metadata.explorer;
        if d.loading || d.saving || !d.error.is_empty() { return; }
        if d.form.is_none() && (d.catalog.is_some() || self.lib.shared.is_none()) {
            let media = self.metadata_active().map(Source::media).unwrap_or(Media::Comic);
            self.work.metadata.explorer.form = Some(Form::new(d.policy.clone(), media, cx));
        }
        let remove = self.result_option_index("meta-unset-term", w);
        if let Some(form) = &mut self.work.metadata.explorer.form {
            form.finish_entries(false, w, cx);
            form.reveal_term(remove, &self.keys.scroll, w, cx);
        }
    }

    pub(in crate::work::metadata) fn metadata_source_choices(&self) -> Option<(Vec<String>, usize)> {
        let media = self.metadata_active().map_or(Media::Comic, Source::media);
        let d = &self.work.metadata.explorer;
        if d.loading || d.saving || d.session.as_ref().is_some_and(|v| v.assist.running.is_some()) { return None; }
        let current = d.session.as_ref().map_or_else(|| self.provider_source(media), |v| v.choice);
        let providers = d.policy.list(media);
        let selected = providers.iter().position(|&p| p == current).unwrap_or(0);
        let labels = providers.iter().map(|p| interface::tr(p.display_name()).to_owned()).collect();
        Some((labels, selected))
    }

    pub(super) fn search_with_source(&mut self, media: Media, source: Provider, page: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.saving_catalog { return; }
        let d = &mut self.work.metadata.explorer;
        let mut next = d.policy.clone();
        next.preferences.insert(media.kind(), source);
        d.pending_page = Some(page);
        self.save_policy(next, Default::default(), false, w, cx);
    }

    pub(in crate::work::metadata) fn set_metadata_source(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let media = self.metadata_active().map_or(Media::Comic, Source::media);
        let d = &mut self.work.metadata.explorer;
        let Some(&provider) = d.policy.list(media).get(index) else { return; };
        if let Some(session) = &mut d.session {
            // Only the next search commits a change made inside the results.
            session.choice = provider;
            return;
        }
        let mut next = d.policy.clone();
        next.preferences.insert(media.kind(), provider);
        if self.lib.shared.is_none() {
            d.policy = next;
        } else {
            self.save_policy(next, Default::default(), false, w, cx);
        }
    }

    pub(super) fn discovery_back(&mut self,changed:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.metadata_dropdown_open(dropdown::Trigger::FilterType) {
            self.close_metadata_dropdown(cx);
            return;
        }
        let d=&mut self.work.metadata.explorer;
        if d.saving {return;}
        if let Some(f) = d.form.as_mut() && f.confirm {
            f.confirm = false;
            cx.notify();
            return;
        }
        let back=d.back;
        d.form=None;
        self.focus.focus(w,cx);
        self.menu=if back {Menu::MetaSearch} else {Menu::None};
        if back && d.session.is_some() {
            if changed { self.refilter_results(w,cx); }
            self.restore_result_focus(w,cx);
        } else { self.restore_control(true, w, cx); }
        cx.notify();
    }

    pub(in crate::work::metadata) fn toggle_exact_title(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let d = &mut self.work.metadata.explorer;
        if d.saving || d.session.as_ref().is_some_and(|v| v.assist.running.is_some()) { return; }
        d.exact = !d.exact;
        // A local page only contains the first 100 matches. Repeat the
        // submitted local query, keeping the draft and next provider untouched.
        if let Some(current) = d.session.as_ref().filter(|s| s.source == Provider::Library)
            && let Some(link) = self.lib.shared.clone() {
            let mut session = Session::new(current.media, current.source, current.term.clone(), current.page);
            session.choice = current.choice;
            self.run_discovery(link, session, RequestKind::LocalFilter, w, cx);
            return;
        }
        self.refilter_results(w,cx);
        cx.notify();
    }

    fn refilter_results(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.work.metadata;
        let d = &mut state.explorer;
        let Some(session) = d.session.as_mut() else { return; };
        let previous = session.current();
        session.filter(&d.policy, d.exact);
        if session.current() == previous {
            if previous.is_some() {
                crate::style::scroll::reveal_item(&session.scroll, session.selected, w, cx);
            }
            return;
        }
        state.lookup.cancel();
        session.detail_pending = false;
        session.image_pending = false;
        if let Some((image,_)) = session.image.take() { cx.drop_image(image,Some(w)); }
        if session.current().is_some() {
            let index = session.selected;
            self.inspect_hit(index,w,cx);
        }
    }

    pub(super) fn save_filter_form(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.metadata_dropdown_open(dropdown::Trigger::FilterType) { return; }
        let d=&mut self.work.metadata.explorer;
        if d.saving {return;}
        let Some(form)=&mut d.form else {return;};
        if form.confirm { return; }
        if !form.finish_entries(true, w, cx) { return; }
        form.save_error.clear();
        // A cache refresh can change the selected provider while this draft stays open.
        let mut next = d.policy.clone();
        next.filters.clone_from(&form.policy.filters);
        self.save_policy(next, Default::default(), true, w, cx);
    }

    pub(super) fn toggle_tag(&mut self,tag:&str,w:&mut Window,cx:&mut Context<Self>) {
        let d=&self.work.metadata.explorer;
        let Some(session)=d.session.as_ref() else {return;};
        if session.detail_pending || d.saving {return;}
        let mut next=d.policy.clone();
        next.filters.get_mut(api::type_key(session.media)).unwrap().toggle(2,tag);
        self.save_policy(next,Default::default(),false,w,cx);
    }

    fn save_policy(&mut self,next:Policy,edits:api::Changes,close:bool,w:&mut Window,cx:&mut Context<Self>) {
        let Some(link)=self.lib.shared.clone() else {self.message("기존 서재 연결이 필요합니다.",cx);return;};
        if self.automated {
            #[cfg(feature="visual-checks")]
            if !runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false) {return;}
            #[cfg(not(feature="visual-checks"))]
            return;
        }
        let d=&mut self.work.metadata.explorer;
        if d.saving || d.loading || self.saving_catalog {return;}
        let old=d.policy.clone();
        d.saving=true;
        self.saving_catalog=true;
        let invalidate=!edits.0.is_empty() || old.options!=next.options;
        let worker=cx.background_spawn(async move {link.save_providers(&old,&next,edits)});
        cx.spawn_in(w,async move |view,cx|{
            let result=worker.await;
            let _=view.update_in(cx,|s,w,cx|{
                s.saving_catalog=false;
                let d=&mut s.work.metadata.explorer;
                d.saving=false;
                let page = d.pending_page.take();
                match result {
                    Ok(policy)=>{
                        d.policy=policy;
                        if invalidate {api::clear();}
                        if close {s.discovery_back(true,w,cx);}
                        if let Some(page) = page && matches!(s.menu, Menu::MetaSearch | Menu::MetaFilters)
                            && s.work.metadata.explorer.session.is_some() {
                            s.discover(page, false, w, cx);
                        }
                    }
                    Err(e) if close && d.form.is_some() => {
                        if let Some(form) = &mut d.form {
                            form.save_error = interface::translated!("설정 저장 실패: {}", interface::tr(&e.to_string()));
                        }
                    }
                    Err(e)=>s.message(crate::interface::translated!("검색 설정을 저장하지 못했습니다. {}", crate::interface::tr(&e.to_string())),cx),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

}
