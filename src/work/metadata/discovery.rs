use super::*;
use anyhow::ensure;
use api::{Hit,Policy};
use crate::art::Picture;

mod settings;
mod filters;
mod assist;
mod thumbnails;
#[cfg(feature="visual-checks")]
mod probe;
use assist::Assist;
mod render;
mod detail;
mod input;
use filters::Form;

#[derive(Clone, Copy, PartialEq, Eq)]
enum RequestKind { Search, Series, LocalFilter }

#[derive(Default)]
pub(super) struct Explorer {
    catalog:Option<Shared>,
    pub(super) loading:bool,
    pub(super) saving:bool,
    cache_error: String,
    policy:Policy,
    pub(super) exact:bool,
    back:bool,
    form:Option<Form>,
    backdrop: crate::style::Visibility,
    entrance: crate::style::Visibility,
    size:Option<(f32,f32)>,
    pending_page:Option<usize>,
    return_focus: Option<FocusHandle>,
    session:Option<Session>,
    titles:assist::Titles,
    error:String,
}

struct Session {
    term:String,
    page:usize,
    media:Media,
    source:Provider,
    choice:Provider,
    results:api::Batch,
    visible:Vec<usize>,
    selected:usize,
    highlights: Vec<style::SelectionHighlight>,
    detailed:HashSet<usize>,
    scroll:ScrollHandle,
    card:ScrollHandle,
    notice_scroll:ScrollHandle,
    image:Option<(Picture,Vec<u8>)>,
    detail_pending:bool,
    image_pending:bool,
    notice:String,
    assist:Assist,
    thumbs:thumbnails::Thumbs,
}

impl Session {
    fn new(media:Media,source:Provider,term:String,page:usize)->Self {
        Self{media,source,choice:source,term,page,results:Default::default(),visible:vec![],selected:0,highlights:vec![],detailed:HashSet::new(),
            scroll:Default::default(),card:Default::default(),notice_scroll:Default::default(),image:None,detail_pending:false,image_pending:false,notice:String::new(),assist:Default::default(),thumbs:Default::default()}
    }

    fn filter(&mut self,policy:&Policy,exact:bool) {
        let selected=self.visible.get(self.selected).copied();
        let filter=policy.filter(self.media);
        self.visible=self.results.items.iter().enumerate().filter_map(|(i,h)| {
            // Compare the displayed provider title, never a normalized series,
            // alias or title with the volume suffix stripped for ranking.
            let matches=!exact || h.title.trim().nfc().eq(self.term.trim().nfc());
            (matches && (self.source==Provider::Library || filter.visible(h))).then_some(i)
        }).collect();
        self.selected=selected.and_then(|id|self.visible.iter().position(|&i|i==id)).unwrap_or(0);
        if self.current()!=selected {
            self.assist=Assist::default();
            self.notice.clear();
        }
    }

    fn current(&self)->Option<usize> {self.visible.get(self.selected).copied()}

    fn hit(&self)->Option<&Hit> {
        if self.assist.translated && let Some(value)=self.assist.result.as_ref() {return Some(value);}
        self.results.items.get(self.current()?)
    }

    fn data(&self,policy:&Policy)->Option<Fields> {
        let hit=self.hit()?;
        Some(if self.source==Provider::Library {hit.fields.clone()} else {hit.edits(self.media,&self.term,policy,true)})
    }
}

pub(super) fn query_for(file: &Source) -> String {
    let series = get(&file.fields, "series");
    let title = get(&file.fields, "title");
    let stem = file.path.file_stem().and_then(|v| v.to_str()).unwrap_or_default();
    let text = [series, title, stem].into_iter().find(|v| !v.trim().is_empty()).unwrap_or_default();
    api::query_title(text)
}

// The provider workers do not have the window's current language.
fn search_error(error:&str)->String {
    if let Some(source)=error.strip_suffix("에 필요한 API 키를 설정하세요.") {
        return interface::format("{}에 필요한 API 키를 설정하세요.",&[interface::tr(source)]);
    }
    if let Some((reason,_))=error.split_once(" (HTTP ") {
        return format!("{}{}",interface::tr(reason),&error[reason.len()..]);
    }
    interface::tr(error).to_owned()
}

