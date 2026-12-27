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
        if let Some(target)=op.strip_prefix("bar-") {
            let position=match target {
                "tab"|"tab-click"|"tab-reduced"=>self.control_center(Area::Header,("tabs",1usize)),
                "home"=>self.control_center(Area::Header,"brand-home"),
                "support"=>self.control_center(Area::Footer,"status-support"),
                "palette"=>self.control_center(Area::Header,("toolbar",1usize)),
                "group"=>self.control_center(Area::Toolbar,"groups"),
                "search-go" | "reset-search" | "search-clear" | "search-db" | "search-history" =>
                    self.control_center(Area::Toolbar, SharedString::from(target.to_owned())),
                "sort"=>self.control_center(Area::Toolbar,"sort"),
                "filters"|"filters-over"=>self.control_center(Area::Toolbar,"filters"),
                "sort-over"=>self.control_center(Area::Toolbar,"sort"),
                "scope"|"target"=>self.control_center(Area::Toolbar,("search-scope",usize::from(target=="target"))),
                "more"=>self.control_center(Area::Toolbar,"more"),
                "layouts"=>self.control_center(Area::Toolbar,"view-options"),
                "initial"=>self.control_center(Area::Toolbar,"initial"),
                "toggle-format"=>self.control_center(Area::Options,("filter-format",0usize)),
                "filter-reset"|"filter-results"=>self.control_center(Area::Options,SharedString::from(target.to_owned())),
                "lang"=>self.control_center(Area::Header,("toolbar",4usize)),
                "panel"=>self.control_center(Area::Header,"panel"),
                name if name.starts_with("tool-rack-") => self.writer_tool_point(&name["tool-rack-".len()..], cx),
                "tool-txt-open-over" => self.control_center(Area::Toolbar, "txt-open"),
                "tool-template-over" => self.control_center(Area::Toolbar, ("writer-new", 1usize)),
                "tool-home" => self.control_center(Area::Toolbar, "welcome-back"),
                "tool-txt" | "tool-txt-over" => self.control_center(Area::Catalog, ("tool-entry", 0usize)),
                "tool-writer" => self.control_center(Area::Catalog, ("tool-entry", 1usize)),
                "tool-names" => self.control_center(Area::Catalog, ("tool-entry", 2usize)),
                "tool-cover" => self.control_center(Area::Catalog, ("tool-entry", 14usize)),
                "tool-epub" => self.control_center(Area::Catalog, ("tool-entry", 15usize)),
                "tool-remove" => self.control_center(Area::Catalog, ("tool-entry", 25usize)),
                "tool-add" => self.control_center(Area::Catalog, ("tool-entry", 26usize)),
                "detail-writer"=>self.control_center(Area::Details,("detail-writer",0usize)),
                "detail-author"=>self.control_center(Area::Details,("detail-byline",0usize)),
                "detail-second"=>self.control_center(Area::Details,("detail-byline",1usize)),
                "detail-more"|"detail-more-over"=>self.control_center(Area::Details,"detail-more"),
                "detail-rating"=>self.control_center(Area::Details,"detail-rating"),
                "detail-clear"=>self.control_center(Area::Details,"side-clear"),
                "detail-actions"=>self.control_center(Area::Details,"side-actions"),
                "batch-cover"=>self.control_center(Area::Details,("batch",4usize)),
                "batch-rename"=>self.control_center(Area::Details,("batch",5usize)),
                "batch-metadata"=>self.control_center(Area::Details,("batch",3usize)),
                "batch-move"=>self.control_center(Area::Details,("batch",0usize)),
                "meta-task" => self.metadata_row_center(1),
                "meta-title" => self.control_center(Area::Toolbar, ("meta-edit", 0usize)),
                "meta-prev" => self.control_center(Area::Toolbar, ("meta-prev", 0usize)),
                "meta-next" => self.control_center(Area::Toolbar, ("meta-prev", 1usize)),
                "meta-tag-tab" | "meta-tag-reduced" => self.control_center(Area::Toolbar, ("meta-tab", 1usize)),
                "meta-publish" => self.control_center(Area::Toolbar, ("meta-tab", 2usize)),
                "meta-document" => self.control_center(Area::Toolbar, ("meta-tab", 3usize)),
                "meta-rights" => self.control_center(Area::Toolbar, ("meta-tab", 4usize)),
                "meta-tag" => self.control_center(Area::Toolbar, ("meta-choice", 10000usize)),
                "meta-images" => self.control_center(Area::Toolbar, "meta-art-images"),
                "meta-publisher" => self.control_center(Area::Toolbar, ("meta-pick", 400usize)),
                "meta-language" => self.control_center(Area::Toolbar, ("meta-pick", 410usize)),
                "meta-trapped" => self.control_center(Area::Toolbar, ("meta-pick", 604usize)),
                "meta-settings" => self.control_center(Area::Toolbar, "meta-settings"),
                "meta-reset" => self.control_center(Area::Toolbar, ("meta-action", 0usize)),
                "meta-result-cover" => self.control_center(Area::Options, "preview-api-image"),
                "meta-result-settings" => self.control_center(Area::Options, "meta-preferences"),
                "meta-result-source" if self.menu == Menu::MetaSources => self.keys.anchor().expect("source").center(),
                "meta-result-source" => self.control_center(Area::Options, "api-source"),
                "meta-result-query" => self.control_center(Area::Options, "meta-query"),
                "meta-source" => self.control_center(Area::Toolbar, "meta-sources"),
                "org-fold" => self.control_center(Area::Toolbar, ("org-action", 0usize)),
                "org-folders" | "org-folders-over" => self.control_center(Area::Toolbar, ("org-action", 1usize)),
                "org-names" | "org-names-over" => self.control_center(Area::Toolbar, ("org-action", 2usize)),
                "org-path" => self.control_center(Area::Toolbar, ("org-dir", 0usize)),
                "org-folder" | "org-folder-over" => self.control_center(Area::Toolbar, ("org-folder", 0usize)),
                "org-batch" | "org-batch-over" => self.control_center(Area::Toolbar, ("org-batch", 0usize)),
                "page-name" | "page-delete" | "page-next" | "file-next" | "file-opt" => self.archive_cell_center(target),
                "file-menu" => self.archive_cell_center("file-menu"),
                "org-conflicts" | "archive-info" | "rename-pattern" | "rename-keep" | "archive-start" | "archive-all" | "archive-custom" =>
                    self.control_center(Area::Toolbar, SharedString::from(target.to_owned())),
                "meta-kind" => self.control_center(Area::Options, "meta-filter-type"),
                "meta-purge" => self.control_center(Area::Options, "meta-purge"),
                "meta-toggle" => self.control_center(Area::Toolbar, "meta-select-all"),
                "meta-copy-over" => self.control_center(Area::Toolbar, ("meta-copy", 0usize)),
                "meta-auto-title" => self.control_center(Area::Toolbar, ("meta-auto", 1usize)),
                "context-add-over" | "context-add" | "context-tools-over" => {
                    let area = if self.menu.flyout() { Area::Parent } else { Area::Options };
                    let index = if target == "context-tools-over" { 100_003usize } else { 8 };
                    self.control_center(area, ("option", index))
                }
                "context-child" => self.keys.options().entries[0].bounds.get().unwrap().center(),
                "leave"=>point(px(4.),px(4.)),
                _=>panic!("unknown workspace target"),
            };
            let click=(target.starts_with("tool-") || target.starts_with("meta-") || target.starts_with("org-") || matches!(target,"archive-info"|"rename-pattern"|"rename-keep"|"archive-start"|"archive-all"|"archive-custom"|"page-name"|"page-delete"|"page-next"|"file-next"|"file-opt")) && !target.ends_with("-over") || matches!(target,"tab-click"|"home"|"panel"|"lang"|"filters"|"group"|"sort"|"scope"|"target"|"more"|"layouts"|"initial"|"toggle-format"|"filter-reset"|"filter-results"
                |"context-add"|"detail-writer"|"detail-author"|"detail-second"|"detail-more"|"detail-rating"|"detail-clear"|"detail-actions"
                |"batch-cover"|"batch-rename"|"batch-metadata"|"batch-move"
                |"search-go"|"reset-search"|"search-clear"|"search-db"|"search-history");
            cx.set_global(if matches!(target,"tab-reduced" | "meta-tag-reduced") {settings::Motion::Reduced}else{settings::Motion::Full});
            let right = target == "file-menu";
            w.on_next_frame(move|w,cx|{
                w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent{position,..Default::default()}),cx);
                if right {
                    w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                        position, button: MouseButton::Right, click_count: 1, ..Default::default()
                    }),cx);
                    w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                        position, button: MouseButton::Right, click_count: 1, ..Default::default()
                    }),cx);
                }
                if click {crate::runcheck::click_at(position.x.into(),position.y.into(),1,Modifiers::default(),w,cx);}
            });
            return None;
        }
        if matches!(op, "support-star" | "support-mug" | "support-ios" | "support-reduced" | "support-leave") {
            let i = match op { "support-mug" => 1usize, "support-ios" => 2, _ => 0 };
            let position = if op == "support-leave" { point(px(4.), px(4.)) }
                else { self.control_center(Area::Footer, ("support", i)) };
            cx.set_global(if op == "support-reduced" { settings::Motion::Reduced } else { settings::Motion::Full });
            w.on_next_frame(move |w, cx| {
                w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx);
            });
            return None;
        }
        if matches!(op, "cover-hover" | "cover-reduced" | "cover-leave") {
            assert!(self.browser.shelf_view() == View::Grid && !self.browser.entries.is_empty());
            let bounds = self.grid_scroll.0.borrow().base_handle.bounds();
            let x = f32::from(bounds.left()) + 18. + self.grid.cover / 2.;
            let y = f32::from(bounds.top()) + self.shelf_rows().top(0) as f32 + 50.;
            let position = if op == "cover-leave" { point(px(4.), px(4.)) } else { point(px(x), px(y)) };
            cx.set_global(if op == "cover-reduced" { settings::Motion::Reduced } else { settings::Motion::Full });
            w.on_next_frame(move |w, cx| {
                w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx);
            });
            return None;
        }
        if matches!(op, "help-word" | "help-paragraph" | "help-start" | "help-drag") {
            assert_eq!(self.menu, Menu::About);
            let left = (self.width - 1090.).max(32.) / 2.;
            let top = (self.height * 0.11).clamp(18., 112.);
            let y = top + if self.width < 828. { 380. } else { 260. };
            let x = left + 52.;
            let count = match op { "help-paragraph" => 3, "help-word" => 2, _ => 1 };
            let (start, drag) = (op == "help-start", op == "help-drag");
            w.on_next_frame(move |w, cx| {
                if start {
                    let position = point(px(x + 102.), px(y));
                    w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                        position, button: MouseButton::Left, click_count: 1, ..Default::default()
                    }), cx);
                } else if drag {
                    let position = point(px(x), px(y));
                    w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent {
                        position, pressed_button: Some(MouseButton::Left), ..Default::default()
                    }), cx);
                    w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                        position, button: MouseButton::Left, click_count: 1, ..Default::default()
                    }), cx);
                } else {
                    crate::runcheck::click_at(x, y, count, Modifiers::default(), w, cx);
                }
            });
            return None;
        }
        if matches!(op, "help-click" | "help-hover" | "help-outside" | "help-faq" | "help-keys") {
            let (x, y) = if op == "help-click" {
                assert_eq!(self.menu, Menu::None);
                let p = self.control_center(Area::Sidebar, "help");
                (f32::from(p.x), f32::from(p.y))
            } else {
                assert_eq!(self.menu, Menu::About);
                let left = (self.width - 1090.).max(32.) / 2.;
                let top = (self.height * 0.11).clamp(18., 112.);
                match op {
                    "help-outside" => (6., 6.),
                    "help-faq" => (left + 90., top + if self.width < 828. { 350. } else { 230. }),
                    "help-keys" => (self.width * 0.5, top + if self.width < 828. { 156. } else { 95. }),
                    _ => (left + 76., top + 95.),
                }
            };
            let hover = op == "help-hover";
            w.on_next_frame(move |w, cx| {
                if hover {
                    let position = point(px(x), px(y));
                    w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx);
                } else {
                    crate::runcheck::click_at(x, y, 1, Modifiers::default(), w, cx);
                }
            });
            return None;
        }
        if op == "author-click" {
            assert_eq!(self.browser.route, Route::Authors);
            let bounds = self.grid_scroll.0.borrow().base_handle.bounds();
            let x = f32::from(bounds.left()) + 28. + self.grid.cover / 2.;
            let y = f32::from(bounds.top()) + self.shelf_rows().top(0) as f32 + 70.;
            w.on_next_frame(move |w, cx| crate::runcheck::click_at(x, y, 1, Modifiers::default(), w, cx));
            return None;
        }
        if op == "author-query" {
            assert!(matches!(self.browser.route, Route::Author(_)));
            self.author_book_search.update(cx, |input, cx| input.set("검색 결과 없음", w, cx));
            self.author_book_search.focus_handle(cx).focus(w, cx);
            return None;
        }
        if matches!(op, "daily-many" | "daily-search") {
            assert!(self.menu == Menu::Recommendations);
            self.daily.exercise_genres(op, w, cx);
            return None;
        }
        if matches!(op, "goal-sample" | "goal-overflow") {
            assert!(self.editing_goal && self.menu == Menu::None);
            self.goal_inputs[1].update(cx, |input, cx| {
                input.set(if op == "goal-sample" { "1.5" } else { "745" }, w, cx);
            });
            return None;
        }
        if op == "journey-sample" {
            self.lib.recent = (0..self.lib.books.len().min(2)).collect();
            for (i, &id) in self.lib.recent.iter().enumerate() {
                self.lib.books[id].percent = [23, 100][i];
                self.lib.activity.dates[0].insert(id, chrono::Local::now().timestamp_millis() - i as i64 * 1000);
            }
            self.lib.activity.checking = false;
            self.lib.activity.resume = Some(self.lib.recent.clone());
            self.detail = false;
            self.go(Route::Recent, w, cx);
            self.browser.query = "검색 결과 없음".into();
            self.search.update(cx, |field, cx| field.set(&self.browser.query, w, cx));
            self.browser.rebuild(&self.lib);
            self.go(Route::Dashboard, w, cx);
            return None;
        }
        if op == "author-sample" {
            let names = ["강서린", "김도윤", "박서연", "윤서현", "이로운", "이하진", "정은재", "한지민"];
            for (i, book) in self.lib.books.iter_mut().enumerate() {
                book.author = names.iter().skip(i % 2).step_by(2).copied().collect::<Vec<_>>().join(", ");
            }
            self.lib.index_authors();
            self.go(Route::Authors, w, cx);
            return None;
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

        if let Some(i) = op.strip_prefix("rating-preview-") {
            let score = i.parse::<u8>().unwrap();
            assert!(matches!(self.menu, Menu::Rating(_)) && score <= 10);
            self.rating.hover = score;
            cx.notify();
            return None;
        }
        if let Some(query) = op.strip_prefix("tag-search-") {
            assert_eq!(self.menu, Menu::Genres);
            self.tag_text.update(cx, |field, cx| field.set(query, w, cx));
            self.tag_text.focus_handle(cx).focus(w, cx);
            return None;
        }
        if let Some(i) = op.strip_prefix("note-filter-") {
            let index = i.parse::<usize>().unwrap();
            assert!(index < 4 && self.browser.route == Route::Notes);
            let button = self.keys.groups[Area::Toolbar as usize].entries.iter()
                .find(|b| b.id == ElementId::from(("notes-filter", index))).unwrap();
            button.focus.focus(w, cx);
            if let Some(bounds) = button.bounds.get() { reveal(&self.notebook.scroll, bounds); }
            return None;
        }
        if let Some(name)=op.strip_prefix("focus-") {
            assert!(matches!(name,"tag-category"|"tag-mode"|"tag-sort"|"choose-tag"|"clear-picks"|"apply-tags"|"unpick-tag"|"tag-more"|"weekly-link"|"weekday"|"quote-link"|"passage-open"|"passage-expand"|"passage-next"|"note-read"|"note-title"|"note-trash"|"note-expand"|"back-notes"|"notes-search"|"compact-notes"|"sort-notes"|"reset-notes"|"note-month"|"welcome-back"|"welcome-open"|"writer-new"|"txt-open"|"txt-home"|"txt-option"|"txt-choice"|"txt-presets"|"txt-pick"|"txt-find"|"txt-review-tab"|"txt-summary"|"txt-backup"|"txt-expand"|"txt-review-nav"|"meta-select-all"|"meta-action"|"meta-save"|"meta-empty"|"meta-all"|"meta-choice"|"filters"|"groups"|"sort"|"initial"|"recent-filter"|"clear-list"|"more"|"actions"|"detail"|"detail-more"|"detail-info"|"detail-rating"|"detail-writer"|"detail-byline"|"side-clear"|"side-actions"|
                "continue-info"|"reading"|"rec-book"|"rec-settings"|"shuffle"|"tracking"|"goal"|"prev-month"|"next-month"|"today"|"author-list"|"author-grid"|"author-sort"|"edit-author"|"author-avatar"|"author-result"|"brand-home"|"tool-settings"|"org-folder"|"org-batch"|"org-dir"|"archive-info"|"rename-pattern"|"search-go"|"view-options"|"panel"|"menu"|"genres"|"new-list"|"choose-path"|"fav"|"help"));
            let button=self.keys.groups.iter().flat_map(|g|&g.entries).find(|b|b.name()==name).expect("control");
            button.focus.focus(w,cx);
            if let Some(bounds) = button.bounds.get() {
                if self.browser.route == Route::Dashboard && matches!(name, "weekly-link" | "weekday" | "quote-link" | "passage-open" | "passage-expand" | "passage-next") {
                    reveal(&self.home_scroll, bounds);
                } else if self.browser.route == Route::Notes && self.notebook.feed {
                    reveal(&self.notebook.scroll, bounds);
                }
            }
            return None;
        }
        if op == "draft-path" {
            assert_eq!(self.menu, Menu::Address);
            self.address.update(cx, |t,cx| t.set("직접 입력", w, cx));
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
            "recent" => Some(Route::Recent), "added" => Some(Route::Added), "updated" => Some(Route::Updated),
            "wishlist" => Some(Route::Want), "favorites" => Some(Route::Favorites),
            "all"=>Some(Route::All),"collections" | "empty-collections"=>Some(Route::Collections),_=>None,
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
        if op == "preferences" {
            self.pop(Menu::Preferences, w, cx);
            return None;
        }
        if matches!(op, "sidebar-links" | "sidebar-libraries") {
            let id = usize::from(op == "sidebar-libraries");
            let point = self.control_center(Area::Sidebar, ("section-more", id));
            w.on_next_frame(move |w, cx| {
                crate::runcheck::click_at(point.x.into(), point.y.into(), 1, Modifiers::default(), w, cx);
            });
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
        if op == "preset-name" {
            assert_eq!(self.menu, Menu::SaveLayout);
            self.layout_name.update(cx, |t, cx| t.set("서재 목록", w, cx));
            return None;
        }
        if op == "section-first" {
            let first = self.keys.groups[Area::Sections as usize].entries.first().expect("visible group");
            first.focus.focus(w, cx);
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
        if op == "detail-small" {
            self.preview_test_language("ko", 155);
            w.resize(size(px(808.), px(590.)));
            cx.notify();
            return None;
        }
        if op == "detail-bottom" {
            self.detail_scroll.scroll_to_bottom();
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
            "escape"|"home"|"end"|"pageup"|"pagedown"|"ctrl-c"|"f1"|"f2"|"f3"|"f5"|"backspace"|"delete"|"1"|"2"|"3"|
            "shift-right"|"shift-left"|"shift-down"|"shift-up"|"shift-f10"|"ctrl-l"|"ctrl-f"|"ctrl-i"|"ctrl-a"|"ctrl-z"|"shift-r"));
        Some(Keystroke::parse_with_os(op,if cfg!(target_os="macos"){OperatingSystem::Mac}else{OperatingSystem::Windows}).unwrap())
    }

    pub(crate) fn tested_language_cursor(&self,w:&Window)->Option<usize> {
        let id=&self.keys.options().active(w)?.id;
        match id {
            ElementId::NamedInteger(name,n) if name=="language-item"=>Some(*n as usize),
            _=>None,
        }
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
            Menu::MoveFiles if self.move_reviewing() => "move-conflict",
            Menu::MoveFiles => "move", Menu::Rename => "rename", Menu::DeleteFiles => "trash",
            Menu::Rating(_) => "rating", Menu::NoteFilter(_) => "annotation-filter",
            Menu::Language=>"language",Menu::RecentOptions(_) => "recent-filter", Menu::LayoutChoice(_)=>"layout-choice",Menu::Initials=>"initials",Menu::Layouts=>"layouts",Menu::SaveLayout=>"save-layout",Menu::RemoveLayout=>"remove-layout",Menu::ReplaceLayout=>"replace-layout",
            Menu::Recommendations => "recommendations", Menu::Redraw => "shuffle",
            Menu::MissingVolumes=>"missing",Menu::None=>"none",Menu::Group=>"group",Menu::Filter=>"filter",Menu::Sort=>"sort",
            Menu::More=>"more",Menu::Context(_)=>"context",Menu::DetailActions(_)=>"detail-actions",Menu::Book(_)=>"book",Menu::Target=>"target",Menu::Scope=>"scope",Menu::Index=>"index",
            Menu::FolderContext(..)=>"folder-context",Menu::SendTo(..)=>"send",Menu::AddTo(..)=>"add",Menu::Columns=>"columns",Menu::Genres=>"genres",Menu::GoTo=>"path",
            Menu::PickCollection=>"picker",Menu::Root(_)=>"root",Menu::RootLists(_)=>"root-lists",Menu::RootTools(_)=>"root-tools",Menu::Address=>"address",
            Menu::Section=>"links-panel", Menu::LibraryDisplay=>"library-panel",Menu::Search=>"queries",Menu::NewCollection=>"new",Menu::EditBook(_)=>"edit",_=>"other",
        };
        let cards=&self.keys.groups[Area::Catalog as usize];
        let card_viewport=self.keys.catalog_scroll.bounds();
        let anchored = self.keys.anchor().is_some_and(|r| {
            viewport.left() < r.left() && viewport.right() <= px(self.left().max(250.))
                && ((viewport.top() - r.bottom() - px(9.)).abs() <= px(2.)
                    || (r.top() - viewport.bottom() - px(9.)).abs() <= px(2.))
        });
        let sidebar=serde_json::json!({
            "anchored": anchored,
            "cards":cards.entries.iter().filter(|b|b.present()).count(),
            "cardInView":cards.active(w).and_then(|b|b.bounds.get()).is_some_and(|r|
                r.top()>=card_viewport.top()-px(1.) && r.bottom()<=card_viewport.bottom()+px(1.)),
            "cardScroll":f32::from(-self.keys.catalog_scroll.offset().y),
            "libraryRows":self.lib.roots.len(),
            "disk":self.directory_report(),
            "picker":self.picker.entries.len(),
            "progress":self.progress_targets,
            "browse":{
                "authorDetail":matches!(self.browser.route,Route::Author(_)),
                "shelfView":format!("{:?}",self.browser.shelf_view()),
                "byAdded":self.browser.sort == Sort::Activity && self.browser.descending,
                "sort":self.browser.sort.key(),"desc":self.browser.descending,"group":self.browser.group.key(),
                "formats":self.browser.format_choices, "selected":self.browser.formats,
                "filter":self.browser.filter.label(), "missing":self.browser.missing_metadata,
                "matches":self.browser.entries.len(), "layouts":self.table.saved.named.len(),
                "period":self.browser.period, "hasDetails":self.has_detail_panel(),
                "tools":self.keys.groups[Area::Toolbar as usize].entries.iter().filter(|b|b.present()).map(Button::name).collect::<Vec<_>>(),
            },
            "editor": (self.menu == Menu::Columns).then(|| {
                let active = self.table.editor.active();
                serde_json::json!({
                    "sort":active.sort_key, "order":active.sort_order, "group":active.group_key,
                    "first":active.columns.first().map(|c| &c.key),
                    "hidden":active.columns.iter().filter(|c| !c.visible).count(),
                })
            }),
            "actions":options.entries.iter().filter(|b|b.present()).map(|b|match &b.id {
                ElementId::NamedInteger(id,i)=>format!("{id}-{i}"),_=>b.name().to_owned(),
            }).collect::<Vec<_>>(),
            "settings":self.library_display(),
            "listViewport":f32::from(self.libs_scroll.bounds().size.height),
            "listExtent":f32::from(self.libs_scroll.max_offset().y),
            "listY":-f32::from(self.libs_scroll.offset().y),
        });
        let mut controls = serde_json::json!({
            "inDashboard":self.work.folder() && self.browser.route == Route::Dashboard,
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
            "coverHover":self.shelf_effects.first(),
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
        });
        if self.menu.collection_dialog() {
            controls["collection"] = serde_json::json!([self.picker.selected, self.picker.editing, self.picker.deleting]);
            controls["collectionField"] = self.editor.focus_handle(cx).is_focused(w).into();
            controls["collectionNotice"] = self.picker.notice.is_some().into();
        }
        if self.menu == Menu::Address {
            controls["pathHistory"] = serde_json::json!(self.navigation.address.showing);
            controls["pathIndex"] = serde_json::json!(self.navigation.cursor);
            controls["pathText"] = serde_json::json!(self.address.read(cx).content.as_ref());
        }
        controls["searchState"] = serde_json::json!({
            "active": !self.browser.query.is_empty(), "here":!self.browser.global_search, "target":self.browser.target,
            "indexHint": self.index_hint().is_some(), "indexBusy":self.find.index.busy(),
        });
        controls["appliedTags"] = serde_json::json!(self.browser.tags.selected.len());
        if self.menu == Menu::Genres {
            let p = &self.find.tags;
            controls["tags"] = serde_json::json!({
                "total":p.catalog.total, "query":p.query, "input":self.tag_text.focus_handle(cx).is_focused(w),
                "category":p.category, "values":p.matches[p.category].len(), "any":p.draft.any,
                "choices":p.draft.selected.len(), "sort":p.order, "desc":p.desc[p.order], "limit":p.shown,
            });
        }
        if self.browser.route == Route::Dashboard {
            controls["journal"] = serde_json::json!({
                "month": self.month, "year": self.year, "day": self.day,
                "focused": self.calendar_focus.is_focused(w), "details": self.journal_details,
                "goal": self.goals, "error": self.goal_error.is_some(), "edit": self.editing_goal,
                "input": self.goal_inputs.iter().position(|field| field.focus_handle(cx).is_focused(w)),
                "values": self.goal_inputs.each_ref().map(|field| field.read(cx).content.to_string()),
            });
        }
        if self.menu == Menu::Recommendations {
            controls["preferences"] = self.daily.preference_probe(w, cx);
        }
        if self.menu == Menu::Rename { controls["rename"] = self.files.rename_probe(w, cx); }
        if self.menu == Menu::Redraw { controls["shuffle"] = self.daily.shuffle_probe(); }
        if self.browser.route == Route::Notes && self.notebook.feed {
            controls["annotation"] = self.notebook.probe(w, cx);
        }
        controls["authorEditor"] = self.author_dialog_probe(w, cx);
        controls["controlId"] = current.and_then(|b| match &b.id {
            ElementId::NamedInteger(_, index) => Some(*index), _ => None,
        }).into();
        let header=&self.keys.groups[Area::Header as usize].entries;
        controls["barTip"]=serde_json::json!(header.iter().find(|b|b.id==ElementId::from(("tabs",1usize)))
            .and_then(Button::explanation).map(|s|s.to_string()));
        controls["barFocus"]=serde_json::json!(header.iter().position(|b|b.focus.is_focused(w)));
        controls["barHover"]=serde_json::json!(self.bar_hover.amount(crate::shell::BarButton::Tab(1)));
        controls["sidebarOpen"]=serde_json::json!(self.sidebar_open);
        controls["barBounds"]=serde_json::json!(header.iter().filter_map(|b|b.bounds.get()
            .map(|r|(b.name(),f32::from(r.left()),f32::from(r.right())))).collect::<Vec<_>>());
        controls["browseBounds"]=serde_json::json!(self.keys.groups[Area::Toolbar as usize].entries.iter()
            .filter(|b|matches!(b.name(), "filters"|"groups"|"sort"|"initial"|"search-scope"|"search-go"|"genres"|"view-options"|"more"|"detail"|"actions"))
            .filter_map(|b|b.bounds.get().map(|r|(b.name(),f32::from(r.left()),f32::from(r.top()),f32::from(r.size.width))))
            .collect::<Vec<_>>());
        controls["browseHover"]=serde_json::json!(self.bar_hover.amount(crate::shell::BarButton::Browse("filters", 0)));
        controls["supportHover"] = serde_json::json!(self.support_probe());
        controls["journey"] = serde_json::json!({
            "index": self.hero,
            "statLinks": self.keys.groups[Area::Toolbar as usize].entries.iter().filter(|b| b.name() == "count").count(),
            "visible": current.and_then(|b| b.bounds.get()).is_some_and(|bounds| {
                let viewport = self.home_scroll.bounds();
                viewport.top() <= bounds.top() && bounds.bottom() <= viewport.bottom()
            }),
            "recent": self.browser.route == Route::Recent,
            "selected": self.browser.selection.active.and_then(|i| self.browser.entries.get(i))
                .and_then(|e| e.book(&self.lib))
                .and_then(|id| self.lib.recent.iter().position(|&book| book == id)),
        });
        if self.menu.flyout() || self.menu.context_parent() {
            let rect = |r: Bounds<Pixels>| [r.left(),r.top(),r.size.width,r.size.height].map(f32::from);
            controls["context"] = serde_json::json!({
                "parent": self.keys.context_bounds.get().map(rect),
                "items": rect(self.keys.scroll.bounds()),
            });
        }
        controls["details"] = serde_json::json!({
            "open": self.detail,
            "side": self.right_detail,
            "moving": self.details_motion.running(),
            "authors": self.browser.route == Route::Authors,
            "batch": self.keys.groups[Area::Details as usize].entries.iter().filter_map(|b| match &b.id {
                ElementId::NamedInteger(name, id) if name == "batch" => Some(*id),
                _ => None,
            }).collect::<Vec<_>>(),
            "query": self.browser.query,
            "moreHover": self.detail_entry.and_then(|e| e.book(&self.lib)).map(|id|
                self.bar_hover.amount(crate::shell::BarButton::Browse("detail-more", id))),
            "scroll": f32::from(-self.detail_scroll.offset().y),
            "height": f32::from(self.detail_scroll.bounds().size.height),
            "maxScroll": f32::from(self.detail_scroll.max_offset().y),
            "visible": self.keys.groups[Area::Details as usize].active(w).and_then(|b| b.bounds.get()).is_some_and(|bounds| {
                let view = self.detail_scroll.bounds();
                bounds.top() >= view.top() && bounds.bottom() <= view.bottom()
            }),
            "controls": self.keys.groups[Area::Details as usize].entries.iter().filter_map(|b| b.bounds.get()
                .map(|r| (b.name(), f32::from(r.left()), f32::from(r.top()), f32::from(r.right()), f32::from(r.bottom()))))
                .collect::<Vec<_>>(),
            "actionY": self.keys.groups[Area::Details as usize].entries.iter()
                .find(|b| b.name() == "detail-more").and_then(|b| b.bounds.get()).map(|r| f32::from(r.top())),
        });
        controls
    }
}
