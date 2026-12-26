use super::*;

impl Desk {
    pub(crate) fn exercise_control(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) -> Option<Keystroke> {
        assert!(self.automated);
        if self.lib.shared.is_some() || self.lib.snapshot.is_some() {
            assert!(crate::runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
            assert!(matches!(op,"home"|"end"|"down"|"up"|"enter"|"escape"|"menu-back"|"dashboard"|"all"|"ctrl-a"|"detail-epub"|"context-epub"|
                "refresh-folder"|"refresh-search"|"f5"));
            if op=="enter" {
                let id=self.keys.options().active(w).map(|b|&b.id);
                assert!(matches!((self.menu,id),
                    (Menu::Root(_),Some(ElementId::NamedInteger(_,8|9))) |
                    (Menu::RootLists(_),Some(ElementId::NamedInteger(_,1))) |
                    (Menu::RootTools(_),Some(ElementId::NamedInteger(_,0..=2))) |
                    (Menu::DetailActions(_),Some(ElementId::NamedInteger(_,1|2|5)))
                ));
            }
        }
        if let Some(kind)=op.strip_prefix("context-") {
            let ix=self.browser.entries.iter().position(|entry|match *entry {
                Entry::Book(i)=>self.lib.path(i).is_some_and(|p|p.extension().is_some_and(|v|v==kind)),
                Entry::Folder(_)=>kind=="folder",
                _=>false,
            }).unwrap();
            self.context_row(ix,w,cx);
            self.popup_origin=point(px(self.width-8.),px(self.height-8.));
            return None;
        }
        if op=="detail-epub" {
            let id=self.lib.books.iter().enumerate().find(|(i,_)|
                self.lib.path(*i).is_some_and(|p|p.extension().is_some_and(|v|v=="epub"))).unwrap().0;
            self.pop(Menu::DetailActions(id),w,cx);
            return None;
        }
        if let Some(name)=op.strip_prefix("disk-") {
            self.exercise_directory(name,w,cx);
            return None;
        }
        if op=="stacked-tools" {
            assert!(self.catalog_open());
            self.preview_test_language("ko",130);
            w.resize(size(px(854.),px(605.)));
            cx.notify();
            return None;
        }
        if op=="tool-cards" {
            self.exercise_card_return(w,cx);
            return None;
        }
        if op=="menu-back" {
            self.return_folder(w,cx);
            return None;
        }

        if let Some(name)=op.strip_prefix("focus-") {
            assert!(matches!(name,"filters"|"groups"|"sort"|"more"|"actions"|"detail-more"|"detail-info"|
                "search-go"|"view-options"|"panel"|"menu"|"genres"|"new-list"|"choose-path"|"path-folders"));
            let button=self.keys.groups.iter().flat_map(|g|&g.entries).find(|b|b.name()==name).expect("control");
            button.focus.focus(w,cx);
            return None;
        }
        if op=="long-path" {
            assert_eq!(self.menu,Menu::GoTo);
            self.form_error=Some(format!("이 경로를 열 수 없습니다. /{}.pdf", "매우긴폴더이름/".repeat(52)));
            return None;
        }
        if op=="long-status" {
            self.message(format!("열지 못한 파일 /{}.pdf", "아주긴폴더이름/".repeat(55)),cx);
            return None;
        }
        if op=="collections" && self.lib.collections.is_empty() {
            self.lib.collections.push(crate::library::Collection {
                key:"test".into(),name:"목록".into(),files:vec![0],folders:vec![],original:None,
            });
        }
        if matches!(op,"note-mark"|"note-commit") {
            assert_eq!(self.browser.route,Route::Notes);
            self.notebook.search.update(cx,|field,cx| {
                use gpui::EntityInputHandler;
                if op=="note-mark" {field.replace_and_mark_text_in_range(None,"ㅎ",Some(1..1),w,cx);}
                else {field.replace_text_in_range(None,"한",w,cx);}
            });
            return None;
        }
        let route=match op {
            "dashboard"=>Some(Route::Dashboard),"notes"=>Some(Route::Notes),"authors"=>Some(Route::Authors),
            "all"=>Some(Route::All),"collections"=>Some(Route::Collections),_=>None,
        };
        if let Some(route)=route {
            self.go(route,w,cx);
            return None;
        }
        if matches!(op,"refresh-folder"|"refresh-search") {
            assert!(self.lib.shared.is_some());
            let path=profile::root().parent().unwrap().join("books/refresh-test");
            let id=self.lib.directory(&path).expect("indexed refresh fixture");
            self.go(Route::Folder(id),w,cx);
            self.browser.global_search=false;
            self.browser.recursive=false;
            self.apply_search(if op=="refresh-search" {"f5-".into()} else {String::new()},w,cx);
            self.focus.focus(w,cx);
            return None;
        }
        if op=="library-panel" {
            self.pop(Menu::LibraryDisplay,w,cx);
            return None;
        }
        if op=="library-end" {
            self.libs_scroll.scroll_to_bottom();
            cx.notify();
            return None;
        }
        if op=="group-files" {
            self.browser.group=crate::browser::Group::Format;
            self.refresh(w,cx);
            return None;
        }
        if op=="queries" {
            assert_eq!(self.menu,Menu::Search);
            self.lib.searches=(0..20).map(|n|format!("검사 {n}")).collect();
            self.search.update(cx,|field,cx|{
                use gpui::EntityInputHandler;
                field.set("입력",w,cx);
                field.replace_text_in_range(None," 중",w,cx);
            });
            return None;
        }
        if op=="directory" {
            let ix=self.browser.entries.iter().position(|entry|matches!(entry,Entry::Folder(_))).unwrap();
            self.choose(ix,false,false,w,cx);
            return None;
        }
        if op=="book" {
            self.detail=true;
            let ix=self.browser.entries.iter().position(|entry|matches!(entry,Entry::Book(_))).unwrap();
            self.choose(ix,false,false,w,cx);
            return None;
        }
        if op=="target" {
            self.pop(Menu::Target,w,cx);
            return None;
        }
        assert!(matches!(op,"tab"|"shift-tab"|"enter"|"space"|"down"|"up"|"left"|"right"|
            "escape"|"home"|"end"|"f1"|"f2"|"f3"|"f5"|"backspace"|"delete"|"1"|"2"|"3"|
            "shift-right"|"shift-left"|"shift-down"|"shift-up"|"ctrl-l"|"ctrl-f"|"ctrl-i"|"ctrl-a"|"ctrl-z"|"shift-r"));
        Some(Keystroke::parse_with_os(op,if cfg!(target_os="macos"){OperatingSystem::Mac}else{OperatingSystem::Windows}).unwrap())
    }

    pub(crate) fn control_probe(&self,w:&Window,cx:&App) -> serde_json::Value {
        let current=self.keys.active(w);
        let handle=&self.grid_scroll.0.borrow().base_handle;
        let options=self.keys.options();
        let visible=options.entries.iter().filter(|b|b.present()).collect::<Vec<_>>();
        let viewport=self.keys.scroll.bounds();
        let in_view=options.active(w).and_then(|b|b.bounds.get()).is_some_and(|r|
            r.top()>=viewport.top()-px(1.) && r.bottom()<=viewport.bottom()+px(1.));
        let menu=match self.menu {
            Menu::Format=>"format",Menu::None=>"none",Menu::Group=>"group",Menu::Filter=>"filter",Menu::Sort=>"sort",
            Menu::More=>"more",Menu::Context(_)=>"context",Menu::DetailActions(_)=>"detail-actions",Menu::Book(_)=>"book",Menu::Target=>"target",
            Menu::SendTo(_)=>"send",Menu::Columns=>"columns",Menu::Genres=>"genres",Menu::GoTo=>"path",
            Menu::ReadingStatus=>"progress",Menu::PickCollection=>"picker",Menu::Root(_)=>"root",Menu::RootLists(_)=>"root-lists",Menu::RootTools(_)=>"root-tools",Menu::Folders=>"folders",
            Menu::LibraryDisplay=>"library-panel",Menu::Search=>"queries",Menu::NewCollection=>"new",Menu::EditBook(_)=>"edit",_=>"other",
        };
        let cards=&self.keys.groups[Area::Catalog as usize];
        let card_viewport=self.keys.catalog_scroll.bounds();
        let sidebar=serde_json::json!({
            "cards":cards.entries.iter().filter(|b|b.present()).count(),
            "cardInView":cards.active(w).and_then(|b|b.bounds.get()).is_some_and(|r|
                r.top()>=card_viewport.top()-px(1.) && r.bottom()<=card_viewport.bottom()+px(1.)),
            "cardScroll":f32::from(-self.keys.catalog_scroll.offset().y),
            "libraryRows":self.lib.roots.len(),
            "disk":self.directory_report(),
            "picker":self.picker.entries.len(),
            "progress":self.progress_targets.len(),
            "actions":options.entries.iter().filter(|b|b.present()).map(|b|match &b.id {
                ElementId::NamedInteger(id,i)=>format!("{id}-{i}"),_=>b.name().to_owned(),
            }).collect::<Vec<_>>(),
            "settings":self.library_display(),
            "listViewport":f32::from(self.libs_scroll.bounds().size.height),
            "listExtent":f32::from(self.libs_scroll.max_offset().y),
            "listY":-f32::from(self.libs_scroll.offset().y),
        });
        serde_json::json!({
            "noteApplied":self.notebook.applied_query()=="한",
            "noteEmpty":self.notebook.applied_query().is_empty(),
            "inCollection":matches!(self.browser.route,Route::Collection(_)),
            "noteSearch":self.notebook.search.focus_handle(cx).is_focused(w),
            "requested":self.keys.reveal_requested.is_some_and(|id|self.browser.selection.active
                .and_then(|i|self.browser.entries.get(i))==Some(&Entry::Book(id))),
            "draft":self.search.read(cx).content.as_ref()=="입력 중",
            "undone":self.search.read(cx).content.as_ref()=="입력",
            "row":current.and_then(|b|match &b.id {ElementId::NamedInteger(_,i)=>Some(*i),_=>None}),
            "recents":self.lib.searches.len(),
            "applied":self.browser.query=="검사 1",
            "localQuery":!self.browser.global_search && self.browser.query=="f5-",
            "columns":self.grid.cols,"groups":self.browser.groups.len(),"folded":self.browser.folded.len(),
            "anchor":self.browser.selection.anchor,"active":self.browser.selection.active,
            "range":[self.visible.start,self.visible.end],
            "sidebar":sidebar,
            "bottom":f32::from(handle.max_offset().y+handle.offset().y),
            "inFolder":matches!(self.browser.route,Route::Folder(_)),
            "view":format!("{:?}",self.browser.view),
            "dialog":self.keys.dialog.as_ref().is_some_and(|dialog|dialog.contains(w,cx)),
            "address":self.address.focus_handle(cx).is_focused(w),
            "layout":self.layout_name.focus_handle(cx).is_focused(w),
            "field":self.fields.iter().position(|text|text.focus_handle(cx).is_focused(w)),
            "inner":f32::from(-self.keys.inner.offset().y),
            "keyboard":w.last_input_was_keyboard(),
            "hint":self.status.is_none() && self.control_hint(w).is_some(),"menu":menu, "control":current.map(Button::name), "count":visible.len(),
            "cursor":visible.iter().position(|b|b.focus.is_focused(w)),
            "checked":visible.iter().position(|b|b.checked),
            "inView":in_view,"scroll":f32::from(-self.keys.scroll.offset().y),
            "main":self.focus.is_focused(w), "search":self.search.focus_handle(cx).is_focused(w),
            "selection":self.browser.selection.indices.len(),"tab":self.work.folder(),
        })
    }
}