// Auto matching does not open a preview, so resolve the same details here.
// New tags from a detail response can exclude the candidate.
fn resolve_match(results:&mut api::Batch,media:Media,policy:&Policy,mut detail:impl FnMut(Hit)->anyhow::Result<Hit>) {
    let filter=policy.filter(media);
    for hit in &mut results.items {
        if !filter.visible(hit) {continue;}
        if hit.needs_detail() {
            match detail(hit.clone()) {
                Ok(updated)=>*hit=updated,
                Err(error)=>results.errors.push((hit.provider,error.to_string())),
            }
        }
        if filter.visible(hit) {break;}
    }
}

pub(super) fn apply_series(q:&mut Queue,tree:&tree::Tree,values:&Fields)->usize {
    let Some(i)=q.active else {return 0;};
    let media=q.files[i].media();
    let mut n=0;
    for &j in tree.group(i) {
        let f=&mut q.files[j];
        let other=f.media();
        if media.kind()!=other.kind() {continue;}
        n+=1;
        // Batch fields are private to the selected book, even within the same series.
        if j == i {
            let batch = f.values_mut(true);
            batch.clear();
            rules::apply(batch, values, other.keys(), false);
        }
        rules::apply(&mut f.fields,values,other.keys().filter(|&k|other!=Media::Text || k!="number"),false);
        rules::complete(f,None,false);
    }
    n
}

impl Desk {
    pub(super) fn provider_width(&self, media: Media, w: &Window) -> f32 {
        let face = Lettering::workspace(13., 400., self.c.ink);
        self.work.metadata.explorer.policy.list(media).into_iter()
            .map(|provider| f32::from(face.shape(interface::tr(provider.display_name()), w).width) + 42.)
            .fold(0., f32::max)
    }

    pub(super) fn provider_source(&self,media:Media)->Provider {
        let d=&self.work.metadata.explorer;
        if self.automated && let Some(v)=&d.session {return v.source;}
        d.policy.preferences[media.kind()]
    }

    pub(crate) fn adopt_search_preferences(&mut self,policy:Policy) {
        let d=&mut self.work.metadata.explorer;
        d.policy=policy;
        d.error.clear();
        // Refresh after any in-flight read of the previous settings finishes.
        if d.loading {d.catalog=None;}
    }

