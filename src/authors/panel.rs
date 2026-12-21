use super::*;
use crate::style::outline;

fn hint(text:impl Into<String>,c:Colors)->Div {
    div().w_full().min_w_0().text_size(px(12.)).line_height(px(18.)).text_color(rgb(c.muted)).child(text.into())
}

fn input(field:&Entity<TextInput>,c:Colors)->Div {
    row().min_w_0().flex_1().p(px(9.)).bg(rgb(c.soft)).border_1().border_color(rgb(c.line)).rounded(px(7.)).child(field.clone())
}

impl Desk {
    pub fn author_dialog(&self,id:usize,cx:&Context<Self>)->Div {
        let Some(edit)=self.portraits.editor.as_ref() else {return div();};
        let c=self.c;
        let mut tabs=row().w_full().gap(px(6.));
        for (i,(tab,title,key)) in [(Tab::Edit,"프로필 편집","Pencil"),(Tab::Find,"프로필 찾기","Search"),
            (Tab::Pictures,"사진 찾기","User"),(Tab::Upload,"사진 업로드","FolderOpen")].into_iter().enumerate() {
            let active=edit.tab==tab;
            let ink=if active {c.accent} else {c.muted};
            tabs=tabs.child(button(center().gap(px(6.)).flex_1().h(px(34.)).rounded(px(7.))
                .when(active,|n|n.bg(rgb(c.tint))).child(icon(key,14.,ink)).child(label(title,13.,620.,ink)),
                ("author-tab",i),c,cx,move |s,w,cx|s.author_tab(tab,w,cx)));
        }
        let content=match edit.tab {
            Tab::Edit=>self.author_form(id,edit,cx),
            Tab::Find|Tab::Pictures=>self.author_results(edit,cx),
            Tab::Upload=>self.author_upload(edit,cx),
        };
        let mut body=col().w_full().gap(px(13.)).p(px(11.)).flex_none().child(tabs)
            .when(edit.busy,|n|n.child(row().w_full().child(label("처리 중…",13.,580.,c.accent)).child(grow())
                .child(button(chip("X","중단",c),"author-stop",c,cx,|s,_,_|{
                    if let Some(edit)=s.portraits.editor.as_mut() {edit.stop();edit.notice=Some("작업을 중단했습니다.".into());}
                }))))
            .when_some(edit.notice.clone(),|n,text|n.child(row().p(px(8.)).rounded(px(6.)).bg(rgb(c.soft)).child(hint(text,c))))
            .child(content);
        let mut bottom=row().w_full().gap(px(8.)).child(grow())
            .child(button(outline(c).child(label("취소",13.,570.,c.muted)),"cancel-author",c,cx,|s,w,cx|{
                s.menu=Menu::None;
                s.portraits.editor=None;
                s.focus.focus(w,cx);
            }));
        if edit.tab==Tab::Edit {
            let action=if edit.hide {"현재 정보 해제"} else if edit.restore {"자동 정보로 복원"} else {"이 정보 사용"};
            let enabled=!edit.busy && !self.lib.profiles.error;
            bottom=bottom.child(center().rounded(px(6.)).px(px(15.)).h(px(33.)).gap(px(6.))
                .bg(rgb(c.accent)).child(icon("Check",14.,c.button)).child(label(action,13.,640.,c.button))
                .id("author-use").when(!enabled,|n|n.opacity(0.42)).when(enabled,|n|n.cursor_pointer()
                    .on_click(cx.listener(|s,_,w,cx|{cx.stop_propagation();s.author_save(w,cx);}))));
        }
        body=body.child(hairline(c.line)).child(bottom);
        body
    }

