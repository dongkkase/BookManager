use super::*;

impl Desk {
    pub(crate) fn exercise_thumb_drag(bounds: Bounds<Pixels>, x: Pixels, inside: bool, w: &mut Window) {
        let start = point(x, bounds.top() + px(10.));
        let position = point(x, bounds.bottom() + px(if inside { -5. } else { 8. }));
        w.on_next_frame(move |w, cx| {
            w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                position: start, button: MouseButton::Left, click_count: 1, ..Default::default()
            }), cx);
            w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent {
                position, pressed_button: Some(MouseButton::Left), ..Default::default()
            }), cx);
            w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                position, button: MouseButton::Left, click_count: 1, ..Default::default()
            }), cx);
        });
    }

    pub(crate) fn exercise_number_step(op: &str, rect: Bounds<Pixels>, w: &mut Window) {
        let press = op.ends_with("-press");
        let release = op.ends_with("-release");
        let x = if release { rect.left() - px(30.) } else { rect.right() + px(7.) };
        let position = point(x, rect.center().y + px(if press { -4. } else { 4. }));
        w.on_next_frame(move |w, cx| {
            let button = MouseButton::Left;
            w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent {
                position, pressed_button: (!press).then_some(button), ..Default::default()
            }), cx);
            if press {
                w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { position, button, click_count: 1, ..Default::default() }), cx);
            } else if release {
                w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { position, button, click_count: 1, ..Default::default() }), cx);
            }
        });
    }

    pub(crate) fn exercise_control(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) -> Option<Keystroke> {
        assert!(self.automated);
        if self.lib.shared.is_some() || self.lib.snapshot.is_some() {
            assert!(crate::runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap());
            let table = self.menu == Menu::None && self.shelf_tab_stop() && self.browser.shelf_view() == View::Table;
            let shelf = self.menu == Menu::None && self.shelf_tab_stop();
            let shelf_button = shelf && self.keys.active(w).is_some_and(|b| matches!(b.name(),
                "detail" | "detail-handle" | "toggle-side" | "select-all" | "first-item" | "last-item"));
            let jump = shelf && self.jump.focus_handle(cx).is_focused(w);
            let sorting = table && self.keys.active(w).is_some_and(|b| b.name() == "column-sort");
            let list_return = self.keys.shelf_return.as_ref().is_some_and(|p| p.is_focused(w));
            let collection = self.menu == Menu::None && self.browser.route == Route::Collections
                && self.focus.is_focused(w) && self.browser.selection.active.and_then(|i| self.browser.entries.get(i))
                    .is_some_and(|e| matches!(e, Entry::Collection(_)));
            assert!(matches!(op,"1"|"2"|"3"|"home"|"end"|"down"|"up"|"shift-down"|"enter"|"escape"|"menu-back"|"dashboard"|"notes"|"all"|"empty-collections"|"csv-table"|"ctrl-a"|"ctrl-l"|"bar-path-over"|"detail-epub"|"context-epub"|"context-pdf"|"context-folder"|
                "book"|"move-source"|"repeated-dates"|"refresh-folder"|"refresh-search"|"visible-cards"|"watch-cards"|"read-cards"|"f5"|"bar-rescan"|"bar-welcome"|"bar-welcome-over"|"bar-active-servers"|"server-status-enter"|
                "tab"|"shift-tab"|"bar-leave"|"bar-sidebar-home-over"|"bar-sidebar-first-over"|"bar-sidebar-links-over"|
                "tree-root-focus"|"bar-sidebar-heading-over"|"bar-sidebar-root-over"|"bar-sidebar-menu-over"|"bar-sidebar-help-over")
                || self.menu == Menu::None && self.work.folder() && matches!(op,
                    "favorites" | "wishlist" | "recent" | "added" | "updated" | "bar-view-table")
                || self.menu == Menu::None && !self.lib.roots.is_empty() && matches!(op,
                    "bar-sidebar-root" | "bar-root-context" | "bar-sidebar-menu" | "bar-tree-context" | "bar-tree-child-context" | "bar-tree-selected-context")
                || table && matches!(op, "focus-column-sort" | "bar-column-size-over" | "bar-column-grip-over" |
                    "bar-column-handle-over" | "column-drag-hold" | "column-drag-pull" | "column-drag-release" |
                    "column-drag-back" | "column-drag-hold-resize" | "column-drag-grow")
                || sorting && matches!(op, "space" | "shift-space" | "ctrl-home" | "ctrl-end" | "alt-up" | "alt-down" | "pageup" | "pagedown")
                || self.menu == Menu::None && op == "space" && self.keys.groups[Area::Toolbar as usize]
                    .active(w).is_some_and(|b| matches!(b.name(), "tag-auto" | "tag-backup" | "tag-existing"))
                || self.keys.pointer_context && op == "space" && self.keys.groups[Area::ShelfStatus as usize].active(w)
                    .is_some_and(|b| matches!(b.name(), "select-all" | "toggle-side"))
                || self.item_scale_focused(w) && (self.menu == Menu::None || self.keys.pointer_context)
                    && matches!(op, "left" | "right")
                || self.menu == Menu::None && self.cleaning_text()
                    && matches!(op, "bar-txt-quote-over" | "bar-txt-quote-first" | "bar-txt-quote-last" | "ctrl-z" | "ctrl-shift-z")
                || self.menu == Menu::None && self.shelf_tab_stop() && !self.browser.entries.is_empty()
                    && matches!(op, "cover-hover" | "cover-leave" | "cover-reduced")
                || (self.menu == Menu::None || self.keys.pointer_context) && self.shelf_tab_stop() && !self.browser.entries.is_empty()
                    && matches!(op, "cover-context" | "cover-context-next" | "cover-select")
                || self.menu == Menu::None && self.shelf_tab_stop() && self.focus.is_focused(w)
                    && matches!(op, "left" | "right" | "pageup" | "pagedown")
                || self.menu == Menu::None && list_return && matches!(op, "left" | "right")
                || self.keys.pointer_context && self.tree_focus.is_focused(w) && matches!(op, "left" | "right")
                || self.keys.context_queries.is_some() && matches!(self.menu, Menu::Collection(_))
                    && matches!(op, "bar-query-first-over" | "bar-query-first-down" | "bar-query-first-up")
                || matches!(self.keys.sidebar_row_focus(w), Some(shell::BarButton::Library(_))) && matches!(op, "pageup" | "pagedown")
                || self.menu == Menu::None && matches!(self.browser.route, Route::Folder(_))
                    && (matches!(op, "bar-path-favorite" | "bar-path-favorite-over")
                        || op == "space" && self.keys.active(w).is_some_and(|b| b.name() == "fav"))
                || self.browser.route == Route::Favorites && self.work.folder() && (
                    self.menu == Menu::None && self.focus.is_focused(w)
                        && matches!(op, "delete" | "backspace" | "shift-right")
                    || matches!(self.menu, Menu::FolderContext(_, false)) && matches!(op, "bar-context-unpin" | "bar-context-trash"))
                || self.menu == Menu::None && op == "bar-nav-up"
                    && matches!(self.parent_route(self.browser.route), Route::Collections | Route::Collection(_) | Route::Favorites)
                || self.work.tab == work::Tab::Renamer && self.menu == Menu::None
                    && matches!(op, "bar-file-gaps-over" | "bar-file-opt")
                || matches!(self.work.tab, work::Tab::Organizer | work::Tab::Renamer) && self.menu == Menu::None
                    && matches!(op, "bar-org-run-over" | "bar-org-run" | "bar-work-check")
                || self.work.tab == work::Tab::Metadata && self.menu == Menu::None && matches!(op,
                    "bar-meta-original" | "bar-meta-batch" | "bar-meta-check" | "bar-meta-toggle" | "bar-meta-save-one-over"
                    | "bar-meta-search" | "secondary-f" | "s" | "shift-enter"
                    | "bar-meta-save-over" | "bar-meta-save-checked" | "bar-meta-save-one")
                || self.menu == Menu::MetaSearch && matches!(op, "ctrl-f" | "bar-meta-result-settings")
                || self.menu == Menu::MetaFilters && matches!(op, "bar-meta-purge" | "bar-meta-cache-no" | "bar-meta-cache-yes")
                || self.result_open() && matches!(op, "ctrl-f" | "ctrl-c" | "left" | "right" | "pageup" | "pagedown" | "space" | "shift-space")
                || self.menu == Menu::ArchiveConfirm && matches!(op, "tab" | "shift-tab" | "space")
                || self.queue_tool_open() && self.menu == Menu::None && matches!(op, "bar-work-check" | "bar-work-remove" | "bar-work-clear")
                || matches!(self.work.tab.slot(), Some(0..=2)) && self.menu == Menu::None && matches!(op,
                    "bar-work-empty-folder-over" | "bar-work-empty-file-over" | "bar-work-empty-file-down" | "bar-work-empty-away")
                || matches!(self.menu, Menu::ToolChoice(kind) if kind.writer_format())
                    && matches!(op, "bar-format-second-over" | "pageup" | "pagedown")
                || self.menu == Menu::Writer && matches!(op,
                    "bar-tool-voice-add" | "bar-tool-voice-add-over" | "bar-tool-voice-replace" | "bar-tool-voice-replace-over")
                || self.work.tab == work::Tab::Tools && self.menu == Menu::None && matches!(op,
                    "bar-tool-rack-guide-over" | "bar-tool-rack-essay-over" | "bar-tool-rack-template-over"
                    | "bar-tool-rack-template" | "bar-tool-rack-essay" | "bar-tool-rack-guide" | "bar-tool-rack-back-over"
                    | "bar-tool-rack-bold-over" | "bar-tool-rack-bold" | "bar-tool-rack-paragraph" | "bar-tool-rack-style"
                    | "bar-tool-rack-highlight" | "bar-tool-rack-color" | "bar-tool-rack-symbols" | "bar-tool-rack-emoji"
                    | "bar-tool-rack-media" | "bar-tool-rack-media-over" | "bar-tool-rack-table" | "bar-tool-rack-table-over"
                    | "bar-tool-rack-audio-range" | "bar-tool-rack-audio" | "bar-tool-rack-footnote"
                    | "bar-tool-rack-templates" | "bar-tool-rack-divider" | "bar-tool-rack-link"
                    | "bar-tool-rack-tts" | "bar-tool-rack-merge-chapters" | "bar-tool-rack-columns"
                    | "bar-tool-rack-find-prev" | "bar-tool-rack-find-prev-over"
                    | "bar-tool-rack-find-next" | "bar-tool-rack-find-next-over"
                    | "bar-tool-rack-find-close" | "bar-tool-rack-find-close-over"
                    | "bar-tool-rack-find-one" | "bar-tool-rack-find-one-over"
                    | "bar-tool-rack-find-all" | "bar-tool-rack-find-all-over"
                    | "bar-tool-rack-find-scope" | "bar-tool-rack-find-case" | "bar-tool-rack-find-case-over"
                    | "bar-tool-rack-find-regex" | "bar-tool-rack-find-regex-over"
                    | "bar-tool-rack-result-open-over" | "bar-tool-rack-result-close" | "bar-tool-rack-result-close-over"
                    | "bar-tool-rack-chapter-first-over" | "bar-tool-rack-add" | "bar-tool-rack-add-over" | "bar-tool-rack-import-over" | "bar-tool-rack-split-over"
                    | "bar-tool-rack-chapters" | "bar-tool-rack-chapters-over" | "bar-tool-rack-outline" | "bar-tool-rack-outline-over"
                    | "bar-tool-rack-properties" | "bar-tool-rack-properties-over" | "bar-tool-rack-defaults" | "bar-tool-rack-defaults-over"
                    | "bar-tool-rack-structure" | "bar-tool-rack-structure-over" | "bar-tool-rack-inspector" | "bar-tool-rack-inspector-over"
                    | "bar-tool-rack-assets" | "bar-tool-rack-assets-over" | "bar-tool-rack-book" | "bar-tool-rack-book-over"
                    | "bar-tool-rack-styles" | "bar-tool-rack-styles-over" | "bar-tool-rack-source-mode-over"
                    | "bar-tool-rack-source-mode" | "bar-tool-rack-edit-mode" | "bar-tool-rack-source" | "bar-tool-rack-focus"
                    | "bar-tool-rack-common" | "bar-tool-rack-local" | "bar-tool-rack-compare"
                    | "bar-tool-rack-asset-import" | "bar-tool-rack-asset-import-over"
                    | "bar-tool-rack-image-grip" | "bar-tool-rack-image-grip-over"
                    | "bar-tool-rack-image-caption" | "bar-tool-rack-image-caption-over"
                    | "bar-tool-rack-preview-mode" | "bar-tool-rack-preview-mode-over"
                    | "bar-tool-rack-continue" | "bar-tool-rack-continue-over" | "bar-tool-rack-recent" | "bar-tool-rack-recent-over"
                    | "bar-tool-rack-commands-over" | "bar-tool-rack-projects-over" | "bar-tool-rack-focus-over"
                    | "bar-tool-rack-save-over" | "bar-tool-rack-save-as-over"
                    | "bar-tool-rack-inspect" | "bar-tool-rack-inspect-over"
                    | "bar-tool-rack-checks-close" | "bar-tool-rack-checks-close-over"
                    | "bar-tool-rack-issue" | "bar-tool-rack-issue-over" | "bar-tool-rack-issue-next"
                    | "bar-tool-rack-device-next" | "bar-tool-rack-device-next-over" | "bar-tool-rack-device-previous"
                    | "bar-tool-rack-export" | "bar-tool-rack-export-over" | "bar-cbz-save"
                    | "bar-tool-epub-drop-over" | "bar-tool-epub-drop"
                    | "bar-tool-tag-target-over" | "bar-tool-tag-drop-over" | "bar-tool-tag-drop"
                    | "bar-tool-tag-auto" | "bar-tool-tag-auto-over"
                    | "bar-tool-tag-help" | "bar-tool-tag-help-over" | "bar-tool-tag-token" | "bar-tool-tag-token-over"
                    | "bar-tool-tag-next" | "bar-tool-tag-prev" | "bar-tool-tag-clear-over" | "bar-tool-tag-clear"
                    | "bar-tool-name-fold-over" | "bar-tool-name-group-over" | "bar-tool-name-group"
                    | "bar-tool-name-title-over" | "bar-tool-name-drop-over" | "bar-tool-name-drop"
                    | "bar-tool-rack-device-preset" | "bar-tool-rack-device-preset-over"
                    | "bar-tool-rack-device-rotate" | "bar-tool-rack-device-rotate-over"
                    | "bar-tool-rack-device-dark" | "bar-tool-rack-device-dark-over"
                    | "bar-tool-rack-device-zoom" | "bar-tool-rack-device-width" | "bar-tool-rack-device-width-over"
                    | "bar-tool-rack-width-up" | "bar-tool-rack-width-up-over" | "bar-tool-rack-width-down"
                    | "bar-tool-rack-image-width-up" | "bar-tool-rack-image-width-down" | "bar-tool-rack-image-width-down-over"
                    | "bar-tool-rack-book-modern" | "bar-tool-rack-book-modern-over" | "bar-tool-rack-date"
                    | "bar-tool-rack-common-over" | "bar-tool-rack-compare-over")
                || self.browser.route == Route::Dashboard && self.menu == Menu::None
                    && (matches!(op, "focus-rec-settings" | "focus-welcome-action" | "bar-rec-settings" | "focus-weekly-link" | "focus-weekday"
                        | "focus-tracking" | "focus-goal" | "focus-prev-month" | "focus-today" | "bar-calendar-over"
                        | "drag-day-scroll" | "day-wheel" | "day-wheel-top" | "pageup" | "pagedown")
                        || op == "space" && self.keys.active(w).is_some_and(|b| b.name() == "welcome-action")
                        || self.calendar_focus.is_focused(w) && matches!(op, "left" | "right"))
                || self.menu == Menu::None && self.browser.selection.indices.len() > 1 && matches!(op,
                    "bar-batch-metadata-over" | "bar-batch-metadata-down" | "bar-batch-move-over"
                    | "bar-batch-move-down" | "bar-batch-release" | "focus-batch-first")
                || self.menu == Menu::None && self.shelf_tab_stop() && self.focus.is_focused(w)
                    && matches!(op, "shift-up" | "shift-left" | "shift-right" | "left" | "right" | "ctrl-i")
                || shelf && self.browser.entries.len() > 1 && matches!(op, "bar-first-item" | "bar-last-item")
                || shelf && !self.browser.entries.is_empty() && op == "bar-select-all"
                || shelf && self.has_detail_panel() && matches!(op, "bar-toggle-side" | "bar-toggle-side-over"
                    | "bar-detail-edge" | "bar-detail-edge-over" | "bar-detail-toggle" | "bar-detail-toggle-over")
                || jump && op.strip_prefix("jump-text-")
                    .is_some_and(|n| n.parse::<usize>().is_ok_and(|i| (1..=self.browser.entries.len()).contains(&i)))
                || shelf_button && op == "space"
                || self.menu == Menu::None && self.shelf_tab_stop() && self.browser.selection.active.is_some()
                    && matches!(op, "bar-selection-actions" | "bar-selection-actions-over")
                || self.menu == Menu::None && self.right_detail && matches!(op,
                    "focus-side-clear" | "focus-side-actions" | "bar-detail-clear" | "bar-detail-clear-over"
                    | "bar-detail-actions" | "bar-detail-actions-over")
                || self.menu == Menu::None && op == "space" && self.keys.groups[Area::Details as usize].active(w)
                    .is_some_and(|b| matches!(b.name(), "side-clear" | "side-actions"))
                || matches!(self.menu, Menu::DetailActions(_)) && op == "bar-detail-metadata"
                || matches!(self.menu, Menu::FolderContext(..)) && matches!(op, "bar-context-name" | "bar-context-name-over" | "bar-context-move" | "bar-context-trash")
                || shelf && op == "bar-nav-back" && !self.browser.back.is_empty()
                || shelf && op == "bar-nav-forward" && !self.browser.forward.is_empty()
                || self.menu.context_parent() && op == "drag-context-scroll"
                || matches!(self.menu, Menu::Context(_) | Menu::FolderContext(..)) && matches!(op, "bar-context-read" | "bar-context-reset")
                || matches!(self.menu, Menu::Context(_)) && matches!(op,
                    "bar-context-location" | "bar-context-location-over" | "bar-context-name" | "bar-context-name-over"
                    | "bar-context-trash" | "bar-context-trash-over" | "bar-context-move" | "bar-context-undo" | "bar-context-refresh" | "bar-context-series" | "bar-context-rating")
                || self.menu.shelf_popup() && matches!(op,
                    "bar-context-add-over" | "bar-context-tools-over" | "bar-context-child")
                || self.keys.pointer_context && matches!(self.menu, Menu::RootLists(_)
                    | Menu::AddTo(..)) && op == "bar-context-add"
                || self.menu == Menu::Rename && self.files.focused_name_input(w, cx).is_some()
                    && matches!(op, "backspace" | "name-step-press" | "name-step-back" | "name-step-release")
                || self.menu == Menu::Rename && matches!(op, "bar-old-label" | "bar-new-label"
                    | "bar-start-label" | "bar-width-label" | "bar-position-label")
                || self.menu == Menu::MoveFiles && self.move_destination_visible() && op == "bar-destination-label"
                || self.menu == Menu::Genres && (op.starts_with("tag-search-")
                    || matches!(op, "pageup" | "pagedown") && self.focused_tag_list(w).is_some()
                    || matches!(op, "focus-choose-tag" | "focus-tag-sort" | "focus-apply-tags" | "focus-unpick-tag" | "bar-clear-field" | "bar-clear-field-over")
                    || op == "space" && self.keys.options().active(w)
                        .is_some_and(|b| matches!(b.name(), "choose-tag" | "tag-more" | "tag-category" | "tag-mode" | "tag-sort" | "unpick-tag" | "clear-picks" | "apply-tags")))
                || self.menu == Menu::Recommendations && matches!(op,
                    "bar-daily-library-over" | "bar-daily-library-down" | "bar-daily-library-up")
                || self.menu == Menu::Recommendations && op == "space" && self.keys.options().active(w)
                    .is_some_and(|b| matches!(b.name(), "daily-all" | "daily-library" | "daily-genre" | "daily-format" | "daily-reset" | "cancel-daily"))
                || self.browser.route == Route::Notes && self.menu == Menu::None
                    && matches!(op, "note-filter-0" | "note-filter-1" | "note-filter-2" | "note-filter-3"
                        | "focus-compact-notes" | "focus-sort-notes" | "focus-note-month" | "focus-reset-notes"
                        | "focus-note-expand" | "focus-note-trash" | "focus-note-title" | "focus-note-read" | "focus-back-notes" | "pageup" | "pagedown"
                        | "bar-note-sort-over" | "bar-note-style-over" | "bar-note-month-over" | "bar-note-trash-over"
                        | "bar-note-copy-over" | "bar-note-title-over" | "bar-note-back-over" | "bar-leave")
                || self.browser.route == Route::Authors && self.menu == Menu::None && matches!(op, "author-click" | "author-over")
                || matches!(self.browser.route, Route::Authors | Route::Author(_)) && self.menu == Menu::None
                    && matches!(op, "left" | "right" | "pageup" | "pagedown")
                || matches!(self.browser.route, Route::Author(_)) && self.menu == Menu::RecentOptions(recent::Selector::Sort)
                    && matches!(op, "pageup" | "pagedown")
                || matches!(self.browser.route, Route::Author(_)) && self.menu == Menu::None
                    && matches!(op, "bar-writer-list" | "bar-writer-grid" | "bar-writer-edit" | "bar-writer-avatar"
                        | "bar-writer-list-over" | "bar-writer-edit-over" | "bar-writer-avatar-over" | "bar-book-magnifier")
                || self.menu == Menu::NoteFilter(notes::Kind::Book) && op == "bar-book-magnifier"
                || self.browser.route.recent().is_some() && self.menu == Menu::None
                    && matches!(op, "focus-recent-filter" | "bar-period" | "bar-period-over" | "bar-reset-recent-over")
                || self.menu == Menu::RecentOptions(recent::Selector::Period) && op == "bar-three-days-over"
                || collection && matches!(op, "shift-r" | "backspace" | "delete")
                || self.menu == Menu::None && self.work.tab == work::Tab::Organizer
                    && matches!(op, "shift-r" | "bar-org-batch" | "bar-org-open")
                || matches!(self.menu, Menu::Collection(_))
                    && matches!(op, "bar-list-open" | "bar-list-edit-over" | "bar-list-edit" | "bar-list-remove-over" | "bar-list-remove")
                || self.browser.route == Route::Collections && self.menu == Menu::None
                    && matches!(op, "bar-collection-manage" | "bar-collection-manage-over")
                || self.menu.collection_dialog() && matches!(op, "bar-collection-rename-over" | "bar-collection-rename"
                    | "bar-collection-trash-over" | "bar-collection-trash" | "bar-undo-delete" | "bar-undo-edit"
                    | "bar-collection-label" | "bar-collection-field" | "bar-collection-padding")
                || self.menu == Menu::None && self.detail_entry.is_some()
                    && matches!(op, "detail-wheel" | "detail-wheel-top" | "detail-bottom")
                || self.menu == Menu::None && matches!(op, "focus-detail-pic" | "detail-title-drag" | "detail-title-over"
                    | "bar-detail-open-over" | "bar-detail-more-over" | "bar-detail-more" | "bar-detail-rating-over"
                    | "bar-detail-author-over" | "bar-detail-writer-over" | "bar-detail-rating"
                    | "bar-detail-cover-over" | "bar-detail-progress-over" | "bar-detail-reading-over" | "bar-detail-bookmark-over" | "bar-table-reading-over")
                || matches!(self.menu, Menu::OrgDone | Menu::ArchiveDone) && matches!(op, "bar-log-view" | "bar-log-clear")
                || matches!(self.menu, Menu::Rating(_)) && matches!(op,
                    "left" | "right" | "rating-reduced" | "rating-preview-5" | "rating-preview-6" | "rating-preview-10"
                    | "rating-down-5" | "rating-up-5" | "rating-down-10" | "rating-up-10")
                || matches!(self.menu, Menu::TxtSymbols(_)) && matches!(op, "bar-symbol-first-over" | "bar-symbol-first" | "pageup" | "pagedown")
                || self.menu == Menu::TxtSymbols(false) && self.in_studio()
                    && matches!(op, "bar-symbol-quote-over" | "bar-symbol-quote" | "bar-symbol-help")
                || self.menu == Menu::Cover && matches!(op, "bar-preview-next-over" | "bar-preview-next"
                    | "bar-preview-first-prev" | "bar-preview-image" | "bar-preview-backdrop" | "left" | "right"));
            if op=="enter" {
                let id=self.keys.options().active(w).map(|b|&b.id);
                let notes = self.browser.route == Route::Notes && self.menu == Menu::None
                    && self.keys.active(w).is_some_and(|b| matches!(b.name(),
                        "notes-filter" | "compact-notes" | "sort-notes" | "note-month" | "note-all-months" | "reset-notes" | "note-expand"));
                let dashboard = self.browser.route == Route::Dashboard && self.menu == Menu::None
                    && (self.editing_goal && self.goal_inputs.iter().any(|input|input.focus_handle(cx).is_focused(w))
                        || self.keys.active(w).is_some_and(|b| matches!(b.name(),
                            "welcome-action" | "rec-settings" | "weekly-link" | "weekday" | "today" | "prev-month" | "next-month" | "goal" | "tracking")));
                let library_dialog = matches!(self.browser.route, Route::Folder(_)) && matches!((self.menu, id),
                    (Menu::FolderContext(..) | Menu::Context(_), Some(ElementId::NamedInteger(key, 101_004))) |
                    (Menu::AddTo(..), Some(ElementId::NamedInteger(key, 1))) if key == "option");
                let detail = self.menu == Menu::None && self.keys.active(w).is_some_and(|b| matches!(b.name(),
                    "detail-pic" | "detail-more" | "detail-rating" | "side-actions" | "side-clear"));
                let actions = (self.menu == Menu::None || self.keys.pointer_context)
                    && self.keys.active(w).is_some_and(|b| b.name() == "actions");
                let library_menu = self.menu == Menu::None && self.keys.active(w).is_some_and(|b| b.name() == "root-menu");
                let letter = self.keys.pointer_context && self.letter_focus.is_focused(w);
                let cancel = self.menu.collection_dialog() && self.keys.options().active(w)
                    .is_some_and(|b| matches!(b.name(), "cancel-delete-list" | "list-cancel"));
                let query = self.keys.context_queries.is_some() && matches!(self.menu, Menu::Collection(_))
                    && self.keys.groups[Area::ContextQueries as usize].active(w).is_some_and(|b| b.name() == "option");
                let metadata_query = self.menu == Menu::None && self.work.tab == work::Tab::Metadata
                    && (self.keys.active(w).is_some_and(|b| b.name() == "meta-search") || self.metadata_query_focused(w, cx));
                let branch = self.keys.pointer_context && self.context_commands().active(w).is_some_and(Button::branch);
                let folder = self.menu == Menu::None && (self.focus.is_focused(w) || list_return) && self.work.folder()
                    && matches!(self.browser.route, Route::Favorites | Route::Collection(_))
                    && self.browser.selection.active.and_then(|i| self.browser.entries.get(i))
                        .is_some_and(|e| matches!(e, Entry::Folder(_)));
                let star = self.menu == Menu::None && matches!(self.browser.route, Route::Folder(_))
                    && self.keys.active(w).is_some_and(|b| b.name() == "fav");
                let tree = self.menu == Menu::None && self.work.folder() && self.tree_focus.is_focused(w)
                    && matches!(self.tree_cursor, Some(Route::Folder(id)) if !self.lib.folders[id].transient);
                assert!(jump || shelf_button || tree || star || folder || branch || query || metadata_query || library_menu || actions || letter || cancel || collection || notes || dashboard || library_dialog || detail || sorting || matches!((self.menu,id),
                    (Menu::OrgRules,Some(ElementId::NamedInteger(_,2 | 8))) |
                    (Menu::Root(_),Some(ElementId::NamedInteger(_,7..=9))) |
                    (Menu::RootLists(_),Some(ElementId::NamedInteger(_,1))) |
                    (Menu::RootTools(_),Some(ElementId::NamedInteger(_,0..=2))) |
                    (Menu::DetailActions(_),Some(ElementId::NamedInteger(_,1|2|5)))
                ));
            }
        }
        if op == "tree-root-focus" {
            assert_eq!(self.menu, Menu::None);
            let Route::Folder(id) = self.browser.route else { panic!("expected root folder"); };
            assert!(self.lib.roots.contains(&id));
            self.tree_cursor = Some(Route::Folder(id));
            self.tree_focus.focus(w, cx);
            self.focus_visible_folder(w, cx);
            return None;
        }
        if op == "server-status-enter" {
            let status = self.keys.groups[Area::Footer as usize].entries.iter()
                .find(|b| b.name() == "active-servers" && b.present()).expect("server status");
            status.focus.focus(w, cx);
            return Some(Keystroke::parse("enter").unwrap());
        }
        cx.default_global::<crate::style::scroll::Samples>().0.clear();
        self.animated_days = 0;
        if matches!(op, "scroll-full" | "scroll-reduced") {
            cx.set_global(if op == "scroll-full" { settings::Motion::Full } else { settings::Motion::Reduced });
            return None;
        }
        if op == "menu-shortcut" {
            let shortcut = if cfg!(target_os = "macos") { "cmd-k" } else { "ctrl-k" };
            return Some(Keystroke::parse(shortcut).unwrap());
        }
        if let Some(target)=op.strip_prefix("bar-") {
            let position=match target {
                "txt-quote-over" | "txt-quote-first" | "txt-quote-last" => self.cleaner_quote_center(w, cx, target == "txt-quote-last"),
                "tab"|"tab-click"|"tab-reduced"=>self.control_center(Area::Header,("tabs",1usize)),
                "home"=>self.control_center(Area::Header,"brand-home"),
                "rec-settings" => self.control_center(Area::Toolbar, "rec-settings"),
                "daily-library" | "daily-library-over" | "daily-library-down" | "daily-library-up" =>
                    self.control_center(Area::Options, ("daily-library", 0usize)),
                "daily-all" => self.control_center(Area::Options, ("daily-all", 0usize)),
                "weekly-over" => self.control_center(Area::Toolbar, ("weekday", 3usize)),
                "calendar-over" => self.calendar_cells.borrow()[self.day.saturating_sub(2)].center(),
                "commands" => self.control_center(Area::Header, "menu"),
                "menu-dismiss" => point(px(80.), px(140.)),
                "guide-padding" => self.guide_padding_position(cx),
                "guide-clear" => self.guide_clear_position(cx),
                "format-second-over" => self.control_center(Area::Options, ("writer-menu", 1usize)),
                "menu-close" | "menu-close-over" => self.control_center(Area::Options, "command-close"),
                "path-second" | "path-second-move" | "path-fourth" => {
                    let list = &self.navigation.address.scroll;
                    let item = if target == "path-fourth" { 4 } else { 2 };
                    let offset = if target == "path-second-move" { px(6.) } else { px(0.) };
                    list.bounds_for_item(item).unwrap().center() + list.offset() + point(offset, px(0.))
                }
                "menu-first-over" | "menu-fourth-over" | "menu-fourth" => {
                    let list = self.command_scroll();
                    list.bounds_for_item(if target == "menu-first-over" { 0 } else { 3 }).unwrap().center() + list.offset()
                }
                "version" | "version-over" => self.control_center(Area::Footer, "build-version"),
                "release-version" | "release-version-over" => self.control_center(Area::Toolbar, "release-build"),
                "release-second" | "release-second-over" => self.control_center(Area::Toolbar, ("version", 1usize)),
                "support"=>self.control_center(Area::Footer,"status-support"),
                "active-servers" => self.control_center(Area::Footer, "active-servers"),
                "mini-play" | "mini-close" | "mini-restore" => self.control_center(Area::Footer, SharedString::from(target.to_owned())),
                "palette"=>self.control_center(Area::Header,("toolbar",1usize)),
                "group"=>self.control_center(Area::Toolbar,"groups"),
                "note-sort-over" => self.control_center(Area::Toolbar, "sort-notes"),
                "note-back-over" => self.control_center(Area::Toolbar, "back-notes"),
                "note-style-over" => self.control_center(Area::Toolbar, ("notes-filter", 0usize)),
                "note-month-over" => self.control_center(Area::Toolbar, ("note-month", 11usize)),
                "note-trash-over" | "note-copy-over" | "note-title-over" => {
                    let name = target.trim_end_matches("-over");
                    self.keys.groups[Area::Toolbar as usize].entries.iter().find(|b| b.name() == name)
                        .and_then(|b| b.bounds.get()).expect("first note action").center()
                }
                "writer-list" | "writer-list-over" => self.control_center(Area::Toolbar, "author-list"),
                "writer-grid" => self.control_center(Area::Toolbar, "author-grid"),
                "writer-avatar" | "writer-avatar-over" => self.control_center(Area::Toolbar, "author-avatar"),
                "writer-edit" | "writer-edit-over" => self.control_center(Area::Toolbar, "edit-author"),
                "nav-up" => self.control_center(Area::Toolbar, ("nav", 2usize)),
                "nav-back" => self.control_center(Area::Toolbar, ("nav", 0usize)),
                "nav-forward" => self.control_center(Area::Toolbar, ("nav", 1usize)),
                "reset-search-over" | "reset-search-down" => self.control_center(Area::Toolbar, "reset-search"),
                "empty-parent-over" | "empty-parent-down" => self.control_center(Area::Toolbar, "empty-parent"),
                "search-go" | "reset-search" | "empty-parent" | "search-clear" | "search-db" | "search-history" =>
                    self.control_center(Area::Toolbar, SharedString::from(target.to_owned())),
                "query-first-over" | "query-first-down" | "query-first-up" => {
                    let position = self.control_center(Area::ContextQueries, ("option", 0usize));
                    assert!(self.query_button_at(position).is_some());
                    assert!(!self.keys.context_bounds.get().is_some_and(|r| r.contains(&position)));
                    position
                }
                "forget-down" | "forget-up" => self.control_center(Area::Options, ("remove-search", 2usize)),
                "forget-all-down" => self.control_center(Area::Options, "clear-searches"),
                "forget-all-away" => self.control_center(Area::Options, ("option", 0usize)),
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
                "rescan"=>self.control_center(Area::Toolbar,"rescan"),
                "period" | "period-over" => self.control_center(Area::Toolbar, ("recent-filter", 0usize)),
                "three-days-over" => self.control_center(Area::Options, ("option", 3usize)),
                "reset-recent-over" => self.control_center(Area::Toolbar, "clear-list"),
                "sidebar-home" | "sidebar-home-over" => self.control_center(Area::Sidebar, ("shortcut", 0usize)),
                "sidebar-notes" => self.control_center(Area::Sidebar, ("shortcut", 8usize)),
                "sidebar-first-over" => self.control_center(Area::Sidebar, ("shortcut", 1usize)),
                "sidebar-links-over" => self.control_center(Area::Sidebar, ("section-more", 0usize)),
                "link-grip" | "link-grip-over" => self.link_row_point(0.5),
                "link-toggle-over" => self.link_row_point(0.5) + point(px(60.), px(0.)),
                "sidebar-heading-over" => self.control_center(Area::Sidebar, ("section", 0usize)),
                "sidebar-marker" => {
                    let main = self.control_center(Area::Sidebar, ("root", self.lib.roots[0]));
                    point(self.libs_scroll.bounds().left() + px(16.), main.y)
                }
                "tree-context" | "tree-child-context" | "tree-selected-context" => {
                    let scroll = &self.tree_scroll.0.borrow().base_handle;
                    let view = scroll.bounds();
                    let index = match target {
                        "tree-context" => 0.5,
                        "tree-child-context" => 1.5,
                        _ => self.directories.viewport.selected_index().expect("selected folder") as f32 + 0.5,
                    };
                    let y = view.top() + scroll.offset().y + px(crate::shell::tree_row_height() * index);
                    let position = point(view.left() + px(76.), y);
                    assert!(view.contains(&position));
                    position
                }
                "root-context" | "sidebar-root" | "sidebar-root-over" => self.control_center(Area::Sidebar, ("root", self.lib.roots[0])),
                "sidebar-menu" | "sidebar-menu-over" => self.control_center(Area::Sidebar, ("root-menu", self.lib.roots[0])),
                "sidebar-help" | "sidebar-help-over" => self.control_center(Area::Sidebar, "help"),
                "toolbar-shortcuts" => self.control_center(Area::Header, ("toolbar", 3usize)),
                name if name.starts_with("tool-rack-") => self.writer_tool_point(&name["tool-rack-".len()..], cx),
                "tool-epub-drop-over" | "tool-epub-drop" => self.epub_remove_hint(w).expect("focused EPUB remove").1.center(),
                "tool-epub-books-find" | "tool-epub-assets-find" | "tool-epub-edge-label" | "tool-epub-quality-label" =>
                    self.epub_label_point(target, cx),
                "tool-tag-scope-find" | "tool-tag-query-find" => self.tag_search_icon(target == "tool-tag-scope-find", cx),
                "tool-tag-target-over" => self.control_center(Area::Toolbar, ("tag-path", 0usize)),
                "tool-tag-drop" | "tool-tag-drop-over" => self.control_center(Area::Toolbar, ("tag-remove", 0usize)),
                "tool-tag-clear" | "tool-tag-clear-over" => self.control_center(Area::Toolbar, "tag-scope-clear"),
                "tool-tag-help" | "tool-tag-help-over" => {
                    let pos = self.control_center(Area::Toolbar, "tag-scope-help");
                    assert!(self.tool_scroll(35).bounds().contains(&pos));
                    pos
                }
                "tool-tag-auto" | "tool-tag-auto-over" => {
                    let pos = self.control_center(Area::Toolbar, "tag-auto");
                    assert!(self.tool_scroll(34).bounds().contains(&pos));
                    pos
                }
                "tool-tag-token" | "tool-tag-token-over" => {
                    let pos = self.control_center(Area::Toolbar, ("tag-token", 0usize));
                    assert!(self.tool_scroll(34).bounds().contains(&pos));
                    pos
                }
                "tool-tag-next" => self.control_center(Area::Toolbar, ("tag-scope-page", 1usize)),
                "tool-tag-prev" => self.control_center(Area::Toolbar, ("tag-scope-page", 0usize)),
                "tool-name-fold-over" => self.control_center(Area::Toolbar, ("opt-folder", 0usize)),
                "tool-name-group" | "tool-name-group-over" => self.control_center(Area::Toolbar, ("opt-folder-drop", 0usize)),
                "tool-name-title-over" => self.control_center(Area::Toolbar, ("opt-name", 0usize)),
                "tool-name-drop" | "tool-name-drop-over" => self.control_center(Area::Toolbar, ("opt-drop", 0usize)),
                "tool-txt-open-over" => self.control_center(Area::Toolbar, "txt-open"),
                "tool-txt-before" | "tool-txt-after" | "tool-txt-term" | "tool-txt-fill" =>
                    self.cleaner_label_center(target, cx),
                "tool-template-over" => self.control_center(Area::Toolbar, ("writer-new", 1usize)),
                "tool-voice-add" | "tool-voice-add-over" | "tool-voice-replace" | "tool-voice-replace-over" => {
                    let target = if target.starts_with("tool-voice-replace") {
                        self.control_center(Area::Options, ("voice-mode", 2usize))
                    } else {
                        self.control_center(Area::Options, "voice-add")
                    };
                    assert!(self.keys.scroll.bounds().contains(&target));
                    target
                }
                "tool-home" => self.control_center(Area::Toolbar, "welcome-back"),
                "tool-list" => self.control_center(Area::Toolbar, "tool-list"),
                "tool-caption" => {
                    let y = self.control_center(Area::Toolbar, "tool-settings").y;
                    point(self.keys.catalog_scroll.bounds().left() + px(94.), y + px(24.))
                }
                "tool-tab" => self.control_center(Area::Header, ("tabs", 4usize)),
                "tool-org" | "tool-org-over" => self.control_center(Area::Catalog, ("tool-entry", 12usize)),
                "tool-ren" | "tool-ren-over" => self.control_center(Area::Catalog, ("tool-entry", 13usize)),
                "tool-meta" | "tool-meta-over" => self.control_center(Area::Catalog, ("tool-entry", 24usize)),
                "tool-txt" | "tool-txt-over" => self.control_center(Area::Catalog, ("tool-entry", 0usize)),
                "tool-writer" => self.control_center(Area::Catalog, ("tool-entry", 1usize)),
                "tool-names" => self.control_center(Area::Catalog, ("tool-entry", 2usize)),
                "tool-cover" => self.control_center(Area::Catalog, ("tool-entry", 14usize)),
                "tool-cover-scope" | "tool-cover-label" => {
                    let id = ElementId::from(("tool-choice", 6usize));
                    let bounds = self.keys.groups[Area::Toolbar as usize].entries.iter().find(|b| b.id == id)
                        .and_then(|b| b.bounds.get()).expect("visible cover scope");
                    if target == "tool-cover-label" { point(bounds.left() - px(20.), bounds.center().y) }
                    else { bounds.center() }
                }
                "tool-epub" => self.control_center(Area::Catalog, ("tool-entry", 15usize)),
                "tool-remove" => self.control_center(Area::Catalog, ("tool-entry", 25usize)),
                "tool-add" => self.control_center(Area::Catalog, ("tool-entry", 26usize)),
                "detail-writer" | "detail-writer-over" => self.control_center(Area::Details,("detail-writer",0usize)),
                "detail-author" | "detail-author-over" => self.control_center(Area::Details,("detail-byline",0usize)),
                "detail-second"=>self.control_center(Area::Details,("detail-byline",1usize)),
                "detail-cover-over" => self.control_center(Area::Details, "detail-pic"),
                "detail-progress-over" | "detail-reading-over" | "detail-bookmark-over" => {
                    let bounds = self.keys.groups[Area::Details as usize].entries.iter().find(|b| b.name() == "detail-pic")
                        .and_then(|b| b.bounds.get()).expect("detail picture");
                    match target {
                        "detail-progress-over" => point(bounds.center().x, bounds.bottom() - px(2.)),
                        "detail-reading-over" => point(bounds.right() - px(40.), bounds.top() + px(16.)),
                        _ => point(bounds.right() - px(16.), bounds.top() + px(16.)),
                    }
                }
                "table-reading-over" => {
                    let bounds = self.table.column_bounds(0).expect("reading column");
                    point(bounds.center().x, bounds.bottom() + px(self.grid.step / 2.))
                }
                "detail-open-over"=>self.control_center(Area::Details,"detail-open"),
                "detail-more"|"detail-more-over"=>self.control_center(Area::Details,"detail-more"),
                "detail-rating" | "detail-rating-over" => self.control_center(Area::Details,"detail-rating"),
                "detail-clear" | "detail-clear-over" => self.control_center(Area::Details, "side-clear"),
                "detail-actions" | "detail-actions-over" => self.control_center(Area::Details, "side-actions"),
                "preview-next-over" | "preview-next" => self.control_center(Area::Options, ("preview-control", 2usize)),
                "preview-first-prev" => {
                    // The disabled button has no focus target. Mirror the enabled one.
                    let next = self.control_center(Area::Options, ("preview-control", 2usize));
                    point(px(self.width) - next.x, next.y)
                }
                "preview-image" => point(px(self.width * 0.5), self.titlebar + px(self.height * 0.5)),
                "preview-backdrop" => point(px(18.), self.titlebar + px(self.height * 0.25)),
                "selection-actions" | "selection-actions-over" => self.control_center(Area::Toolbar, "actions"),
                "list-open" => self.control_center(Area::Options, ("option", 0usize)),
                "list-edit-over" | "list-edit" => self.control_center(Area::Options, ("option", 1usize)),
                "list-remove-over" | "list-remove" => self.control_center(Area::Options, ("option", 2usize)),
                "collection-manage-over" | "collection-manage" => self.control_center(Area::Toolbar, "new-list"),
                "collection-rename-over" | "collection-rename" => self.control_center(Area::Options, ("rename-list", 1usize)),
                "collection-trash-over" | "collection-trash" => self.control_center(Area::Options, ("delete-list", 0usize)),
                "undo-delete" => self.control_center(Area::Options, "cancel-delete-list"),
                "undo-edit" => self.control_center(Area::Options, "list-cancel"),
                "old-label" => self.files.name_label_point(0, cx),
                "new-label" => self.files.name_label_point(1, cx),
                "start-label" => self.files.name_label_point(2, cx),
                "width-label" => self.files.name_label_point(4, cx),
                "position-label" => {
                    let bounds = self.keys.option_target("name-position").unwrap().1;
                    point(bounds.left() - px(14.), bounds.center().y)
                }
                "destination-label" => {
                    let bounds = self.keys.option_target("move-destination").unwrap().1;
                    point(bounds.left() + px(25.), bounds.top() - px(16.))
                }
                "collection-label" | "collection-field" | "collection-padding" => {
                    let bounds = self.editor.read(cx).rendered_bounds().unwrap();
                    if target == "collection-label" {
                        point(bounds.left() + px(6.), bounds.top() - px(20.))
                    } else if target == "collection-padding" {
                        point(bounds.left() - px(6.), bounds.center().y)
                    } else { bounds.center() }
                }
                "batch-cover"=>self.control_center(Area::Details,("batch",4usize)),
                "batch-rename"=>self.control_center(Area::Details,("batch",5usize)),
                "batch-metadata" | "batch-metadata-over" | "batch-metadata-down" =>
                    self.control_center(Area::Details, ("batch", 3usize)),
                "batch-move" | "batch-move-over" | "batch-move-down" =>
                    self.control_center(Area::Details, ("batch", 0usize)),
                "welcome-over" | "welcome" => self.control_center(Area::Toolbar, "welcome-action"),
                "meta-task" | "meta-task-over" => self.metadata_row_center(1),
                "meta-second" | "meta-second-over" => self.metadata_row_center(2),
                "meta-dir" | "meta-dir-over" => self.metadata_row_center(0),
                "meta-check" | "meta-check-over" => self.metadata_checkbox_center(1),
                "meta-title" => self.control_center(Area::Toolbar, ("meta-edit", 0usize)),
                "meta-count" => self.control_center(Area::Toolbar, ("meta-edit", 6usize)),
                "meta-count-plus" | "meta-count-plus-over" => self.control_center(Area::Toolbar, ("meta-number", 13usize)),
                "meta-count-copy" | "meta-count-copy-over" => self.control_center(Area::Toolbar, ("meta-copy", 7usize)),
                "meta-title-first" => {
                    let hit = self.keys.groups[Area::Toolbar as usize].entries.iter()
                        .find(|b|b.id == ElementId::from(("meta-edit", 0usize))).and_then(|b|b.bounds.get()).unwrap();
                    point(hit.left() + px(13.), hit.bottom() - px(3.))
                }
                "meta-rights-field" => self.control_center(Area::Toolbar, ("meta-edit", 800usize)),
                "meta-summary" => self.control_center(Area::Toolbar, ("meta-edit", 4usize)),
                "meta-prev" => self.control_center(Area::Toolbar, ("meta-prev", 0usize)),
                "meta-next" | "meta-next-over" => self.control_center(Area::Toolbar, ("meta-prev", 1usize)),
                "meta-first" => self.control_center(Area::Toolbar, ("meta-tab", 0usize)),
                "meta-tag-tab" | "meta-tag-reduced" => self.control_center(Area::Toolbar, ("meta-tab", 1usize)),
                "meta-publish" => self.control_center(Area::Toolbar, ("meta-tab", 2usize)),
                "meta-document" => self.control_center(Area::Toolbar, ("meta-tab", 3usize)),
                "meta-rights" => self.control_center(Area::Toolbar, ("meta-tab", 4usize)),
                "meta-tag" => self.control_center(Area::Toolbar, ("meta-choice", 10000usize)),
                "meta-chip-last" | "meta-chip-last-over" => self.keys.groups[Area::Toolbar as usize].entries.iter()
                    .filter(|b|b.name()=="meta-chip").nth(102).and_then(|b|b.bounds.get()).unwrap().center(),
                "meta-art-select" | "meta-art-select-over" => self.control_center(Area::Toolbar, "meta-art-select"),
                "meta-art-save" => self.control_center(Area::Toolbar, "meta-art-save"),
                "meta-art-embedded" => self.control_center(Area::Toolbar, "meta-art-embedded"),
                "meta-art-cancel" => self.control_center(Area::Toolbar, "meta-art-cancel"),
                "meta-art-remove" => self.control_center(Area::Toolbar, "meta-art-remove"),
                "meta-images" => self.control_center(Area::Toolbar, "meta-art-images"),
                "meta-publisher" => self.control_center(Area::Toolbar, ("meta-pick", 400usize)),
                "meta-comic-publisher" => self.control_center(Area::Toolbar, ("meta-edit", 400usize)),
                "meta-language" => {
                    let center = self.control_center(Area::Toolbar, ("meta-pick", 410usize));
                    assert!(self.metadata_scroll().bounds().contains(&center));
                    center
                }
                "meta-trapped" => self.control_center(Area::Toolbar, ("meta-pick", 604usize)),
                "meta-settings" | "meta-settings-over" => self.control_center(Area::Toolbar, "meta-settings"),
                "meta-search" | "meta-search-over" => self.control_center(Area::Toolbar, "meta-search"),
                "meta-latest" => self.control_center(Area::Toolbar, ("meta-action", 1usize)),
                "meta-original" | "meta-original-over" => self.control_center(Area::Toolbar, ("meta-action", 2usize)),
                "meta-batch" | "meta-batch-over" => self.control_center(Area::Toolbar, ("meta-action", 4usize)),
                "meta-save-over" | "meta-save-checked" => self.control_center(Area::Toolbar, ("meta-save", 1usize)),
                "meta-save-one-over" | "meta-save-one" => self.control_center(Area::Toolbar, ("meta-save", 0usize)),
                "meta-section-over" => self.control_center(Area::Toolbar, ("meta-tab", 1usize)),
                "meta-reset" => self.control_center(Area::Toolbar, ("meta-action", 0usize)),
                "meta-result-cover-over" => self.control_center(Area::Options, "preview-api-image"),
                "meta-exact" => self.control_center(Area::Toolbar, "meta-exact"),
                "meta-result-exact" => self.control_center(Area::Options, "meta-result-exact"),
                "meta-query-over" => self.control_center(Area::Options, "meta-query"),
                "meta-identify-over" => self.control_center(Area::Options, "identify-local"),
                "meta-translate-over" => self.control_center(Area::Options, "translate-selection"),
                "meta-apply-over" => self.control_center(Area::Options, "query-apply"),
                "meta-tag-over" => self.control_center(Area::Options, ("api-tag", 0usize)),
                "meta-candidate" | "meta-candidate-over" => self.control_center(Area::Options, ("cover-candidate", 1usize)),
                "clear-field" | "clear-field-over" | "book-magnifier" => {
                    let (field, size) = match self.menu {
                        Menu::Genres => (&self.tag_text, 12.),
                        Menu::Recommendations => (self.daily.genre_field(), 13.),
                        Menu::NoteFilter(_) => (self.notebook.book_field(), 13.),
                        Menu::None if matches!(self.browser.route, Route::Author(_)) => (&self.author_book_search, 12.),
                        _ => panic!("expected a search input"),
                    };
                    let bounds = field.read(cx).rendered_bounds().unwrap();
                    let x = if target == "book-magnifier" {
                        bounds.left() - px(if self.menu == Menu::None { 14. } else { 26. })
                    } else { bounds.right() + px((interface::size(size) + 3.) / 2.) };
                    point(x, bounds.center().y)
                }
                "tag-value-over" => self.control_center(Area::Options, ("choose-tag", 0usize)),
                "tag-name-over" => self.control_center(Area::Options, ("tag-sort", 1usize)),
                "cbz-save" => self.control_center(Area::Toolbar, "tag-apply"),
                "tag-apply-over" => self.control_center(Area::Options, "apply-tags"),
                "log-view" | "log-clear" => self.log_button_point(target == "log-clear", cx),
                "meta-result-cover" => self.control_center(Area::Options, "preview-api-image"),
                "meta-result-settings" => self.control_center(Area::Options, "meta-preferences"),
                "meta-result-source" => self.control_center(Area::Options, "api-source"),
                "meta-result-query" => self.control_center(Area::Options, "meta-query"),
                "meta-source-label" | "meta-result-label" | "meta-type-label" => {
                    let (_, field) = match target {
                        "meta-source-label" => self.keys.toolbar_field("meta-sources"),
                        "meta-result-label" => self.keys.option_target("api-source"),
                        _ => self.keys.option_target("meta-filter-type"),
                    }.expect("metadata select");
                    point(field.left() - px(24.), field.center().y)
                }
                "meta-source" => self.control_center(Area::Toolbar, "meta-sources"),
                "work-check" => self.control_center(Area::Toolbar, ("work-btn", 0usize)),
                "work-remove" => self.control_center(Area::Toolbar, ("work-btn", 1usize)),
                "work-clear" | "work-clear-over" | "work-clear-down" | "work-clear-up" =>
                    self.control_center(Area::Toolbar, ("work-btn", 2usize)),
                "work-empty-folder-over" => self.control_center(Area::Toolbar, "work-empty-folder"),
                "work-empty-file-over" | "work-empty-file-down" => self.control_center(Area::Toolbar, "work-empty-file"),
                "work-clear-away" | "work-empty-away" => point(px(3.), px(54.)),
                "org-fold" => self.control_center(Area::Toolbar, ("org-action", 0usize)),
                "org-folders" | "org-folders-over" => self.control_center(Area::Toolbar, ("org-action", 1usize)),
                "org-names" | "org-names-over" => self.control_center(Area::Toolbar, ("org-action", 2usize)),
                "org-path" => self.control_center(Area::Toolbar, ("org-dir", 0usize)),
                "org-open" => self.control_center(Area::Toolbar, ("org-open", 0usize)),
                "org-copy-folder" => self.control_center(Area::Toolbar, ("org-dir-op", 0usize)),
                "org-search-folder" => self.control_center(Area::Toolbar, ("org-dir-op", 1usize)),
                "org-path-padding" => self.control_center(Area::Toolbar, ("org-dir", 0usize)) - point(px(0.), px(12.)),
                "page-name-padding" => self.archive_cell_center("page-name") - point(px(0.), px(12.)),
                "org-title-over" => self.organizer_title_point(0),
                "org-volume-over" => self.organizer_title_point(1),
                "org-folder" | "org-folder-over" => self.control_center(Area::Toolbar, ("org-folder", 0usize)),
                "org-batch-second" => self.control_center(Area::Toolbar, ("org-batch", 1usize)),
                "org-batch" | "org-batch-over" => self.control_center(Area::Toolbar, ("org-batch", 0usize)),
                "page-name" | "page-delete" | "page-next" | "file-next" | "file-opt" | "file-mark" | "file-remove-over" | "file-gaps-over" => self.archive_cell_center(target),
                "file-menu" | "file-other" => self.archive_cell_center(target),
                "tool-archive-name-label" => {
                    let input = self.edited_name_bounds(cx);
                    point(input.center().x, input.top() - px(20.))
                }
                "tool-pattern-label" => {
                    let button = self.keys.groups[Area::Toolbar as usize].entries.iter()
                        .find(|b| b.name() == "rename-pattern").unwrap().bounds.get().unwrap();
                    point(button.left() - px(24.), button.center().y)
                }
                "tool-start-label" => self.control_center(Area::Toolbar, "archive-start") - point(px(80.), px(0.)),
                "file-rename" | "file-reload" => self.control_center(Area::Options, ("option", if target == "file-rename" { 1usize } else { 2 })),
                "org-run" | "org-run-over" => self.control_center(Area::Toolbar, "archive-run"),
                "org-conflicts" | "archive-skipped" | "archive-info" | "rename-pattern" | "rename-keep" | "archive-start" | "archive-all" | "archive-custom" =>
                    self.control_center(Area::Toolbar, SharedString::from(target.to_owned())),
                "meta-kind" => self.control_center(Area::Options, "meta-filter-type"),
                "meta-purge" | "meta-purge-over" => self.control_center(Area::Options, "meta-purge"),
                "meta-cache-yes" | "meta-cache-no" => self.control_center(Area::Options, SharedString::from(target.to_owned())),
                "meta-last-term" | "meta-last-term-over" => self.control_center(Area::Options, ("meta-unset-term", 41usize*3)),
                "meta-fold" => self.control_center(Area::Toolbar, "meta-fold-all"),
                "meta-summary-cover" | "meta-summary-cover-over" => self.control_center(Area::Toolbar, "meta-summary-cover"),
                "meta-toggle" => self.control_center(Area::Toolbar, "meta-select-all"),
                "meta-copy-over" => self.control_center(Area::Toolbar, ("meta-copy", 0usize)),
                "meta-auto-title" => self.control_center(Area::Toolbar, ("meta-auto", 1usize)),
                "path-favorite" | "path-favorite-over" => self.control_center(Area::Toolbar, "fav"),
                "context-location" | "context-location-over" => self.control_center(Area::Options, ("option", 1usize)),
                "context-name" | "context-name-over" => self.control_center(Area::Options, ("option", 101_001usize)),
                "detail-metadata" => self.control_center(Area::Options, ("option", 4usize)),
                "context-read" => self.control_center(Area::Options, ("option", 10usize)),
                "context-reset" => self.control_center(Area::Options, ("option", 11usize)),
                "context-rating" => self.control_center(Area::Options, ("option", 14usize)),
                "context-undo" => self.control_center(Area::Options, ("option", 101_002usize)),
                "context-refresh" => self.control_center(Area::Options, ("option", 101_006usize)),
                "context-series" => self.control_center(Area::Options, ("option", 101_005usize)),
                "context-move" => self.control_center(Area::Options, ("option", 101_004usize)),
                "context-trash" | "context-trash-over" => self.control_center(Area::Options, ("option", 101_003usize)),
                "context-unpin" => self.control_center(Area::Options, ("option", 1usize)),
                "context-add-over" | "context-add" | "context-tools-over" => {
                    let area = if self.menu.flyout() { Area::Parent } else { Area::Options };
                    let index = if target != "context-tools-over" { 8usize }
                        else if matches!(self.menu, Menu::Root(_) | Menu::RootLists(_) | Menu::RootTools(_)) { 9 }
                        else { 100_003 };
                    self.control_center(area, ("option", index))
                }
                "letter-first" | "letter-first-over" => {
                    let bounds = self.letters.bounds();
                    point(bounds.center().x, bounds.top() + px(10.))
                }
                "item-scale" | "item-scale-over" => self.control_center(Area::ShelfStatus, "item-scale"),
                "toggle-side-over" => self.control_center(Area::ShelfStatus, "toggle-side"),
                "detail-toggle" | "detail-toggle-over" => self.control_center(Area::Toolbar, "detail"),
                "toggle-side" | "select-all" | "first-item" | "last-item" =>
                    self.control_center(Area::ShelfStatus, SharedString::from(target.to_owned())),
                "path" | "path-over" => self.control_center(Area::Toolbar, "choose-path"),
                "view-table" => self.control_center(Area::Toolbar, ("view", 0usize)),
                "column-grip-over" | "column-handle-over" => {
                    let bounds = self.table.column_bounds(3).unwrap();
                    point(if target == "column-grip-over" { bounds.left() + px(9.) } else { bounds.right() }, bounds.center().y)
                }
                "column-size-over" => self.control_center(Area::Toolbar, ("column-sort", 5usize)),
                "section-first" | "section-first-over" => {
                    let mut position = self.control_center(Area::Sections, ("section-toggle", 0usize));
                    // A table heading spans the entire horizontally scrollable table.
                    position.x = position.x.min(px(self.left() + 67.));
                    position
                }
                "detail-edge" | "detail-edge-over" => self.control_center(Area::Details, "detail-handle"),
                "context-child" => self.keys.options().entries[0].bounds.get().unwrap().center(),
                "symbol-quote-over" | "symbol-quote" => self.control_center(Area::Options, ("character-quote", 4usize)),
                "symbol-help" => self.control_center(Area::Options, "chapter-quote-help"),
                "symbol-first-over" | "symbol-first" => {
                    let grid = self.cleaner_scroll(29);
                    assert_eq!(grid.offset().y, px(0.));
                    grid.bounds().origin + point(px(20.), px(20.))
                }
                "leave" | "batch-release" | "empty-release" => point(px(4.), px(4.)),
                _=>panic!("unknown workspace target"),
            };
            let click=(target.starts_with("sidebar-") || target == "toolbar-shortcuts" || target.starts_with("tool-") || target.starts_with("meta-") || target.starts_with("org-") || matches!(target,"symbol-first"|"symbol-quote"|"symbol-help"|"txt-quote-first"|"txt-quote-last"|"work-check"|"work-remove"|"work-clear"|"archive-skipped"|"archive-info"|"rename-pattern"|"rename-keep"|"archive-start"|"archive-all"|"archive-custom"|"page-name"|"page-name-padding"|"page-delete"|"page-next"|"file-rename"|"file-reload"|"file-other"|"file-next"|"file-opt"|"file-mark")) && !target.ends_with("-over") || matches!(target,"log-view"|"log-clear"|"tab-click"|"home"|"active-servers"|"version"|"release-version"|"release-second"|"commands"|"menu-dismiss"|"guide-padding"|"guide-clear"|"menu-close"|"menu-fourth"|"welcome"|"panel"|"rescan"|"lang"|"filters"|"group"|"sort"|"scope"|"target"|"more"|"layouts"|"initial"|"toggle-format"|"filter-reset"|"filter-results"
                |"path-favorite"|"context-location"|"context-name"|"context-read"|"context-reset"|"context-undo"|"context-refresh"|"context-rating"|"context-series"|"context-move"|"detail-metadata"|"context-trash"|"context-unpin"|"view-table"|"cbz-save"|"letter-first"|"toggle-side"|"select-all"|"first-item"|"last-item"|"item-scale"|"context-add"|"path"|"section-first"|"detail-toggle"|"detail-edge"|"detail-writer"|"detail-author"|"detail-second"|"detail-more"|"detail-rating"|"detail-clear"|"detail-actions"
                |"selection-actions"|"list-open"|"list-edit"|"list-remove"|"collection-manage"|"collection-rename"|"collection-trash"|"undo-delete"|"undo-edit"|"collection-label"|"collection-field"|"collection-padding"|"batch-cover"|"batch-rename"|"batch-metadata"|"batch-move"
                |"clear-field"|"book-magnifier"|"writer-list"|"writer-grid"|"writer-avatar"|"writer-edit"|"rec-settings"|"daily-library"|"daily-all"
                | "preview-image" | "preview-first-prev" | "preview-next" | "preview-backdrop"
                | "old-label" | "new-label" | "start-label" | "width-label" | "position-label" | "destination-label"
                |"link-grip"|"period"|"nav-up"|"nav-back"|"nav-forward"|"search-go"|"reset-search"|"empty-parent"|"search-clear"|"search-db"|"search-history");
            let shelf_navigation = self.shelf_tab_stop() && matches!(target, "first-item" | "last-item"
                | "select-all" | "toggle-side" | "detail-edge" | "detail-toggle" | "letter-first" | "leave");
            let footer = matches!(self.work.tab, work::Tab::Organizer | work::Tab::Renamer | work::Tab::Metadata)
                && (target.starts_with("org-run") || target.starts_with("meta-save") || target == "leave");
            if !footer && !shelf_navigation && (!self.in_studio() || !(target.starts_with("tool-rack-") || target == "leave")) {
                cx.set_global(if matches!(target,"tab-reduced" | "meta-tag-reduced") {settings::Motion::Reduced}else{settings::Motion::Full});
            }
            let right = matches!(target, "file-menu" | "root-context" | "tree-context" | "tree-child-context" | "tree-selected-context");
            let press = matches!(target, "query-first-down" | "forget-down" | "forget-all-down" | "daily-library-down" | "batch-metadata-down" | "batch-move-down"
                | "reset-search-down" | "empty-parent-down" | "work-clear-down" | "work-empty-file-down");
            let release = matches!(target, "query-first-up" | "forget-up" | "forget-all-away" | "daily-library-up" | "batch-release" | "empty-release" | "work-clear-up" | "work-clear-away" | "work-empty-away");
            w.on_next_frame(move|w,cx|{
                w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent{position,..Default::default()}),cx);
                let button = if right { MouseButton::Right } else { MouseButton::Left };
                if right || press {
                    w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                        position, button, click_count: 1, ..Default::default()
                    }),cx);
                }
                if right || release {
                    w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                        position, button, click_count: 1, ..Default::default()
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
        if matches!(op, "cover-hover" | "cover-reduced" | "cover-leave" | "cover-context" | "cover-context-next" | "cover-select") {
            assert!(!self.browser.entries.is_empty());
            let bounds = self.grid_scroll.0.borrow().base_handle.bounds();
            let view = self.browser.shelf_view();
            let x = f32::from(bounds.left()) + match view {
                View::Table => 142.,
                View::Tile => 27. + self.grid.cover / 2.,
                View::Grid => 18. + self.grid.cover / 2.,
            };
            let button = match op {
                "cover-select" => Some(MouseButton::Left),
                "cover-context" | "cover-context-next" => Some(MouseButton::Right),
                _ => None,
            };
            let x = if op == "cover-context-next" {
                let (width, gap, _) = self.grid.cell_metrics(view);
                assert!(self.grid.cols > 1);
                x + width + gap
            } else { x };
            let rows = self.shelf_rows();
            let offset = rows.offset(&self.grid_scroll.0.borrow().base_handle) as f32;
            let first = rows.top(0) as f32 - offset;
            let visible = if button.is_some() && first < -50. { first.rem_euclid(self.grid.step) } else { first };
            let y = f32::from(bounds.top()) + visible + (self.grid.step * 0.5).min(50.);
            let position = if op == "cover-leave" { point(px(4.), px(4.)) } else { point(px(x), px(y)) };
            if button.is_none() {
                cx.set_global(if op == "cover-reduced" { settings::Motion::Reduced } else { settings::Motion::Full });
            }
            w.on_next_frame(move |w, cx| {
                w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx);
                if let Some(button) = button {
                    w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { position, button, click_count: 1, ..Default::default() }), cx);
                    w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { position, button, click_count: 1, ..Default::default() }), cx);
                }
            });
            return None;
        }
        if matches!(op, "rights-taller" | "rights-shorter") {
            let grow = op == "rights-taller";
            let position = if grow {
                self.keys.groups[Area::Toolbar as usize].entries.iter().find(|b|b.id == ElementId::from(("meta-edit",800usize)))
                    .and_then(|b|b.bounds.get()).unwrap().bottom_right() - point(px(5.),px(5.))
            } else { self.metadata_editor_corner(cx) + point(px(5.),px(1.)) };
            let end = position + point(px(0.),px(if grow { 65. } else { -240. }));
            let button = MouseButton::Left;
            w.on_next_frame(move |w,cx| {
                for event in [
                    PlatformInput::MouseDown(MouseDownEvent{position,button,click_count:1,..Default::default()}),
                    PlatformInput::MouseMove(MouseMoveEvent{position:end,pressed_button:Some(button),..Default::default()}),
                    PlatformInput::MouseUp(MouseUpEvent{position:end,button,click_count:1,..Default::default()}),
                ] { w.dispatch_event(event,cx); }
            });
            cx.notify();
            return None;
        }
        if op == "guide-results-click" {
            assert_eq!(self.menu, Menu::Help);
            let bounds = self.guide_scroll().bounds();
            let x = f32::from(bounds.left()) + 65.;
            let y = f32::from(bounds.top()) + 30.;
            w.on_next_frame(move |w, cx| crate::runcheck::click_at(x, y, 1, Modifiers::default(), w, cx));
            cx.notify();
            return None;
        }
        if matches!(op, "help-word" | "help-paragraph" | "help-start" | "help-drag" | "help-wrapped-start" | "help-wrapped-drag") {
            assert_eq!(self.menu, Menu::About);
            let left = (self.width - 1090.).max(32.) / 2.;
            let top = f32::from(self.titlebar) + (self.height * 0.11).clamp(18., 112.);
            let (x, y) = match op {
                "help-wrapped-start" => (left + 45., top + 298.),
                "help-wrapped-drag" => (left + 615., top + 337.),
                _ => (left + if op == "help-start" { 154. } else { 52. }, top + if self.width < 828. { 380. } else { 260. }),
            };
            let count = match op { "help-paragraph" => 3, "help-word" => 2, _ => 1 };
            let (start, drag) = (op.ends_with("-start"), op.ends_with("-drag"));
            w.on_next_frame(move |w, cx| {
                if start {
                    let position = point(px(x), px(y));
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
        if matches!(op, "help-click" | "help-hover" | "help-link-hover" | "help-outside" | "help-faq" | "help-keys") {
            let (x, y) = if op == "help-click" {
                assert_eq!(self.menu, Menu::None);
                let p = self.control_center(Area::Sidebar, "help");
                (f32::from(p.x), f32::from(p.y))
            } else {
                assert_eq!(self.menu, Menu::About);
                let left = (self.width - 1090.).max(32.) / 2.;
                let top = f32::from(self.titlebar) + (self.height * 0.11).clamp(18., 112.);
                match op {
                    "help-link-hover" => (left + 112., top + 386.),
                    "help-outside" => (6., f32::from(self.titlebar) + 6.),
                    "help-faq" => (left + 90., top + if self.width < 828. { 350. } else { 230. }),
                    "help-keys" => (self.width * 0.5, top + if self.width < 828. { 156. } else { 95. }),
                    _ => (left + 76., top + 95.),
                }
            };
            let hover = op.ends_with("-hover");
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
        if matches!(op, "author-click" | "author-over") {
            assert_eq!(self.browser.route, Route::Authors);
            let bounds = self.grid_scroll.0.borrow().base_handle.bounds();
            let x = f32::from(bounds.left()) + 28. + self.grid.cover / 2.;
            let y = f32::from(bounds.top()) + self.shelf_rows().top(0) as f32 + 70.;
            let click = op == "author-click";
            w.on_next_frame(move |w, cx| {
                w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent {
                    position: point(px(x), px(y)), ..Default::default()
                }), cx);
                if click { crate::runcheck::click_at(x, y, 1, Modifiers::default(), w, cx); }
            });
            return None;
        }
        if matches!(op, "bio-press" | "bio-move" | "bio-short" | "bio-tall") {
            self.drag_biography(op, w);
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
        if matches!(op, "name-fit" | "name-narrow" | "name-widen" | "name-scroll-down" | "name-scroll-right") {
            assert_eq!(self.menu, Menu::Rename);
            let list = self.files.rename_scroll().bounds();
            let table = self.files.rename_columns().bounds();
            let grip = point(list.left() + px(self.files.rename_first_width() - 4.), list.top() - px(self.rename_preview_header() / 2.));
            let (position, end) = match op {
                "name-scroll-down" => (point(table.right() + px(5.), table.top() + px(8.)), point(table.right() + px(5.), table.bottom())),
                "name-scroll-right" => (point(table.left() + px(8.), table.bottom() + px(5.)), point(table.right(), table.bottom() + px(5.))),
                "name-narrow" => (grip, point(list.left() + px(10.), grip.y)),
                "name-widen" => (grip, point(list.left() + px(810.), grip.y)),
                _ => (grip, grip),
            };
            let click_count = if op == "name-fit" { 2 } else { 1 };
            let moving = !matches!(op, "name-fit" | "name-narrow");
            w.on_next_frame(move |w, cx| {
                let button = MouseButton::Left;
                w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx);
                w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { position, button, click_count, ..Default::default() }), cx);
                if moving {
                    w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent {
                        position: end, pressed_button: Some(button), ..Default::default()
                    }), cx);
                }
                w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { position: end, button, click_count, ..Default::default() }), cx);
            });
            return None;
        }
        if matches!(op, "goal-press" | "goal-back" | "goal-release" | "name-step-press" | "name-step-back" | "name-step-release") {
            let rect = if op.starts_with("goal-") {
                assert!(self.editing_goal && self.menu == Menu::None);
                self.goal_inputs[0].read(cx).rendered_bounds().unwrap()
            } else {
                assert_eq!(self.menu, Menu::Rename);
                self.files.focused_name_input(w, cx).unwrap()
            };
            Self::exercise_number_step(op, rect, w);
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
            self.lib.activity.latest = (0..self.lib.books.len().min(12)).collect();
            self.lib.suggestions = self.lib.recent.clone();
            self.suggestion = 0;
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
            crate::runcheck::resize_workspace(w, 760., 605.);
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

        if let Some(action) = op.strip_prefix("rating-") {
            assert!(matches!(self.menu, Menu::Rating(_)));
            if action == "drag" {
                let bounds = self.keys.scroll.bounds();
                Self::exercise_thumb_drag(bounds, bounds.right() - px(5.), true, w);
                return None;
            }
            if action == "reduced" {
                cx.set_global(settings::Motion::Reduced);
                cx.notify();
                return None;
            }
            let bounds = self.keys.options().entries.iter().find(|b| b.name() == "rating-value")
                .and_then(|b| b.bounds.get()).unwrap();
            let offset = |score: u8| {
                let index = f32::from(score.max(1) - 1);
                bounds.size.width * index + px((index / 2.).floor() * 8.)
            };
            let left = bounds.left() - offset(self.rating.score);
            let (command, value) = action.split_once('-').unwrap();
            let value = value.parse::<u8>().unwrap();
            assert!((1..=10).contains(&value));
            let x = if command == "gap" { px(-4.) } else { bounds.size.width * 0.5 };
            let position = point(left + offset(value) + x, bounds.center().y);
            let button = MouseButton::Left;
            let press = matches!(command, "down");
            let release = matches!(command, "up");
            w.on_next_frame(move |w, cx| {
                w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent {
                    position, pressed_button: release.then_some(button), ..Default::default()
                }), cx);
                if press {
                    w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { position, button, click_count: 1, ..Default::default() }), cx);
                }
                if release {
                    w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { position, button, click_count: 1, ..Default::default() }), cx);
                }
            });
            return None;
        }
        if let Some(query) = op.strip_prefix("tag-search-") {
            assert_eq!(self.menu, Menu::Genres);
            self.tag_text.update(cx, |field, cx| field.set(query, w, cx));
            self.tag_text.focus_handle(cx).focus(w, cx);
            return None;
        }
        if matches!(op, "note-copy-failed" | "note-delete-failed") {
            self.probe_note_feedback(op, cx);
            return None;
        }
        if let Some(value) = op.strip_prefix("note-query-") {
            self.type_note_filter(value, w, cx);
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
        if op == "focus-meta-last-choice" {
            let button = self.keys.groups[Area::Toolbar as usize].entries.iter().rev()
                .find(|b| b.name()=="meta-choice").expect("metadata choices");
            button.focus.focus(w,cx);
            if let Some(bounds) = button.bounds.get() { reveal_navigation(&self.metadata_scroll(), bounds); }
            return None;
        }
        if op == "focus-batch-first" {
            let first = self.keys.groups[Area::Details as usize].entries.iter().find(|b| b.name() == "batch").unwrap();
            first.focus.focus(w, cx);
            if let Some(bounds) = first.bounds.get() {
                reveal_navigation(&self.detail_scroll, bounds);
            }
            return None;
        }
        if let Some(name)=op.strip_prefix("focus-") {
            assert!(matches!(name,"mini-seek"|"mini-play"|"mini-close"|"mini-restore"|"tag-category"|"tag-mode"|"tag-sort"|"choose-tag"|"clear-picks"|"apply-tags"|"unpick-tag"|"tag-more"|"weekly-link"|"weekday"|"quote-link"|"passage-open"|"passage-expand"|"passage-next"|"note-read"|"note-title"|"note-trash"|"note-expand"|"back-notes"|"notes-search"|"compact-notes"|"sort-notes"|"reset-notes"|"note-month"|"welcome-back"|"welcome-open"|"writer-new"|"txt-open"|"txt-home"|"txt-option"|"txt-choice"|"txt-presets"|"txt-pick"|"txt-find"|"txt-review-tab"|"txt-summary"|"txt-backup"|"txt-expand"|"txt-review-nav"|"meta-select-all"|"meta-action"|"meta-save"|"meta-empty"|"meta-all"|"meta-choice"|"filters"|"groups"|"sort"|"initial"|"recent-filter"|"clear-list"|"more"|"actions"|"view"|"column-sort"|"item-scale"|"toggle-side"|"first-item"|"last-item"|"select-all"|"detail"|"detail-handle"|"detail-more"|"detail-pic"|"detail-rating"|"detail-writer"|"detail-byline"|"side-clear"|"side-actions"|
                "release-build"|"version"|"welcome-action"|"continue-info"|"reading"|"rec-book"|"rec-settings"|"shuffle"|"play"|"shelf-move"|"shelf-link"|"shelf"|"tracking"|"goal"|"prev-month"|"next-month"|"today"|"author-list"|"author-grid"|"author-sort"|"edit-author"|"author-avatar"|"author-result"|"brand-home"|"open-folder"|"tool-settings"|"org-folder"|"org-batch"|"org-dir"|"archive-skipped"|"archive-info"|"rename-pattern"|"search-go"|"empty-parent"|"reset-search"|"view-options"|"panel"|"menu"|"genres"|"new-list"|"choose-path"|"fav"|"help"));
            let button=self.keys.groups.iter().flat_map(|g|&g.entries).find(|b|b.name()==name).expect("control");
            button.focus.focus(w,cx);
            if let Some(bounds) = button.bounds.get() {
                if self.browser.route == Route::Dashboard && matches!(name, "shelf-move" | "shelf-link" | "shelf" | "weekly-link" | "weekday" | "quote-link" | "passage-open" | "passage-expand" | "passage-next") {
                    reveal_navigation(&self.home_scroll, bounds);
                } else if self.browser.route == Route::Notes && self.notebook.feed {
                    reveal_navigation(&self.notebook.scroll, bounds);
                }
            }
            return None;
        }
        if op == "draft-path" {
            assert_eq!(self.menu, Menu::Address);
            self.address.update(cx, |t,cx| {
                use gpui::EntityInputHandler;
                t.highlight_all(w, cx);
                t.replace_text_in_range(None, "직접 입력", w, cx);
            });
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
                key:"test".into(),name:"목록".into(),files:(0..self.lib.books.len().min(1)).collect(),..Default::default()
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
        if op == "scale-release" {
            let midpoint = self.control_center(Area::ShelfStatus, "item-scale");
            w.on_next_frame(move |w, cx| {
                let button = MouseButton::Left;
                w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                    position: midpoint, button, click_count: 1, ..Default::default()
                }), cx);
                w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent {
                    position: midpoint - point(px(100.), px(0.)), pressed_button: Some(button), ..Default::default()
                }), cx);
                w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                    position: midpoint + point(px(100.), px(0.)), button, click_count: 1, ..Default::default()
                }), cx);
            });
            return None;
        }
        match op {
            "visible-cards" => { self.poll_folder_cards(w, cx); return None; }
            "watch-cards" => { Self::watch_folder_cards(w, cx); return None; }
            "read-cards" => return None,
            _ => {}
        }
        if matches!(op, "move-source" | "repeated-dates") {
            assert!(self.lib.shared.is_some());
            let source = profile::root().parent().unwrap().join("books/working").join(op);
            self.browse_here(source, w, cx);
            self.focus.focus(w, cx);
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
        if matches!(op, "sidebar-wheel" | "sidebar-wheel-top" | "library-wheel" | "library-wheel-top" | "detail-wheel" | "detail-wheel-top"
            | "form-wheel" | "form-wheel-top" | "day-wheel" | "day-wheel-top") {
            let detail = op.starts_with("detail-");
            let sidebar = op.starts_with("sidebar-");
            let bounds = if sidebar { self.sidebar_scroll.bounds() }
                else if op.starts_with("day-") { self.day_scroll.bounds() }
                else if op.starts_with("form-") { self.metadata_scroll().bounds() }
                else if detail { self.detail_scroll.bounds() } else { self.libs_scroll.bounds() };
            // Keep the pointer clear of the sidebar's 8px splitter and the open menu.
            let position = point(bounds.left() + px(if detail { 24. } else { 2. }), bounds.center().y);
            let direction = if op.ends_with("-top") { 1. } else { -1. };
            let delta = if sidebar { ScrollDelta::Lines(point(0., 12. * direction)) }
                else { ScrollDelta::Pixels(point(px(0.), px(160. * direction))) };
            w.on_next_frame(move |w, cx| {
                w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx);
                w.dispatch_event(PlatformInput::Scroll(ScrollEvent { position, delta, ..Default::default() }), cx);
            });
            return None;
        }
        if op=="library-end" {
            self.libs_scroll.scroll_to_bottom();
            cx.notify();
            return None;
        }
        if let Some(part) = op.strip_prefix("layout-pick-") {
            let p = self.layout_select_point(part, w);
            w.on_next_frame(move |w, cx| crate::runcheck::click_at(p.x.into(), p.y.into(), 1, Modifiers::default(), w, cx));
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
        if op == "csv-table" {
            assert_eq!(self.menu, Menu::None);
            return None;
        }
        if op=="group-files" {
            self.browser.group=crate::browser::Group::Format;
            self.browser.folded.clear();
            self.reorder_shelf(w,cx);
            return None;
        }
        if matches!(op, "no-matches" | "no-matches-long" | "collection-query") {
            assert!(self.search.focus_handle(cx).is_focused(w));
            let query = match op {
                "collection-query" => "주말".to_owned(),
                "no-matches-long" => "NoMatchingItem-47".repeat(9),
                _ => "NoMatchingItem-47".to_owned(),
            };
            self.search.update(cx, |field, cx| {
                use gpui::EntityInputHandler;
                field.replace_text_in_range(None, &query, w, cx);
            });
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
        if matches!(op, "letter-drag" | "author-drag" | "queries-drag" | "path-drag" | "move-preview-drag") {
            let (bounds, x) = if op == "queries-drag" {
                assert!(self.query_history_open());
                let bounds = self.query_scroll().bounds();
                (bounds, bounds.right() - px(5.))
            } else if op == "path-drag" {
                assert_eq!(self.menu, Menu::Address);
                let bounds = self.navigation.address.scroll.bounds();
                (bounds, bounds.right() - px(5.))
            } else if op == "move-preview-drag" {
                assert_eq!(self.menu, Menu::MoveFiles);
                let list = self.move_preview_scroll().unwrap().bounds();
                let header = px(self.move_preview_header());
                let bounds = Bounds::from_corners(list.origin - point(px(0.), header), list.bottom_right());
                (bounds, bounds.right() + px(5.))
            } else if op == "author-drag" {
                let bounds = self.author_directory_scroll().bounds();
                (bounds, bounds.right() + px(5.))
            } else {
                let bounds = self.letters.bounds();
                (bounds, bounds.center().x)
            };
            Self::exercise_thumb_drag(bounds, x, !matches!(op, "letter-drag" | "author-drag"), w);
            return None;
        }
        if matches!(op, "thumb-commands" | "thumb-results") {
            let bounds = if op == "thumb-commands" {
                assert_eq!(self.menu, Menu::Commands);
                self.command_scroll().bounds()
            } else {
                self.result_scroll().bounds()
            };
            Self::exercise_thumb_drag(bounds, bounds.right() - px(5.), true, w);
            return None;
        }
        let sidebar = op.starts_with("resize-sidebar-");
        let resize = op.strip_prefix("resize-sidebar-").or_else(|| op.strip_prefix("resize-"));
        if let Some(stage @ ("over" | "move" | "end")) = resize {
            let side = self.right_detail;
            let mut position = if sidebar {
                assert!(self.sidebar_open);
                point(px(self.left() + 3.), px(self.height * 0.42))
            } else {
                assert!(self.detail && self.has_detail_panel());
                let mut grip = self.control_center(Area::Details, "detail-handle");
                if side { grip.y -= px(70.); } else { grip.x -= px(70.); }
                grip
            };
            let (start, end) = (stage == "move", stage == "end");
            w.on_next_frame(move |w, cx| {
                if start {
                    w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                        position, button: MouseButton::Left, click_count: 1, ..Default::default()
                    }), cx);
                }
                if start || end {
                    if sidebar { position.x += px(133.); }
                    else if side { position.x -= px(33.); }
                    else { position.y -= px(33.); }
                }
                if end {
                    w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                        position, button: MouseButton::Left, click_count: 1, ..Default::default()
                    }), cx);
                } else {
                    w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent {
                        position, pressed_button: start.then_some(MouseButton::Left), ..Default::default()
                    }), cx);
                }
            });
            return None;
        }
        if let Some(text) = op.strip_prefix("jump-text-") {
            use gpui::EntityInputHandler;
            assert!(self.jump.focus_handle(cx).is_focused(w));
            self.jump.update(cx, |input, cx| input.replace_text_in_range(None, text, w, cx));
            return None;
        }
        if let Some(step) = op.strip_prefix("column-drag-") {
            if step == "release" {
                let position = w.mouse_position();
                w.on_next_frame(move |w, cx| {
                    w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                        position, button: MouseButton::Left, click_count: 1, ..Default::default()
                    }), cx);
                });
                return None;
            }
            let (position, end, hold) = if let Some(step) = step.strip_prefix("layout-") {
                assert_eq!(self.menu, Menu::Columns);
                let fields = &self.table.editor.active().columns;
                let grip = |i: usize| self.control_center(Area::Options, ("column-move", fields[i].index()));
                let start = grip(0);
                let bounds = self.keys.inner.bounds();
                match step {
                    "click" => (start, start + point(px(1.), px(2.)), false),
                    "hold" => (start, grip(2) + point(px(0.), px(6.)), true),
                    "back" => (grip(2), start - point(px(0.), px(5.)), false),
                    "outside" => (start, point(bounds.right() + px(12.), grip(2).y), false),
                    "edge" => (start, point(start.x, bounds.bottom() - px(2.)), true),
                    _ => panic!("unknown layout drag"),
                }
            } else {
                assert_eq!(self.browser.view, View::Table);
                let column = |slot| self.table.column_bounds(slot).unwrap();
                let grip = |slot| point(column(slot).left() + px(9.), column(slot).center().y);
                let resize = point(column(3).right(), grip(3).y);
                match step {
                    "hold" => (grip(3), grip(3), true),
                    "right" | "pull" => (grip(3), grip(5), true),
                    "back" => (grip(5), grip(3), true),
                    "hold-resize" => (resize, resize, true),
                    "grow" => (resize, resize + point(px(35.), px(0.)), true),
                    "left" => (grip(5), grip(3), false),
                    "outside" => (grip(3), grip(5) + point(px(0.), px(58.)), false),
                    "resize" => (resize, resize + point(px(35.), px(0.)), true),
                    "finish" => (resize, resize + point(px(35.), px(0.)), false),
                    _ => panic!("unknown column interaction"),
                }
            };
            let continuing = matches!(step, "pull" | "grow");
            w.on_next_frame(move |w, cx| {
                let button = MouseButton::Left;
                if !continuing {
                    w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx);
                    w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { position, button, click_count: 1, ..Default::default() }), cx);
                }
                w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: end, pressed_button: Some(button), ..Default::default() }), cx);
                if !hold {
                    w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { position: end, button, click_count: 1, ..Default::default() }), cx);
                }
            });
            cx.notify();
            return None;
        }
        if matches!(op, "drag-guide-x" | "drag-guide-y" | "drag-context-scroll" | "drag-day-scroll" | "drag-quote-scroll" | "drag-link-row" | "drag-link-hold" | "drag-link-outside" | "drag-link-hint") {
            let (position, end) = if matches!(op, "drag-guide-x" | "drag-guide-y") {
                assert_eq!(self.menu, Menu::About);
                let rect = self.guide_scroll().bounds();
                if op == "drag-guide-x" {
                    let y = rect.bottom() + px(5.);
                    (point(rect.left() + px(6.), y), point(rect.right() - px(16.), y))
                } else {
                    let x = rect.right() - px(5.);
                    (point(x, rect.top() + px(6.)), point(x, rect.bottom() - px(5.)))
                }
            } else if matches!(op, "drag-context-scroll" | "drag-day-scroll" | "drag-quote-scroll") {
                let rect = if op == "drag-day-scroll" {
                    assert_eq!(self.browser.route, Route::Dashboard);
                    self.day_scroll.bounds()
                } else if op == "drag-quote-scroll" {
                    assert_eq!(self.browser.route, Route::Dashboard);
                    self.notebook.expanded_passage().unwrap().bounds()
                } else {
                    assert!(self.menu.context_parent());
                    self.keys.scroll.bounds()
                };
                let position = point(rect.right() - px(5.), rect.top() + px(6.));
                (position, point(position.x, rect.bottom() - px(5.)))
            } else {
                assert_eq!(self.menu, Menu::Section);
                let mut end = self.link_row_point(if op == "drag-link-hint" { -0.5 } else { 3.75 });
                if op == "drag-link-outside" { end.x = self.keys.scroll.bounds().right() + px(16.); }
                (self.link_row_point(0.5), end)
            };
            let button = MouseButton::Left;
            let hold = op == "drag-link-hold";
            w.on_next_frame(move |w, cx| {
                w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx);
                w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { position, button, click_count: 1, ..Default::default() }), cx);
                w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: end, pressed_button: Some(button), ..Default::default() }), cx);
                if !hold {
                    w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { position: end, button, click_count: 1, ..Default::default() }), cx);
                }
            });
            cx.notify();
            return None;
        }
        if op == "detail-small" {
            self.preview_test_language("ko", 155);
            crate::runcheck::resize_workspace(w, 808., 590.);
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
        if matches!(op, "detail-title-drag" | "detail-title-over") {
            let bounds = self.passages.title_bounds();
            let drag = op == "detail-title-drag";
            w.on_next_frame(move |w, cx| {
                let button = MouseButton::Left;
                let position = if drag { bounds.origin + point(px(1.), px(1.)) } else { bounds.center() };
                w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx);
                if drag {
                    w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                        position, button, click_count: 1, ..Default::default()
                    }), cx);
                    let position = point(bounds.right() - px(1.), bounds.bottom() - px(1.));
                    w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent {
                        position, pressed_button: Some(button), ..Default::default()
                    }), cx);
                    w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                        position, button, click_count: 1, ..Default::default()
                    }), cx);
                }
            });
            return None;
        }
        if op == "book-dialog" {
            let id = self.detail_entry.and_then(|e| e.book(&self.lib)).expect("selected book");
            self.pop(Menu::Book(id), w, cx);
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
        if matches!(op, "enter" | "shift-enter" | "ctrl-enter" | "alt-enter" | "space" | "shift-space") {
            self.keys.reveal_requested = None;
        }
        assert!(matches!(op,"tab"|"shift-tab"|"enter"|"shift-enter"|"ctrl-enter"|"alt-enter"|"s"|"space"|"shift-space"|"down"|"up"|"ctrl-down"|"left"|"right"|
            "escape"|"home"|"end"|"pageup"|"pagedown"|"ctrl-c"|"c"|"x"|"d"|"z"|"f1"|"f2"|"f3"|"f4"|"f5"|"backspace"|"delete"|"0"|"1"|"2"|"3"|"7"|"한"|"글"|
            "shift-right"|"shift-left"|"shift-down"|"shift-up"|"shift-home"|"shift-end"|"ctrl-home"|"ctrl-end"|"alt-up"|"alt-down"|"alt-left"|"alt-right"|"shift-f10"|"ctrl-l"|"ctrl-f"|"ctrl-s"|"ctrl-shift-s"|"ctrl-i"|"ctrl-a"|"ctrl-z"|"shift-r"|
            "shift-pageup"|"shift-pagedown"|"secondary-f"|"secondary-s"|"secondary-shift-s"|"cmd-f"|"cmd-s"|"cmd-shift-s"|"ctrl-cmd-f"|"ctrl-cmd-s"|"ctrl-shift-z"));
        let op = if self.cleaning_text() && cfg!(target_os = "macos") {
            match op { "ctrl-a" => "cmd-a", "ctrl-z" => "cmd-z", "ctrl-shift-z" => "cmd-shift-z", _ => op }
        } else { op };
        let op = if op == "ctrl-a" && cfg!(target_os = "macos") && (self.work.tab == work::Tab::Renamer
            || self.work.tab == work::Tab::Metadata && self.metadata_option_input_focused(w, cx)) {
            "cmd-a"
        } else { op };
        Some(Keystroke::parse_with_os(op,if cfg!(target_os="macos"){OperatingSystem::Mac}else{OperatingSystem::Windows}).unwrap())
    }

    pub(crate) fn tested_language_cursor(&self,w:&Window)->Option<usize> {
        let id=&self.keys.options().active(w)?.id;
        match id {
            ElementId::NamedInteger(name,n) if name=="language-item"=>Some(*n as usize),
            _=>None,
        }
    }

    pub(crate) fn appearance_toolbar(&self, w: &Window) -> Option<u64> {
        let active = self.keys.groups[Area::Header as usize].active(w)?;
        match &active.id {
            ElementId::NamedInteger(name, i) if name == "toolbar" => Some(*i),
            _ => None,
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
            Menu::AuthorAuto => "author-auto",
            Menu::MoveFiles if self.move_reviewing() => "move-conflict",
            Menu::MoveFiles => "move", Menu::Rename => "rename", Menu::DeleteFiles => "trash",
            Menu::Rating(_) => "rating", Menu::NoteFilter(_) => "annotation-filter",
            Menu::Language=>"language",Menu::RecentOptions(_) => "recent-filter",Menu::Initials=>"initials",Menu::Layouts=>"layouts",Menu::SaveLayout=>"save-layout",Menu::RemoveLayout=>"remove-layout",Menu::ReplaceLayout=>"replace-layout",
            Menu::Commands => "commands",
            Menu::Recommendations => "recommendations", Menu::Redraw => "shuffle",
            Menu::MissingVolumes=>"missing",Menu::None=>"none",Menu::Group=>"group",Menu::Filter=>"filter",Menu::Sort=>"sort",
            Menu::More=>"more",Menu::Context(_)=>"context",Menu::Collection(_)=>"collection-menu",Menu::DetailActions(_)=>"detail-actions",Menu::Book(_)=>"book",Menu::Target=>"target",Menu::Scope=>"scope",Menu::Index=>"index",
            Menu::FolderContext(..)=>"folder-context",Menu::SendTo(..)=>"send",Menu::AddTo(..)=>"add",Menu::Columns=>"columns",Menu::Genres=>"genres",Menu::GoTo=>"path",
            Menu::PickCollection=>"picker",Menu::Root(_)=>"root",Menu::RootLists(_)=>"root-lists",Menu::RootTools(_)=>"root-tools",Menu::Address=>"address",
            Menu::Section=>"links-panel", Menu::LibraryDisplay=>"library-panel",Menu::Search=>"queries",Menu::NewCollection=>"new",Menu::EditBook(_)=>"edit",_=>"other",
        };
        let cards=&self.keys.groups[Area::Catalog as usize];
        let card_viewport=self.keys.catalog_scroll.bounds();
        let anchored = self.keys.anchor().is_some_and(|r| {
            // Library options scroll with their 4px vertical padding.
            let inset = if self.menu == Menu::LibraryDisplay { px(5.) } else { px(9.) };
            viewport.left() < r.left() && viewport.right() <= px(self.left().max(250.))
                && ((viewport.top() - r.bottom() - inset).abs() <= px(2.)
                    || (r.top() - viewport.bottom() - inset).abs() <= px(2.))
        });
        let shelf = self.libs_scroll.bounds();
        let sidebar_bounds = self.sidebar_scroll.bounds();
        let tree_index = if self.tree_focus.is_focused(w) {
            let rows = self.directories.rows(&self.lib, &self.browser.expanded);
            sidebar::tree::cursor(&rows, self.tree_cursor, self.browser.route)
        } else { None };
        let tree_visible = tree_index.is_some_and(|i| {
            let scroll = &self.tree_scroll.0.borrow().base_handle;
            let view = scroll.bounds();
            let height = px(crate::shell::tree_row_height());
            let top = view.top() + scroll.offset().y + height * i as f32;
            top >= view.top().max(sidebar_bounds.top()) - px(1.)
                && top + height <= view.bottom().min(sidebar_bounds.bottom()) + px(1.)
        });
        let showing = tree_visible || self.keys.groups[Area::Sidebar as usize].active(w).is_some_and(|button| {
            if matches!(button.name(), "manage" | "help") { return button.present(); }
            button.bounds.get().is_some_and(|r| {
                r.top() >= sidebar_bounds.top() && r.bottom() <= sidebar_bounds.bottom()
                    && (!matches!(button.name(), "root" | "root-menu" | "scan-root")
                        || (r.top() >= shelf.top() && r.bottom() <= shelf.bottom()))
            })
        });
        let full_rows = self.keys.groups[Area::Sidebar as usize].entries.iter()
            .filter(|b| b.name() == "root")
            .filter_map(|b| b.bounds.get())
            .filter(|r| r.top() >= shelf.top() && r.bottom() <= shelf.bottom())
            .count();
        let sidebar=serde_json::json!({
            "anchored": anchored,
            "width":self.left(),
            "pending":if let Some(Drag::Sidebar(_, width))=self.drag {Some(width)} else {None},
            "edge":self.bar_hover.amount(crate::shell::BarButton::SidebarEdge),
            "rootHover":self.lib.roots.first().map(|i| self.bar_hover.amount(crate::shell::BarButton::Library(*i))),
            "cards":cards.entries.iter().filter(|b|b.present()).count(),
            "cardInView":cards.active(w).and_then(|b|b.bounds.get()).is_some_and(|r|
                r.top()>=card_viewport.top()-px(1.) && r.bottom()<=card_viewport.bottom()+px(1.)),
            "cardScroll":f32::from(-self.keys.catalog_scroll.offset().y),
            "cardFocus": self.keys.catalog_focus, "cardHover": self.keys.catalog_hover,
            "cardBounds":cards.active(w).and_then(|b|b.bounds.get()).map(|r|
                [f32::from(r.left()), f32::from(r.top()), f32::from(r.size.width), f32::from(r.size.height)]),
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
            "layoutError":(self.menu == Menu::SaveLayout).then_some(self.table.name_error).flatten(),
            "editor": (self.menu == Menu::Columns).then(|| {
                let active = self.table.editor.active();
                serde_json::json!({
                    "sort":active.sort_key, "order":active.sort_order, "group":active.group_key,
                    "first":active.columns.first().map(|c| &c.key),
                    "orderKeys":active.columns.iter().map(|c| &c.key).collect::<Vec<_>>(),
                    "dragging":matches!(self.drag, Some(Drag::LayoutColumn { position: Some(_), .. })),
                    "scroll":-f32::from(self.keys.inner.offset().y),
                    "hidden":active.columns.iter().filter(|c| !c.visible).count(),
                })
            }),
            "actions":options.entries.iter().filter(|b|b.present()).map(|b|match &b.id {
                ElementId::NamedInteger(id,i)=>format!("{id}-{i}"),_=>b.name().to_owned(),
            }).collect::<Vec<_>>(),
            "settings":self.library_display(),
            "links":self.links().rows(),
            "visibleLinks":self.links().visible().map(|(id, _, _)| id - 1).collect::<Vec<_>>(),
            "linkCursor":self.link_cursor,
            "linkFocusVisible": self.link_focus_visible(w),
            "dropRow":if let Some(Drag::Shortcut { to, .. }) = self.drag { to } else { None },
            "grip":self.link_grip,
            "menuInset":self.keys.groups[Area::Sidebar as usize].entries.iter()
                .find(|b| b.name() == "root-menu").and_then(|b| b.bounds.get())
                .map(|r| f32::from(self.libs_scroll.bounds().right() - r.right())),
            "treeIndex":tree_index,
            "treeSelected":self.directories.viewport.selected_index(),
            "treeY":-f32::from(self.tree_scroll.0.borrow().base_handle.offset().y),
            "treeLimit":f32::from(self.tree_scroll.0.borrow().base_handle.max_offset().y),
            "treeViewport":f32::from(self.tree_scroll.0.borrow().base_handle.bounds().size.width),
            "treeHeight":f32::from(self.tree_scroll.0.borrow().base_handle.bounds().size.height),
            "treeExtent":f32::from(self.tree_scroll.0.borrow().base_handle.max_offset().x),
            "showingFocus":showing,
            "fullRows":full_rows,
            "outerY":-f32::from(self.sidebar_scroll.offset().y),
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
            "hint":self.control_hint(w).is_some(),"menu":menu, "control":current.map(Button::name), "count":visible.len(),
            "cursor":visible.iter().position(|b|b.focus.is_focused(w)),
            "checked":visible.iter().position(|b|b.checked),
            "inView":in_view,"scroll":f32::from(-self.keys.scroll.offset().y),
            "main":self.focus.is_focused(w), "search":self.search.focus_handle(cx).is_focused(w),
            "selection":self.browser.selection.indices.len(),"tab":self.work.folder(),
        });
        controls["workspaceFocusVisible"] = self.workspace_focus_visible().into();
        self.probe_layout_choices(&mut controls, w);
        controls["favoriteCount"] = self.lib.favorites.len().into();
        controls["noticeVisible"] = self.status.is_some().into();
        controls["queryPopup"] = self.query_history_open().into();
        if self.query_history_open() {
            let scroll = self.query_scroll();
            controls["queryScroll"] = serde_json::json!([-f32::from(scroll.offset().y), f32::from(scroll.max_offset().y)]);
        }
        controls["querySelected"] = self.query_field().read(cx).selected_all().into();
        controls["authorIndex"] = self.author_focus.index.into();
        controls["authorFocusVisible"] = (self.keys.focus_visible(&self.author_focus.directory, w)
            || self.keys.focus_visible(&self.author_focus.shelf, w)).into();
        controls["authorRemaining"] = self.browser.author_pending.len().into();
        if matches!(self.browser.route, Route::Authors | Route::Author(_)) {
            controls["authorShelfScroll"] = serde_json::json!([-f32::from(handle.offset().y), f32::from(handle.max_offset().y)]);
        }
        if matches!(self.browser.route, Route::Author(_)) {
            controls["authorPhotoOpacity"] = self.author_photo_opacity().into();
            let scroll = self.author_directory_scroll();
            controls["authorScroll"] = serde_json::json!([-f32::from(scroll.offset().y), f32::from(scroll.max_offset().y)]);
        }
        controls["authorFocus"] = if self.author_focus.directory.is_focused(w) { "directory-author".into() }
            else if self.author_focus.shelf.is_focused(w) {
                (if self.browser.route == Route::Authors { "author-card" } else { "author-book" }).into()
            } else if self.author_book_search.focus_handle(cx).is_focused(w) { "author-search".into() }
            else { serde_json::Value::Null };
        if matches!(self.menu, Menu::Rating(_)) {
            controls["ratingScore"] = serde_json::json!(self.rating.score);
            controls["ratingHover"] = serde_json::json!(self.rating.hover);
            controls["ratingLimit"] = f32::from(self.keys.scroll.max_offset().y).into();
            controls["ratingPage"] = f32::from(page_step(self.keys.scroll.bounds().size.height)).into();
        }
        if self.menu == Menu::RecentOptions(recent::Selector::Period) {
            let amount = |kind, day| self.bar_hover.amount(crate::shell::BarButton::Context(self.menu, kind, day));
            controls["periodHighlights"] = serde_json::json!([amount("recent-focus", 7), amount("option", 3)]);
        }
        if matches!(self.menu, Menu::Rating(_) | Menu::Cover | Menu::MetaCover | Menu::Recommendations) {
            controls["keyboardFocus"] = serde_json::json!(current.is_some_and(|button| {
                self.keys.keyboard_focus.as_ref().is_some_and(|f| f == &button.focus)
            }));
        }
        if let Some(server) = current.filter(|b| b.name() == "active-servers") {
            controls["serverHint"] = serde_json::json!(server.hint.as_deref());
        }
        controls["miniHover"] = serde_json::json!([0, 1, 2].map(|i| self.bar_hover.amount(crate::shell::BarButton::Mini(i))));
        controls["commandHover"] = serde_json::json!([0, 3].map(|i| self.bar_hover.amount(crate::shell::BarButton::CommandRow(i))));
        if self.release_news_visible() {
            controls["releaseY"] = f32::from(-self.release_scroll().offset().y).into();
            controls["releaseHeight"] = f32::from(self.release_scroll().bounds().size.height).into();
            controls["focusedVersion"] = serde_json::json!(current.and_then(|b| match &b.id {
                ElementId::NamedInteger(name, index) if name == "version" => Some(*index),
                _ => None,
            }));
            controls["releaseLink"] = current.and_then(|b| b.bounds.get()).is_some_and(|b|
                b.size.width > px(0.) && b.size.height > px(0.) && self.release_scroll().bounds().contains(&b.center())).into();
        }
        controls["coverFocus"] = self.preview.focused(w).into();
        controls["coverAmbientHeight"] = self.preview.ambient_height().into();
        controls["revealedFolder"] = self.keys.revealed_folder.is_some_and(|id| self.browser.route == Route::Folder(id)).into();
        controls["openedFolder"] = self.keys.folder_requested.is_some_and(|id| self.browser.selection.active
            .and_then(|i| self.browser.entries.get(i)) == Some(&Entry::Folder(id))).into();
        if self.menu == Menu::MoveFiles {
            let scroll = self.move_preview_scroll().unwrap_or_else(|| self.keys.scroll.clone());
            controls["moveScroll"] = serde_json::json!([
                -f32::from(scroll.offset().y), f32::from(scroll.max_offset().y), f32::from(scroll.bounds().size.height),
            ]);
        }
        if self.menu.collection_dialog() {
            controls["collection"] = serde_json::json!([self.picker.selected, self.picker.editing, self.picker.deleting]);
            controls["collectionField"] = self.editor.focus_handle(cx).is_focused(w).into();
            controls["collectionSelected"] = self.editor.read(cx).selected_all().into();
            controls["collectionRoot"] = self.keys.dialog_focused(w).into();
            controls["collectionOutline"] = self.keys.dialog_focus_visible(w).into();
            controls["collectionNotice"] = self.picker.notice.is_some().into();
            controls["membership"] = serde_json::json!(self.picker.notice);
            controls["collectionScroll"] = serde_json::json!([
                f32::from(self.keys.inner.bounds().size.height), f32::from(self.keys.inner.max_offset().y),
                -f32::from(self.keys.inner.offset().y), f32::from(self.keys.scroll.max_offset().y),
            ]);
        }
        if self.menu == Menu::Address {
            controls["pathSelected"] = self.address.read(cx).selected_all().into();
            controls["pathSelection"] = self.address.read(cx).selection_offsets().into();
            controls["pathHistory"] = serde_json::json!(self.navigation.address.showing);
            controls["pathIndex"] = serde_json::json!(self.navigation.cursor);
            controls["pathScroll"] = f32::from(-self.navigation.address.scroll.offset().y).into();
            controls["pathText"] = serde_json::json!(self.address.read(cx).content.as_ref());
        }
        controls["searchState"] = serde_json::json!({
            "active": !self.browser.query.is_empty(), "here":!self.browser.global_search, "target":self.browser.target,
            "indexHint": self.index_hint(w).is_some(), "indexBusy":self.find.index.busy(),
            "warning": self.search_result().and_then(|r| r.warning()).map(interface::tr),
            "noticeHeight": self.search_notice_height(),
            "reset": self.keys.groups[Area::Toolbar as usize].entries.iter().any(|b| b.name() == "reset-search" && b.present()),
            "columns": self.keys.groups[Area::Toolbar as usize].entries.iter().any(|b| b.name() == "column-sort" && b.present()),
        });
        controls["appliedTags"] = serde_json::json!(self.browser.tags.selected.len());
        if self.menu == Menu::Index { controls["contentIndex"] = self.find.index.inspected(); }
        if self.menu == Menu::Genres {
            let p = &self.find.tags;
            let picks = &p.scroll[2];
            let chip = current.filter(|b| b.name() == "unpick-tag").and_then(|b| b.bounds.get());
            controls["tags"] = serde_json::json!({
                "offsets": p.scroll.each_ref().map(|s| f32::from(-s.offset().y)),
                "extents": p.scroll.each_ref().map(|s| f32::from(s.max_offset().y)),
                "pickScroll": f32::from(-picks.offset().y),
                "pickVisible": chip.map(|r| r.top() >= picks.bounds().top() - px(1.) && r.bottom() <= picks.bounds().bottom() + px(1.)),
                "total":p.catalog.total, "query":p.query, "input":self.tag_text.focus_handle(cx).is_focused(w),
                "category":p.category, "values":p.matches[p.category].len(), "any":p.draft.any,
                "valueHover":self.bar_hover.amount(crate::shell::BarButton::Context(Menu::Genres, "value", 0)),
                "choices":p.draft.selected.len(), "sort":p.order, "desc":p.desc[p.order], "limit":p.shown,
            });
        }
        if self.browser.route == Route::Dashboard {
            let bounds = self.home_scroll.bounds();
            let visible = |item: Bounds<Pixels>| item.size.height > px(0.) && item.top() >= bounds.top() && item.bottom() <= bounds.bottom();
            let dates = self.calendar_cells.borrow();
            controls["passageScroll"] = serde_json::json!(self.notebook.expanded_passage().map(|s| [
                -f32::from(s.offset().y), f32::from(s.max_offset().y), f32::from(s.bounds().size.height)
            ]));
            let hovered = crate::shell::BarButton::Dashboard("day", self.day.saturating_sub(1).max(1));
            controls["journal"] = serde_json::json!({
                "scroll": -f32::from(self.home_scroll.offset().y), "limit": f32::from(self.home_scroll.max_offset().y),
                "dayScroll": -f32::from(self.day_scroll.offset().y),
                "dayLimit": f32::from(self.day_scroll.max_offset().y),
                "dayHeight": f32::from(self.day_scroll.bounds().size.height),
                "dayTop": f32::from(self.day_scroll.bounds().top() - bounds.top() - self.home_scroll.offset().y),
                "journalTop": self.home_scroll.bounds_for_item(1).map(|item| f32::from(item.top() - bounds.top())),
                "hover": self.bar_hover.amount(hovered),
                "animatedDays": (0..31).filter(|index| self.animated_days & (1 << index) != 0).map(|index| index + 1).collect::<Vec<_>>(),
                "focusRing": self.calendar_focus.is_focused(w)
                    && self.keys.keyboard_focus.as_ref().is_some_and(|focus| focus == &self.calendar_focus),
                "dateVisible": self.day.checked_sub(1).and_then(|i| dates.get(i)).copied().is_some_and(visible),
                "inputsVisible": self.editing_goal && self.goal_inputs.iter().all(|input| input.read(cx).rendered_bounds().is_some_and(visible)),
                "month": self.month, "year": self.year, "day": self.day,
                "section": self.journal_focus.is_focused(w), "focused": self.calendar_focus.is_focused(w), "details": self.journal_details,
                "goal": self.goals, "error": self.goal_error.is_some(), "edit": self.editing_goal,
                "saveFailed": self.goal_error.as_deref() == Some(crate::dashboard::GOAL_SAVE_FAILED),
                "steppingUp": self.number_repeat.as_ref().map(|(_, up, _)| *up),
                "input": self.goal_inputs.iter().position(|field| field.focus_handle(cx).is_focused(w)),
                "selected": self.goal_inputs.each_ref().map(|field| field.read(cx).selected_all()),
                "values": self.goal_inputs.each_ref().map(|field| field.read(cx).content.to_string()),
            });
        }
        if self.menu == Menu::Recommendations {
            controls["preferences"] = self.daily.preference_probe(w, cx);
            controls["preferences"]["root"] = self.keys.dialog_focused(w).into();
            controls["preferences"]["bodyScroll"] = (-f32::from(self.keys.scroll.offset().y)).into();
            controls["preferences"]["bodyLimit"] = f32::from(self.keys.scroll.max_offset().y).into();
        }
        if self.menu == Menu::Rename {
            controls["rename"] = self.files.rename_probe(w, cx);
            controls["rename"]["steppingUp"] = self.number_repeat.as_ref().map(|(_, up, _)| *up).into();
            controls["rename"]["body"] = serde_json::json!([
                f32::from(viewport.size.height), f32::from(self.keys.scroll.max_offset().y)
            ]);
            if let Some(bounds) = self.files.focused_name_input(w, cx) {
                controls["inView"] = (bounds.top() >= viewport.top() - px(1.) && bounds.bottom() <= viewport.bottom() + px(1.)).into();
            }
        }
        if self.menu == Menu::Redraw {
            controls["shuffle"] = self.daily.shuffle_probe();
            controls["shuffle"]["root"] = self.keys.dialog_focused(w).into();
        }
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
        if self.work.tab == work::Tab::Organizer {
            controls["pathBounds"] = serde_json::json!(self.keys.groups[Area::Toolbar as usize].entries.iter()
                .filter(|b| matches!(b.name(), "org-dir" | "org-open" | "org-folder" | "org-batch" | "org-dir-op" | "org-remove"))
                .filter_map(|b| b.bounds.get().map(|r| (b.name(), f32::from(r.left()), f32::from(r.right()))))
                .take(7).collect::<Vec<_>>());
        }
        controls["browseBounds"]=serde_json::json!(self.keys.groups[Area::Toolbar as usize].entries.iter()
            .filter(|b|matches!(b.name(), "filters"|"groups"|"sort"|"initial"|"search-scope"|"search-go"|"genres"|"view-options"|"more"|"detail"|"actions")
                || self.browser.route.recent().is_some() && matches!(b.name(), "recent-filter"|"clear-list"|"view"))
            .filter_map(|b|b.bounds.get().map(|r|(b.name(),f32::from(r.left()),f32::from(r.top()),f32::from(r.size.width))))
            .collect::<Vec<_>>());
        if (self.menu.toolbar_dropdown() || self.menu.organizer_dropdown()) && let Some(button) = self.keys.anchor() {
            let trigger = self.content_bounds(button);
            let items = self.content_bounds(viewport);
            controls["dropdown"] = serde_json::json!({
                "triggerLeft": f32::from(trigger.left()),
                "left": f32::from(items.left()),
                "triggerTop": f32::from(trigger.top()),
                "triggerBottom": f32::from(trigger.bottom()),
                "width": f32::from(items.size.width),
                "top": f32::from(items.top()),
                "bottom": f32::from(items.bottom()),
                "extent": f32::from(self.keys.scroll.max_offset().y),
            });
        }
        if self.menu.organizer_dropdown() && self.keys.organizer_group_menu() {
            let body = self.content_bounds(self.archive_scroll(19).bounds());
            controls["dropdown"]["tree"] = serde_json::json!([f32::from(body.top()), f32::from(body.bottom())]);
        }
        if self.menu == Menu::Initials {
            controls["initialLabels"] = serde_json::json!(self.browser.initial_choices.iter().map(|(c, _)| *c).collect::<String>());
        }
        controls["browseHover"]=serde_json::json!(self.bar_hover.amount(crate::shell::BarButton::Browse("filters", 0)));
        controls["supportHover"] = serde_json::json!(self.support_probe(shell::support::SupportBar::Footer));
        controls["guideHover"] = serde_json::json!(self.support_probe(shell::support::SupportBar::Page));
        controls["journey"] = serde_json::json!({
            "index": self.hero,
            "pick": self.suggestion,
            "autoplay": self.autoplay,
            "shelves": self.shelves,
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
        let rect = |r: Bounds<Pixels>| [r.left(),r.top() - crate::titlebar::height(w),r.size.width,r.size.height].map(f32::from);
        if let Some(button) = self.keys.groups[Area::Toolbar as usize].entries.iter()
            .find(|b| b.name() == "welcome-action").and_then(|b| b.bounds.get()) {
            controls["welcome"] = serde_json::json!({
                "button": rect(button),
                "viewport": rect(self.home_scroll.bounds()),
            });
        }
        if self.menu.flyout() || self.menu.context_parent() {
            controls["context"] = serde_json::json!({
                "parent": self.keys.context_bounds.get().map(rect),
                "anchor": self.keys.anchor().map(rect),
                "height": self.height,
                "items": rect(self.keys.scroll.bounds()),
                "extent": f32::from(self.keys.scroll.max_offset().y),
            });
        }
        if self.browser.shelf_view() == View::Table {
            let columns = &self.table.saved.columns;
            controls["table"] = serde_json::json!({
                "order": columns.iter().filter(|c| c.visible).map(|c| c.index()).collect::<Vec<_>>(),
                "widths": columns.iter().map(|c| c.width).collect::<Vec<_>>(),
                "source": match self.drag { Some(Drag::ColumnOrder { slot, .. }) => Some(slot), _ => None },
                "target": match self.drag { Some(Drag::ColumnOrder { target, .. }) => target, _ => None },
                "resizing": matches!(self.drag, Some(Drag::ColumnWidth(..))),
            });
        }
        let grid_view = self.grid_scroll.0.borrow().base_handle.bounds();
        if let Some(button) = self.keys.groups[Area::Toolbar as usize].active(w)
            && let ElementId::NamedInteger(name, index) = &button.id
            && name == "column-sort"
            && let Some(bounds) = button.bounds.get() {
            controls["column"] = serde_json::json!({
                "index":index, "offset":self.table.offset,
                "buttonVisible":bounds.left() + px(18.) < grid_view.right() && bounds.right() - px(10.) > grid_view.left(),
                "visible":bounds.left() >= grid_view.left() - px(1.) && bounds.right() <= grid_view.right() + px(1.)
            });
        }
        controls["shelfStatus"] = serde_json::json!({
            "drawn":[f32::from(grid_view.top() - crate::titlebar::height(w)), f32::from(grid_view.size.height)],
            "measured":[self.grid.origin, self.grid.height],
            "focusVisible": self.shelf_focus_visible(w),
            "statusWrapped": self.status_wrapped,
            "statusHeight": self.status_bar_height(),
            "offset": self.shelf_rows().offset(&self.grid_scroll.0.borrow().base_handle),
            "step": self.grid.step,
            "cover": self.grid.cover,
            "firstRow": (!self.browser.entries.is_empty()).then(|| self.shelf_rows().top(0)),
            "scale": self.scales[self.browser.view as usize],
            "letter": self.letter_focus.is_focused(w).then_some(self.letter_at.unwrap_or_default()),
            "letters": self.browser.letters.len(),
            "lettersOffset": -f32::from(self.letters.offset().y),
            "lettersMax": f32::from(self.letters.max_offset().y),
            "lettersHeight": f32::from(self.letters.bounds().size.height),
            "letterTarget": self.browser.letters.get(self.letter_at.unwrap_or_default())
                .and_then(|key| self.browser.initials.get(key)).map(|(at, _)| *at),
            "jumpFocused": self.jump.focus_handle(cx).is_focused(w),
            "jumpSelected": self.jump.read(cx).selected_all(),
            "jump": self.jump.read(cx).content.to_string(),
            "target": self.grid_offset,
            "count": self.browser.entries.len(),
            "buttons": self.keys.groups[Area::ShelfStatus as usize].entries.iter()
                .filter(|b| b.present()).map(|b| b.name()).collect::<Vec<_>>(),
        });
        let cover_button = current.filter(|b| matches!(b.name(), "rec-book" | "info-cover" | "meta-summary-cover" | "preview-api-image"))
            .or_else(|| [Area::Parent, Area::Options].into_iter().find_map(|area|
                self.keys.groups[area as usize].entries.iter().find(|b| matches!(b.name(), "info-cover" | "preview-api-image"))))
            .or_else(|| self.keys.groups[Area::Toolbar as usize].entries.iter().find(|b| b.name() == "meta-summary-cover"))
            .or_else(|| self.keys.groups[Area::Details as usize].entries.iter().find(|b| b.name() == "detail-pic"));
        if let Some(bounds) = cover_button.and_then(|b| b.bounds.get()) {
            controls["coverButton"] = serde_json::json!(rect(bounds));
        }
        if cover_button.is_some() || matches!(self.menu, Menu::Cover | Menu::MetaCover) {
            controls["coverOrigin"] = serde_json::json!(self.preview.source_bounds().map(rect));
        }
        controls["details"] = serde_json::json!({
            "open": self.detail,
            "side": self.right_detail,
            "selectedChars": self.passages.count(),
            "shelf": [self.grid.width, self.grid.height],
            "pending": match self.drag { Some(Drag::Detail { pending, .. }) => Some(pending), _ => None },
            "moving": self.details_motion.running(),
            "authors": self.browser.route == Route::Authors,
            "batch": self.keys.groups[Area::Details as usize].entries.iter().filter_map(|b| match &b.id {
                ElementId::NamedInteger(name, id) if name == "batch" => Some(*id),
                _ => None,
            }).collect::<Vec<_>>(),
            "query": self.browser.query,
            "openHover": self.detail_entry.and_then(|e| e.book(&self.lib)).map(|id|
                self.bar_hover.amount(crate::shell::BarButton::Browse("detail-open", id))),
            "moreHover": self.detail_entry.and_then(|e| e.book(&self.lib)).map(|id|
                self.bar_hover.amount(crate::shell::BarButton::Browse("detail-more", id))),
            "scroll": f32::from(-self.detail_scroll.offset().y),
            "height": f32::from(self.detail_scroll.bounds().size.height),
            "content": self.detail_scroll.bounds_for_item(0).map(|bounds| f32::from(bounds.size.height)),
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