    pub(super) fn discovery_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu==Menu::MetaFilters {self.configure_if_ready(w,cx);}
        if self.menu==Menu::MetaSearch {self.discover_images(w,cx);}
        self.sync_title_choices(w,cx);
        let present = self.discovery_present();
        let state=&mut self.work.metadata;
        let d=&mut state.explorer;
        if !present {
            if self.menu != Menu::MetaFilters { d.cache_error.clear(); }
            d.backdrop = Default::default();
            d.entrance = Default::default();
            if !d.titles.is_empty() {d.titles=Default::default();}
        }
        if !matches!(self.menu,Menu::MetaSearch|Menu::MetaSources|Menu::MetaFilters|Menu::MetaCover) {
            d.form=None;
            if d.session.is_some() {d.discard(w,cx);state.lookup.cancel();}
        }
        if self.work.tab!=Tab::Metadata && self.menu!=Menu::MetaFilters || d.loading || d.saving {return;}
        let Some(link)=self.lib.shared.clone() else {d.catalog=None;return;};
        if d.catalog.as_ref().is_some_and(|other|other.same_catalog(&link)) || d.session.is_some() || d.form.is_some() {return;}
        d.catalog=Some(link.clone());
        d.loading=true;
        let worker=cx.background_spawn(async move{link.provider_policy()});
        cx.spawn(async move |view,cx|{
            let result=worker.await;
            let _=view.update(cx,|s,cx|{
                let d=&mut s.work.metadata.explorer;
                d.loading=false;
                match result {
                    Ok(policy)=>{d.policy=policy;d.error.clear();}
                    Err(_)=>d.error="기존 검색 설정을 읽지 못했습니다. 내 서재만 검색할 수 있습니다.".into(),
                }
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn metadata_query(&self) -> &Entity<TextInput> {
        let state = &self.work.metadata;
        if self.discovery_present() { &state.dialog_query } else { &state.query }
    }

    fn open_metadata_results(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        // The results dialog has its own editable query. Preserve the text,
        // selection and edit history of the field behind it.
        let state = &mut self.work.metadata;
        let Some(session) = &state.explorer.session else { return; };
        state.dialog_query.update(cx, |input, cx| input.set(&session.term, w, cx));
        state.explorer.return_focus = if w.last_input_was_keyboard() { w.focused(cx) } else { None };
        self.pop(Menu::MetaSearch, w, cx);
    }

    fn return_from_results(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.menu = Menu::None;
        self.restore_control(false, w, cx);
        if let Some(previous) = self.work.metadata.explorer.return_focus.take()
            && self.focus.is_focused(w) {
            previous.focus(w, cx);
        }
    }

    pub(super) fn discover(&mut self,page:usize,auto:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.finish_metadata_input(w, cx);
        let file = self.metadata_active();
        let media = file.map_or(Media::Comic, Source::media);
        let Some(link)=self.lib.shared.clone() else {self.message("기존 서재에 연결한 뒤 검색하세요.",cx);return;};
        let d=&self.work.metadata.explorer;
        if d.loading || d.saving {self.message("검색 설정을 확인하고 있습니다.",cx);return;}
        // The isolated desktop fixture searches a local catalogue. Only
        // explicit searches from an interactive session use the provider.
        let source = if self.automated { Provider::Library } else { self.provider_source(media) };
        let term = if auto {
            let Some(file) = file else { return; };
            query_for(file)
        } else { self.metadata_query().read(cx).content.trim().to_string() };
        if term.is_empty() {self.message("검색할 제목을 입력하세요.",cx);return;}
        // Clearing the cache can repeat a search under the open settings dialog.
        let in_settings = self.menu == Menu::MetaFilters && d.session.is_some();
        if !self.automated && (self.menu == Menu::MetaSearch || in_settings) && let Some(session) = &d.session
            && session.choice != source {
            self.search_with_source(media, session.choice, page, w, cx);
            return;
        }
        if self.menu != Menu::MetaSearch && !in_settings { self.work.metadata.explorer.size = None; }
        if auto {self.work.metadata.query.update(cx,|f,cx|f.set(&term,w,cx));}
        let session = Session::new(media, source, term, page.max(1));
        let kind = if auto { RequestKind::Series } else { RequestKind::Search };
        self.run_discovery(link, session, kind, w, cx);
    }

    fn run_discovery(&mut self, link: Shared, session: Session, kind: RequestKind, w: &mut Window, cx: &mut Context<Self>) {
        let guard = self.metadata_active().map(|f| f.path.clone());
        let state=&mut self.work.metadata;
        state.editing=None;
        // The local query returns a new list, so the previous row number
        // no longer identifies the selected result. Compare its original fields.
        let selected = state.explorer.session.as_ref().filter(|_| kind == RequestKind::LocalFilter)
            .and_then(|s| s.results.items.get(s.current()?)).map(|hit| hit.fields.clone());
        state.explorer.discard(w,cx);
        let path = guard.clone();
        let automated=self.automated;
        let auto = kind == RequestKind::Series;
        let (media, source, page) = (session.media, session.source, session.page);
        let term = session.term.clone();
        let mode = if state.explorer.exact && !auto { lookup::TitleMatch::Exact } else { lookup::TitleMatch::Contains };
        let fetch = move |cancelled: &AtomicBool| {
            if source==Provider::Library {
                let files=lookup::search(&link,&term,path.as_deref().unwrap_or(Path::new("")),media,mode,cancelled)?;
                let items=files.into_iter().map(|v|{
                    let mut hit=Hit::new(Provider::Library,get(&v,"title"));
                    hit.fields=v;
                    hit
                }).collect();
                return Ok::<_,anyhow::Error>((None,api::Batch{items,received:1,..Default::default()}));
            }
            ensure!(!automated,"자동 검증 중에는 외부 요청이 차단됩니다.");
            let access=link.provider_access()?;
            let mut batch=api::search(&access,media,source,&term,page,cancelled)?;
            if auto {
                resolve_match(&mut batch,media,&access.policy,|hit|api::detail(&access,media,hit,cancelled));
            }
            Ok((Some(access.policy),batch))
        };
        if auto {
            self.start_series_match(source, session.term, move || fetch(&AtomicBool::new(false)), w, cx);
            return;
        }
        let (id,cancelled)=state.lookup.begin();
        state.explorer.session=Some(session);
        if kind == RequestKind::Search && self.menu != Menu::MetaFilters {
            if self.menu != Menu::MetaSearch {
                self.open_metadata_results(w, cx);
                self.focus.focus(w, cx);
            } else if !state.dialog_query.focus_handle(cx).is_focused(w) {
                self.focus.focus(w, cx);
            }
        }
        let worker=cx.background_spawn(async move { fetch(&cancelled) });
        cx.spawn_in(w,async move |view,cx|{
            let result=worker.await;
            let _=view.update_in(cx,|s,w,cx|{
                if !s.active_discovery(id, guard.as_deref()) {return;}
                let state=&mut s.work.metadata;
                let d=&mut state.explorer;
                let Some(session)=d.session.as_mut() else {return;};
                state.lookup.pending=false;
                match result {
                    Ok((policy,results))=>{
                        if let Some(policy)=policy {d.policy=policy;}
                        session.results=results;
                        session.filter(&d.policy,d.exact);
                        if !session.visible.is_empty() {
                            let at = selected.and_then(|fields| session.visible.iter()
                                .position(|&i| session.results.items[i].fields == fields)).unwrap_or(0);
                            s.inspect_hit(at,w,cx);
                        }
                    }
                    Err(e)=>state.lookup.error=e.to_string(),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    fn start_series_match(&mut self, source: Provider, query: String,
        fetch: impl FnOnce() -> anyhow::Result<(Option<Policy>, api::Batch)> + Send + 'static,
        w: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.metadata_active() else { return; };
        let (guard, media) = (file.path.clone(), file.media());
        self.work.metadata.lookup.cancel();
        self.run_atomic("시리즈 자동 매칭 중...", w, cx, move || Ok(fetch()), move |s, result, _, cx| {
            if s.metadata_active().is_some_and(|f| f.path == guard) {
                s.complete_series_match(source, media, &query, result, cx);
            }
        });
    }

    fn complete_series_match(&mut self, source: Provider, media: Media, query: &str,
        result: anyhow::Result<(Option<Policy>, api::Batch)>, cx: &mut Context<Self>) {
        let state = &mut self.work.metadata;
        let (policy, results) = match result {
            Ok(value) => value,
            Err(error) => {
                state.status = interface::format("자동 매칭 실패: {}", &[&search_error(&error.to_string())]);
                return;
            }
        };
        if let Some(policy) = policy { state.explorer.policy = policy; }
        if results.received == 0 && let Some((_, error)) = results.errors.first() {
            state.status = if error.is_empty() { "자동 매칭에 실패했습니다.".into() } else { search_error(error) };
            return;
        }
        let policy = &state.explorer.policy;
        let Some(hit) = results.items.iter().find(|h| source == Provider::Library || policy.filter(media).visible(h)) else {
            state.status = "자동 매칭 결과가 없습니다.".into();
            self.message("검색 결과가 없습니다.", cx);
            return;
        };
        let data = if source == Provider::Library { hit.fields.clone() } else { hit.edits(media, query, policy, false) };
        apply_series(&mut self.work.queues[2], &state.tree, &data);
        if results.errors.iter().any(|(provider,_)|*provider==hit.provider) {
            let text="상세 조회에 실패해 기본 검색 결과로 자동 매칭했습니다.";
            state.status=text.into();
            self.notice(crate::notice::Tone::Warning,text,cx);
            return;
        }
        state.status = "시리즈 자동 매칭을 적용했습니다.".into();
        self.notice(crate::notice::Tone::Success, "시리즈 자동 매칭이 완료되었습니다.", cx);
    }

    fn active_discovery(&self, id: u64, path: Option<&Path>) -> bool {
        self.discovery_present() && self.work.metadata.lookup.id == id
            && self.metadata_active().map(|file| file.path.as_path()) == path
    }

    fn inspect_hit(&mut self,position:usize,w:&mut Window,cx:&mut Context<Self>) {
        let state=&mut self.work.metadata;
        let guard = state.bound.clone();
        let Some(session)=state.explorer.session.as_mut() else {return;};
        let Some(&index)=session.visible.get(position) else {return;};
        if session.selected==position && (session.detail_pending || session.image_pending) {return;}
        let hit=session.results.items[index].clone();
        let media=session.media;
        if let Some((img,_))=session.image.take() {cx.drop_image(img,Some(w));}
        session.assist=Default::default();
        session.notice.clear();
        session.selected=position;
        crate::style::scroll::reveal_item(&session.scroll, position, w, cx);
        session.card=ScrollHandle::new();
        session.detail_pending=!self.automated && hit.needs_detail() && !session.detailed.contains(&index);
        session.image_pending = !self.automated && !hit.covers.is_empty();
        let (id,cancelled)=state.lookup.begin();
        state.lookup.pending=session.detail_pending;
        cx.notify();
        if session.detail_pending {
            let Some(link) = self.lib.shared.clone() else {
                state.lookup.pending = false;
                session.detail_pending = false;
                return;
            };
            let code=hit.id.clone();
            let provider=hit.provider;
            let worker=cx.background_spawn(async move {
                let access=link.provider_access()?;
                api::detail(&access,media,hit,&cancelled)
            });
            cx.spawn_in(w,async move |view,cx|{
                let result=worker.await;
                let _=view.update_in(cx,|s,w,cx|{
                    if !s.active_discovery(id, guard.as_deref()) {return;}
                    let state=&mut s.work.metadata;
                    let d=&mut state.explorer;
                    let Some(current)=d.session.as_mut() else {return;};
                    if current.current()!=Some(index) || current.hit().is_none_or(|h|h.id!=code || h.provider!=provider) {return;}
                    current.detail_pending=false;
                    current.image_pending=false;
                    state.lookup.pending=false;
                    current.detailed.insert(index);
                    let mut message=None;
                    match result {
                        Ok(new) if new.id==code && new.provider==provider=>{
                            current.results.items[index]=new;
                            current.filter(&d.policy,d.exact);
                        }
                        _=>{
                            message=Some("상세 조회에 실패했습니다. 기본 검색 결과를 확인하세요.");
                        }
                    }
                    if !current.visible.is_empty() {
                        let j=current.selected;
                        s.inspect_hit(j,w,cx);
                    }
                    if let Some(text)=message && let Some(current)=s.work.metadata.explorer.session.as_mut() {
                        current.notice=text.into();
                    }
                    cx.notify();
                });
            }).detach();
        } else if session.image_pending {
            let worker=cx.background_spawn(async move {api::thumbnail(&hit,&cancelled)});
            cx.spawn(async move |view,cx|{
                let data=worker.await;
                let _=view.update(cx,|s,cx|{
                    if !s.active_discovery(id, guard.as_deref()) {return;}
                    if let Some(current)=&mut s.work.metadata.explorer.session && current.current()==Some(index) {
                        current.image=data;
                        current.image_pending=false;
                        cx.notify();
                    }
                });
            }).detach();
        }
    }

    fn can_pick_image(&self)->bool {
        let state=&self.work.metadata;
        !state.explorer.saving && !state.lookup.pending && self.metadata_active().is_some_and(covers::editable)
            && state.explorer.session.as_ref().is_some_and(|v|v.image.is_some() && !v.image_pending && !v.detail_pending)
    }

    fn pick_image(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if !self.can_pick_image() {return;}
        let d=&mut self.work.metadata.explorer;
        let Some((_,data))=d.session.as_ref().and_then(|v|v.image.as_ref()) else {return;};
        let input=images::Input::Bytes(data.clone());
        d.discard(w,cx);
        self.import_artwork(input,covers::Origin::Search,w,cx);
    }

    fn select_hit(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.metadata_active().is_none() { return; }
        let blank=self.metadata_active().is_some_and(|f|covers::editable(f)
            && f.meta.as_ref().is_some_and(|v|v.allow_auto_cover()));
        let state=&mut self.work.metadata;
        let d=&mut state.explorer;
        let Some(session)=d.session.as_ref() else {return;};
        if session.detail_pending || d.saving || state.lookup.pending {return;}
        let Some(data)=session.data(&d.policy) else {return;};
        let image=if blank {
            if session.image_pending {
                self.message("표지를 불러오는 중입니다. 잠시 후 다시 선택하세요.",cx);
                return;
            }
            session.image.as_ref().map(|v|images::Input::Bytes(v.1.clone()))
        } else {None};
        state.lookup.cancel();
        d.discard(w,cx);
        let text = "검색 결과를 일괄 편집창에 불러왔습니다.";
        state.status = text.into();
        self.return_from_results(w, cx);
        self.metadata_merge(&data);
        if let Some(input)=image {self.import_artwork(input,covers::Origin::Automatic,w,cx);}
        self.notice(crate::notice::Tone::Success, text, cx);
        cx.notify();
    }

    #[cfg(feature="visual-checks")]
    pub(super) fn visible_results(&self)->usize {
        self.work.metadata.explorer.session.as_ref().map_or(0,|v|v.visible.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn unified_search_reports_failure_even_if_only_one_provider_was_enabled() {
        let mut v = Session::new(Media::Comic, Provider::Unified, "책".into(), 1);
        v.results.errors.push((Provider::Ridi, "HTTP 503".into()));
        interface::with_language(1, || {
            assert_eq!(render::result_status(Some(&v), false, ""), "All API searches failed.");
            v.source = Provider::Ridi;
            assert_eq!(render::result_status(Some(&v), false, ""), "HTTP 503");
            assert_eq!(render::result_status(Some(&v), true, ""), "Searching...");
            let policy = Policy::read(&serde_json::json!({}));
            let key = policy.targets(Media::Comic, Provider::Yes24).unwrap_err().to_string();
            assert_eq!(render::result_status(Some(&v), false, &key), "API key is required. Please set it in Settings.");
        });
    }

    #[::core::prelude::v1::test]
    fn provider_errors_keep_the_http_status_and_key_name_in_the_window_language() {
        let key="Hardcover에 필요한 API 키를 설정하세요.";
        let server="제공처의 서버 오류입니다. 잠시 뒤 다시 시도하세요. (HTTP 503)";
        interface::with_language(0,||assert_eq!(search_error(server),server));
        interface::with_language(1,||{
            assert_eq!(search_error(key),"Set the API key for Hardcover.");
            assert_eq!(search_error(server),"The provider reported a server error. Try again later. (HTTP 503)");
        });
        interface::with_language(2,||{
            assert_eq!(search_error(key),"HardcoverのAPIキーを設定してください。");
            assert_eq!(search_error("사이트가 자동 요청을 허용하지 않았습니다."),"サイトが自動リクエストを拒否しました。");
        });
    }

    #[::core::prelude::v1::test]
    fn matching_resolves_details_until_the_first_visible_result_and_keeps_partial_data() {
        let policy=Policy::read(&serde_json::json!({"metadata_search_settings":{"comic":{"excludedResultTags":["종료"]}}}));
        let mut batch=api::Batch{items:vec![Hit::new(Provider::Ridi,"첫 책"),Hit::new(Provider::Vine,"둘째 책"),
            Hit::new(Provider::Kmas,"셋째 책")],..Default::default()};
        resolve_match(&mut batch,Media::Comic,&policy,|mut h|{
            match h.provider {
                Provider::Ridi=>h.fields.insert("tags","종료".into()),
                Provider::Vine=>h.fields.insert("writer","작가".into()),
                _=>panic!("unexpected detail"),
            };
            Ok(h)
        });
        let first=batch.items.iter().find(|h|policy.filter(Media::Comic).visible(h)).unwrap();
        assert_eq!(first.fields["writer"],"작가");
        resolve_match(&mut batch,Media::Comic,&policy,|_|anyhow::bail!("조회 실패"));
        assert_eq!(batch.errors,[(Provider::Vine,"조회 실패".to_owned())]);
        assert_eq!(batch.items[1].title,"둘째 책");
    }

    #[::core::prelude::v1::test]
    fn exact_search_only_accepts_the_complete_original_title_and_preserves_pages() {
        let mut v = Session::new(Media::Comic, Provider::Unified, "톰 소여".into(), 2);
        let titles = ["톰 소여의 모험", "톰 소여", "톰 소여 1권", "톰소여", "톰 소여!", "톰  소여", " 톰 소여 "];
        v.results.items = titles.into_iter().map(|name| Hit::new(Provider::Ridi, name)).collect();
        v.results.items.push(Hit::new(Provider::Vine, &v.term.nfd().collect::<String>()));
        v.results.items[0].fields.insert("series", v.term.clone());
        v.results.next = true;
        let policy = Policy::default();
        v.filter(&policy, false);
        v.selected = 2;
        v.assist.result = Some(Hit::new(Provider::Ridi, "톰 소여"));
        v.assist.translated = true;
        v.filter(&policy, true);
        assert_eq!(v.visible, [1, 6, 7]);
        assert_eq!(v.current(), Some(1));
        assert!(v.assist.result.is_none());
        v.selected = 2;
        v.filter(&policy, false);
        assert_eq!(v.visible.len(), 8);
        assert_eq!(v.current(), Some(7));
        v.results.items[7].title = "톰 소여 (개정판)".into();
        v.filter(&policy, true);
        assert_eq!(v.visible, [1, 6]);
        assert!(v.results.next);
        assert_eq!(v.page, 2);
        v.term = "소여".into();
        v.filter(&policy, true);
        assert!(v.hit().is_none());
        assert!(v.results.next);
    }

    #[::core::prelude::v1::test]
    fn excluded_page_keeps_next_and_selected_book_is_removed_if_details_change() {
        let policy=Policy::read(&serde_json::json!({"metadata_search_settings":{"comic":{"excludedResultTags":["종료"]}}}));
        let mut v=Session::new(Media::Comic,Provider::Unified,"작품".to_owned(),1);
        let mut hit=Hit::new(Provider::Ridi,"작품 1");
        hit.fields.insert("tags","종료".into());
        v.results=api::Batch{items:vec![hit,Hit::new(Provider::Vine,"작품 2")],next:true,received:2,..Default::default()};
        v.filter(&policy,false);
        assert_eq!(v.current(),Some(1));
        v.assist.translated=true;
        v.assist.result=Some(Hit::new(Provider::Vine,"translated"));
        v.results.items[1].fields.insert("genre","종료".into());
        v.filter(&policy,false);
        assert!(v.visible.is_empty() && v.current().is_none() && v.results.next);
        assert!(v.hit().is_none() && v.assist.result.is_none());
        v.filter(&Policy::default(),false);
        assert_eq!(v.visible,[0,1]);
        assert_eq!(v.hit().unwrap().title,"작품 1");
    }

    #[::core::prelude::v1::test]
    fn changing_query_and_closing_cancel_both_worker_tokens() {
        let mut lookup=lookup::Search::default();
        let (a,first)=lookup.begin();
        let (b,second)=lookup.begin();
        assert_ne!(a,b);
        assert!(first.load(Ordering::Acquire) && !second.load(Ordering::Acquire));
        lookup.cancel();
        assert_ne!(lookup.id,b);
        assert!(second.load(Ordering::Acquire) && !lookup.pending);
    }

    #[::core::prelude::v1::test]
    fn auto_match_uses_the_books_series_then_title_then_filename() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let (mut q, _) = super::super::tests::setup(dir.path())?;
        let book = &mut q.files[0];
        book.fields.insert("series", "두 번째 04권".into());
        book.fields.insert("title", "별의 기록 02권".into());
        assert_eq!(query_for(book), "두 번째");
        book.fields.insert("series", "  ".into());
        assert_eq!(query_for(book), "별의 기록");
        book.fields.remove("title");
        assert_eq!(query_for(book), "첫 책");
        Ok(())
    }

    #[::core::prelude::v1::test]
    fn batch_match_populates_individual_and_bulk_fields_but_keeps_txt_numbers()->anyhow::Result<()> {
        let dir=tempfile::tempdir()?;
        let (mut q,tree)=super::super::tests::setup(dir.path())?;
        q.toggle(1);
        q.files[0].values_mut(true).insert("publisher", "이전 일괄 값".into());
        q.files[1].values_mut(true).insert("writer", "따로 입력한 값".into());
        let values=Fields::from([("writer","테스트".into()),("number","90".into())]);
        assert_eq!(apply_series(&mut q,&tree,&values),2);
        assert_eq!(get(q.files[0].values(true), "writer"), "테스트");
        assert_eq!(get(q.files[0].values(true), "publisher"), "");
        assert_eq!(get(q.files[1].values(true), "writer"), "따로 입력한 값");
        for row in &q.files[..2] {
            assert_eq!(get(&row.fields,"writer"),"테스트");
            assert_eq!(get(&row.fields,"number"),"7.20");
        }
        for row in &q.files[2..] {assert_eq!(get(row.values(true),"writer"),"");}
        assert_eq!(get(&q.files[1].fields,"title"),"첫 책 03권");
        Ok(())
    }
}
