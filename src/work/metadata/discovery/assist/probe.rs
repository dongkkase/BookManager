use super::*;

impl Session {
    pub(in crate::work::metadata::discovery) fn assist_status(&self,titles:&Titles)->serde_json::Value {
        let a=&self.assist;
        let viewport = self.scroll.bounds();
        serde_json::json!({
            "viewport":[f32::from(viewport.top()), f32::from(viewport.size.height)],
            "sent":a.held.as_ref().map(|v|match v.task {Request::Identify=>"cover",Request::Translate(lang)=>lang}),
            "translated":a.translated,"cached":a.result.is_some(),
            "source":self.hit().is_some_and(|h|h.link=="https://ridibooks.com/books/123"),
            "translation":self.hit().is_some_and(|h|h.title=="Wave" && get(&h.fields,"writer")=="Pencil"),
            "error":!a.status.is_empty() && a.running.is_none(),
            "noCandidates":a.status == interface::tr("선택할 수 있는 제목 후보가 없습니다."),
            "candidates":if titles.query.is_some() {titles.items.len()} else {0},"selected":titles.selected,
        })
    }
}

impl Desk {
    pub(in crate::work::metadata::discovery) fn fixture_titles()->Vec<ai::Title> {
        [("원제","海の歌","鉛筆"),("영문명","Song of the Sea","Pencil"),("한글명","바다의 노래","연필")]
            .map(|(kind,title,author)|ai::Title{kind,title:title.into(),author:author.into()}).into()
    }

    pub(in crate::work::metadata::discovery) fn exercise_assist(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        assert!(self.automated && self.menu==Menu::MetaSearch);
        match op.trim_start_matches("organize-meta-api-assist-") {
            "translate"=>self.translate_selected(w,cx),
            "english"|"japanese"=>{
                let lang=if op.ends_with("-english") {"en"} else {"ja"};
                interface::with_language(interface::language(lang),||self.translate_selected(w,cx));
            }
            "identify"|"empty"=>{
                let q=&mut self.work.queues[2];
                let i=q.active.unwrap();
                let saved=op.ends_with("-empty").then(||{
                    let m=q.files[i].meta.as_mut().unwrap();
                    std::mem::replace(&mut m.change,Change::Remove)
                });
                let policy=&mut self.work.metadata.explorer.policy;
                let ready=std::mem::replace(&mut policy.ai_ready,true);
                self.find_cover_title(w,cx);
                self.work.metadata.explorer.policy.ai_ready=ready;
                if let Some(previous)=saved {
                    self.work.queues[2].files[i].meta.as_mut().unwrap().change=previous;
                }
            }
            "query"=>{
                let state=&self.work.metadata;
                let v=state.explorer.session.as_ref().unwrap();
                assert_eq!(state.dialog_query.read(cx).content,"Song of the Sea");
                assert_eq!(v.term,"Song of the Sea");
                assert_eq!(v.page,1);
                assert_eq!(v.source, Provider::Library);
                assert!(!state.lookup.pending && state.lookup.error.is_empty());
                assert_eq!(v.results.received, 1);
            }
            action=>{
                let pending=self.work.metadata.explorer.session.as_mut().unwrap().assist.held.take()
                    .expect("the button should have dispatched the request");
                let mut answer=ai::Answer{fields:Fields::new(),candidates:vec![],references:0};
                if pending.task==Request::Identify {
                    let data=ai::thumbnail_data(pending.picture.as_ref().unwrap()).unwrap();
                    assert!(!data.is_empty());
                    answer.candidates=Self::fixture_titles();
                    answer.references=2;
                } else {
                    assert!(pending.picture.is_none());
                    answer.fields=Fields::from([("title","Wave".into()),("writer","Pencil".into())]);
                }
                let result=match action {
                    "late"=>{
                        self.inspect_hit(1,w,cx);
                        assert!(pending.cancel.load(Ordering::Acquire));
                        Ok(answer)
                    }
                    "reopen"=>{
                        assert!(self.close_discovery(w,cx));
                        assert!(pending.cancel.load(Ordering::Acquire));
                        assert!(self.menu == Menu::None && self.work.metadata.explorer.session.is_none());
                        self.exercise_discovery("organize-meta-api", w, cx);
                        Ok(answer)
                    }
                    "replace"=>{
                        let v=self.work.metadata.explorer.session.as_mut().unwrap();
                        v.results.items[0].id="changed".into();
                        Ok(answer)
                    }
                    "no-candidates" if pending.task == Request::Identify => {
                        answer.candidates.clear();
                        Ok(answer)
                    }
                    "reply"=>Ok(answer),
                    "error"=>Err(anyhow::anyhow!("검사용 요청 오류")),
                    _=>panic!("unknown assistance check"),
                };
                self.finish_assist(pending,result,w,cx);
            }
        }
    }
}
