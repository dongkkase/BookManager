use super::*;
use crate::work::panel::check;

pub(super) struct Form {
    pub policy:Policy,
    pub media:Media,
    pub tab:usize,
    pub entries:[Entity<TextInput>;3],
    pub models:[Entity<TextInput>;2],
    pub rules:Entity<TextInput>,
    edits:api::Changes,
    guide:Option<Provider>,
    confirm:bool,
}

impl Form {
    fn bind(&self,w:&mut Window,cx:&mut Context<Desk>) {
        for (id,input) in self.entries.iter().enumerate() {
            let data=self.policy.filter(self.media).0[id].join(", ");
            input.update(cx,|f,cx|{f.lines(3,cx);f.set(&data,w,cx);});
        }
    }

    fn collect(&mut self,cx:&App) {
        let filters=self.policy.filters.get_mut(api::type_key(self.media)).unwrap();
        for (i,entry) in self.entries.iter().enumerate() {
            let text=&entry.read(cx).content;
            if text.as_ref()!=filters.0[i].join(", ") {filters.0[i]=api::split_tags(text);}
        }
        self.policy.tag_rules=self.rules.read(cx).content.to_string();
        self.policy.models=std::array::from_fn(|i|self.models[i].read(cx).content.trim().to_owned());
    }
}

impl Desk {
    pub(crate) fn metadata_preferences(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.work.metadata.explorer;
        if d.saving || d.session.as_ref().is_some_and(|v|v.assist.busy) {return;}
        d.back=self.menu==Menu::MetaSearch || d.session.is_some();
        self.work.metadata.lookup.cancel();
        if let Some(v)=&mut d.session {v.image_pending=false;v.detail_pending=false;v.auto=false;}
        d.form=None;
        if !d.back {d.catalog=None;}
        self.pop(Menu::MetaFilters,w,cx);
    }

    pub(super) fn configure_if_ready(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let d=&self.work.metadata.explorer;
        if d.loading || d.saving || d.form.is_some() || !d.error.is_empty() || d.catalog.is_none() {return;}
        let media=self.metadata_active().map(Source::media).unwrap_or(Media::Comic);
        let policy=d.policy.clone();
        let entries=std::array::from_fn(|_|cx.new(|cx|TextInput::new("쉼표 또는 줄바꿈으로 구분",cx)));
        let models=["gemini-2.5-flash","gpt-4.1-mini"].map(|s|cx.new(|cx|TextInput::new(s,cx)));
        let rules=cx.new(|cx|TextInput::new("원래 태그, 동의어 -> 바꿀 태그",cx));
        rules.update(cx,|f,cx|{f.lines(8,cx);f.set(&policy.tag_rules,w,cx);});
        for (i,input) in models.iter().enumerate() {input.update(cx,|f,cx|f.set(&policy.models[i],w,cx));}
        let (tab,confirm)=self.prefs.api_panel();
        let form=Form{policy,media,tab,entries,models,rules,edits:Default::default(),guide:None,confirm};
        form.bind(w,cx);
        self.work.metadata.explorer.form=Some(form);
    }

    pub(in crate::work::metadata) fn choose_source(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.work.metadata.explorer;
        if d.loading || d.saving || d.session.as_ref().is_some_and(|v|v.assist.busy) {return;}
        d.back=self.menu==Menu::MetaSearch;
        self.work.metadata.lookup.cancel();
        if let Some(v)=&mut d.session {v.image_pending=false;v.detail_pending=false;v.auto=false;}
        self.pop(Menu::MetaSources,w,cx);
    }

    fn source(&mut self,p:Provider,w:&mut Window,cx:&mut Context<Self>) {
        let Some(media)=self.metadata_active().map(Source::media) else {return;};
        let d=&mut self.work.metadata.explorer;
        if p==Provider::Library {
            d.local=true;
            self.discovery_back(true,w,cx);
        } else {
            let mut next=d.policy.clone();
            next.preferences.insert(media.kind(),p);
            d.local=false;
            self.save_policy(next,Default::default(),true,w,cx);
        }
    }

