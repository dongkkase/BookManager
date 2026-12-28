use super::*;
use super::filters::Form;

impl Desk {
    pub(crate) fn metadata_preferences(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.work.metadata.explorer;
        if d.saving || d.session.as_ref().is_some_and(|v|v.assist.busy) {return;}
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
            form.reveal_term(remove, &self.keys.scroll, cx);
        }
    }

    pub(in crate::work::metadata) fn choose_source(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.work.metadata.explorer;
        if d.loading || d.saving || d.session.as_ref().is_some_and(|v|v.assist.busy) {return;}
        d.back=self.menu==Menu::MetaSearch;
        if d.session.is_none() { self.work.metadata.lookup.cancel(); }
        self.pop(Menu::MetaSources,w,cx);
    }

    pub(super) fn search_with_source(&mut self, media: Media, source: Provider, page: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.saving_catalog { return; }
        let d = &mut self.work.metadata.explorer;
        let mut next = d.policy.clone();
        next.preferences.insert(media.kind(), source);
        d.pending_page = Some(page);
        self.save_policy(next, Default::default(), false, w, cx);
    }

    fn source(&mut self,p:Provider,w:&mut Window,cx:&mut Context<Self>) {
        let d = &mut self.work.metadata.explorer;
        if d.back && let Some(session) = &mut d.session {
            session.choice = p;
            self.discovery_back(false, w, cx);
            return;
        }
        let media = self.metadata_active().map_or(Media::Comic, Source::media);
        if self.provider_source(media) == p { self.discovery_back(false, w, cx); return; }
        let mut next = self.work.metadata.explorer.policy.clone();
        next.preferences.insert(media.kind(), p);
        if self.lib.shared.is_none() {
            self.work.metadata.explorer.policy = next;
            self.discovery_back(true,w,cx);
        } else {
            self.save_policy(next, Default::default(), true, w, cx);
        }
    }

    pub(super) fn discovery_back(&mut self,changed:bool,w:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.work.metadata.explorer;
        if d.saving {return;}
        if let Some(f) = d.form.as_mut() && (f.choice.take().is_some() || f.confirm) {
            f.confirm = false;
            cx.notify();
            return;
        }
        let back=d.back;
        d.form=None;
        self.focus.focus(w,cx);
        self.menu=if back {Menu::MetaSearch} else {Menu::None};
        if back && let Some(session)=d.session.as_mut() {
            let previous = session.current();
            if changed {
                session.filter(&d.policy);
            }
            // Only replace the in-flight detail/cover when filtering actually
            // changes the selected hit. Opening a menu cannot cancel a search.
            if session.current() != previous {
                self.work.metadata.lookup.cancel();
                session.detail_pending = false;
                session.image_pending = false;
                if let Some((image,_)) = session.image.take() { cx.drop_image(image,Some(w)); }
                if session.current().is_some() {
                    let index = session.selected;
                    self.inspect_hit(index,w,cx);
                }
            }
            self.restore_result_focus(w,cx);
        } else { self.restore_control(true, w, cx); }
        cx.notify();
    }

    pub(super) fn save_filter_form(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.work.metadata.explorer;
        if d.saving {return;}
        let Some(form)=&mut d.form else {return;};
        if form.choice.is_some() || form.confirm { return; }
        if !form.finish_entries(true, w, cx) { return; }
        let next = form.policy.clone();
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
                        else if let Some(page) = page && s.menu == Menu::MetaSearch { s.discover(page,false,w,cx); }
                    }
                    Err(e)=>s.message(crate::interface::translated!("검색 설정을 저장하지 못했습니다. {}", crate::interface::tr(&e.to_string())),cx),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(crate) fn metadata_source_options(&self, cx: &Context<Self>) -> Div {
        let d = &self.work.metadata.explorer;
        let media = self.metadata_active().map_or(Media::Comic, Source::media);
        let current = d.session.as_ref().map_or_else(|| self.provider_source(media), |v| v.choice);
        let mut list = col().w_full().flex_none();
        for (i, provider) in d.policy.list(media).into_iter().enumerate() {
            let selected = current == provider;
            let node = self.metadata_option(provider.display_name(), selected, false);
            let option = click(node, ("meta-provider",i), cx, move |s,w,cx| s.source(provider,w,cx));
            keyboard::checked(selected);
            let c = self.c;
            list = list.child(option.when(!selected, |n| n.hover(move |v| v.bg(rgb(c.hover)))));
        }
        list
    }
}
