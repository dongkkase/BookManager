use super::*;

impl Desk {
    pub(crate) fn writer_moving(&self, cx: &App) -> bool {
        if !self.in_studio() { return false; }
        let t = self.studio();
        (t.mode() == header::View::Edit && t.body.read(cx).boundary_moving())
            || t.device.theme_moving()
            || (t.active() && t.left == Some(Panel::Chapters) && !t.focus && t.panels.selection_moving.get())
    }

    pub(in crate::work) fn chapter_drag_points(&self) -> [Point<Pixels>; 3] {
        let scroll = self.writer_panel_scroll(54);
        let rect = scroll.bounds();
        let x = rect.left() + px(39.);
        let first = rect.top() + scroll.offset().y;
        let start = point(x, (first + px(chapter_height() * 0.4)).max(rect.top() + px(6.)));
        let end = point(x, (first + px(chapter_height() * 1.75)).min(rect.bottom() - px(5.)));
        assert!(rect.contains(&start) && rect.contains(&end) && start.y < first + px(chapter_height() - 4.));
        assert!(self.writer_panel_scroll(53).bounds().contains(&start), "first chapter is outside the panel");
        [start, end, point(rect.right() + px(26.), end.y)]
    }

    pub(in crate::work) fn sheet_note_target(&self, inline: bool, cx: &App) -> Point<Pixels> {
        self.studio().body.read(cx).sheet_note_point(inline)
    }

    pub(in crate::work) fn sheet_turn_target(&self, forward: bool, cx: &App) -> Point<Pixels> {
        self.studio().body.read(cx).sheet_turn_point(forward)
    }