    pub(super) fn discovery_back(&mut self,changed:bool,w:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.work.metadata.explorer;
        if d.saving {return;}
        if let Some(f)=d.form.as_mut() && (f.guide.is_some() || f.confirm) {
            f.guide=None;
            f.confirm=false;
            self.focus.focus(w,cx);
            cx.notify();
            return;
        }
        let back=d.back;
        d.form=None;
        self.focus.focus(w,cx);
        self.menu=if back {Menu::MetaSearch} else {Menu::None};
        if back && let Some(session)=d.session.as_mut() {
            if changed {
                session.auto=false;
                session.filter(&d.policy);
            }
            let index=session.selected;
            let available=!session.visible.is_empty();
            let source=session.source;
            let media=session.media;
            if self.provider_source(media)!=source {
                self.work.metadata.lookup.cancel();
                self.work.metadata.explorer.discard(w,cx);
                self.work.metadata.lookup.error="검색원을 바꿨습니다. 검색을 눌러 다시 조회하세요.".into();
            } else if available {self.inspect_hit(index,w,cx);}
        }
        cx.notify();
    }

    pub(super) fn save_filter_form(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let d=&mut self.work.metadata.explorer;
        if d.saving {return;}
        let Some(form)=&mut d.form else {return;};
        if form.guide.is_some() || form.confirm {return;}
        form.collect(cx);
        let edits=std::mem::take(&mut form.edits);
        let next=form.policy.clone();
        self.save_policy(next,edits,true,w,cx);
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
                match result {
                    Ok(policy)=>{
                        d.policy=policy;
                        if invalidate {api::clear();}
                        if close {s.discovery_back(true,w,cx);}
                    }
                    Err(e)=>s.message(crate::interface::translated!("검색 설정을 저장하지 못했습니다. {}", crate::interface::tr(&e.to_string())),cx),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(super) fn source_dialog(&self,cx:&Context<Self>)->Div {
        let d=&self.work.metadata.explorer;
        let c=self.c;
        let Some(media)=self.metadata_active().map(Source::media) else {return col();};
        let mut body=col().gap(px(4.)).w_full();
        let mut list=col().id("provider-choices").max_h(px((self.height-236.).clamp(120.,435.))).overflow_y_scroll();
        for (i,p) in std::iter::once(Provider::Library).chain(d.policy.list(media)).enumerate() {
            let needs_key=p.key().is_some() && !d.policy.configured.contains(&p);
            let active=self.provider_source(media)==p;
            let node=row().h(px(33.)).w_full().flex_none().px(px(10.)).gap(px(8.)).rounded(px(6.))
                .when(active,|n|n.bg(rgb(c.tint)))
                .child(icon(if active {"Check"} else if p==Provider::Library {"LibraryBig"} else {"Search"},14.,if active {c.accent} else {c.muted}))
                .child(label(p.name(),13.,600.,if active {c.accent} else {c.ink})).child(grow())
                .when(needs_key,|n|n.child(label("API 키 필요",11.,550.,c.muted)));
            list=list.child(button(node,("provider",i),c,cx,move |s,w,cx|s.source(p,w,cx)));
        }
        body=body.child(list).child(hairline(c.line))
            .child(button(chip("Settings","검색 설정",c),"provider-options",c,cx,Self::metadata_preferences));
        body
    }

    fn edit_key(&mut self,k:Key,erase:bool,cx:&mut Context<Self>) {
        let d=&mut self.work.metadata.explorer;
        let Some(form)=d.form.as_mut() else {return;};
        if erase {form.edits.0.insert(k,String::new());}
        else if let Some(text)=cx.read_from_clipboard().and_then(|item|item.text()).map(|s|s.trim().to_string())
            && !text.is_empty() && text.len()<=8192 && text.is_ascii() && !text.chars().any(char::is_control) {
            form.edits.0.insert(k,text);
        } else {self.message("클립보드에서 한 줄짜리 키를 확인할 수 없습니다.",cx);}
        cx.notify();
    }

    pub(super) fn preference_dialog(&self,cx:&Context<Self>)->Div {
        let d=&self.work.metadata.explorer;
        let c=self.c;
        let mut body=col().w_full().p(px(10.)).gap(px(11.));
        let Some(form)=d.form.as_ref() else {
            let text=if self.lib.shared.is_none() {"기존 서재에 연결한 뒤 설정할 수 있습니다."}
                else if d.error.is_empty() {"설정을 읽는 중입니다…"} else {&d.error};
            return body.child(line(text.to_owned(),13.,550.,c.muted));
        };
        if let Some(p)=form.guide {return self.guide_dialog(p,cx);}
        if form.confirm {return self.clear_dialog(cx);}
        let mut tabs=row().gap(px(7.)).w_full();
        for (i,title) in ["검색 제외","검색원","지역 · 화질","API 키 · AI","태그 변환"].into_iter().enumerate() {
            let node=outline(c).when(i==form.tab,|e|e.bg(rgb(c.tint))).child(label(title,12.,620.,if i==form.tab {c.accent} else {c.muted}));
            tabs=tabs.child(button(node,("meta-setting-tab",i),c,cx,move |s,w,cx|{
                if let Some(form)=&mut s.work.metadata.explorer.form {form.tab=i;}
                s.focus.focus(w,cx);
            }));
        }
        body=body.child(tabs).child(hairline(c.line));
        let mut panel=col().w_full().gap(px(9.));
        match form.tab {
            0=>{
                let mut types=row().gap(px(6.));
                for (i,m) in api::TYPES.into_iter().enumerate() {
                    let node=outline(c).when(m==form.media,|n|n.bg(rgb(c.tint))).child(label(api::type_name(m),12.,610.,if m==form.media {c.accent} else {c.ink}));
                    types=types.child(button(node,("meta-type",i),c,cx,move |s,w,cx|{
                        if let Some(form)=&mut s.work.metadata.explorer.form {
                            form.collect(cx);
                            form.media=m;
                            form.bind(w,cx);
                        }
                        s.focus.focus(w,cx);
                    }));
                }
                panel=panel.child(types);
                for (i,text) in ["제목에 포함되면 검색 결과에서 숨길 단어","장르나 태그가 일치하면 숨길 검색 결과","결과는 남기고 적용할 때만 제외할 태그"].into_iter().enumerate() {
                    panel=panel.child(label(text,12.5,620.,c.ink))
                        .child(outline(c).w_full().h(px(70.)).child(form.entries[i].clone()));
                }
            }
            1=>{
                panel=panel.child(self.source_defaults(form,cx));
                panel=panel.child(label("통합검색은 활성화된 검색원 중 사용할 수 있는 곳만 조회합니다.",12.,550.,c.muted));
                for (row_index,items) in api::ALL.chunks(2).enumerate() {
                    let mut group=row().w_full().gap(px(8.));
                    for (col,&p) in items.iter().enumerate() {
                        let selected=!form.policy.disabled.contains(&p);
                        let node=outline(c).flex_1().child(check(usize::from(selected),1,c)).child(label(p.name(),12.,610.,c.ink)).child(grow())
                            .when(!form.policy.configured.contains(&p),|n|n.child(label("키 필요",11.5,530.,c.muted)));
                        group=group.child(button(node,("use-api",row_index*2+col),c,cx,move |s,_,_|{
                            if let Some(f)=&mut s.work.metadata.explorer.form {
                                if selected {f.policy.disabled.insert(p);} else {f.policy.disabled.remove(&p);}
                            }
                        })).child(button(square("Info",c),("api-guide",row_index*2+col),c,cx,move |s,w,cx|{
                            if let Some(form)=&mut s.work.metadata.explorer.form {form.guide=Some(p);}
                            s.focus.focus(w,cx);
                        }));
                    }
                    panel=panel.child(group);
                }
            }
            2=>{
                for (i,title) in ["iTunes 국가","iTunes 표지 해상도","Kobo 국가","Kobo 언어","Audible 지역"].into_iter().enumerate() {
                    let value=form.policy.options[i].clone();
                    let mut item=row().w_full().h(px(40.)).gap(px(6.)).child(label(title,13.,600.,c.ink)).child(grow());
                    for dir in [-1isize,1] {
                        if dir==1 {item=item.child(center().w(px(112.)).child(label(value.clone(),13.,600.,c.accent)));}
                        let node=square(if dir<0 {"ChevronLeft"} else {"ChevronRight"},c);
                        item=item.child(button(node,("region",i*2+usize::from(dir==1)),c,cx,move |s,_,_|{
                            if let Some(f)=&mut s.work.metadata.explorer.form {
                                let choices=api::PROVIDER_OPTIONS[i];
                                let at=choices.iter().position(|&v|v==f.policy.options[i]).unwrap_or(0);
                                f.policy.options[i]=choices[(at as isize+dir).rem_euclid(choices.len() as isize) as usize].into();
                            }
                        }));
                    }
                    panel=panel.child(item).child(hairline(c.line));
                }
            }
            3=>{
                panel=panel.child(label("저장하면 기존 앱의 설정 파일에 반영됩니다. 등록된 키는 표시하지 않습니다.",12.,560.,c.muted));
                for (i,(k,title)) in api::API_FIELDS.into_iter().enumerate() {
                    let text=if let Some(v)=form.edits.0.get(k) {if v.is_empty() {"삭제 예정"} else {"저장 예정"}}
                        else if form.policy.keys_present.contains(k) {"등록됨"} else {"미등록"};
                    panel=panel.child(row().gap(px(8.)).child(label(title,13.,600.,c.ink)).child(grow()).child(label(text,12.,560.,c.muted))
                        .child(button(chip("ClipboardList","키 붙여넣기",c),("api-key",i),c,cx,move |s,_,cx|s.edit_key(k,false,cx)))
                        .child(button(square("Trash2",c),("api-clear",i),c,cx,move |s,_,cx|s.edit_key(k,true,cx))));
                }
                panel=panel.child(hairline(c.line)).child(label("번역과 표지 제목 추정에 사용할 제공처 · 모델",12.,620.,c.ink));
                for (i,name) in ["Gemini","OpenAI"].into_iter().enumerate() {
                    let node=outline(c).w(px(112.)).child(check(usize::from(form.policy.ai==name),1,c)).child(label(name,12.,600.,c.ink));
                    panel=panel.child(row().gap(px(8.)).child(button(node,("select-ai",i),c,cx,move |s,_,_|{
                        if let Some(f)=&mut s.work.metadata.explorer.form {f.policy.ai=name;}
                    })).child(outline(c).flex_1().child(form.models[i].clone())));
                }
            }
            _=>{
                panel=panel.child(label("한 줄에 규칙 하나를 입력하세요. 예시  액션, Action -> 액션",12.5,560.,c.muted))
                    .child(outline(c).w_full().h(px(180.)).child(form.rules.clone()));
            }
        }
        let mut footer=row().gap(px(8.)).w_full();
        footer=footer.child(button(outline(c).child(icon("Trash2",14.,c.muted)).child(label("검색 캐시 비우기",12.,600.,c.muted)),"meta-purge",c,cx,|s,w,cx|{
            if let Some(f)=&mut s.work.metadata.explorer.form {f.confirm=true;}
            s.focus.focus(w,cx);
        })).child(grow()).child(button(outline(c).child(label("취소",12.,600.,c.muted)),"meta-filter-cancel",c,cx,|s,w,cx|s.discovery_back(false,w,cx)))
            .child(button(chip("Check",if d.saving {"저장 중"} else {"저장"},c),"meta-filter-save",c,cx,Self::save_filter_form));
        body.child(col().id(("provider-settings",form.tab)).max_h(px((self.height-257.).clamp(170.,432.))).overflow_y_scroll()
            .child(panel)).child(hairline(c.line)).child(footer)
    }
}

impl Desk {
    fn source_defaults(&self,form:&Form,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut body=col().gap(px(4.)).child(label("기본 검색원",13.,650.,c.ink));
        for (i,media) in [Media::Comic,Media::Book,Media::Pdf,Media::Audio].into_iter().enumerate() {
            let kind=media.kind();
            let p=form.policy.preferences[kind];
            let blocked=p!=Provider::Unified && (!form.policy.configured.contains(&p) || form.policy.disabled.contains(&p));
            let media=if media==Media::Book {"전자책 · TXT"} else {api::type_name(media)};
            let mut item=row().w_full().gap(px(7.)).child(label(media,12.,590.,c.muted))
                .child(grow()).when(blocked,|n|n.child(label("활성화와 키 확인 필요",11.,580.,c.muted)));
            for step in [-1isize,1] {
                if step>0 {item=item.child(center().w(px(145.)).child(label(p.name(),12.5,640.,c.ink)));}
                let node=square(if step<0 {"ChevronLeft"} else {"ChevronRight"},c);
                item=item.child(button(node,("default-source",i*2+usize::from(step>0)),c,cx,move |s,_,_|{
                    if let Some(f)=&mut s.work.metadata.explorer.form {
                        let media=api::TYPES.into_iter().find(|v|v.kind()==kind).unwrap();
                        let sources=f.policy.list(media);
                        let current=sources.iter().position(|&v|v==p).unwrap_or(0);
                        let next=(current as isize+step).rem_euclid(sources.len() as isize) as usize;
                        f.policy.preferences.insert(kind,sources[next]);
                    }
                }));
            }
            body=body.child(item);
        }
        body.child(hairline(c.line))
    }

    fn guide_dialog(&self,p:Provider,cx:&Context<Self>)->Div {
        let c=self.c;
        let (url,registration)=p.guide();
        let media=api::TYPES.into_iter().filter(|m|p.allows(*m)).map(api::type_name).collect::<Vec<_>>().join(" · ");
        let help=if registration.is_some() {
            "제공처에서 발급한 키를 복사하고 ‘API 키 · AI’에서 해당 서비스의 ‘키 붙여넣기’를 누른 뒤 저장하세요. 사용량 제한은 제공처에서 확인할 수 있습니다."
        } else {
            "별도 키가 필요하지 않습니다. 검색원을 활성화한 뒤 해당 책의 검색창에서 선택하세요. 네트워크 오류 또는 사이트 변경으로 결과가 제한될 수 있습니다."
        };
        let mut footer=row().w_full().gap(px(7.)).child(button(chip("BookOpen","서비스 안내",c),"guide-url",c,cx,move |_,_,cx|cx.open_url(url)));
        if let Some(reg)=registration {
            footer=footer.child(button(chip("Settings","키 등록 페이지",c),"guide-register",c,cx,move |_,_,cx|cx.open_url(reg)));
        }
        col().w_full().p(px(13.)).gap(px(13.)).child(label(p.name(),16.,690.,c.ink)).child(label(media,12.,590.,c.accent))
            .child(label(help,13.,530.,c.ink).whitespace_normal().line_height(px(22.)))
            .child(footer.child(grow()).child(button(outline(c).child(label("돌아가기",12.,600.,c.ink)),"guide-close",c,cx,|s,w,cx|s.discovery_back(false,w,cx))))
    }

    fn clear_dialog(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let rerun=self.work.metadata.explorer.session.is_some();
        let note=if rerun {"현재 창의 조건 변경은 저장하지 않습니다. 기존 검색 설정으로 첫 쪽을 다시 조회합니다."}
            else {"Rust 앱이 임시로 보관 중인 검색 결과와 상세 정보만 지웁니다. 기존 서재의 파일과 저장한 설정은 유지됩니다."};
        col().w_full().p(px(13.)).gap(px(14.)).child(label("검색 캐시를 비울까요?",16.,670.,c.ink))
            .child(label(note,13.,550.,c.muted).whitespace_normal())
            .child(row().w_full().gap(px(7.)).child(grow())
                .child(button(outline(c).child(label("취소",12.,600.,c.muted)),"clear-cancel",c,cx,|s,w,cx|s.discovery_back(false,w,cx)))
                .child(button(chip("Trash2","캐시 비우기",c),"clear-yes",c,cx,move |s,w,cx|{
                    api::clear();
                    if let Some(f)=&mut s.work.metadata.explorer.form {f.confirm=false;}
                    if rerun {s.work.metadata.explorer.form=None;s.discover(1,false,w,cx);}
                    else {s.message("Rust 검색 캐시를 비웠습니다.",cx);}
                })))
    }
}
