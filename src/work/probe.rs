use super::*;

impl Desk {
    pub fn probe_queues(&self,w:&Window,cx:&App)->serde_json::Value {
        let layout = (self.menu == Menu::Commands).then(|| {
            let columns = columns::normalize(&serde_json::Value::Null);
            serde_json::json!({
                "tabs": ORDER.into_iter().filter(|t| t.available())
                    .map(|t| (t.id(), t.caption(), t.icon())).collect::<Vec<_>>(),
                "sort": Sort::BROWSE.map(Sort::key),
                "groups": Group::OPTIONS.map(|(field, _)| field.key()),
                "columns": columns.iter().map(|column| (&column.key, column.width, column.visible, column.sort().is_some()))
                    .collect::<Vec<_>>(),
            })
        });
        let mut result = serde_json::json!({
            "layout": layout,
            "tab":self.work.tab.id(),
            "commands": self.command_report(cx),
            "commandIndex":self.work.cursor,"commandY":f32::from(-self.command_scroll().offset().y),
            "sharing":self.sharing_probe(w,cx),
            "releases":self.release_report(),
            "guide":self.guide_report(cx),
            "dropReport":self.work.drops.summary(),
            "prefs":self.preferences_probe(w,cx),
            "setup":self.setup_probe(),
            "closing":self.exit_probe(),
            "job":self.job_probe(cx),
            "log":self.log_probe(),
            "recovery":[self.recovery.failed,crate::reader::failed_surface(cx)],
            "organizer":self.organizer_probe(),
            "organizerFocus":self.organizer_selection(w,cx),
            "renamer":self.renamer_selection(w,cx),
            "metadata":self.metadata_probe(w, cx),
            "forward":self.probe_forward(),
            "metadataOrder":self.work.queues[2].files.iter().take(8).map(|f|self.work.queues[1].files.iter().position(|v|v.path==f.path)).collect::<Vec<_>>(),
            "pages":self.work.queues[1].files.first().map(|f|[f.pages.count(),f.pages.deleted,f.pages.active]),
            "images": ([0, 1].map(|i| self.archive_preview(i).image.is_some())),
            "samePreview": std::ptr::eq(self.archive_preview(0), self.archive_preview(1)),
            "menu":format!("{:?}",self.menu),
            "viewportHeight":self.height,
            "archiveView": self.work.queues.iter().take(2).map(|q| {
                let view = &q.viewport;
                [view.bounds().top(), view.bounds().bottom(), -view.offset().y, view.max_offset().y,
                    q.scroll.0.borrow().base_handle.bounds().size.height,
                    q.detail.0.borrow().base_handle.bounds().size.height].map(f32::from)
            }).collect::<Vec<_>>(),
            "skippedHeight":self.work.queues.iter().take(2).map(|q|
                q.omitted_list.as_ref().map(|list| f32::from(list.viewport_bounds().size.height))).collect::<Vec<_>>(),
            "skippedTop":self.work.queues.iter().take(2).map(|q|
                q.omitted_list.as_ref().map(|list| list.logical_scroll_top().item_ix)).collect::<Vec<_>>(),
            "skippedOpen":self.work.queues.iter().take(2).map(|q|q.omitted_list.is_some()).collect::<Vec<_>>(),
            "queues":self.work.queues.iter().take(3).map(|q|[q.files.len(),q.checked,q.omitted.len(),q.duplicates]).collect::<Vec<_>>(),
            "tools":self.tool_probe(w,cx),
            "selected":self.browser.selection.indices.len(),
            "dragging":self.lifting(),
            "fan":self.work.transfer.fan_probe(),
            "marquee":self.marquee_active().then(|| (0..self.browser.entries.len().min(6)).map(|i|
                self.marquee_mark(i, self.browser.selection.indices.contains(&i))).collect::<Vec<_>>()),
            "delivery":self.work.transfer.deliveries,
            "dropOverlay":self.drop_overlay_probe(),
            "active":self.browser.selection.active,
            "visible":self.visible.clone().last(),
            "cursor":self.work.cursor,
        });
        result["tabIcons"] = serde_json::json!(self.work.transfer.tab_icons.iter().filter_map(|icon| icon.get())
            .map(|r| [r.left(), r.right(), r.size.height].map(f32::from)).collect::<Vec<_>>());
        result["previewSizes"] = serde_json::json!(self.work.previews.each_ref().map(|v| v.rendered_size.get()));
        result["filteredPreviews"] = serde_json::json!([0, 1].map(|slot|
            self.archive_preview(slot).image.is_some() && self.work.previews[slot].filtered.get()));
        if self.menu == Menu::Commands {
            result["commandSelection"] = serde_json::json!(self.work.command.read(cx).selection_offsets());
        }
        result["dragTab"] = serde_json::json!(ORDER.into_iter().find(|&tab| self.dragging_over_tab(tab)).map(Tab::id));
        result["tableScroll"] = serde_json::json!([self.table.offset, self.table.max(self.grid.width),
            -f32::from(self.grid_scroll.0.borrow().base_handle.offset().y)]);
        if let Some(frames) = cx.try_global::<crate::style::scroll::Samples>() {
            result["scrollFrames"] = serde_json::json!(frames.0);
        }
        result["archiveStatus"] = self.archive_analysis_status().into();
        if self.menu == Menu::WorkReport {
            let list = &self.keys.inner;
            result["reportScroll"] = serde_json::json!([-f32::from(list.offset().y), f32::from(list.max_offset().y)]);
        }
        result
    }