    fn author_form(&self,id:usize,edit:&Editor,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut avatar=center().size(px(92.)).rounded_full().bg(rgb(c.soft)).overflow_hidden();
        avatar=if let Some(image)=edit.preview.as_ref().or_else(||self.portraits.cache.get(&edit.draft.photo)?.as_ref()) {
            avatar.child(img(image.clone()).size_full().rounded_full().object_fit(ObjectFit::Cover))
        } else {avatar.child(icon("User",38.,c.muted))};
        let mut details=col().gap(px(6.)).flex_1().min_w_0()
            .child(line(self.lib.authors[id].0.clone(),19.,730.,c.ink))
            .child(line(crate::interface::translated!("소장 {}권 · {}",self.lib.authors[id].1,search::label(&edit.draft.provider)),12.,520.,c.muted));
        let mut actions=row().flex_wrap().w_full().gap(px(6.)).child(button(chip("FolderOpen","사진 선택",c),"select-author-image",c,cx,
            |s,w,cx|s.author_tab(Tab::Upload,w,cx)));
        if !edit.draft.photo.is_empty() || !edit.draft.photo_url.is_empty() {
            actions=actions.child(button(chip("Pencil","사진 편집",c),"crop-current",c,cx,|s,_,cx|s.edit_current_portrait(cx)))
                .child(button(outline(c).child(label("사진 제거",12.,550.,c.muted)),"remove-photo",c,cx,
                    |s,_,_|if let Some(e)=s.portraits.editor.as_mut(){e.remove_photo();}));
        }
        for (name,link) in [("정보 출처",&edit.draft.source_url),("사진 출처",&edit.draft.image_source_url)] {
            if !(search::reference(link) || name=="사진 출처" && crate::work::image_origin(link).is_some()
                || name=="정보 출처" && search::profile_reference(&edit.draft)) {continue;}
            let link=link.clone();
            actions=actions.child(button(outline(c).child(label(name,12.,580.,c.accent)),name,c,cx,
                move |_,_,cx|cx.open_url(&link)));
        }
        details=details.child(actions);
        let mut body=col().gap(px(9.)).w_full().child(row().w_full().gap(px(16.))
            .child(click(center().child(avatar),"editor-photo",cx,|s,w,cx|s.author_tab(Tab::Pictures,w,cx))).child(details));
        if !edit.draft.image_artist.is_empty() || !edit.draft.image_license.is_empty() {
            body=body.child(hint(crate::interface::translated!("사진  {}  {}",edit.draft.image_artist,edit.draft.image_license),c));
        }
        for (i,field) in edit.inputs.iter().enumerate() {
            body=body.child(row().w_full().gap(px(8.))
                .child(label(editor::INPUTS[i],12.5,620.,c.muted).w(px(80.)).flex_none()).child(input(field,c)));
        }
        let mut toggles=row().w_full().gap(px(8.)).child(button(
            chip(if edit.hide {"Check"} else {"X"},"현재 정보 해제",c),"author-hide",c,cx,|s,_,_|{
                if let Some(e)=s.portraits.editor.as_mut(){e.hide = !e.hide;e.restore=false;}
            }));
        if self.lib.profiles.manual.contains_key(&edit.key) {
            toggles=toggles.child(button(chip(if edit.restore {"Check"} else {"RotateCcw"},"자동 정보로 복원",c),
                "author-restore",c,cx,|s,_,_|if let Some(e)=s.portraits.editor.as_mut(){e.restore = !e.restore;e.hide=false;}));
        }
        let hint_text=if edit.hide {"저장하면 선택한 저자의 프로필을 숨깁니다. 도서의 저자명은 유지됩니다."}
            else if edit.restore {"저장하면 직접 입력한 정보가 해제됩니다. 자동 정보가 없으면 빈 프로필이 표시됩니다."}
            else {"다른 이름은 쉼표, 작품은 | 기호로 구분합니다. 저자 정보는 Rust 프로필에 보관합니다."};
        body.child(toggles).child(hint(hint_text,c))
    }

