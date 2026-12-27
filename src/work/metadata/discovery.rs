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

#[derive(Default)]
pub(super) struct Explorer {
    catalog:Option<Shared>,
    pub(super) loading:bool,
    pub(super) saving:bool,
    policy:Policy,
    back:bool,
    form:Option<Form>,
    backdrop: crate::style::Visibility,
    size:Option<(f32,f32)>,
    pending_page:Option<usize>,
    session:Option<Session>,
    error:String,
}

struct Session {
    term:String,
    page:usize,
    media:Media,
    source:Provider,
    choice:Provider,
    auto:bool,
    results:api::Batch,
    visible:Vec<usize>,
    selected:usize,
    detailed:HashSet<usize>,
    scroll:ScrollHandle,
    card:ScrollHandle,
    image:Option<(Picture,Vec<u8>)>,
    detail_pending:bool,
    image_pending:bool,
    notice:String,
    assist:Assist,
    thumbs:thumbnails::Thumbs,
}

impl Session {
    fn new(media:Media,source:Provider,term:String,page:usize,auto:bool)->Self {
        Self{media,source,choice:source,term,page,auto,results:Default::default(),visible:vec![],selected:0,detailed:HashSet::new(),
            scroll:Default::default(),card:Default::default(),image:None,detail_pending:false,image_pending:false,notice:String::new(),assist:Default::default(),thumbs:Default::default()}
    }

    fn filter(&mut self,policy:&Policy) {
        let selected=self.visible.get(self.selected).copied();
        self.visible=self.results.items.iter().enumerate()
            .filter_map(|(i,h)|(self.source==Provider::Library || policy.filter(self.media).visible(h)).then_some(i)).collect();
        self.selected=selected.and_then(|id|self.visible.iter().position(|&i|i==id)).unwrap_or(0);
        if self.current()!=selected {
            self.assist.translated=false;
            self.assist.result=None;
        }
    }

    fn current(&self)->Option<usize> {self.visible.get(self.selected).copied()}

    fn hit(&self)->Option<&Hit> {
        if self.assist.translated && let Some(value)=self.assist.result.as_ref() {return Some(value);}
        self.results.items.get(self.current()?)
    }

    fn data(&self,policy:&Policy)->Option<Fields> {
        let hit=self.hit()?;
        Some(if self.source==Provider::Library {hit.fields.clone()} else {hit.edits(self.media,&self.term,policy,!self.auto)})
    }
}

fn apply_series(q:&mut Queue,tree:&tree::Tree,values:&Fields)->usize {
    let Some(i)=q.active else {return 0;};
    let media=q.files[i].media();
    let mut n=0;
    for &j in tree.group(i) {
        let f=&mut q.files[j];
        let other=f.media();
        if media.kind()!=other.kind() {continue;}
        n+=1;
        rules::apply(f.values_mut(true),values,other.keys(),false);
        rules::apply(&mut f.fields,values,other.keys().filter(|&k|other!=Media::Text || k!="number"),false);
        rules::complete(f,None,false);
    }
    n
}

impl Desk {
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
        let present = self.discovery_present();
        let state=&mut self.work.metadata;
        let d=&mut state.explorer;
        if !present { d.backdrop = Default::default(); }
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