    pub(crate) fn writer_tool_point(&self, name: &str, cx: &App) -> Point<Pixels> {
        use shortcuts::Command::*;
        let area = keyboard::Area::Toolbar;
        let panel_point = |index, pos| {
            assert!(self.writer_panel_scroll(index).bounds().contains(&pos), "off-screen editor control: {name}");
            pos
        };
        match name {
            "voice-original-label" | "voice-spoken-label" | "voice-replacement-label" => self.voice_caption_point(name, cx),
            "table-rows-label" | "table-columns-label" => {
                let index = usize::from(name == "table-columns-label");
                let b = self.studio().matrix.fields[index].read(cx).rendered_bounds().unwrap();
                point(b.left() - px(30.), b.center().y)
            }
            "image-alt" | "image-size" | "image-properties" => {
                let index = match name { "image-alt" => 6usize, "image-size" => 7, _ => 9 };
                self.control_center(keyboard::Area::ChapterTools, ("chapter-context", index))
            }
            "image-apply" => self.control_center(keyboard::Area::Options, "write-accept"),
            "image-cancel" => self.control_center(keyboard::Area::Options, "write-dismiss"),
            "find-label" | "replace-label" => {
                let f = &self.studio().find;
                let input = if name == "find-label" { &f.term } else { &f.fill };
                let bounds = input.read(cx).rendered_bounds().unwrap();
                point(bounds.left() - px(28.), bounds.center().y)
            }
            "scope-label" => {
                let center = self.control_center(area, ("chapter-search", 5usize));
                point(center.x - px(68.), center.y)
            }
            "book-title-label" | "book-author-label" | "book-description-label" => {
                let index = match name { "book-title-label" => 0, "book-author-label" => 1, _ => 5 };
                let bounds = self.studio().inspector.fields[index].read(cx).rendered_bounds().unwrap();
                panel_point(55, point(bounds.left() + px(12.), bounds.top() - px(22.)))
            }
            "book-date-label" | "book-cover-label" | "book-font-label" | "book-size-label" => {
                let id = match name {
                    "book-date-label" => "book-published".into(),
                    "book-cover-label" => "book-cover-mode".into(),
                    "book-font-label" => "book-font".into(),
                    _ => ElementId::from(("book-range", 0usize)),
                };
                let at = self.control_center(area, id);
                panel_point(55, point(at.x, at.y - px(32.)))
            }
            "title" => self.studio().paper_title.read(cx).rendered_bounds().unwrap().center(),
            "body" => {
                let body = self.studio().body.read(cx);
                point(body.code_bounds().center().x, body.code_caret().center().y)
            }
            "template-over" | "template" => self.control_center(area, ("writer-new", 0usize)),
            "essay-over" | "essay" => self.control_center(area, ("writer-new", 1usize)),
            "guide-over" | "guide" => self.control_center(area, ("writer-new", 2usize)),
            "continue" | "continue-over" => self.control_center(area, "writer-continue"),
            "recent" | "recent-over" => self.control_center(area, ("writer-recovery", 0usize)),
            "commands-over" => self.control_center(area, ("writer-head", 0usize)),
            "projects-over" => self.control_center(area, ("writer-head", 1usize)),
            "save-over" => self.control_center(area, ("writer-head", 2usize)),
            "save-as-over" => self.control_center(area, ("writer-head", 3usize)),
            "back-over" => self.control_center(area, "write-home"),
            "zoom" => self.control_center(area, "write-zoom"),
            "asset-import" | "asset-import-over" => self.control_center(area, ("writer-import-assets", 0usize)),
            "book-modern" | "book-modern-over" => self.control_center(area, ("book-preset", 1usize)),
            "date" => self.control_center(area, "book-published"),
            "device-preset" | "device-preset-over" => self.control_center(area, "proof-sizes"),
            "device-rotate" | "device-rotate-over" => self.control_center(area, "proof-rotate"),
            "device-dark" | "device-dark-over" => self.control_center(area, ("proof-theme", 1usize)),
            "device-next" | "device-next-over" => self.control_center(area, ("proof-turn", 1usize)),
            "device-previous" => self.control_center(area, ("proof-turn", 0usize)),
            "checks-close" | "checks-close-over" => self.control_center(area, "writer-checks-close"),
            "issue" | "issue-over" | "issue-next" => {
                let list = self.studio().press.issue_scroll();
                let row = if name == "issue-next" { 1.5 } else { 0.5 };
                point(list.bounds().center().x, list.bounds().top() + list.offset().y + px(row * interface::size(34.).max(42.)))
            }
            "device-zoom" => self.control_center(area, "proof-zoom"),
            "device-width" | "device-width-over" => self.studio().device.fields[0].read(cx).rendered_bounds().unwrap().center(),
            "width-up" | "width-up-over" | "width-down" => {
                let rect = self.studio().device.fields[0].read(cx).rendered_bounds().unwrap();
                point(rect.right() + px(7.), rect.center().y + px(if name == "width-down" { 4. } else { -4. }))
            }
            "image-width-up" | "image-width-down" | "image-width-down-over" => {
                let rect = self.studio().illustration.fields[2].read(cx).rendered_bounds().unwrap();
                point(rect.right() + px(7.), rect.center().y + px(if name == "image-width-up" { -4. } else { 4. }))
            }
            "image-grip" | "image-grip-over" => self.studio().body.read(cx).grip_point(),
            "image-caption" | "image-caption-over" => self.studio().illustration.fields[0].read(cx).rendered_bounds().unwrap().center(),
            "preview-mode" | "preview-mode-over" => self.control_center(area, ("writer-mode", 5usize)),
            "inspect" | "inspect-over" => self.control_center(area, ("writer-head", 4usize)),
            "export" | "export-over" => self.control_center(area, ("writer-head", 5usize)),
            "source" | "common" | "local" | "compare" | "common-over" | "compare-over" => {
                let i = match name {
                    "source" => 0usize,
                    "common" | "common-over" => 1,
                    "local" => 2,
                    _ => 3,
                };
                self.control_center(area, ("writer-source", i))
            }
            "find-prev" | "find-prev-over" => self.control_center(area, ("chapter-search", 0usize)),
            "find-next" | "find-next-over" => self.control_center(area, ("chapter-search", 1usize)),
            "find-close" | "find-close-over" => self.control_center(area, ("chapter-search", 2usize)),
            "find-one" | "find-one-over" => self.control_center(area, ("chapter-search", 3usize)),
            "find-all" | "find-all-over" => self.control_center(area, ("chapter-search", 4usize)),
            "find-scope" => self.control_center(area, ("chapter-search", 5usize)),
            "find-case" | "find-case-over" => self.control_center(area, ("chapter-search", 6usize)),
            "find-regex" | "find-regex-over" => self.control_center(area, ("chapter-search", 7usize)),
            "result-open-over" => self.control_center(area, "writer-export-open"),
            "result-close" | "result-close-over" => self.control_center(area, "writer-export-close"),
            "chapter-first-over" => self.chapter_drag_points()[0],
            "add" | "add-over" => panel_point(53, self.control_center(area, "write-add")),
            "import-over" => self.control_center(area, ("write-chapter-action", 0usize)),
            "split-over" => self.control_center(area, ("write-chapter-action", 1usize)),
            "format-link" | "format-link-over" => panel_point(55, self.control_center(area, "write-to-format")),
            "toc" | "toc-over" => panel_point(55, self.control_center(area, "write-toc")),
            "chapter-search" => panel_point(53, self.studio().filter.read(cx).rendered_bounds().unwrap().center()),
            "style-size" | "style-size-over" => panel_point(55, self.control_center(area, ("book-range", 0usize))),
            "style-line" | "style-line-over" => panel_point(55, self.control_center(area, ("book-range", 1usize))),
            "chapters" | "chapters-over" => self.control_center(area, ("writer-panel", 0usize)),
            "outline" | "outline-over" => self.control_center(area, ("writer-panel", 1usize)),
            "properties" | "properties-over" => self.control_center(area, ("writer-panel", 3usize)),
            "defaults" | "defaults-over" => self.control_center(area, ("writer-panel", 4usize)),
            "structure" | "structure-over" => self.control_center(area, ("writer-toggle", 0usize)),
            "inspector" | "inspector-over" => self.control_center(area, ("writer-toggle", 1usize)),
            "assets" | "assets-over" => self.control_center(area, ("writer-mode", 2usize)),
            "book" | "book-over" => self.control_center(area, ("writer-mode", 3usize)),
            "styles" | "styles-over" => self.control_center(area, ("writer-mode", 4usize)),
            "source-mode" | "source-mode-over" => self.control_center(area, ("writer-mode", 1usize)),
            "edit-mode" => self.control_center(area, ("writer-mode", 0usize)),
            "focus" | "focus-over" => self.control_center(area, "write-focus"),
            "family" | "size" | "indent" => self.control_center(area, ("write-picker",
                match name { "family" => 0usize, "size" => 1, _ => 2 })),
            _ => {
                let command = match name {
                    "paragraph" => ParagraphFormat, "style" => TextStyles, "highlight" => Highlight,
                    "bold" | "bold-over" => Bold, "color" => Color, "find" => Search, "help" => Shortcuts,
                    "blank" => RemoveBlankLines, "symbols" => SpecialCharacters, "emoji" => Emoji,
                    "media" | "media-over" => Media, "table" | "table-over" => AddTable,
                    "audio-range" => AttachAudio, "audio" => AddAudio, "footnote" => Footnote,
                    "templates" => Templates, "divider" => HorizontalRule, "link" => Link,
                    "tts" => Tts, "merge-chapters" => MergeChapters, "columns" => Columns,
                    _ => panic!("unknown author command"),
                };
                self.control_center(area, ("write-command", command as usize))
            }
        }
    }