    fn author_results(&self,edit:&Editor,cx:&Context<Self>)->Div {
        let c=self.c;
        let photos=edit.tab==Tab::Pictures;
        let mut providers=row().flex_wrap().gap(px(5.)).w_full();
        for (i,&(source,name)) in search::SOURCES.iter().enumerate() {
            if source=="naver" && !photos {continue;}
            let selected=source==edit.source;
            providers=providers.child(button(center().h(px(28.)).px(px(9.)).rounded(px(6.))
                .bg(rgb(if selected {c.tint} else {c.soft})).child(label(name,12.,580.,if selected {c.accent} else {c.muted})),
                ("profile-provider",i),c,cx,move |s,_,_|if let Some(e)=s.portraits.editor.as_mut() {
                    e.stop();e.source=source;e.report=None;e.notice=None;
                }));
        }
        if let Some(p)=&edit.pending_profile {
            let empty=p.photo_url.is_empty() && p.photo.is_empty();
            return col().w_full().gap(px(12.)).p(px(10.))
                .child(line(p.name.clone(),16.,680.,c.ink))
                .child(label(if empty {"선택한 프로필에 사진이 없습니다. 현재 사진을 유지할까요?"}
                    else {"프로필 정보와 함께 사진도 변경할까요?"},14.,620.,c.ink).whitespace_normal())
                .child(row().gap(px(7.)).flex_wrap()
                    .child(button(outline(c).child(label("취소",13.,550.,c.muted)),"author-revise",c,cx,|s,_,_|{
                        if let Some(e)=s.portraits.editor.as_mut() {e.pending_profile=None;}
                    }))
                    .child(button(outline(c).child(label(if empty {"사진 제거"} else {"후보 사진으로 교체"},13.,620.,c.ink)),
                        "author-new-photo",c,cx,|s,w,cx|s.resolve_candidate(false,w,cx)))
                    .child(button(chip("Check","현재 사진 유지",c),"author-keep-photo",c,cx,|s,w,cx|s.resolve_candidate(true,w,cx))));
        }
        let web=search::web(edit.source,"test",photos).is_some();
        let mut body=col().gap(px(10.)).w_full().child(providers)
            .child(row().w_full().gap(px(9.)).child(input(&edit.query,c))
                .child(button(chip("Search","검색",c),"author-search",c,cx,|s,_,cx|s.author_search(cx)))
                .when(web,|n|n.child(button(outline(c).child(label("브라우저에서 검색",12.,580.,c.muted)),
                    "author-web",c,cx,|s,_,cx|s.lookup_author(None,true,cx)))))
            .child(hint(crate::interface::tr(if web {"결과가 제한되면 브라우저에서 검색하세요. 사진은 업로드 탭에 끌어 놓을 수 있습니다."}
                else if photos && edit.source=="all" {"‘전체’에서는 등록한 네이버 키로 사진도 찾습니다. Google 이미지는 따로 검색하세요."}
                else {"검색하면 선택한 서비스에 검색어를 보냅니다. 일치하는 저자를 선택하세요."}),c));
        let Some(report)=edit.current(cx) else {return body;};
        if !photos && report.items.iter().any(|p|matches!(p.provider.as_str(),"openlibrary"|"wikidata"|"wikipedia")) {
            body=body.child(row().w_full().gap(px(8.)).child(button(chip("Check","일치하는 자동 정보 저장",c),
                "author-current-auto",c,cx,|s,w,cx|s.automatic_author(w,cx))).child(line("직접 저장한 내용이 우선합니다.",12.,520.,c.muted)));
        }
        for (i,p) in report.items.iter().take(edit.shown).enumerate() {
            let provider=search::label(&p.provider);
            let mut info=col().min_w_0().flex_1().gap(px(4.))
                .child(row().gap(px(7.)).child(line(p.name.clone(),14.,680.,c.ink))
                    .child(label(provider,11.,600.,c.accent).px(px(5.)).bg(rgb(c.tint)).rounded(px(4.))));
            let summary=[p.birth_date.as_str(),p.top_work.as_str(),p.description.as_str()].into_iter()
                .filter(|s|!s.is_empty()).collect::<Vec<_>>().join("  ·  ");
            if !summary.is_empty() {
                info=if !photos && p.provider=="google" {
                    info.child(label(summary.chars().take(200).collect::<String>(),12.,520.,c.muted).whitespace_normal())
                } else {info.child(line(summary,12.,520.,c.muted))};
            }
            let source=p.source_url.clone();
            let preview=if photos {
                let frame=center().size(px(64.)).flex_none().rounded(px(8.)).overflow_hidden().bg(rgb(c.soft));
                match self.portraits.thumbnails.get(&p.photo_url) {
                    Some(Some(image))=>frame.child(img(image.clone()).size_full().object_fit(ObjectFit::Cover)),
                    Some(None)=>frame.child(label("미리보기 실패",10.,520.,c.muted)),
                    None=>frame.child(label("…",16.,540.,c.muted)),
                }
            } else {center().child(icon("BookOpen",24.,c.muted))};
            body=body.child(row().w_full().gap(px(6.)).p(px(10.)).border_1().border_color(rgb(c.line)).rounded(px(9.))
                .child(preview).child(info)
                .child(button(outline(c).child(label("출처",12.,560.,c.muted)),("profile-link",i),c,cx,
                    move |_,_,cx|cx.open_url(&source)))
                .child(button(chip(if photos {"Pencil"} else {"Check"},if photos {"사진 열기"} else {"선택"},c),
                    ("profile-choose",i),c,cx,move |s,w,cx|s.use_candidate(i,w,cx))));
        }
        if !edit.busy && (report.items.len()>edit.shown || report.next.is_some()) {
            body=body.child(button(chip("ChevronDown","더 보기",c),"profile-more",c,cx,|s,_,cx|s.more_authors(cx)));
        }
        body
    }

