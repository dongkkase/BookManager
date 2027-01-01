use super::*;
use super::http::{check::Mock,Request,Target};
use Provider::*;

pub(super) fn reply(request:&Request)->Result<String> {
    let Target::Source(source)=request.target else {anyhow::bail!("unexpected AI call");};
    let url=&request.url;
    let raw=match source {
        Ridi if url.contains("/books/")=>return Ok(r#"<script type="application/ld+json">{"datePublished":"2024-11-03","isbn":"9780306406157"}</script>"#.into()),
        Ridi=>json!({"book":{"books":[{"b_id":"330","title":"바다","buyer_rating_score":3.4,"author":[{"name":"유"}],
            "cover":{"large":"https://img.ridicdn.net/cover/330"},"tags_info":[{"tag_name":"소설"}]}]}}),
        Munpia=>json!({"code":"M000_00000","result":{"searchNovelTabDtos":[{"novelId":3,"title":"바다","entryCount":"002",
            "mainGenre":"판타지","coverUrl":"https://cdn1.munpia.com/v2/files/cover/2000/cover1"}]}}),
        Yes24=>{
            assert!(request.headers.iter().any(|(key,v)|*key=="X-Api-Key" && v=="yes"));
            json!({"success":true,"data":{"items":[{"itemId":2,"title":"바다","starScore":8.2,"contentDetail":{"bookIntroduction":"<b>소개</b>"}}]}})
        }
        Kmas if url.contains("searchDetail")=>return Ok("<html></html>".into()),
        Kmas if url.contains("search/detail/")=>return Ok(r#"<div class="detail-basic with-img"><dl><dt>글작가</dt><dd>연필</dd></dl></div>"#.into()),
        Kmas=>{
            assert!(request.body.as_deref().unwrap().contains("recordCountPerPage=10"));
            json!({"result":"success","allDataObj":{"dataList":[{"MASTR_ID":"1","LIST_SE_CD":1,"TITLE":"바다"}]},
                "pageInfo":{"totalRecordCount":19}})
        }
        Audible|AudNexus if url.contains("audible.")=>json!({"products":[{"asin":"B0TEST1234","title":"바다",
            "authors":[{"name":"잉크"}],"narrators":[{"name":"연필"}],"release_date":"2023-09-13"}],"total_results":20}),
        AudNexus=>json!({"asin":"B0TEST1234","title":"바다","rating":"4.5","seriesPrimary":{"name":"파도"}}),
        Libro=>json!({"audiobook_collection":{"audiobooks":[{"isbn":"9780306406157","title":"바다","cover_url":"/cover.jpg"}],"total_pages":2}}),
        OpenLibrary=>json!({"docs":[{"key":"/works/OL31W","title":"test","editions":{"docs":[{"title":"바다","key":"/books/OL2M",
            "language":["kor"],"isbn":["9780306406157"],"publisher":["도서관"]}]}}]}),
        Itunes=>json!({"results":[{"kind":"ebook","trackName":"바다","trackId":23,"artistName":"연필",
            "artworkUrl100":"https://a.mzstatic.com/image/100x100bb.jpg"}]}),
        Ranobe=>json!({"currentPage":1,"totalPages":2,"releases":[{"title":"바다","id":54,"release_date_parsed":"2023-02-29"}]}),
        Hardcover=>{
            assert!(request.headers.iter().any(|(k,v)|*k=="Authorization" && v=="Bearer book"));
            let results=json!({"hits":[{"document":{"title":"바다","id":1,"author_names":["저자"]}}]});
            json!({"data":{"search":{"error":null,"results":results.to_string()}}})
        }
        Google=>json!({"totalItems":1,"items":[{"id":"p_1","volumeInfo":{"title":"바다","industryIdentifiers":[
            {"identifier":"9780306406157"}],"averageRating":4.5}}]}),
        Anilist=>json!({"data":{"Page":{"media":[{"title":{"native":"바다"},"id":31,"averageScore":84,
            "staff":{"edges":[{"role":"Story & Art","node":{"name":{"full":"연필"}}}]}}]}}}),
        MangaBaka=>json!({"status":200,"data":[{"state":"active","type":"manhwa","id":51,"title":"Sea",
            "titles":[{"title":"바다","language":"ko","is_primary":true}],"rating":87,"published":{"start_date":"1991-09-01",
            "start_date_is_estimated":true},"tags_v2":[{"is_genre":true,"name":"장르"}]}],
            "pagination":{"page":1,"limit":20,"next":"/next"}}),
        Vine if url.contains("/search/")=>json!({"status_code":1,"results":[{"id":3,"name":"바다","first_issue":{"id":30}}],"number_of_total_results":1}),
        Vine if url.contains("/volumes/")=>json!({"status_code":1,"results":[{"id":3,"image":{"original_url":"https://comicvine1.cbsistatic.com/uploads/img.png"}}]}),
        Vine if url.contains("/volume/")=>json!({"status_code":1,"results":{"id":3,"name":"바다","characters":[{"name":"기차"}]}}),
        Vine=>json!({"status_code":1,"results":{"id":30,"volume":{"id":3},"name":"별도 이슈",
            "person_credits":[{"role":"Script","name":"연필"},{"role":"artist","name":"색연필"}]}}),
        Goodreads if url.contains("/search")=>return Ok(r#"<table><tr itemtype="https://schema.org/Book"><td><a class="bookTitle" href="/book/show/578.sea">바다</a></td></tr></table>"#.into()),
        Lubimy if url.contains("/szukaj/")=>return Ok(r#"<div class="book-card"><a class="book-card__title" href="/ksiazka/58/sea">바다</a></div>"#.into()),
        Kobo if url.contains("/search")=>return Ok(r#"<a data-testid="title" href="/us/en/ebook/sea">바다</a>"#.into()),
        Amazon if url.contains("/s?")=>return Ok(r#"<div data-asin="B0TEST1234" data-component-type="s-search-result"><h2><a href="/dp/B0TEST1234">바다</a></h2></div>"#.into()),
        Goodreads|Lubimy|Kobo|Amazon=>return Ok(r#"<script type="application/ld+json">{"@type":"Book","name":"바다","author":[{"name":"그림"}],"isbn":"9780306406157"}</script>"#.into()),
        _=>anyhow::bail!("unexpected provider"),
    };
    Ok(raw.to_string())
}

#[test]
fn all_nineteen_providers_parse_publications_without_network_or_user_data()->Result<()> {
    let access=Access::read(&json!({"api_keys":{"yes24":"yes","vine":"key","hardcover":"Bearer book","google":"key"}}));
    let c=Client{access:&access,cancel:&AtomicBool::new(false),transport:&Mock(reply)};
    for p in ALL {
        let media=if matches!(p,Audible|AudNexus|Libro) {Media::Audio} else if p==Amazon {Media::Book} else {Media::Comic};
        let mut batch=service::run(&c,media,p,"모의 검색",1)?;
        assert!(batch.errors.is_empty(),"{p:?} {:?}",batch.errors);
        let item=batch.items.pop().unwrap_or_else(||panic!("no row for {p:?}"));
        assert_eq!(item.title,"바다","{p:?}");
        let h=service::enrich(&c,media,item)?;
        let f=|k:&str|get(&h.fields,k);
        let edits=h.edits(media,"모의 검색",&access.policy,true);
        assert_eq!(get(&edits,"title"),"바다","{p:?}");
        assert!(!get(&edits,"series").is_empty(),"{p:?}");
        assert!(edits.keys().all(|&key|media.keys().any(|k|k==key)),"{p:?}");
        for key in ["writer","publisher","isbn","rating","penciller","editor","characters","album"] {
            if media.keys().any(|k|k==key) {assert_eq!(get(&edits,key),f(key),"{p:?} {key}");}
        }
        assert_eq!(edits.contains_key("format"),media==Media::Comic,"{p:?}");
        match p {
            Ridi=>assert_eq!((f("year"),f("day"),f("isbn"),f("rating")),("2024","3","9780306406157","6.8")),
            Munpia=>assert!(h.covers[0].ends_with(".origin.") && f("volume_count")=="2"),
            Kmas=>assert!(batch.next && f("writer")=="연필"),
            Yes24=>assert_eq!(f("summary"),"소개"),
            Google|AudNexus=>assert_eq!(f("rating"),"9"),
            Anilist=>assert_eq!((f("writer"),f("penciller"),f("rating")),("연필","연필","8.4")),
            MangaBaka=>assert!(batch.next && f("rating")=="8.7" && f("month").is_empty()),
            Vine=>assert!(h.credits && f("writer")=="연필" && f("characters")=="기차" && h.title=="바다" && !h.covers.is_empty()),
            Goodreads|Kobo|Amazon|Lubimy=>assert_eq!(f("isbn"),"9780306406157"),
            OpenLibrary=>assert_eq!((h.id.as_str(),f("publisher"),f("language")),("OL2M","도서관","ko")),
            Itunes=>assert!(h.covers[0].contains("1200x1200") && !batch.next),
            Ranobe=>assert!(f("day").is_empty() && batch.next),
            Audible=>assert!(f("narrator")=="연필" && f("composer").is_empty()),
            Libro=>assert!(batch.next),
            Hardcover=>assert_eq!(f("writer"),"저자"),
            _=>unreachable!(),
        }
    }
    Ok(())
}

#[test]
fn ridi_recovers_a_changed_response_without_slicing_the_requested_page_twice()->Result<()> {
    let a=Access::read(&Value::Null);
    let fetch=Mock(|r:&Request|{
        if r.url.contains("/apps/search/") {return Ok("invalid json".to_owned());}
        assert!(r.url.contains("ridibooks.com/search?") && r.url.contains("page=2"));
        Ok(r#"<script type="application/ld+json">{"@graph":[
            {"url":"https://ridibooks.com/books/103","name":"별 &amp; 달","author":{"name":"나루"},
             "publisher":{"name":"강변"},"datePublished":"2024-12-20","isbn":"9780306406157"},
            {"url":"https://other.test/books/123","name":"무관한 책"}]}</script>
            <a href="/books/103">다른 제목</a>
            <a href="/books/104"><img data-src="//img.ridicdn.net/cover/104" alt="마을"></a>
            <a href="/books/105"><img alt="옆 책" src="https://other.test/cover"></a>"#.to_owned())
    });
    let c=Client{access:&a,cancel:&AtomicBool::new(false),transport:&fetch};
    let page=korea::page(Ridi,"마을",2,&c)?;
    assert_eq!(page.items.len(),3);
    assert_eq!(page.items[0].title,"별 & 달");
    assert_eq!(page.items[0].fields["writer"],"나루");
    assert!(!page.items[0].needs_detail());
    assert_eq!(page.items[1].title,"마을");
    assert_eq!(page.items[1].covers,["https://img.ridicdn.net/cover/104"]);
    assert!(page.items[2].covers.is_empty());
    for blocked in [true,false] {
        let fetch=Mock(|r:&Request|{
            assert!(r.url.contains("/apps/search/"));
            if blocked {anyhow::bail!("access denied");}
            Ok(json!({"book":{"books":[]}}).to_string())
        });
        let c=Client{access:&a,cancel:&AtomicBool::new(false),transport:&fetch};
        let page=korea::page(Ridi,"마을",1,&c);
        if blocked {assert!(page.is_err());} else {assert!(page?.items.is_empty());}
    }
    Ok(())
}

#[test]
fn google_uses_the_public_volume_rating_only_when_needed()->Result<()> {
    let access=Access::read(&json!({"api_keys":{"google":"test-only"}}));
    let api=Mock(|r:&Request|{
        assert!(r.url.starts_with("https://www.googleapis.com/books/v1/volumes?"));
        Ok(json!({"items":[{"id":"example","volumeInfo":{"title":"Example","averageRating":2.25}}]}).to_string())
    });
    let c=Client{access:&access,cancel:&AtomicBool::new(false),transport:&api};
    let mut page=catalog::page(Google,"Example",Media::Book,1,&c)?;
    let h=service::enrich(&c,Media::Book,page.items.pop().unwrap())?;
    assert_eq!(get(&h.fields,"rating"),"4.5");
    for (i,(fragment,rating)) in [
        (r#"<span itemprop="starRating"><meta content="4.25" itemprop="ratingValue"></span>"#,"8.5"),
        (r#"<div itemprop="starRating" aria-label="별표 5개 만점에 4.5개"></div>"#,"9"),
        (r#"<span itemprop="starRating">3,5<i>star</i></span>"#,"7"),
        (r#"<meta itemprop="ratingValue" content="5"><div itemprop="starRating">15 ratings</div>"#,""),
    ].into_iter().enumerate() {
        let fetch=Mock(|r:&Request|{
            assert_eq!(r.url,format!("https://books.google.com/books?id=mock_{i}"));
            assert!(r.headers.is_empty() && r.body.is_none());
            Ok(fragment.to_string())
        });
        let c=Client{access:&access,cancel:&AtomicBool::new(false),transport:&fetch};
        let hit=Hit::identified(Google,format!("mock_{i}"),"바다").unwrap();
        let h=service::enrich(&c,Media::Book,hit)?;
        assert_eq!(get(&h.fields,"rating"),rating);
        assert_eq!(get(&h.edits(Media::Book,"바다",&access.policy,true),"rating"),rating);
    }
    let mut hit=Hit::identified(Google,"unsafe&key=value".into(),"바다").unwrap();
    assert!(!hit.needs_detail());
    hit.id="mock_5".into();
    hit.score(&json!(4.6),5.);
    assert!(!hit.needs_detail());
    Ok(())
}

#[test]
fn manual_search_normalizes_korean_and_classifies_only_hardcover_errors()->Result<()> {
    use unicode_normalization::UnicodeNormalization;
    let access=Access::read(&json!({"api_keys":{"hardcover":"book"}}));
    let fetch=Mock(|r:&Request|{
        let data:Value=serde_json::from_str(r.body.as_deref().unwrap())?;
        assert_eq!(data["variables"]["q"],"등대의 불빛");
        Ok(json!({"errors":[{"message":"access denied"}],
            "data":{"search":{"results":{"hits":[{"document":{"title":"Pirates"}}]}}}}).to_string())
    });
    let c=Client{access:&access,cancel:&AtomicBool::new(false),transport:&fetch};
    let term="  등대의 불빛 ".nfd().collect::<String>();
    let batch=service::run(&c,Media::Book,Hardcover,&term,1)?;
    assert_eq!(batch.errors,[(Hardcover,"인증에 실패했습니다.".into())]);
    Ok(())
}

#[test]
fn search_removes_repeat_records_and_keeps_distinct_editions() -> Result<()> {
    let access = Access::read(&json!({}));
    let fetch = Mock(|req: &Request| {
        assert!(req.target == Target::Source(Ridi));
        Ok(json!({"book":{"books":[
            {"b_id":"711","title":"같은 제목"},
            {"b_id":"711","title":"같은 제목"},
            {"b_id":"712","title":"같은 제목"}
        ]}}).to_string())
    });
    let c = Client { access: &access, cancel: &AtomicBool::new(false), transport: &fetch };
    let batch = service::run(&c, Media::Book, Ridi, "표지 검색 중복 검사", 1)?;
    assert_eq!(batch.items.iter().map(|hit| hit.id.as_str()).collect::<Vec<_>>(), ["711", "712"]);
    Ok(())
}

#[test]
fn unified_search_retains_provider_errors_and_never_serves_disabled_results()->Result<()> {
    let mut access=Access::read(&json!({}));
    access.policy.disabled=ALL.into_iter().filter(|p|!matches!(p,OpenLibrary|Munpia|Ridi)).collect();
    let fetch=Mock(|req:&Request|if req.target==Target::Source(Munpia) {anyhow::bail!("한도")} else {reply(req)});
    let stop=AtomicBool::new(false);
    let c=Client{access:&access,cancel:&stop,transport:&fetch};
    let batch=service::run(&c,Media::Text,Unified,"통합 테스트",1)?;
    assert_eq!(batch.received,2);
    assert_eq!(batch.errors,[(Munpia,"한도".into())]);
    assert_eq!(batch.items.len(),2);
    stop.store(true,Ordering::Release);
    assert!(service::run(&c,Media::Text,Unified,"통합 테스트",1).is_err());
    access.policy.disabled.insert(OpenLibrary);
    let c=Client{access:&access,cancel:&AtomicBool::new(false),transport:&fetch};
    assert!(service::run(&c,Media::Text,OpenLibrary,"통합 테스트",1).is_err());
    Ok(())
}
