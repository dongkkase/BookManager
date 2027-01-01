use super::*;

impl Desk {
    pub(in crate::work::metadata) fn discovery_opening(&self) -> bool {
        let explorer = &self.work.metadata.explorer;
        self.discovery_present() && (explorer.entrance.running() || explorer.backdrop.running())
    }

    pub(in crate::work::metadata) fn discovery_status(&self, w: &Window)->serde_json::Value {
        let d=&self.work.metadata.explorer;
        let bounds = |name: &str| self.keys.option_target(name)
            .map(|(_, b)| [b.left(), b.top(), b.size.width, b.size.height].map(f32::from));
        let controls = ["query-close-top", "api-source", "meta-preferences", "meta-query", "identify-local", "api-hit"];
        let filter_buttons = ["close", "meta-filter-type", "meta-purge", "meta-filter-cancel", "meta-filter-apply"];
        serde_json::json!({
            "filterButtons":filter_buttons.map(bounds),
            "confirmCache":d.form.as_ref().is_some_and(|f|f.confirm),
            "clearingCache":self.prefs.clearing_search_cache,
            "filterError":!d.cache_error.is_empty() || d.form.as_ref().is_some_and(|f| !f.save_error.is_empty()),
            "exact":d.exact,
            "searchPage":d.session.as_ref().map(|v| v.page),
            "dialogFocused":self.keys.dialog_focused(w),
            "status":d.session.as_ref().map(|v| render::result_status(Some(v),
                self.work.metadata.lookup.pending && !v.detail_pending && v.assist.running.is_none(), &self.work.metadata.lookup.error)),
            "noticeTop":d.session.as_ref().map(|v| -f32::from(v.notice_scroll.offset().y)),
            "focusedHit":self.result_option_index("api-hit",w),
            "candidateFocus":self.result_option_index("cover-candidate", w),
            "candidateCell":bounds("cover-candidate"),
            "resultControls":controls.map(bounds),
            "searchTerm":d.session.as_ref().map(|v| &v.term),
            "coverButton":self.keys.option_target("preview-api-image")
                .map(|(_, r)| [r.size.width, r.size.height].map(f32::from)),
            "index":d.session.as_ref().map(|v|v.selected),
            "choice":d.session.as_ref().map(|v|v.choice.name()),
            "resultsTop":d.session.as_ref().map(|v| -f32::from(v.scroll.offset().y)),
            "cardTop":d.session.as_ref().map(|v| -f32::from(v.card.offset().y)),
            "cardLimit":d.session.as_ref().map(|v| f32::from(v.card.max_offset().y)),
            "focusedTag":self.result_option_index("api-tag",w),
            "next":d.session.as_ref().is_some_and(|v|v.results.next),
            "assist":d.session.as_ref().map(|v|v.assist_status(&d.titles)),
            "draft":d.form.is_some(),"type":d.form.as_ref().map(|f| api::type_key(f.media)),"omitted":d.policy.filter(Media::Comic).0[2].len(),
            "openType":self.work.metadata.dropdown.as_ref().filter(|m| m.popup.field == dropdown::Trigger::FilterType
                && !m.popup.motion.closing).map(|m| m.popup.cursor),
            "termFocus":d.form.as_ref().map(|form|form.term_status(&self.keys.scroll)),
            "terms":d.form.as_ref().map(|form| form.policy.filter(form.media).0.each_ref().map(Vec::len)),
            "title":self.metadata_active().map(|f|get(&f.fields,"title")),
            "batchTitle":self.metadata_active().map(|f|get(f.values(true),"title")),
            "batchWriter":self.metadata_active().map(|f|get(f.values(true),"writer")),
            "saved":self.metadata_active().is_some_and(|v|get(v.values(true),"writer")=="가온"),
        })
    }

    pub(in crate::work::metadata) fn exercise_filter_input(&mut self, op: &str, w: &mut Window, cx: &mut Context<Self>) {
        let form = self.work.metadata.explorer.form.as_ref().expect("open filters");
        let field = form.entries.iter().find(|field| field.focus_handle(cx).is_focused(w)).expect("focused rule");
        field.update(cx, |f,cx| {
            if op.ends_with("compose") {
                f.set("별",w,cx);
                f.marked_range = Some(0..f.content.len());
            } else if op.ends_with("many") {
                let terms = (1..=42).map(|i|format!("직접추가{i}")).collect::<Vec<_>>().join(", ");
                f.set(&terms,w,cx);
            } else {
                f.set("별빛, 새벽, 별빛",w,cx);
            }
        });
    }