    fn author_upload(&self,edit:&Editor,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut body=col().items_center().gap(px(12.)).w_full().child(center().gap(px(10.))
            .child(button(chip("FolderOpen","사진 파일 선택",c),"author-pick",c,cx,|s,w,cx|s.author_choose_photo(w,cx)))
            .child(button(chip("Copy","클립보드에서 붙여넣기",c),"author-paste",c,cx,|s,_,cx|s.author_paste(cx))));
        if let Some(photo)=&edit.photo_edit {
            let [x,y,width]=photo.bounds();
            let scale=232./width as f32;
            let (a,b)=photo.raster.dimensions();
            body=body.child(center().size(px(232.)).relative().bg(rgb(c.soft)).rounded(px(10.)).overflow_hidden()
                .child(img(photo.image.clone()).absolute().left(px(-(x as f32)*scale)).top(px(-(y as f32)*scale))
                    .w(px(a as f32*scale)).h(px(b as f32*scale)).object_fit(ObjectFit::Fill)));
            let mut controls=center().gap(px(6.));
            for (i,text) in ["축소","확대","왼쪽","오른쪽","위","아래","회전","가운데"].into_iter().enumerate() {
                controls=controls.child(button(outline(c).child(label(text,12.,600.,c.ink)),("author-crop",i),c,cx,
                    move |s,_,_|if let Some(p)=s.portraits.editor.as_mut().and_then(|e|e.photo_edit.as_mut()) {
                        match i {
                            0=>p.zoom=(p.zoom-0.2).max(1.),
                            1=>p.zoom=(p.zoom+0.2).min(4.),
                            2..=5=>{
                                let axis=(i-2)/2;
                                p.position[axis]=(p.position[axis]+if i%2==0 {-0.06} else {0.06}).clamp(0.,1.);
                            }
                            6=>p.rotate(),
                            _=>{p.position=[0.5;2];p.zoom=1.;}
                        }
                    }));
            }
            body=body.child(controls)
                .child(button(chip("Check","편집 적용",c),"apply-photo",c,cx,|s,_,cx|s.apply_portrait(cx)));
        } else {
            body=body.child(col().items_center().justify_center().gap(px(13.)).w_full().h(px(193.)).bg(rgb(c.soft))
                .border_1().border_color(rgb(c.line)).rounded(px(12.)).child(icon("User",43.,c.muted))
                .child(label("여기에 사진 한 장 또는 웹 이미지 주소를 끌어 놓으세요.",14.,620.,c.ink))
                .child(label("JPG · PNG · WebP · GIF · BMP  /  16 MB 이하",12.,520.,c.muted))
                .relative().when_some(self.portraits.drop_zone.as_ref(),|n,zone|n.child(zone.layer())));
        }
        body
    }
}