    pub(in crate::work::tools) fn writer_report(&self, w: &Window, cx: &App)->serde_json::Value {
        let t=self.studio();
        let doc=t.session.as_ref();
        let cells=doc.and_then(|s|s.flow.table(&s.current().content,&t.body.read(cx).range()).ok())
            .map(|g|[g.grid.rows,g.grid.columns,g.grid.cells.len(),g.area.top,g.area.left]);
        let mut report=json!({"recent":t.records.len(),"menu":format!("{:?}",self.menu),
            "composing":t.body.read(cx).composing(),"finding":t.find.open,
            "dialog":format!("{:?}",t.dialog),"open":doc.is_some(),"index":doc.map(|s|s.i),
            "chapters":doc.map(|s|s.project().chapters.len()),"assets":doc.map(|s|s.project().assets.len()),
            "dirty":doc.is_some_and(|s|s.work.dirty()),"saved":doc.is_some_and(|s|s.work.saved_hash.is_some()),
            "plain":t.import.file.as_ref().and_then(|i|i.preview.as_ref().ok()).map(|v|v.count()),
            "issues":t.report.as_ref().map(|r|r.issues.len()),"pending":doc.is_some_and(|s|s.work.pending()),"error":!t.error.is_empty(),
            "found":t.find.live().map(|r|r.total),"blanks":t.blank.as_ref().map(|p|p.removed),
            "selected":t.find.live().is_some_and(|r|r.at(&t.body.read(cx).range()).is_some()),
            "zoom":t.body.read(cx).chapter_zoom(),"sample":t.body.read(cx).zoom_sample(),"top":t.body.read(cx).top_position(),
            "edge":[t.body.read(cx).chapter_edge(false),t.body.read(cx).chapter_edge(true)],
            "head":t.body.read(cx).head(),"rev":doc.map(|s|s.project().revision),
            "block":doc.and_then(|s|s.current().content.content.first().map(|n|n.kind.as_str())),
            "hitTest":t.body.read(cx).position_check(),
            "presets":t.presets.probe(cx),
            "book":self.book_report(),
            "picture":self.figure_report(),
            "media":self.media_report(cx),
            "device":t.device.report(),"toolbar":t.toolbar.state,"help":f32::from(self.keys.inner.offset().y),
            "rack":[f32::from(t.toolbar.rack.bounds().size.height),f32::from(-t.toolbar.rack.offset().y),f32::from(t.toolbar.rack.max_offset().y)],
            "strike":doc.is_some_and(|s|s.on(format::Style::Mark("strike"),t.body.read(cx).range().start)),
            "press":self.press_report(w, cx),
            "voice":self.voice_report(w,cx),"sheets":self.sheet_report(cx),
            "cells":cells,
            "css":doc.map(|s|s.project().common_css.len()),"chars":t.body.read(cx).text().len_chars()});
        report["formatHover"] = self.bar_hover.amount(crate::shell::BarButton::Context(self.menu, "writer-format", 1)).into();
        report["status"] = json!(t.status);
        report["chapterDrag"] = json!(matches!(self.drag, Some(Drag::Chapter { active: true, .. })));
        report["displayedCharacters"] = json!(doc.map(|s| t.panels.count(s.current())));
        report["welcomeOffset"] = f32::from(-self.welcome_scroll().offset().y).into();
        report["welcomeLimit"] = f32::from(self.welcome_scroll().max_offset().y).into();
        report["origin"] = json!(t.project_origin.is_focused(w));
        report["sourceFocus"] = json!(t.press.source_focused(w, cx));
        report["comparisonFocus"] = json!(t.press.proof_focus.is_focused(w));
        report["cssFocus"] = json!(t.css.focus_handle(cx).is_focused(w));
        report["chapterCursor"] = json!(t.chapter_focus.is_focused(w).then(|| t.chapter_cursor.get()));
        report["titleFocus"] = json!(t.paper_title.focus_handle(cx).is_focused(w));
        report["bookRanges"] = self.book_ranges();
        report["chapterField"] = json!([&t.paper_title, &t.filter, &t.title, &t.toc, &t.resources.query]
            .iter().position(|f| f.focus_handle(cx).is_focused(w)));
        report["inToc"] = json!(doc.map(|s| s.current().in_toc));
        report["chapterQuery"] = json!(t.filter.read(cx).content.as_ref());
        report["firstChapters"] = json!(doc.map(|s| s.project().chapters.iter().take(4).map(|ch| &ch.title).collect::<Vec<_>>()));
        report["expanded"] = json!(t.expanded_warnings.len());
        report["select"] = json!(t.selects.current());
        report["selectBox"] = json!(t.selects.position(w));
        report["whole"] = json!(t.blank.as_ref().map(|p| p.all));
        if self.menu == Menu::Writer && t.dialog == Dialog::Plain {
            report["plainOptions"] = json!([t.import.file.as_ref().map(|f| f.encoding), t.import.cursor,
                t.input.read(cx).content.as_ref(), t.selects.current(), t.can_import_text(cx)]);
        }
        if self.menu == Menu::Writer && t.dialog == Dialog::Merge {
            report["merge"] = json!([t.merge.first, t.merge.last, t.merge.headings, t.input.read(cx).content.as_ref(),
                t.selects.current(), t.can_merge(cx)]);
        }
        report["resources"]=self.resource_report(cx);
        report["details"] = self.detail_report(cx);
        report["contextTools"] = t.inline.tools.report();
        report["linkForm"] = self.link_report(cx);
        report["tableRange"] = json!(t.matrix.fields.each_ref().map(|f| f.read(cx).content.to_string()));
        let track = self.writer_panel_scroll(54);
        let sidebar = self.writer_panel_scroll(53);
        let inspector = self.writer_panel_scroll(55);
        let left = self.writer_panel_scroll(53);
        report["leftScroll"] = json!([f32::from(-left.offset().y), f32::from(left.max_offset().y)]);
        report["rightScroll"] = json!([f32::from(-inspector.offset().y), f32::from(inspector.max_offset().y)]);
        report["datePart"] = json!(t.inspector.publication.part());
        report["deviceFocus"] = json!(t.device.fields.iter().position(|f| f.focus_handle(cx).is_focused(w)));
        if t.device.open {
            report["deviceFields"] = json!(t.device.fields.each_ref().map(|f| f.read(cx).content.to_string()));
            report["deviceFrame"] = json!(t.device.frame.is_focused(w));
        }
        report["frameFocus"] = json!(t.device.frame.is_focused(w));
        report["pictureFocus"] = json!(t.illustration.fields.iter().position(|f| f.focus_handle(cx).is_focused(w)));
        if self.menu == Menu::Writer && matches!(t.dialog, Dialog::ImageAlt | Dialog::ImageSize) {
            report["imageDraft"] = t.illustration.attributes.report(w, cx);
        }
        report["inspectorFocus"] = json!(t.inspector.fields.iter().position(|f| f.focus_handle(cx).is_focused(w)));
        report["chapterList"] = json!([f32::from(track.bounds().size.height),
            f32::from(track.bounds().size.width), f32::from(sidebar.max_offset().y), chapter_height()]);
        report["searchPanel"] = json!([t.find.active, t.find.whole, t.find.case, t.find.regex, t.find.term.read(cx).content.as_ref()]);
        report["videoFocus"] = json!(t.body.read(cx).focused_video(w));
        report["chapterBoundary"] = json!(t.body.read(cx).focused_boundary(w));
        report["toolAnchor"] = json!(t.body.read(cx).tool_anchor(false).map(|p| [f32::from(p.top()), f32::from(p.bottom())]));
        report["tableFocus"] = json!(t.matrix.fields.iter().position(|f| f.focus_handle(cx).is_focused(w)));
        report["tableSize"] = json!([t.matrix.fields[0].read(cx).content.as_ref(), t.matrix.fields[1].read(cx).content.as_ref()]);
        report["dividers"] = json!(doc.map(|s| s.flow.rows.iter().filter(|r| r.node.kind == "horizontalRule")
            .map(|r| r.node.attr("dividerStyle")).collect::<Vec<_>>()));
        report["ink"] = json!({
            "field": t.typography.field.read(cx).content.as_ref(),
            "picker": self.color_chooser.is_some(),
            "scroll": f32::from(-self.keys.inner.offset().y),
        });
        report["workspace"] = json!({
            "mode": format!("{:?}", t.mode()), "compact": t.compact, "focus": t.focus,
            "left": t.left.map(|p| format!("{p:?}")), "right": t.right.map(|p| format!("{p:?}")),
            "titlesMatch": doc.is_some_and(|s| [&t.title, &t.paper_title].iter()
                .all(|f| f.read(cx).content.as_ref() == s.current().title)),
        });
        report
    }
    pub(in crate::work::tools) fn exercise_writer(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        let file=folder.join("Draft.bmepub");
        match op.trim_start_matches("organize-tool-writer-") {
            next if next.starts_with("detail-") => self.detail_probe(next, folder, w, cx),
            next if next.starts_with("preset-")=>self.preset_probe(next,w,cx),
            "stamped"=>self.writer_target(folder.join("Stamped.bmepub"),true,w,cx),
            next if next.starts_with("book-")=>self.book_probe(next,folder,w,cx),
            next if next.starts_with("pic-")=>self.figure_probe(next,folder,w,cx),
            next if next.starts_with("device-")=>self.device_probe(next,w,cx),
            next if next.starts_with("press-")=>self.exercise_press(next,folder,w,cx),
            next if next.starts_with("sheet-")=>self.exercise_sheet(next,folder,w,cx),
            next if next.starts_with("voice-")=>self.exercise_voice(next,folder,w,cx),
            next if next.starts_with("asset-")=>self.exercise_assets(next,folder,w,cx),
            next if next.starts_with("clip-")=>self.exercise_media(next,folder,w,cx),
            "motion-full" | "motion-reduced" => {
                let mode = if op.ends_with("-reduced") { settings::Motion::Reduced } else { settings::Motion::Full };
                cx.set_global(mode);
                cx.notify();
            }
            "chapter-reveal" => {
                let mut row = self.writer_panel_scroll(54).bounds();
                row.size.height = px(chapter_height() - 4.);
                keyboard::reveal_navigation(&self.writer_panel_scroll(53), row);
                cx.notify();
            }
            "pane-chapters" => self.show_writer_panel(Panel::Chapters, w, cx),
            "pane-assets" => self.show_writer_panel(Panel::Assets, w, cx),
            "pane-elements" => self.show_writer_panel(Panel::Elements, w, cx),
            "pane-properties" => self.show_writer_panel(Panel::Properties, w, cx),
            "pane-book" => self.show_writer_panel(Panel::Book, w, cx),
            "pane-style" => self.show_writer_panel(Panel::Styles, w, cx),
            "mode-source" => self.writer_mode(header::View::Source, w, cx),
            "mode-preview" => self.writer_mode(header::View::Preview, w, cx),
            "mode-edit" => self.writer_mode(header::View::Edit, w, cx),
            "mode-focus" => self.author_command(shortcuts::Command::FocusMode, w, cx),
            "paper-title" => self.studio().paper_title.update(cx, |v, cx| v.set("수평선 너머", w, cx)),
            "long-title" => self.studio().paper_title.update(cx, |v, cx| {
                v.set("수평선 너머에서 발견한 이야기와 기록을 따라 걷는 봄날의 여행 ".repeat(6).trim(), w, cx);
            }),
            "side-title" => self.studio().title.update(cx, |v, cx| v.set("두 번째 장", w, cx)),
            "middle"=>self.studio().body.update(cx,|m,cx|m.scroll_to(0.5,cx)),
            "wheel-down" | "wheel-up" => {
                let position = self.studio().body.read(cx).viewport().center();
                let delta = ScrollDelta::Lines(point(0., if op.ends_with("-down") { -3. } else { 3. }));
                w.on_next_frame(move |w, cx| {
                    w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx);
                    w.dispatch_event(PlatformInput::Scroll(ScrollEvent { position, delta, ..Default::default() }), cx);
                });
                cx.notify();
            }
            "help-strike" => {
                let query = &self.studio().toolbar.query;
                assert!(self.writer_help_open() && query.focus_handle(cx).is_focused(w));
                query.update(cx, |f, cx| f.set(interface::tr("취소선"), w, cx));
            }
            "key-start"=>{
                self.studio().body.focus_handle(cx).focus(w,cx);
                self.studio().body.update(cx,|m,cx|m.show(0.."하늘".len(),false,w,cx));
            }
            "zoom-in"=>self.studio().body.update(cx,|m,cx|m.scroll_test(-200.,true,cx)),
            "zoom-reset"=>self.writer_zoom(100.,w,cx),
            "zoom-wide"=>self.writer_zoom(200.,w,cx),
            "edge-next"=>self.studio().body.update(cx,|m,cx|m.scroll_test(72.,false,cx)),
            "edge-prev"=>self.studio().body.update(cx,|m,cx|m.scroll_test(-72.,false,cx)),
            "edge-start"=>self.studio().body.update(cx,|m,cx|m.enter_chapter(true,w,cx)),
            "edge-end"=>self.studio().body.update(cx,|m,cx|m.enter_chapter(false,w,cx)),
            "long-body"=>self.studio().body.update(cx,|m,cx|m.insert(&"해가 저물자 서쪽 창이 물들었다.\n".repeat(190),w,cx)),
            "shortcut"=>self.select_tab(Tab::Tools,w,cx),
            "compose"=>self.studio().body.update(cx,|m,cx|m.replace_and_mark_text_in_range(None,"ㅎ",None,w,cx)),
            "uncompose"=>self.studio().body.update(cx,|m,cx|m.replace_text_in_range(None,"",w,cx)),
            "zoom-focus" => self.focus_tool_control("write-zoom".into(), w, cx),
            "start-first" => self.focus_tool_control(("writer-new", 0usize).into(), w, cx),
            "start-last" => self.focus_tool_control(("writer-new", 2usize).into(), w, cx),
            "home"=>self.open_tool(Tool::Writer,vec![],w,cx),
            "epub"=>self.open_tool(Tool::Writer,vec![folder.join("Incoming.epub")],w,cx),
            "plain"=>self.open_tool(Tool::Writer,vec![folder.join("Manuscript.txt")],w,cx),
            "plain-dialog" => self.begin_writer_text(None, w, cx),
            "plain-drop" => { assert!(self.drop_writer_text(&[folder.join("Manuscript.txt")], w, cx)); }
            "utf"=>self.writer_text_read(None,1,w,cx),
            "bad"=>{assert!(self.drop_writer_text(&[folder.join("Fourth.epub")],w,cx));}
            "short"=>{assert!(self.drop_writer_text(&[folder.join("First 3.txt")],w,cx));}
            "cursor"=>self.studio_mut().import.cursor=true,
            "sym"=>self.show_symbols(false,w,cx),
            "emoji" => self.show_symbols(true, w, cx),
            "symbol-search" => self.character_query("올린 엄지", w, cx),
            "symbol-clear" => self.character_query("", w, cx),
            "symbol-jamo" => self.character_query("ㅁ+한자", w, cx),
            "find-phrase" => self.studio().find.term.update(cx, |f, cx| f.set("하늘", w, cx)),
            "find-clear" => self.studio().find.term.update(cx, |f, cx| f.set("", w, cx)),
            "find-fill" => self.studio().find.fill.update(cx, |f, cx| f.set("우주", w, cx)),
            "find"=>{
                self.writer_find_open(true,w,cx);
                let f=&mut self.studio_mut().find;
                f.regex=true;
                f.whole=true;
                f.term.update(cx,|v,cx|v.set("오늘도 (작은)",w,cx));
                f.fill.update(cx,|v,cx|v.set("내일도 $1",w,cx));
            }
            "prev"=>self.writer_find_move(false,w,cx),
            "one"=>self.writer_replace(false,w,cx),
            "all"=>self.writer_replace(true,w,cx),
            "sundo"=>self.writer_history(false,true,w,cx),
            "blank-current" => self.inspect_blank(false, w, cx),
            "blanks"=>self.inspect_blank(true,w,cx),
            "dismiss"=>self.close_writer_prompt(w,cx),
            "new"=>self.writer_new("blank",w,cx),
            "open"=>self.active_tool_files(vec![file],true,w,cx),
            "resume"=>self.writer_resume(0,w,cx),
            "type" => {
                let body = &self.studio().body;
                body.focus_handle(cx).focus(w, cx);
                body.update(cx, |m, cx| {
                    m.replace_and_mark_text_in_range(None,"ㅎ",None,w,cx);
                    m.replace_and_mark_text_in_range(None,"하",None,w,cx);
                    m.replace_text_in_range(None,"하",w,cx);
                    m.insert("늘을 걷는 밤\n창을 열면 새벽이 보였다. 바다 건너에서 희미한 불빛이 떠올랐다.\n아침이 왔다.",w,cx);
                });
            }
            "bold"=>{
                self.studio().body.update(cx,|m,cx|m.show(0.."하늘".len(),false,w,cx));
                self.writer_format(format::Style::Mark("bold"),w,cx);
            }
            "heading"=>self.writer_format(format::Style::Heading(2),w,cx),
            "list"=>self.writer_format(format::Style::Paragraph(Block::List(true)),w,cx),
            "large" => {
                let pick = Choice::Size(0);
                let i = (0..self.writer_options(pick)).find(|i| self.writer_label(pick, *i) == "32 px").unwrap();
                self.writer_apply(pick, i, w, cx);
            }
            "colors"=>self.typeface(typography::Page::Text,w,cx),
            #[cfg(target_os = "macos")]
            "panel-pick" | "panel-closed" => {
                use objc2_app_kit::{NSColor, NSColorPanel, NSColorPanelColorDidChangeNotification};
                assert!(self.automated && std::env::var_os("BM_TEST_COLOR_PANEL").is_some());
                let panel = NSColorPanel::sharedColorPanel(objc2::MainThreadMarker::new().unwrap());
                if op.ends_with("closed") {
                    assert!(!panel.isVisible());
                } else {
                    assert!(panel.isVisible());
                    panel.setColor(&NSColor::colorWithSRGBRed_green_blue_alpha(0.2, 0.4, 0.6, 1.));
                    // SAFETY: The AppKit notification and color panel live on this thread.
                    unsafe { objc2_foundation::NSNotificationCenter::defaultCenter()
                        .postNotificationName_object(NSColorPanelColorDidChangeNotification, Some(&panel)); }
                }
            }
            "custom"=>{
                self.studio().typography.field.update(cx,|v,cx|v.set("#126",w,cx));
                self.save_swatch(false,cx);
            }
            "indented"=>self.writer_format(format::Style::Paragraph(Block::First(Some(-1))),w,cx),
            "link-url" => self.studio().inline.address.update(cx, |v, cx| v.set("https://example.org/", w, cx)),
            "link"=>{
                self.studio().body.update(cx,|m,cx|m.show(0.."하늘".len(),false,w,cx));
                self.author_link(w,cx);
                self.link_target_for_test(0, &[0], w, cx);
            }
            "follow"=>self.follow_link(w,cx),
            "note-end" => self.studio().body.update(cx, |m, cx| m.scroll_to(1., cx)),
            "note-top" => self.studio().body.update(cx, |m, cx| m.scroll_to(0., cx)),
            "note-edit" => self.studio().inline.note.update(cx, |v, cx| v.set("다시 쓴 각주입니다.\n두 줄로 표시합니다.", w, cx)),
            "note"=>{
                let at=self.studio().session.as_ref().unwrap().flow.rows[0].end;
                self.studio().body.update(cx,|m,cx|m.show(at..at,false,w,cx));
                self.author_note(w,cx);
                self.studio().inline.note.update(cx,|v,cx|v.set("장 안의 첫 각주입니다.",w,cx));
            }
            "twocol"=>{
                let rows=&self.studio().session.as_ref().unwrap().flow.rows;
                let r=rows[1].start..rows.last().unwrap().end;
                self.studio().body.update(cx,|m,cx|m.show(r,false,w,cx));
                self.editor_columns(2,w,cx);
            }
            "separator"=>{
                let at=self.studio().session.as_ref().unwrap().flow.rows[0].end;
                self.studio().body.update(cx,|m,cx|m.show(at..at,false,w,cx));
                self.writer_prompt(Dialog::Divider,w,cx);
            }
            "select-star" => self.select_divider(8, w, cx),
            "stars" => {
                self.select_divider(8, w, cx);
                self.apply_writer_prompt(w, cx);
            }
            "down"=>self.element_action(crate::writer::elements::Change::Move(true),w,cx),
            "split"=>{
                let at="하늘을 걷는 밤\n".len();
                self.studio().body.update(cx,|m,cx|m.show(at..at,false,w,cx));
                self.writer_chapter(chapters::Change::Split,w,cx);
            }
            "copy-chapter" => self.writer_chapter(chapters::Change::Copy, w, cx),
            "add"=>self.writer_chapter(chapters::Change::Add,w,cx),
            "first"=>self.writer_choose(0,w,cx),
            "last"=>self.writer_choose(self.studio().session.as_ref().unwrap().project().chapters.len()-1,w,cx),
            "merge"=>self.writer_prompt(Dialog::Merge,w,cx),
            "remove-chapter" => self.writer_prompt(Dialog::Delete, w, cx),
            "merge-title" => self.studio().input.update(cx, |f, cx| f.set("여행 기록", w, cx)),
            "merge-empty" => self.studio().input.update(cx, |f, cx| f.set("  ", w, cx)),
            "back"=>self.writer_leave(Exit::Home,w,cx),
            "yes"=>self.apply_writer_prompt(w,cx),
            "css"=>{
                self.source_tab(Some(false), w, cx);
                self.studio().css.update(cx,|m,cx|m.insert("p { line-height: 1.9; }",w,cx));
            }
            "assets"=>self.register_writer_assets(vec![folder.join("sample.png"),folder.join("First 3.txt"),folder.join("sample.png")],None,w,cx),
            "place"=>self.writer_edit(w,cx,|s,_|s.insert_assets(s.flow.text.len_bytes(),&[s.project().assets[0].id.clone()])),
            "table"=>self.writer_table(false,w,cx),
            "cells"=>self.writer_table(true,w,cx),
            "combine"=>{
                for field in &self.studio().matrix.fields[2..4] {field.update(cx,|f,cx|f.set("2",w,cx));}
                self.select_table_cells(w, cx);
                self.author_command(shortcuts::Command::MergeCells, w, cx);
            }
            "divide" => self.author_command(shortcuts::Command::SplitCell, w, cx),
            "tint" => self.writer_edit(w, cx, |s, range| {
                let mut root = s.current().content.clone();
                s.flow.style_cells(&mut root, &range, "backgroundColor", json!("#ff77dd"))?;
                s.edited(root, range)
            }),
            "width"=>self.writer_edit(w,cx,|s,r|s.resize_column(r.start,0,165)),
            "table-end"=>{
                let t=self.studio();
                let s=t.session.as_ref().unwrap();
                let at=s.flow.rows.iter().rev().find(|r|r.path.len()>=4).unwrap().start;
                t.body.update(cx,|m,cx|m.show(at..at,false,w,cx));
                t.body.focus_handle(cx).focus(w,cx);
            }
            "undo"=>self.writer_history(false,false,w,cx),
            "redo"=>self.writer_history(true,false,w,cx),
            "save"=>self.writer_target(file,true,w,cx),
            "copy"=>self.manage_writer(0,true,w,cx),
            "remove"=>self.writer_prompt(Dialog::Remove(0),w,cx),
            "close"=>self.tool_back(w,cx),
            _=>panic!("unknown author command"),
        }
    }
}
