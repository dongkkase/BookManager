use super::*;
use crate::shared::Shared;
use crate::work::images::web as address;
use web::Engine;

mod strip;

#[derive(Clone)]
enum Entry {
    Catalog(Box<api::Hit>),
    Web(web::Hit),
    #[cfg(feature="visual-checks")]
    Sample(Candidate),
}

impl Entry {
    fn title(&self)->&str {
        match self {
            Self::Web(hit)=>&hit.title,
            Self::Catalog(hit)=>&hit.title,
            #[cfg(feature="visual-checks")]
            Self::Sample(_)=>"표지 검색 예시",
        }
    }

    fn small(self,cancel:&AtomicBool)->Option<(Picture,Candidate)> {
        if cancel.load(Ordering::Acquire) {return None;}
        let data=match self {
            Self::Catalog(mut hit)=>{
                hit.covers.reverse();
                let (pic,data)=api::thumbnail(&hit,cancel)?;
                return Some((pic,Candidate::new(&data).ok()?));
            }
            Self::Web(hit)=>address::bytes(&hit.preview).ok()?,
            #[cfg(feature="visual-checks")]
            Self::Sample(candidate)=>candidate.bytes().ok()?,
        };
        let asset=Candidate::new(&data).ok()?;
        Some((art::decode_cover(data,false)?,asset))
    }

    fn original(self,link:Option<Shared>,media:Media,thumb:Option<&Candidate>,stop:&AtomicBool)->Option<Candidate> {
        if stop.load(Ordering::Acquire) {return None;}
        let bytes=match self {
            Self::Catalog(item)=>{
                let hit=if item.needs_detail() {
                    let access=link?.provider_access().ok()?;
                    api::detail(&access,media,*item,stop).ok()?
                } else {
                    if item.covers.len()==1 && thumb.is_some() {return None;}
                    *item
                };
                api::thumbnail(&hit,stop)?.1
            }
            Self::Web(hit)=>{
                if hit.preview==hit.original && thumb.is_some() {return None;}
                address::bytes(&hit.original).ok()?
            }
            #[cfg(feature="visual-checks")]
            Self::Sample(_)=>return None,
        };
        Candidate::new(&bytes).ok()
    }
}

fn larger(a:&Candidate,b:&Candidate)->bool {
    let area=|v:&Candidate|{let (w,h)=v.dimensions();u64::from(w)*u64::from(h)};
    area(a)>area(b)
}

#[derive(Default)]
struct Results {
    entries:Vec<Entry>,
    warning:String,
    failed:bool,
    next:bool,
}

impl Results {
    fn failure(message: &str) -> Self {
        Self { failed: true, warning: interface::tr(message).to_owned(), ..Self::default() }
    }

    fn catalog(batch:api::Batch)->Self {
        if batch.received == 0 && !batch.errors.is_empty() {
            return Self::failure("표지 검색에 실패했습니다. 다시 시도하세요.");
        }
        // The provider service already removes duplicate books by source and ID.
        // Different results can share one thumbnail.
        let entries = batch.items.into_iter()
            .filter(|hit| !hit.covers.is_empty() || hit.needs_detail())
            .map(|hit| Entry::Catalog(Box::new(hit))).collect();
        let warning = if batch.errors.is_empty() { String::new() } else {
            let names = batch.errors.iter().map(|(source, _)| source.name()).collect::<Vec<_>>().join(", ");
            interface::translated!("{} 검색 실패. 다른 출처의 결과는 선택할 수 있습니다.", names)
        };
        Self { entries, warning, failed: false, next: batch.next }
    }
}

#[derive(Default)]
pub(in crate::work::tools::covers) struct Search {
    pub(super) catalog:bool,
    pub(super) engine:Engine,
    page:usize,
    query:String,
    results:Results,
    visible:HashMap<usize,Option<(Picture,Candidate)>>,
    loading:HashSet<usize>,
    stop:Arc<AtomicBool>,
    busy:bool,
    selected:Option<usize>,
    offset:f32,
    target:f32,
    last:Option<Instant>,
}

impl Drop for Search {
    fn drop(&mut self) {self.stop.store(true,Ordering::Release);}
}

