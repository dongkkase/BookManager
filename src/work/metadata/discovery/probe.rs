use super::*;

impl Desk {
    pub(in crate::work::metadata) fn discovery_status(&self)->serde_json::Value {
        let d=&self.work.metadata.explorer;
        serde_json::json!({
            "index":d.session.as_ref().map(|v|v.selected),
            "next":d.session.as_ref().is_some_and(|v|v.results.next),
            "assist":d.session.as_ref().map(Session::assist_status),
            "draft":d.form.is_some(),"omitted":d.policy.filter(Media::Comic).0[2].len(),
            "saved":self.metadata_active().is_some_and(|v|get(v.values(true),"writer")=="가온"),
        })
    }

    pub(in crate::work::metadata) fn exercise_discovery(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        assert!(self.automated && runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
        match op {
            op if op.starts_with("organize-meta-api-assist-")=>self.exercise_assist(op,w,cx),
            "organize-meta-api-art"=>{
                let media=self.metadata_active().unwrap().media();
                let mut v=Session::new(media,Provider::Unified,"밤바다".into(),1,false);
                let mut hit=Hit::new(Provider::Ridi,"밤바다");
                hit.fields.insert("writer","초안".to_owned());
                v.results.received=1;
                v.results.items.push(hit);
                let state=&mut self.work.metadata;
                state.query.update(cx,|f,cx|f.set("밤바다",w,cx));
                v.filter(&state.explorer.policy);
                state.explorer.session=Some(v);
                self.pop(Menu::MetaSearch,w,cx);
                self.inspect_hit(0,w,cx);
                let data=include_bytes!("../../../../assets/app.png").to_vec();
                let image=Candidate::new(&data).unwrap();
                let session=self.work.metadata.explorer.session.as_mut().unwrap();
                session.image=Some((image.preview().unwrap(),data));
                self.focus.focus(w,cx);
            }
            "organize-meta-api"=>{
                let mut v=Session::new(Media::Comic,Provider::Unified,"바다".into(),1,false);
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
                v.filter(&state.explorer.policy);
                state.explorer.session=Some(v);
                self.pop(Menu::MetaSearch,w,cx);
                self.inspect_hit(0,w,cx);
            }
            "organize-meta-api-tag"=>self.toggle_tag("모험",w,cx),
            "organize-meta-api-settings"=>self.metadata_preferences(w,cx),
            "organize-meta-api-providers"=>self.work.metadata.explorer.form.as_mut().unwrap().tab=1,
            "organize-meta-api-keys"=>self.work.metadata.explorer.form.as_mut().unwrap().tab=3,
            "organize-meta-api-rule"=>{
                let f=self.work.metadata.explorer.form.as_mut().unwrap();
                f.tab=0;
                f.entries[0].update(cx,|input,cx|input.set("바다, sea",w,cx));
                f.entries[1].update(cx,|input,cx|input.set("연재 중",w,cx));
            }
            "organize-meta-api-save"=>self.save_filter_form(w,cx),
            "organize-meta-api-sources"=>self.choose_source(w,cx),
            _=>panic!("unknown provider check"),
        }
        cx.notify();
    }
}