    pub fn exercise_work(&mut self,op:&str,pdf:usize,epub:usize,w:&mut Window,cx:&mut Context<Self>) {
        match op {
            "organize-work-log-ren"|"organize-work-log-org"|"organize-work-log-meta"=>{
                assert!(runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
                let dir=profile::root().parent().unwrap().join("books/WorkLog");
                let (tab,files)=match op {
                    "organize-work-log-ren"=>(Tab::Renamer,vec!["C.cbz","A.cbz","B.cbz"]),
                    "organize-work-log-org"=>(Tab::Organizer,vec!["D.cbz"]),
                    _=>(Tab::Metadata,vec!["Ledger.txt","A.cbz","Notes.epub","Notes.pdf"]),
                };
                self.add_work(tab,files.into_iter().map(|s|dir.join(s)).collect(),true,w,cx);
            }
            "organize-work-drop-mix"|"organize-work-drop-cover"|"organize-work-drop-rate"|"organize-work-drop-root"=>{
                let file=self.lib.path(epub).unwrap();
                let root=file.parent().unwrap().to_owned();
                let rejected=root.join("Missing.bmignored");
                let files=if op.ends_with("mix") {vec![root,rejected,file.clone(),file]}
                    else if op.ends_with("root") {vec![root.clone(),root]}else{vec![root]};
                self.dropped_books(files,w,cx);
                if op.ends_with("cover"){self.preview_cover(epub,crate::cover::Source::Book,w,cx);}
                if op.ends_with("rate"){self.rate_book(epub,w,cx);}
            }
            "organize-work-log-hover"=>{}
            "organize-work-log-change"=>{
                let q=&mut self.work.queues[1];
                q.files[1].pages.manual.insert(0, "Changed.png".into());
            }
            "organize-work-log-fields"=>{
                for (i,f) in self.work.queues[2].files.iter_mut().enumerate() {
                    f.fields.insert("title",format!("편집 제목 {i}"));
                    f.fields.insert("summary","긴 설명\n두 번째".into());
                }
            }
            "organize-work-shelf"=>self.return_folder(w,cx),
            op if op.starts_with("organize-work-setup-")=>self.exercise_setup(&op["organize-work-setup-".len()..],w,cx),
            op if op.starts_with("organize-work-prefs-")=>self.exercise_preferences(&op["organize-work-prefs-".len()..],w,cx),
            action if action.starts_with("organize-work-guide-")=>self.exercise_guide(&action["organize-work-guide-".len()..],w,cx),
            action if action.starts_with("organize-work-result-")=>self.exercise_log(&action["organize-work-result-".len()..],w,cx),
            action if action.starts_with("organize-work-news-")=>self.exercise_releases(&action["organize-work-news-".len()..],w,cx),
            "organize-work-sharing"=>self.select_tab(Tab::Sharing,w,cx),
            op if op.starts_with("organize-work-service-")=>self.exercise_service(&op[22..],w,cx),
            "organize-work-books"=>{
                self.go(Route::All,w,cx);
                for (slot,i) in [pdf,epub].into_iter().enumerate() {
                    let item=self.browser.entries.iter().position(|e|e.book(&self.lib)==Some(i)).unwrap();
                    self.choose(item,false,slot>0,w,cx);
                }
            }
            "organize-work-menu"=>self.pop(Menu::Commands,w,cx),
            "organize-work-query"=>{
                self.work.command.update(cx,|f,cx|f.set("메타데이터",w,cx));
                assert_eq!(self.menu,Menu::Commands);
            }
            "organize-work-no-command"=>{
                assert_eq!(self.menu,Menu::Commands);
                self.work.command.update(cx,|f,cx|f.set("zzz-no-such-entry",w,cx));
            }
            "organize-work-skipped" | "organize-work-skipped-many" => {
                assert!(self.automated && self.lib.shared.is_none() && self.lib.snapshot.is_none());
                assert!(matches!(self.work.tab, Tab::Organizer | Tab::Renamer));
                let count = if op.ends_with("-many") { 21 } else { 1 };
                let paths = (0..count).map(|n| profile::root().join(format!("열리지 않는 압축파일 {:02}.cbz", n + 4))).collect();
                self.add_work(self.work.tab, paths, false, w, cx);
            }
            "organize-work-org"=>self.select_tab(Tab::Organizer,w,cx),
            "organize-work-ren"=>self.select_tab(Tab::Renamer,w,cx),
            "organize-work-meta"=>self.select_tab(Tab::Metadata,w,cx),
            "organize-work-just"=>self.apply_scope(false,w,cx),
            "organize-work-parents"=>self.apply_scope(true,w,cx),
            "organize-work-cancel"=>{self.menu=Menu::None;self.focus.focus(w,cx);}
            "organize-work-exclude" if self.work.tab == Tab::Organizer => self.organizer_remove_checked(cx),
            "organize-work-exclude"=>self.work.queues[self.work.tab.slot().unwrap()].remove_checked(self.work.tab),
            "organize-work-stop"=>{
                let paths=self.selected_work_paths(None);
                self.add_work(Tab::Organizer,paths,true,w,cx);
                self.stop_work();
            }
            "organize-work-one"|"organize-work-all"=>{
                self.go(Route::All,w,cx);
                let first=self.browser.entries.iter().position(|e|e.book(&self.lib)
                    .is_some_and(|i|self.lib.path(i).is_some_and(|p|intake::archive(&intake::ext(&p))))).unwrap();
                self.choose(first,false,false,w,cx);
                if op=="organize-work-all" {
                    self.choose(0,false,false,w,cx);
                    self.choose(self.browser.entries.len()-1,true,false,w,cx);
                }
                self.reveal(first,ScrollStrategy::Top);
            }
            "organize-work-table"=>{
                self.go(Route::All,w,cx);
                self.set_view(View::Table,w,cx);
                self.detail=false;
            }
            "organize-work-replace"=>{
                self.metadata_drop(vec![self.lib.path(pdf).unwrap()], true, w, cx);
            }
            "organize-work-meta-drop" => {
                let paths = self.selected_work_paths(None);
                self.select_tab(Tab::Metadata, w, cx);
                self.metadata_drop(paths, false, w, cx);
            }
            "organize-work-guard"=>{
                self.start_search(w,cx);
                self.search.update(cx,|f,_|f.marked_range=Some(0..0));
                self.key(&KeyDownEvent {keystroke:Keystroke::parse("f3").unwrap(),is_held:false,prefer_character_input:false},w,cx);
                assert!(self.work.folder() && self.menu==Menu::Search && self.work.incoming.is_none());
                self.menu=Menu::None;
                self.search.update(cx,|f,_|f.marked_range=None);
                self.focus.focus(w,cx);
            }
            _=>panic!("unknown task probe"),
        }
        cx.notify();
    }

    pub fn task_gesture(&self,op:&str,epub:usize,cx:&App)->Vec<PlatformInput> {
        if let Some(mode) = op.strip_prefix("organize-gesture-edit-") { return self.picture_gesture(mode); }
        if let Some(mode)=op.strip_prefix("organize-gesture-asset-") {return self.asset_gesture(mode,cx);}
        let handle=self.grid_scroll.0.borrow().base_handle.clone();
        let area=handle.bounds();
        let p=|x:f32,y:f32|point(area.origin.x+px(x),area.origin.y+px(y));
        let modifiers = Modifiers {
            platform: matches!(op, "organize-gesture-add" | "organize-gesture-sweep-add" | "organize-gesture-sweep-grid"),
            shift: op == "organize-gesture-sweep-shift", ..Default::default()
        };
        let end=p(f32::from(area.size.width)-130.,f32::from(area.size.height)-3.);
        let start=p(28.,12.);
        let mut events=vec![];
        let down=|position|PlatformInput::MouseDown(MouseDownEvent {
            position,button:MouseButton::Left,click_count:1,first_mouse:false,modifiers,
        });
        let movement=|position|PlatformInput::MouseMove(MouseMoveEvent {position,pressed_button:Some(MouseButton::Left),modifiers});
        let up=|position|PlatformInput::MouseUp(MouseUpEvent {position,button:MouseButton::Left,click_count:1,modifiers});
        if let Some(mode) = op.strip_prefix("organize-gesture-field-") {
            if matches!(mode, "meta-release" | "meta-quick-release") {
                let end = self.metadata_editor_corner(cx) - point(px(1.), px(5.));
                if mode == "meta-quick-release" { return vec![up(end)]; }
                return vec![movement(end), up(end)];
            }
            let start = if mode == "address" {
                let (_, bounds) = self.keys.toolbar_field("choose-path").expect("folder address");
                point(bounds.left() + px(28.), bounds.center().y)
            } else if mode == "page" {
                self.archive_cell_center("page-field-start") + point(px(10.), px(0.))
            } else {
                let id = match mode {
                    "meta-press" | "meta-reverse" => ("meta-edit", 0usize),
                    "publisher" => ("meta-pick", 400),
                    "destination" => ("org-dir", 0),
                    _ => panic!("unknown input gesture"),
                };
                let (_, bounds) = self.keys.toolbar_field(id).expect("visible inline field");
                point(bounds.left() + px(6.), bounds.center().y)
            };
            let end = start + point(px(24.), px(0.));
            return match mode {
                "meta-press" => vec![down(start)],
                "meta-reverse" => vec![down(end), movement(start), up(start)],
                _ => vec![down(start), movement(end), up(end)],
            };
        }
        let drop_position = |mode: &str| {
            let (top, height) = self.drop_area();
            let (x, y) = match mode {
                "body" => (0.25, 0.2), "replace" => (0.5, 0.15), "append" => (0.5, 0.65),
                _ => unreachable!(),
            };
            point(px(self.width * x), self.titlebar + px(top + height * y))
        };
        if let Some(action) = op.strip_prefix("organize-gesture-queue-") {
            assert!(self.automated && (self.lib.shared.is_none()
                || runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap()));
            let (mode, items) = action.split_once('-').unwrap();
            let position = drop_position(mode);
            if items == "submit" {
                return vec![PlatformInput::FileDrop(FileDropEvent::Submit { position }),
                    PlatformInput::FileDrop(FileDropEvent::Ended)];
            }
            let dir = if self.lib.shared.is_some() {
                profile::root().parent().unwrap().join("books/drop")
            } else {
                profile::root().join("drop")
            };
            let mut events = Vec::new();
            let items = if let Some(next) = items.strip_prefix("reenter-") {
                events.push(PlatformInput::FileDrop(FileDropEvent::Exited));
                next
            } else { items };
            let paths = ExternalPaths(items.split('+').map(|name| {
                assert!(matches!(name, "A.cbz" | "B.cbz" | "C.cbz" | "A.epub" | "B.epub" | "C.epub" | "bad.zip" | "series"));
                dir.join(name)
            }).collect());
            events.push(PlatformInput::FileDrop(FileDropEvent::Entered { position, paths }));
            events.push(PlatformInput::FileDrop(FileDropEvent::Pending { position }));
            return events;
        }
        if let Some(action) = op.strip_prefix("organize-gesture-contact-") {
            let (stage, which) = action.split_once('-').unwrap();
            let (id, letter) = match which {
                "first" => (0, 3),
                "last" => (1, 10),
                _ => panic!("unknown help paragraph"),
            };
            let position = self.passages.contact_point(id, letter);
            return match stage {
                "word" | "paragraph" => vec![PlatformInput::MouseDown(MouseDownEvent {
                    position, button: MouseButton::Left, click_count: if stage == "word" { 2 } else { 3 },
                    first_mouse: false, modifiers,
                })],
                "end" => vec![movement(position), up(position)],
                _ => panic!("unknown drag stage"),
            };
        }
        if let Some(action) = op.strip_prefix("organize-gesture-carry-") {
            assert!(self.automated && self.lib.shared.is_none() && self.dragged_item());
            let (stage, target) = action.split_once('-').unwrap();
            let at = if matches!(target, "body" | "replace" | "append") {
                drop_position(target)
            } else {
                self.work.transfer.tab_center(ORDER.into_iter().find(|tab| tab.id() == target).unwrap())
            };
            return match stage {
                "over" => vec![movement(at)],
                "drop" => vec![movement(at), up(at)],
                _ => panic!("unknown drag stage"),
            };
        }
        if let Some(action) = op.strip_prefix("organize-gesture-fan-") {
            assert!(self.automated && self.lib.shared.is_none());
            let (stage, index) = action.split_once('-').unwrap();
            let index = index.parse::<usize>().unwrap();
            assert!(index < 3);
            let at = self.work.transfer.fan_point(index, self.width, self.height, self.titlebar);
            return match stage {
                "over" => vec![movement(at)],
                "drop" => vec![up(at)],
                _ => panic!("unknown drag target"),
            };
        }
        if let Some(gesture) = op.strip_prefix("organize-gesture-org-") {
            let bounds = self.archive_scroll(19).bounds();
            if matches!(gesture, "end-home" | "home-end") {
                let keys = if gesture == "end-home" { ["end", "home"] } else { ["home", "end"] };
                return keys.into_iter().map(|key| PlatformInput::KeyDown(KeyDownEvent {
                    keystroke: Keystroke::parse(key).unwrap(), is_held: false, prefer_character_input: false,
                })).collect();
            }
            if gesture == "thumb-end" {
                let x = bounds.right() - px(5.);
                let from = point(x, bounds.top() - px(self.organizer_header_height()) + px(6.));
                let to = point(x, bounds.bottom() - px(1.));
                return vec![down(from), movement(to), up(to)];
            }
            if gesture.starts_with("wheel-") {
                let position = match gesture {
                    "wheel-columns" => bounds.origin + point(px(112.), px(-14.)),
                    "wheel-volume" => self.organizer_title_point(1),
                    "wheel-path" => point(bounds.center().x, bounds.top() + px(14.)),
                    _ => bounds.origin + point(px(112.), px(14.)),
                };
                let deltas: &[f32] = match gesture {
                    "wheel-step" | "wheel-reduced" => &[-2.],
                    "wheel-repeat" => &[-2., -2., -2.],
                    "wheel-reverse" => &[-2., -2., 2.],
                    "wheel-volume" | "wheel-heading" | "wheel-path" | "wheel-columns" => &[0.],
                    _ => panic!("unknown organizer wheel input"),
                };
                let mut events = vec![PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() })];
                events.extend(deltas.iter().map(|&lines| {
                    let delta = if lines == 0. { ScrollDelta::Pixels(point(px(0.), px(-48.))) }
                        else { ScrollDelta::Lines(point(0., lines)) };
                    PlatformInput::Scroll(ScrollEvent { position, delta, ..Default::default() })
                }));
                return events;
            }
            let blank = point(bounds.left() + px(92.), bounds.bottom() - px(7.));
            let last = self.organizer_title_point(7) + point(px(235.), px(0.));
            let first = self.organizer_title_point(1);
            if matches!(gesture, "sweep" | "sweep-end") {
                let position = first + point(px(160.), -self.archive_scroll(19).offset().y);
                if gesture == "sweep-end" { return vec![up(position)]; }
                let delta = ScrollDelta::Lines(point(0., -12.));
                return vec![down(first), movement(position),
                    PlatformInput::Scroll(ScrollEvent { position, delta, ..Default::default() })];
            }
            return match gesture {
                "item" => vec![down(first), up(first)],
                "double" => vec![PlatformInput::MouseDown(MouseDownEvent {
                    position: first, button: MouseButton::Left, click_count: 2, first_mouse: false, modifiers,
                }), up(first)],
                "blank" => vec![down(blank), up(blank)],
                "hold" => vec![down(blank), movement(last)],
                "release" => vec![up(last)],
                _ => panic!("unknown organizer selection gesture"),
            };
        }
        if let Some(gesture) = op.strip_prefix("organize-gesture-page-") {
            let first = self.archive_cell_center("page-first");
            let next = self.archive_cell_center("page-next");
            let lift = first + point(px(8.), px(0.));
            let outside = point(first.x, self.archive_scroll(21).bounds().top() - px(17.));
            return match gesture {
                "select" => {
                    let bounds = self.edited_name_bounds(cx);
                    let start = point(bounds.left() + px(1.), bounds.center().y);
                    let end = point(bounds.right() - px(1.), bounds.center().y);
                    vec![down(start), movement(bounds.center()), movement(end), up(end)]
                }
                "hold" => vec![down(first), movement(lift), movement(next)],
                "edge" => {
                    let edge = point(first.x, self.archive_scroll(21).bounds().bottom() - px(1.));
                    vec![down(first), movement(lift), movement(edge)]
                }
                "exit" => vec![movement(outside), up(outside)],
                "drop" => vec![up(next)],
                "reverse" => vec![down(next), movement(next + point(px(8.), px(0.))), movement(first), up(first)],
                "outside" => vec![down(first), movement(lift), movement(next), movement(outside), up(outside)],
                _ => panic!("unknown page gesture"),
            };
        }
        if let Some(gesture) = op.strip_prefix("organize-gesture-chapter-") {
            let [from, to, outside] = self.chapter_drag_points();
            return match gesture {
                "select" => vec![down(from), up(from)],
                "hold" => vec![down(from), movement(to)],
                "release" => vec![up(to)],
                "down" => vec![down(from), movement(to), up(to)],
                "outside" => vec![down(from), movement(to), movement(outside), up(outside)],
                _ => panic!("unknown chapter gesture"),
            };
        }
        if matches!(op, "organize-gesture-sheet-note" | "organize-gesture-sheet-inline") {
            let here = self.sheet_note_target(op.ends_with("-inline"), cx);
            return vec![down(here), up(here)];
        }
        if matches!(op, "organize-gesture-sheet-prev" | "organize-gesture-sheet-next") {
            let here = self.sheet_turn_target(op.ends_with("-next"), cx);
            return vec![down(here), up(here)];
        }
        match op {
            "organize-gesture-skipped-end" => {
                let slot = self.work.tab.slot().unwrap();
                let list = self.work.queues[slot].omitted_list.as_ref().unwrap();
                let bounds = list.viewport_bounds();
                let max = f32::from(list.max_offset_for_scrollbar().y);
                let (top, h) = shell::thumb_metrics(list.scroll_px_offset_for_scrollbar().y, f32::from(bounds.size.height), max);
                let x = bounds.right() + px(if slot == 0 { 13. } else { 15. });
                let start = point(x, bounds.top() + px(top + h / 2.));
                let end = point(x, bounds.bottom() - px(1.));
                return vec![down(start), movement(end), up(end)];
            }
            "organize-gesture-hover-file" | "organize-gesture-hover-replace" | "organize-gesture-hover-append"
            | "organize-gesture-hover-image" | "organize-gesture-hover-mixed" | "organize-gesture-add-book" => {
                assert!(self.automated && self.lib.shared.is_none());
                let (top, height) = self.drop_area();
                let y = top + 0.3 * height + if op.ends_with("replace") { -1. } else { 1. };
                let position = point(px(self.width * 0.5), self.titlebar + px(y));
                if !cx.has_active_drag() {
                    let mut paths = ExternalPaths(Default::default());
                    if op.ends_with("image") || op.ends_with("mixed") {
                        paths.0.push(profile::root().join("sample.png"));
                    }
                    if !op.ends_with("image") { paths.0.push(self.lib.path(epub).unwrap()); }
                    events.push(PlatformInput::FileDrop(FileDropEvent::Entered { position, paths }));
                }
                events.push(PlatformInput::FileDrop(FileDropEvent::Pending { position }));
                if op == "organize-gesture-add-book" {
                    assert_eq!(self.work.tab, Tab::Tools);
                    assert_eq!(self.work.tools.current, tools::Tool::Cover);
                    events.push(up(position));
                    events.push(PlatformInput::FileDrop(FileDropEvent::Ended));
                }
            }
            "organize-gesture-hover-exit" => events.push(PlatformInput::FileDrop(FileDropEvent::Exited)),
            "organize-gesture-over-renamer"|"organize-gesture-over-sharing"=>{
                assert!(runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
                let tab=if op.ends_with("sharing"){Tab::Sharing}else{Tab::Renamer};
                let position=self.work.transfer.tab_center(tab);
                let path=profile::root().parent().unwrap().join("books/WorkLog/A.cbz");
                let paths=ExternalPaths([path.clone(),path].into_iter().collect());
                events.push(PlatformInput::FileDrop(FileDropEvent::Entered{position,paths}));
                events.push(PlatformInput::FileDrop(FileDropEvent::Pending{position}));
            }
            "organize-gesture-end-renamer"|"organize-gesture-end-sharing"=>{
                let tab=if op.ends_with("sharing"){Tab::Sharing}else{Tab::Renamer};
                let position=self.work.transfer.tab_center(tab);
                events.push(up(position));
                events.push(PlatformInput::FileDrop(FileDropEvent::Ended));
            }
            "organize-gesture-fold"=>{
                assert!(self.automated && self.lib.shared.is_none() && self.lib.snapshot.is_none());
                let button = self.control_center(keyboard::Area::Sections, ("section-toggle", 0usize));
                let position = point(p(40., 0.).x, button.y);
                events.extend([down(position),up(position)]);
            }
            "organize-gesture-band"=>{
                assert!(self.automated && self.lib.shared.is_none() && self.lib.snapshot.is_none());
                let from=p(3.,43.);
                let to=p(f32::from(area.size.width)-48.,self.grid.step+38.);
                events.extend([down(from),movement(to),up(to)]);
            }
            "organize-gesture-table-shift" | "organize-gesture-table-side" | "organize-gesture-table-trackpad"
            | "organize-gesture-table-home" => {
                let position = area.center();
                let home = op.ends_with("-home");
                let shift = op.ends_with("-shift") || home;
                let delta = if shift { ScrollDelta::Lines(point(0., -2.)) }
                    else if op.ends_with("-side") { ScrollDelta::Lines(point(-2., 0.)) }
                    else { ScrollDelta::Pixels(point(px(32.), px(0.))) };
                events.push(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }));
                events.push(PlatformInput::Scroll(ScrollEvent {
                    position, delta, modifiers: Modifiers { shift, ..Default::default() }, ..Default::default()
                }));
                if home {
                    let logo = self.control_center(keyboard::Area::Header, "brand-home");
                    events.extend([down(logo), up(logo)]);
                }
            }
            "organize-gesture-sweep-wheel" => {
                let position = p(322., self.grid.step * 2.5);
                let delta = ScrollDelta::Lines(point(0., -24.));
                events.push(PlatformInput::Scroll(ScrollEvent { position, delta, ..Default::default() }));
            }
            "organize-gesture-sweep-start" | "organize-gesture-sweep-finish" | "organize-gesture-sweep-selected"
            | "organize-gesture-sweep-add" | "organize-gesture-sweep-shift" | "organize-gesture-sweep-cover"
            | "organize-gesture-sweep-click" | "organize-gesture-sweep-tile" | "organize-gesture-sweep-title"
            | "organize-gesture-sweep-grid" | "organize-gesture-sweep-name" => {
                assert!(self.automated && self.work.folder());
                let step = self.grid.step;
                let first = p(440., step * 0.5);
                let cover = p(142., step * 0.5);
                let last = p(322., step * 2.5);
                let (from, to) = match op {
                    "organize-gesture-sweep-finish" => { events.push(up(last)); return events; }
                    "organize-gesture-sweep-click" => { events.extend([down(cover), up(cover)]); return events; }
                    "organize-gesture-sweep-cover" => (cover, last),
                    "organize-gesture-sweep-name" => (p(900., step * 0.5), last),
                    "organize-gesture-sweep-add" => (p(142., step * 1.5), last),
                    "organize-gesture-sweep-shift" => (last, p(142., step * 1.5)),
                    "organize-gesture-sweep-tile" => (p(170., 95.), p(575., 114.)),
                    "organize-gesture-sweep-title" => (p(170., 39.), p(575., 114.)),
                    "organize-gesture-sweep-grid" => (p(65., 79.), p(362., 148.)),
                    _ => (first, last),
                };
                events.extend([down(from), movement(to)]);
                if matches!(op, "organize-gesture-sweep-add" | "organize-gesture-sweep-shift") { events.push(up(to)); }
            }
            "organize-gesture-area"=>{events.push(down(start));events.push(movement(end));}
            "organize-gesture-add"=>{
                let from=p(28.,f32::from(area.size.height)-100.);
                let to=p(185.,f32::from(area.size.height)-19.);
                events.extend([down(from),movement(to),up(to)]);
            }
            "organize-gesture-release"=>events.push(up(end)),
            "organize-gesture-hold"|"organize-gesture-drop"=>{
                let start=p(56.,63.);
                let target=point(px(self.width*0.5),px(self.height-108.));
                events.extend([down(start),movement(target)]);
                if op=="organize-gesture-drop" {events.push(up(target));}
            }
            _=>panic!("unknown test gesture"),
        }
        events
    }
}