impl Search {
    pub(super) fn reset(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.stop.store(true,Ordering::Release);
        for (pic,_) in self.visible.drain().filter_map(|(_,v)|v) {cx.drop_image(pic,Some(w));}
        let (catalog,engine)=(self.catalog,self.engine);
        *self=Self::default();
        self.catalog=catalog;
        self.engine=engine;
    }

    pub(super) fn working(&self)->bool {self.busy || !self.loading.is_empty()}

    pub(super) fn pending_other_query(&self, input: &str) -> bool {
        self.busy && input.trim() != self.query && web::query(input).as_deref() != Some(self.query.as_str())
    }

    pub(super) fn suspend(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        if self.busy { return self.reset(w, cx); }
        self.stop.store(true, Ordering::Release);
        self.stop = Default::default();
        self.loading.clear();
        self.last = None;
    }
}

impl Editor {
    pub(super) fn switch_search(&mut self,catalog:bool,w:&mut Window,cx:&mut Context<Desk>) {
        if self.search.catalog==catalog {return;}
        if catalog {self.transfer.zone=None;}
        // Keep the last completed page and its small visible strip on each tab.
        // An unfinished request may not populate the other tab after the swap.
        self.search.suspend(w, cx);
        std::mem::swap(&mut self.search,&mut self.hidden_search);
        self.search.catalog=catalog;
        let term=web::query(&self.picker.read(cx).content);
        if self.search.page!=0 && term.as_ref()!=Some(&self.search.query) {self.search.reset(w,cx);}
    }

    pub(super) fn media(&self)->Media {
        self.current.as_ref().map_or(Media::Book,|b|Media::of(&b.path))
    }

    pub(super) fn source(&self) -> Provider {
        // API keys are checked at search time. Falling back to a different
        // service when a key is missing would send the query to other sites.
        self.prefs.selected.filter(|p| p.allows(self.media()) && !self.prefs.policy.disabled.contains(p))
            .unwrap_or(Provider::Unified)
    }
}

impl Desk {
    pub(crate) fn cover_web_picture(&self, i: usize, cx: &App) -> Option<crate::work::WebPicture> {
        let editor = &self.work.tools.covers;
        let state = &editor.search;
        if self.menu != Menu::None || self.work.tab != Tab::Tools || self.work.tools.current != Tool::Cover
            || !self.split_web() || state.busy || editor.report.is_some()
            || web::query(&editor.picker.read(cx).content).as_ref() != Some(&state.query) { return None; }
        let address = match state.results.entries.get(i)? {
            Entry::Web(hit) => Some(hit.preview.clone()),
            #[cfg(feature = "visual-checks")]
            Entry::Sample(_) => None,
            _ => return None,
        };
        Some(crate::work::WebPicture {
            address, guard: state.stop.clone(), back: state.page > 1,
            picture: state.visible.get(&i).and_then(|v| v.as_ref()).map(|(p, _)| p.clone()),
        })
    }

    pub(crate) fn cover_picture_action(&mut self, i: usize, row: usize, w: &mut Window, cx: &mut Context<Self>) {
        let page = self.work.tools.covers.search.page;
        match row {
            0 => self.choose_art_hit(i, w, cx),
            3 if page > 1 => self.begin_art_search(page - 1, w, cx),
            4 => self.begin_art_search(page, w, cx),
            _ => {}
        }
    }

    pub(super) fn turn_art_page(&mut self, page: usize, w: &mut Window, cx: &mut Context<Self>) {
        // Paging belongs to the displayed results even if a new query has been typed.
        let editor = &self.work.tools.covers;
        let term = &editor.search.query;
        if editor.search.catalog && editor.picker.read(cx).content.as_ref() != term {
            editor.picker.update(cx, |input, cx| input.set(term, w, cx));
        }
        self.begin_art_search(page, w, cx);
    }