    pub(in crate::work::metadata) fn exercise_discovery(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated && op == "organize-meta-api-titles" {
            assert!(self.menu == Menu::MetaSearch);
            let state=&mut self.work.metadata;
            state.explorer.titles=assist::Titles::new(Self::fixture_titles(),2);
            state.dialog_query.focus_handle(cx).focus(w,cx);
            return;
        }
        if self.automated && op == "organize-meta-api-result-image" {
            assert!(self.menu == Menu::MetaSearch);
            let data = include_bytes!("../../../../assets/app.png").to_vec();
            let image = Candidate::new(&data).unwrap();
            let session = self.work.metadata.explorer.session.as_mut().unwrap();
            session.image = Some((image.preview().unwrap(),data));
            cx.notify();
            return;
        }
        if self.automated && matches!(op, "organize-meta-api-exact" | "organize-meta-api-results" | "organize-meta-api-empty"
            | "organize-meta-api-partial" | "organize-meta-api-filtered" | "organize-meta-api-failure"
            | "organize-meta-api-single" | "organize-meta-api-missing-key"
            | "organize-meta-api-series" | "organize-meta-api-series-empty" | "organize-meta-api-series-failed") {
            let media = self.metadata_active().map_or(Media::Comic, Source::media);
            let series = op.starts_with("organize-meta-api-series");
            let term = if series { self.metadata_active().map(query_for).unwrap_or_default() } else { "01 Coast".into() };
            let source = match op {
                "organize-meta-api-failure" => Provider::Unified,
                "organize-meta-api-missing-key" => Provider::Yes24,
                _ => Provider::Ridi,
            };
            let mut session = Session::new(media, source, term, 1);
            self.work.metadata.lookup.error.clear();
            if op.ends_with("single") {
                session.results.errors.push((source, "요청을 처리할 수 없습니다.".into()));
            }
            if op.ends_with("missing-key") {
                let policy = Policy::read(&serde_json::json!({}));
                self.work.metadata.lookup.error = policy.targets(media, source).unwrap_err().to_string();
            }
            if op.ends_with("partial") || op.ends_with("failure") {
                for source in [Provider::Google, Provider::Goodreads, Provider::Anilist, Provider::Vine, Provider::OpenLibrary] {
                    session.results.errors.push((source, "검색 응답을 받지 못했습니다.".into()));
                }
            }
            if op.ends_with("-exact") {
                session.term = "톰 소여".into();
                session.results.received = 1;
                session.results.next = true;
                session.results.items = ["톰 소여의 모험","톰 소여","톰 소여 1권","톰소여"].into_iter()
                    .map(|title| Hit::new(source,title)).collect();
            }
            if op.ends_with("results") || op.ends_with("-series") || op.ends_with("partial") || op.ends_with("filtered") {
                session.results.received = 1;
                session.results.next = true;
                for i in 1..=14 {
                    let mut hit = Hit::new(Provider::Ridi, &format!("해안의 풍경 {i}"));
                    hit.score = "9.4".into();
                    for (key,value) in [
                        ("writer","강물, 고은"), ("publisher","나래출판"), ("year","2026"), ("month","04"), ("day","15"),
                        ("genre","여행"), ("tags","봄, 바다, 섬, 여행, 지도, 풍경"), ("language","ko"), ("volume_count","14"),
                        ("isbn","9780001234567"), ("summary","바닷길을 따라 걷는 사람들의 이야기입니다.\n\n파란 등대와 작은 항구에서 만난 풍경을 기록했습니다."),
                    ] { hit.fields.insert(key, value.to_owned()); }
                    session.results.items.push(hit);
                }
            }
            let state = &mut self.work.metadata;
            state.query.update(cx,|input,cx|input.set(&session.term,w,cx));
            if series {
                let mut results = session.results;
                if op.ends_with("failed") {
                    results.errors.push((Provider::Ridi, "검색 응답을 받지 못했습니다.".into()));
                }
                self.start_series_match(session.source, session.term, move || Ok((None, results)), w, cx);
                return;
            }
            if op.ends_with("filtered") {
                let mut policy = state.explorer.policy.clone();
                policy.filters.get_mut(api::type_key(media)).unwrap().toggle(0, "해안의 풍경");
                session.filter(&policy, state.explorer.exact);
            } else { session.filter(&state.explorer.policy, state.explorer.exact); }
            state.explorer.session = Some(session);
            self.open_metadata_results(w, cx);
            self.inspect_hit(0,w,cx);
            return;
        }
        assert!(self.automated && runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
        match op {
            op if op.starts_with("organize-meta-api-assist-")=>self.exercise_assist(op,w,cx),
            "organize-meta-api-art"=>{
                let media=self.metadata_active().unwrap().media();
                let mut v=Session::new(media,Provider::Unified,"밤바다".into(),1);
                let mut hit=Hit::new(Provider::Ridi,"밤바다");
                hit.fields.insert("writer","초안".to_owned());
                v.results.received=1;
                v.results.items.push(hit);
                let state=&mut self.work.metadata;
                state.query.update(cx,|f,cx|f.set("밤바다",w,cx));
                v.filter(&state.explorer.policy, state.explorer.exact);
                state.explorer.session=Some(v);
                self.open_metadata_results(w, cx);
                self.inspect_hit(0,w,cx);
                let data=include_bytes!("../../../../assets/app.png").to_vec();
                let image=Candidate::new(&data).unwrap();
                let session=self.work.metadata.explorer.session.as_mut().unwrap();
                session.image=Some((image.preview().unwrap(),data));
                self.focus.focus(w,cx);
            }
            "organize-meta-api"=>{
                let mut v=Session::new(Media::Comic,Provider::Unified,"바다".into(),1);
                v.results.next=true;
                v.results.received=3;
                v.results.errors.push((Provider::Anilist,"검사용 응답 지연".into()));
                let path=self.metadata_active().unwrap().path.clone();
                for (i,(p,title)) in [(Provider::Ridi,"바다 1권"),(Provider::Kmas,"바다의 노래"),(Provider::Vine,"Sea")].into_iter().enumerate() {
                    let mut hit=Hit::new(p,title);
                    hit.id=format!("{i}");
                    if i==0 {hit.link="https://ridibooks.com/books/123".into();}
                    hit.fields.insert("writer",if i==1 {"가온"} else {"연필"}.to_owned());
                    hit.fields.insert("publisher","바닷가".into());
                    hit.fields.insert("tags","여행, 모험".to_owned());
                    hit.fields.insert("genre","만화".to_owned());
                    hit.fields.insert("summary","파도가 밀려오는 모래사장을 걸었다.\n배가 항구에 닿을 때까지 이야기가 이어졌다.".into());
                    hit.score="4.5 / 5".into();
                    v.results.items.push(hit);
                    v.thumbs.images.insert(i,art::local_cover(&path));
                }
                let state=&mut self.work.metadata;
                state.query.update(cx,|f,cx|f.set("바다",w,cx));
                v.filter(&state.explorer.policy, state.explorer.exact);
                state.explorer.session=Some(v);
                self.open_metadata_results(w, cx);
                self.inspect_hit(0,w,cx);
            }
            "organize-meta-api-tag"=>self.toggle_tag("모험",w,cx),
            "organize-meta-api-settings"=>self.metadata_preferences(w,cx),
            "organize-meta-api-type-pdf" => self.select_filter_type(Media::Pdf, w, cx),
            "organize-meta-api-type-comic" => self.select_filter_type(Media::Comic, w, cx),
            "organize-meta-api-rule"=>{
                let f=self.work.metadata.explorer.form.as_mut().unwrap();
                f.entries[0].update(cx,|input,cx|input.set("바다, sea",w,cx));
                f.entries[1].update(cx,|input,cx|input.set("연재 중",w,cx));
            }
            "organize-meta-api-save"=>self.save_filter_form(w,cx),
            "organize-meta-api-sources"=>self.open_metadata_dropdown(dropdown::Trigger::Source,w,cx),
            _=>panic!("unknown provider check"),
        }
        cx.notify();
    }
}