    pub(super) fn discover(&mut self,page:usize,auto:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.finish_metadata_input(w, cx);
        let Some(file)=self.metadata_active() else {return;};
        let (path,media)=(file.path.clone(),file.media());
        let Some(link)=self.lib.shared.clone() else {self.message("기존 서재에 연결한 뒤 검색하세요.",cx);return;};
        let d=&self.work.metadata.explorer;
        if d.loading || d.saving {self.message("검색 설정을 확인하고 있습니다.",cx);return;}
        // The isolated desktop fixture searches a local catalogue. Only
        // explicit searches from an interactive session use the provider.
        let source = if self.automated { Provider::Library } else { self.provider_source(media) };
        let mut term=self.work.metadata.query.read(cx).content.trim().to_string();
        if auto {
            let inferred=rules::infer(file,true);
            let title=[get(&inferred,"series"),get(&inferred,"title"),&term].into_iter().find(|s|!s.is_empty()).unwrap_or_default();
            term=api::query_title(title);
        }
        if term.is_empty() {self.message("검색할 제목을 입력하세요.",cx);return;}
        if !self.automated && self.menu == Menu::MetaSearch && let Some(session) = &d.session
            && session.choice != source {
            self.search_with_source(media, session.choice, page, w, cx);
            return;
        }
        if self.menu != Menu::MetaSearch { self.work.metadata.explorer.size = None; }
        if auto {self.work.metadata.query.update(cx,|f,cx|f.set(&term,w,cx));}
        let state=&mut self.work.metadata;
        state.editing=None;
        let (id,cancelled)=state.lookup.begin();
        let page=page.max(1);
        state.explorer.discard(w,cx);
        state.explorer.session=Some(Session::new(media,source,term.clone(),page,auto));
        if self.menu!=Menu::MetaSearch {self.pop(Menu::MetaSearch,w,cx);}
        self.focus.focus(w,cx);
        let guard=path.clone();
        let automated=self.automated;
        let worker=cx.background_spawn(async move {
            if source==Provider::Library {
                let files=lookup::search(&link,&term,&path,media,false,&cancelled)?;
                let items=files.into_iter().map(|v|{
                    let mut hit=Hit::new(Provider::Library,get(&v,"title"));
                    hit.fields=v;
                    hit
                }).collect();
                return Ok::<_,anyhow::Error>((None,api::Batch{items,received:1,..Default::default()}));
            }
            ensure!(!automated,"자동 검증 중에는 외부 요청이 차단됩니다.");
            let access=link.provider_access()?;
            let batch=api::search(&access,media,source,&term,page,&cancelled)?;
            Ok((Some(access.policy),batch))
        });
        cx.spawn_in(w,async move |view,cx|{
            let result=worker.await;
            let _=view.update_in(cx,|s,w,cx|{
                if !s.active_discovery(id,&guard) {return;}
                let state=&mut s.work.metadata;
                let d=&mut state.explorer;
                let Some(session)=d.session.as_mut() else {return;};
                state.lookup.pending=false;
                match result {
                    Ok((policy,results))=>{
                        if let Some(policy)=policy {d.policy=policy;}
                        session.results=results;
                        session.filter(&d.policy);
                        if !session.visible.is_empty() {s.inspect_hit(0,w,cx);}
                    }
                    Err(e)=>state.lookup.error=e.to_string(),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    fn active_discovery(&self,id:u64,path:&Path)->bool {
        self.discovery_present() && self.work.metadata.lookup.id==id
            && self.metadata_active().is_some_and(|file|file.path==path)
    }

    fn inspect_hit(&mut self,position:usize,w:&mut Window,cx:&mut Context<Self>) {
        let state=&mut self.work.metadata;
        let Some(guard)=state.bound.clone() else {return;};
        let Some(session)=state.explorer.session.as_mut() else {return;};
        let Some(&index)=session.visible.get(position) else {return;};
        if session.selected==position && (session.detail_pending || session.image_pending) {return;}
        let hit=session.results.items[index].clone();
        let media=session.media;
        if let Some((img,_))=session.image.take() {cx.drop_image(img,Some(w));}
        if let Some(pic)=session.assist.preview.take() {cx.drop_image(pic,Some(w));}
        session.assist=Default::default();
        session.notice.clear();
        session.selected=position;
        session.scroll.scroll_to_item(position);
        session.card=ScrollHandle::new();
        session.detail_pending=!self.automated && hit.needs_detail() && !session.detailed.contains(&index);
        session.image_pending = !self.automated && !session.auto && !hit.covers.is_empty();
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
                    if !s.active_discovery(id,&guard) {return;}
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
                            current.filter(&d.policy);
                        }
                        _=>{
                            if current.auto {current.auto=false;}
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
        } else if session.auto {
            self.select_hit(w,cx);
        } else if session.image_pending {
            let worker=cx.background_spawn(async move {api::thumbnail(&hit,&cancelled)});
            cx.spawn(async move |view,cx|{
                let data=worker.await;
                let _=view.update(cx,|s,cx|{
                    if !s.active_discovery(id,&guard) {return;}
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
        self.import_artwork(input,w,cx);
    }

    fn select_hit(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let blank=self.metadata_active().is_some_and(|f|covers::editable(f)
            && f.meta.as_ref().is_some_and(|v|v.allow_auto_cover()));
        let state=&mut self.work.metadata;
        let d=&mut state.explorer;
        let Some(session)=d.session.as_ref() else {return;};
        if session.detail_pending || d.saving || state.lookup.pending {return;}
        let Some(data)=session.data(&d.policy) else {return;};
        let auto=session.auto;
        let image=if blank && !auto {
            if session.image_pending {
                self.message("표지를 불러오는 중입니다. 잠시 후 다시 선택하세요.",cx);
                return;
            }
            session.image.as_ref().map(|v|images::Input::Bytes(v.1.clone()))
        } else {None};
        state.lookup.cancel();
        d.discard(w,cx);
        self.menu=Menu::None;
        self.focus.focus(w,cx);
        if auto {
            let n=apply_series(&mut self.work.queues[2],&state.tree,&data);
            self.message(crate::interface::translated!("같은 시리즈 {}권에 첫 검색 결과를 적용했습니다. 저장 전에 확인하세요.", n),cx);
        } else {
            self.metadata_merge(&data);
            if let Some(input)=image {self.import_artwork(input,w,cx);}
            self.message("선택한 검색 결과를 일괄 편집란에 불러왔습니다.",cx);
        }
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
    fn excluded_page_keeps_next_and_selected_book_is_removed_if_details_change() {
        let policy=Policy::read(&serde_json::json!({"metadata_search_settings":{"comic":{"excludedResultTags":["종료"]}}}));
        let mut v=Session::new(Media::Comic,Provider::Unified,"작품".to_owned(),1,false);
        let mut hit=Hit::new(Provider::Ridi,"작품 1");
        hit.fields.insert("tags","종료".into());
        v.results=api::Batch{items:vec![hit,Hit::new(Provider::Vine,"작품 2")],next:true,received:2,..Default::default()};
        v.filter(&policy);
        assert_eq!(v.current(),Some(1));
        v.assist.translated=true;
        v.assist.result=Some(Hit::new(Provider::Vine,"translated"));
        v.results.items[1].fields.insert("genre","종료".into());
        v.filter(&policy);
        assert!(v.visible.is_empty() && v.current().is_none() && v.results.next);
        assert!(v.hit().is_none() && v.assist.result.is_none());
        v.filter(&Policy::default());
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
    fn batch_match_populates_individual_and_bulk_fields_but_keeps_txt_numbers()->anyhow::Result<()> {
        let dir=tempfile::tempdir()?;
        let (mut q,tree)=super::super::tests::setup(dir.path())?;
        q.toggle(1);
        let values=Fields::from([("writer","테스트".into()),("number","90".into())]);
        assert_eq!(apply_series(&mut q,&tree,&values),2);
        for row in &q.files[..2] {
            assert_eq!(get(row.values(true),"writer"),"테스트");
            assert_eq!(get(&row.fields,"writer"),"테스트");
            assert_eq!(get(&row.fields,"number"),"7.20");
        }
        for row in &q.files[2..] {assert_eq!(get(row.values(true),"writer"),"");}
        assert_eq!(get(&q.files[1].fields,"title"),"첫 책 03권");
        Ok(())
    }
}