    pub(super) fn begin_art_search(&mut self,page:usize,w:&mut Window,cx:&mut Context<Self>) {
        if self.work_busy() || self.menu != Menu::None { return; }
        let editor=&mut self.work.tools.covers;
        if editor.current.is_none() || editor.archive || editor.report.is_some() {return;}
        let Some(term)=web::query(&editor.picker.read(cx).content) else {
            self.message("검색어는 1~300자로 입력하세요.",cx);
            return;
        };
        let media=editor.media();
        let source=editor.source();
        let state=&mut editor.search;
        let page=if term!=state.query {1} else {page.clamp(1,10000)};
        state.reset(w,cx);
        editor.sources.set_offset(Point::default());
        state.query=term.clone();
        state.page=page;
        let (catalog, engine) = (state.catalog, state.engine);
        if self.automated {
            #[cfg(feature = "visual-checks")]
            { editor.search_count += 1; }
            cx.notify();
            return;
        }
        state.busy = true;
        let link=self.lib.shared.clone();
        let guard=state.stop.clone();
        let stop=guard.clone();
        let language=crate::interface::current();
        let worker=cx.background_spawn(async move {
            let lookup=||->Result<Results>{
                if stop.load(Ordering::Acquire) {return Ok(Results::default());}
                if catalog {
                    let access=link.context("서재 연결과 검색원 설정을 확인하세요.")?.provider_access()?;
                    if access.policy.targets(media, source).is_err() {
                        return Ok(Results::failure(if source == Provider::Unified {
                            "사용 가능한 메타데이터 검색 API가 없습니다. 설정에서 소스 활성화 상태와 필요한 API 키를 확인하세요."
                        } else {
                            "환경설정에서 API 키를 입력해주세요."
                        }));
                    }
                    Ok(Results::catalog(api::search(&access,media,source,&term,page,&stop)?))
                } else {
                    let entries=engine.search(&term,page)?.into_iter().map(Entry::Web).collect::<Vec<_>>();
                    Ok(Results{next:entries.len()>=10,entries,..Results::default()})
                }
            };
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(||crate::interface::with_language(language,lookup))) {
                Ok(Ok(items))=>items,
                _ => interface::with_language(language, || Results::failure(if catalog {
                    "표지 검색에 실패했습니다. 다시 시도하세요."
                } else {
                    "이미지를 불러올 수 없습니다. 브라우저에서 확인하세요."
                })),
            }
        });
        cx.spawn_in(w, async move |view, cx| {
            let response = worker.await;
            let _ = view.update_in(cx, |s, w, cx| {
                if guard.load(Ordering::Acquire) { return; }
                let editor = &mut s.work.tools.covers;
                if editor.search.pending_other_query(&editor.picker.read(cx).content) {
                    editor.search.reset(w, cx);
                    cx.notify();
                    return;
                }
                if catalog && !response.warning.is_empty() {
                    s.message(response.warning.clone(), cx);
                }
                let v=&mut s.work.tools.covers.search;
                v.busy=false;
                v.results=response;
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(super) fn art_strip_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let width=self.art_strip_width();
        let state=&mut self.work.tools.covers.search;
        if state.results.entries.is_empty() {return;}
        if !state.catalog { state.animate(width,w,cx); }
        let visible = self.art_search_range();
        let state = &mut self.work.tools.covers.search;
        state.visible.retain(|idx,item|{
            if visible.contains(idx) {return true;}
            if let Some((old,_))=item.take() {cx.drop_image(old,Some(w));}
            false
        });
        for i in visible {
            if state.loading.len()>=2 {break;}
            if state.visible.contains_key(&i) || state.loading.contains(&i) {continue;}
            let item=state.results.entries[i].clone();
            if self.automated {
                #[cfg(not(feature="visual-checks"))]
                continue;
                #[cfg(feature="visual-checks")]
                if !matches!(item,Entry::Sample(_)) {continue;}
            }
            state.loading.insert(i);
            let stop=state.stop.clone();
            let guard=stop.clone();
            let worker=cx.background_spawn(async move {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(||item.small(&stop))).ok().flatten()
            });
            cx.spawn(async move |view,cx|{
                let result=worker.await;
                let _=view.update(cx,|s,cx|{
                    if guard.load(Ordering::Acquire) {return;}
                    let state=&mut s.work.tools.covers.search;
                    state.loading.remove(&i);
                    state.visible.insert(i,result);
                    cx.notify();
                });
            }).detach();
        }
    }

    pub(super) fn choose_art_hit(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        let editor=&mut self.work.tools.covers;
        let media=editor.media();
        let state=&mut editor.search;
        let Some(hit)=state.results.entries.get(i).cloned() else {return;};
        if self.automated {
            #[cfg(not(feature="visual-checks"))]
            return;
            #[cfg(feature="visual-checks")]
            if !matches!(hit,Entry::Sample(_)) {return;}
        }
        let thumb=state.visible.get(&i).and_then(|v|v.as_ref()).map(|(_,asset)|asset.clone());
        let origin = if state.catalog { Origin::Catalog } else { Origin::Web(state.engine) };
        state.selected=Some(i);
        let link=self.lib.shared.clone();
        self.focus.focus(w,cx);
        self.load_tool_image(true, Some(origin), move |stop| {
            let better=hit.original(link,media,thumb.as_ref(),stop);
            let chosen=match (better,thumb) {
                (Some(v),Some(t))=>if larger(&v,&t) {v} else {t},
                (Some(v),None)|(None,Some(v))=>v,
                _=>anyhow::bail!("이 그림을 가져올 수 없습니다. 다른 결과를 선택하세요."),
            };
            Ok(Some(chosen))
        },w,cx);
    }
}

#[cfg(feature="visual-checks")]
impl Search {
    pub(super) fn mock(&mut self,candidate:Candidate,query:String,count:usize,w:&mut Window,cx:&mut Context<Desk>) {
        self.reset(w,cx);
        self.query=query;
        self.page=1;
        self.results=Results{entries:vec![Entry::Sample(candidate);count],next:true,..Results::default()};
    }

    pub(super) fn stats(&self)->[usize;3] {
        [self.results.entries.len(),self.visible.values().flatten().count(),self.selected.map_or(0,|v|v+1)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn pending_results_only_match_the_current_normalized_title() {
        use unicode_normalization::UnicodeNormalization;

        let mut state = Search::default();
        state.busy = true;
        state.query = "여름".into();
        assert!(!state.pending_other_query(" 여름 "));
        assert!(!state.pending_other_query(&"여름".nfd().collect::<String>()));
        assert!(state.pending_other_query("여름 2"));
        assert!(state.pending_other_query(""));
    }

    #[::core::prelude::v1::test]
    fn mixed_providers_keep_distinct_covers_and_failed_source_names() {
        let mut hit = api::Hit::new(Provider::Ridi, "봄");
        hit.id = "1".into();
        hit.covers.push("https://test.invalid/a".into());
        let mut edition = hit.clone();
        edition.id = "2".into();
        let mut other = hit.clone();
        other.provider = Provider::OpenLibrary;
        let items = vec![hit, edition, other, api::Hit::new(Provider::Google, "이미지 없음")];
        let errors = vec![(Provider::Kmas, "private".into()), (Provider::Munpia, "private".into())];
        let result = Results::catalog(api::Batch { items, received: 2, errors, next: true });
        assert!(result.next && !result.failed);
        assert_eq!(result.entries.len(), 3);
        assert!(result.warning.contains("한국웹툰, 문피아"));
        assert!(!result.warning.contains("private"));
    }

    #[::core::prelude::v1::test]
    fn failed_cover_search_and_an_empty_page_have_different_feedback() {
        let failure = Results::catalog(api::Batch {
            errors: vec![(Provider::Ridi, "private".into())],
            ..Default::default()
        });
        assert!(failure.failed && !failure.next);
        assert!(!failure.warning.is_empty() && !failure.warning.contains("private"));
        let empty = Results::catalog(api::Batch { received: 1, ..Default::default() });
        assert!(!empty.failed && empty.warning.is_empty());
    }

    #[::core::prelude::v1::test]
    fn next_page_and_horizontal_range_keep_a_small_working_set() {
        let mut v=Search::default();
        v.results.entries=vec![Entry::Web(web::Hit{preview:String::new(),original:String::new(),title:String::new()});1000];
        v.offset=v.limit(780.);
        assert_eq!(v.range(780.).end,1000);
        assert!(v.range(780.).len()<=10);
    }
}
