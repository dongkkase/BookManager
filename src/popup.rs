use super::*;

mod browse;
mod entry;
pub(crate) use entry::FolderAction;
pub(crate) use browse::{heading as menu_heading, list_item_height, menu_face};
mod context;
mod collections;
mod question;
#[cfg(all(feature = "visual-checks", target_os = "macos"))]
pub(crate) use question::sheet_attached;
pub(crate) use question::{approval, choice, primary_choice, question, yes_no};
mod transition;
pub(crate) use transition::Transition;
pub(crate) use context::Items as ContextItems;

pub(crate) fn item(
    id: usize,
    name: &'static str,
    text: impl crate::interface::Caption,
    on: bool,
    c: Colors,
    cx: &Context<Desk>,
    action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static,
) -> Stateful<Div> {
    let ink = if on { c.accent } else { c.ink };
    let entry=button(
        row()
            .w_full()
            .flex_none()
            .h(px(34.))
            .gap(px(9.))
            .px(px(9.))
            .rounded(px(7.))
            .when(on, |n| n.bg(rgb(c.tint)))
            .child(icon(name, 15., if on { c.accent } else { c.muted }))
            .child(line(text, 12.5, if on { 640. } else { 530. }, ink))
            .child(grow())
            .when(on, |n| n.child(icon("Check", 14., c.accent))),
        ("option", id),
        c,
        cx,
        move |s, w, cx| {
            s.menu = Menu::None;
            s.focus.focus(w, cx);
            action(s, w, cx);
        },
    );
    keyboard::checked(on);
    entry
}
fn hint(text: &'static str, c: Colors) -> Div {
    div().w_full().flex_none().text_size(px(interface::size(12.))).line_height(px(interface::size(20.))).text_color(rgb(c.muted)).p(px(9.)).child(interface::tr(text))
}
impl Desk {
    pub fn show_book_folder(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.go(Route::Folder(self.lib.books[id].folder), w, cx);
        if let Some(ix) = self.browser.entries.iter().position(|e| *e == Entry::Book(id)) {
            self.choose(ix, false, false, w, cx);
            self.grid = self.measure_grid();
            self.reveal(ix, ScrollStrategy::Center);
        }
    }

    pub fn reveal_book(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        if self.automated {
            #[cfg(feature="visual-checks")]
            {self.keys.reveal_requested=self.lib.lookup(&path);}
            return;
        }
        let file = cx.background_spawn(async move {
            leaf::book_file::locate(&path).ok().filter(|(_, info)| info.is_file())
        });
        cx.spawn_in(w, async move |view, cx| {
            let found = file.await;
            let _ = view.update(cx, |s, cx| {
                if let Some((actual, _)) = found {
                    cx.reveal_path(&actual);
                } else {
                    s.notice(notice::Tone::Error,"파일 위치를 확인할 수 없습니다. 저장소 연결과 파일명을 확인하세요.", cx);
                }
            });
        }).detach();
    }

    pub(crate) fn close_folder_dialog(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let rename = self.menu == Menu::Rename;
        self.menu = Menu::None;
        if rename && self.files.return_to_tree && self.sidebar_open && self.sections[2] {
            self.tree_focus.focus(w, cx);
            return;
        }
        // Shift+R opens the organizer editor without a toolbar trigger.
        if rename && self.keys.anchor().is_none() && self.restore_organizer_tree(w, cx) { return; }
        self.restore_control(true, w, cx);
    }

    pub(crate) fn folder_card(&self, title: &'static str, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let key = shell::BarButton::Context(self.menu, "folder-close", 0);
        let hover = self.bar_hover.amount(key);
        let library_move = self.menu == Menu::MoveFiles && self.move_destination_visible();
        let ink = mix(c.muted, c.ink, hover);
        let close = center().size(px(28.)).rounded(px(4.)).flex_none().bg(rgb(mix(c.card, c.hover, hover)))
            .when(library_move, |n| n.child(icon("ToolXmark", 13. * interface::scale(), ink)))
            .when(!library_move, |n| n.child(label("×", 18., 400., ink).line_height(px(interface::size(18.)))));
        let face = Lettering::listing(17., if library_move { 600. } else { 700. }, c.ink);
        col().w(px(width.min(self.width - 40.))).bg(rgb(c.card)).border_1().border_color(rgb(c.line))
            .rounded(px(14.)).shadow(c.floating_shadow()).occlude().overflow_hidden()
            .child(row().py(px(14.)).flex_none().w_full().gap(px(4.)).px(px(20.))
                .border_b_1().border_color(rgb(c.line))
                .when(self.menu == Menu::Genres, |n| n.child(label("#", 17., face.weight, c.accent)))
                .when(library_move, |n| n.gap(px(8.)).child(icon("ToolFolderOpen", 13. * interface::scale(), c.accent)))
                .child(face.ellipsis(interface::tr(title).to_owned(), leading(face.size, 1.5)).flex_1())
                .child(self.bar_button(click(close, "close", cx, Self::close_folder_dialog), key, cx)))
    }

    fn folder_dialog(&mut self, window: &Window, build: impl FnOnce(&mut Self) -> Div, cx: &Context<Self>) -> Div {
        let panel = self.controls(keyboard::Area::Options, build);
        let backdrop = div().absolute().inset_0().occlude().child(crate::style::backdrop(self.c.scrim(), 5.))
            .on_mouse_down(MouseButton::Left, cx.listener(|s,_,w,cx| {
                if !s.move_reviewing() { s.close_folder_dialog(w, cx); }
                cx.stop_propagation();
                cx.notify();
            }));
        let mut layer = center().absolute().inset_0().size_full();
        if self.menu == Menu::SaveLayout && self.keys.opened_by_layout_editor() {
            let parent = keyboard::passive(|| self.layout_options(window, cx));
            layer = layer.child(center().absolute().inset_0().size_full()
                .child(crate::style::backdrop(self.c.scrim(), 5.)).child(parent));
        }
        layer.child(backdrop).child(self.keys.wrap_dialog(panel))
    }

    pub fn popup(&mut self, window: &mut Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let menu = self.menu;
        if self.files.confirming { return div().absolute().inset_0().occlude(); }
        if self.table.confirming {
            let mut layer = center().absolute().inset_0().size_full().occlude();
            if self.keys.opened_by_layout_editor() {
                layer = layer.child(crate::style::backdrop(c.scrim(), 5.))
                    .child(keyboard::passive(|| self.layout_options(window, cx)));
            }
            return layer;
        }
        if menu==Menu::Preferences{return self.preferences_view(window,cx);}
        if self.discovery_present() { return self.metadata_results_window(window, cx); }
        if self.result_open(){return self.result_window(window,cx);}
        if menu == Menu::Writer { return self.writer_window(window, cx); }
        if matches!(menu,Menu::Help|Menu::About){return self.guide_window(window, cx);}
        let (title, width, modal, estimate): (&str, f32, bool, f32) = match menu {
            Menu::Language=>("언어 변경",172.,false,150.),
            Menu::Root(_) | Menu::Context(_) | Menu::FolderContext(..) | Menu::RootLists(_) | Menu::AddTo(..)
            | Menu::RootTools(_) | Menu::SendTo(..) | Menu::Collection(_) | Menu::DetailActions(_) => {
                let (content, width) = self.controls(keyboard::Area::Options, |s| s.context_rows(menu, window, cx));
                return self.context_popup(content, width.min(self.width - 16.), window, cx);
            }
            Menu::Scan(_,metadata)=>(if metadata {"메타데이터 최적화"} else {"인덱스 색인 갱신"},510.,true,320.),
            Menu::Libraries => ("라이브러리 열기", 428., true, 516.),
            Menu::Palette => return self.appearance_menu(window, cx),
            Menu::Update => return self.update_view(window, cx),
            Menu::Commands => {
                let card = self.controls(keyboard::Area::Options, |s| s.command_screen(window, cx));
                return row().absolute().top_0().left_0().size_full().items_start().justify_center()
                    .pt(px((self.height * 0.11).clamp(18., 112.)))
                    .child(div().absolute().top_0().left_0().size_full().occlude()
                        .child(crate::style::backdrop(c.scrim(), 4.))
                        .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                            s.close_commands(w, cx);
                            cx.stop_propagation();
                        })))
                    .child(self.keys.wrap_dialog(card));
            }
            Menu::MetadataScope => ("메타데이터 분석 범위", 458., true, 245.),
            Menu::ArchivePattern => ("파일명 패턴", self.archive_pattern_width(window), false, 187.),
            Menu::ArchiveSource => ("원본 파일", Self::archive_source_width(window), false, 119.),
            Menu::ArchiveName => return self.archive_name_window(window, cx),
            Menu::ArchiveConfirm=>("내부 파일명 변경", interface::size(480.).clamp(480., self.width.max(512.) - 32.), true, interface::size(370.).max(394.)),
            Menu::MetaPick => return self.metadata_select_window(window,cx),
            Menu::MetaSources | Menu::MetaPictures => return self.metadata_dropdown_view(window, cx).unwrap_or_else(div),
            Menu::MetaSearch | Menu::MetaCover => return self.metadata_results_window(window, cx),
            Menu::MetaFilters => return self.metadata_filter_window(window, cx),
            // The fallback confirmation wraps at large text sizes. Let both choices fit.
            Menu::MetaRemove(_) | Menu::MetaReset => ("경고", 454., true, self.height),
            Menu::OrgFolders => ("일괄 폴더명", self.organizer_menu_width(menu, window), false, 117.),
            Menu::OrgRules => ("일괄 파일명", self.organizer_menu_width(menu, window), false, 327.),
            Menu::TxtConfirm=>("저장하지 않은 변경",470.,true,240.),
            Menu::TxtFind | Menu::TxtSymbols(_) => return self.cleaner_window(window, cx),
            Menu::ToolChoice(kind) => ("", self.tool_dropdown_width(kind, self.keys.anchor().map_or(220., |r| f32::from(r.size.width)), window), false, 244.),
            Menu::ToolReceive=>("작업 목록에 추가",514.,true,268.),
            Menu::ArtHelp | Menu::ArtNames(_) => return self.art_help_window(window, cx),
            Menu::ArtRemote=>("웹 이미지 가져오기",468.,true,275.),
            Menu::DropReport => ("열 수 없는 항목", 528., true, 474.),
            Menu::WorkReport => ("분석에서 제외한 항목", 528., true, 550.),
            Menu::Sort | Menu::Group | Menu::Filter | Menu::Scope | Menu::Target |
            Menu::Initials | Menu::More | Menu::Layouts => {
                let content = self.controls(keyboard::Area::Options, |s| s.options(menu, window, cx));
                return self.context_popup(content, self.toolbar_menu_width(menu, window), window, cx);
            }
            Menu::Genres => return self.folder_dialog(window, |s| s.tag_options(window, cx), cx),
            Menu::Index => return self.folder_dialog(window, |s| s.index_options(window, cx), cx),
            Menu::RecentOptions(field) => {
                let (content, width) = self.controls(keyboard::Area::Options, |s| s.recent_options(field, window, cx));
                return self.context_popup(content, width.min(self.width - 16.), window, cx);
            }
            Menu::SaveLayout => {
                let title = if self.keys.opened_by_layout_editor() { "레이아웃 추가" } else { "현 레이아웃 저장" };
                return self.folder_dialog(window, |s| s.folder_input(title, "저장할 레이아웃 이름을 입력하세요:",
                    &s.layout_name, s.table.name_error, window, cx), cx);
            }
            Menu::ReplaceLayout => ("현 레이아웃 저장", 420., true, 214.),
            Menu::RemoveLayout => ("레이아웃 삭제", 420., true, 214.),
            Menu::MissingVolumes => return self.folder_dialog(window, |s| s.missing_dialog(window, cx), cx),
            Menu::Columns | Menu::LayoutChoice(_) => {
                let picker = matches!(menu, Menu::LayoutChoice(_));
                let card = self.controls(if picker { keyboard::Area::Parent } else { keyboard::Area::Options },
                    |s| s.layout_options(window, cx)).on_mouse_move(cx.listener(Self::drag_in_panel));
                let mut area = center().absolute().left_0().top_0().size_full()
                    .child(div().absolute().size_full().occlude().child(crate::style::backdrop(c.scrim(), 4.))
                        .on_mouse_move(cx.listener(Self::drag_in_panel))
                        .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                            s.close_folder_dialog(w, cx);
                            cx.stop_propagation();
                        })))
                    .child(self.keys.wrap_dialog(card)).children(self.layout_column_preview());
                if let Menu::LayoutChoice(field) = menu {
                    let content = self.controls(keyboard::Area::Options, |s| s.layout_choices(field, cx));
                    let width = self.keys.anchor().map_or(218., |r| f32::from(r.size.width).max(184.));
                    area = area.child(self.context_popup(content, width, window, cx));
                }
                return area;
            }
            Menu::Search => return self.query_history(window, cx),
            Menu::Book(_) => ("도서 정보", 536., true, 678.),
            Menu::AuthorEdit(id) => {
                return self.controls(keyboard::Area::Options, |s| s.author_dialog(id, window, cx));
            }
            Menu::AuthorAuto => ("저자 자동 조회",458.,true,344.),
            Menu::Contributors(_) => ("저자 선택", 388., true, 448.),
            Menu::Rating(id) => return self.rating_window(id, window, cx),
            Menu::EditBook(_) => ("도서 정보 편집", 486., true, 464.),
            Menu::PickCollection | Menu::NewCollection => {
                let card = self.controls(keyboard::Area::Options, |s| s.collection_window(window, cx))
                    .on_mouse_move(cx.listener(Self::drag_in_panel));
                return center().absolute().left_0().top_0().size_full()
                    .child(div().absolute().size_full().occlude().child(crate::style::backdrop(rgba(0x00000080), 10.)))
                    .child(self.keys.wrap_dialog(card));
            }
            Menu::Note(_) => ("내가 남긴 문장", 506., true, 488.),
            Menu::NoteFilter(kind) => {
                let content = self.controls(keyboard::Area::Options, |s| s.note_options(kind, window, cx));
                let trigger = self.keys.anchor().map_or(0., |r| f32::from(r.size.width));
                let width = kind.width(window).max(trigger).min((self.browse_width() - 16.).max(1.));
                return self.context_popup(content, width, window, cx);
            }
            Menu::DeleteNote(_) => ("주석 삭제", 460., true, 399.),
            Menu::NoteExport => ("주석 내보내기",340.,true,253.),
            Menu::CopyNote => ("문장 직접 복사",484.,true,233.),
            Menu::ImportNotes => ("기존 책갈피와 강조 가져오기", 458., true, 326.),
            Menu::ClearDuplicates=>("저장한 중복 검사 결과를 비울까요?",431.,true,212.),
            Menu::Duplicates => ("파일명 중복 검사", 614., true, 545.),
            Menu::FileCheck => ("서재 파일 연결 검사", 628., true, 548.),
            Menu::Address if self.floating_address() => return self.controls(keyboard::Area::Options, |s| s.path_bar(window, cx)),
            Menu::Address => return self.address_history(window, cx),
            Menu::Rename if self.files.single_name() => {
                return self.folder_dialog(window, |s| s.filename_input(window, cx), cx);
            }
            Menu::Rename => return self.folder_dialog(window, |s| s.rename_view(window, cx), cx),
            Menu::MoveFiles => return self.folder_dialog(window, |s| s.move_view(window, cx), cx),
            Menu::DeleteFiles => (self.delete_title(),552.,true,564.),
            Menu::GoTo => ("경로 이동", 555., true, 473.),
            Menu::LibraryDisplay=>("라이브러리 표시",self.display_options_width(window),false,340.),
            Menu::Section => ("모아보기", 240., false, 410.),
            Menu::ClearHistory => ("최근 기록 전체 삭제", 424., true, 216.),
            _ => ("BookManager · GPUI", 390., true, 245.),
        };
        let max_height = estimate.min(self.height - 55.);
        let left = f32::from(self.popup_origin.x) - 10.;
        let top = (f32::from(self.popup_origin.y - self.titlebar) + 15.).clamp(12., self.height - max_height - 10.);
        let close = || button(square("X", c), "close", c, cx, |s, w, cx| {
            if s.saving_catalog { return; }
            if matches!(s.menu, Menu::MetaRemove(_) | Menu::MetaReset) { s.cancel_metadata_question(w,cx); return; }
            if s.close_discovery(w,cx) || s.close_writer_window(w,cx) {return;}
            s.menu = Menu::None;
            s.focus.focus(w, cx);
        });
        let (close, content) = if menu.common_dialog() {
            self.controls(keyboard::Area::Options, |s| (close(), s.options(menu, window, cx)))
        } else if menu.dropdown() {
            (close(), self.controls(keyboard::Area::Options, |s| s.options(menu, window, cx)))
        } else { (close(), self.options(menu, window, cx)) };
        if menu == Menu::Language {
            let width = if interface::current() != 0 { 222. } else { width };
            return self.context_popup(content, width * interface::scale().max(1.), window, cx);
        }
        if menu.surface() {
            return self.context_popup(content, width, window, cx);
        }
        let heading = row()
            .h(px(41.))
            .flex_none()
            .w_full()
            .pl(px(9.))
            .child(label(title, 14., 690., c.ink))
            .child(grow())
            .when(!self.saving_catalog, |n| n.child(close));
        let popup = card(c).bg(rgb(c.card))
            .rounded(c.round(13.))
            .w(px(width))
            .p(px(8.))
            .occlude()
            .shadow(shadow(0x0b1e3434, 7., 24.))
            .child(heading)
            .child(hairline(c.line).mb(px(5.)))
            .child(
                col()
                    .id(("menu-list", title.len()))
                    .when(menu.dropdown() || menu.common_dialog(),|n|n.smooth_scroll(&self.keys.scroll))
                    .w_full()
                    .max_h(px(max_height - 64.))
                    .overflow_y_scroll()
                    .child(content),
            );
        let mut area = center().absolute().left_0().top_0().size_full();
        {
            area = area.child(
                div().absolute().size_full().occlude().when(modal, |n| n.child(crate::style::backdrop(c.scrim(), 4.))).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, _, w, cx| {
                        if s.saving_catalog { cx.stop_propagation(); return; }
                        if matches!(s.menu, Menu::MetaRemove(_) | Menu::MetaReset) {
                            s.cancel_metadata_question(w,cx);
                            cx.stop_propagation();
                            return;
                        }
                        if s.close_discovery(w,cx) || s.close_writer_window(w,cx) {cx.stop_propagation();return;}
                        s.menu = Menu::None;
                        s.focus.focus(w, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
            );
        }
        if modal {
            area.child(self.keys.wrap_dialog(popup))
        } else if menu.dropdown() && let Some(anchor)=self.keys.anchor() {
            area.child(anchored().attach(anchor,Anchor::BottomLeft)
                .offset(point(px(0.),px(5.))).snap_to_window_with_margin(self.popup_margin(9.)).child(popup))
        } else {
            area.child(popup.absolute().left(px(left.clamp(10., self.width - width - 10.))).top(px(top)))
        }
    }

    fn context_pane(&self, menu: Menu, content: Div, width: f32, scroll: &ScrollHandle, cx: &Context<Self>) -> Div {
        let c = self.c;
        if matches!(menu, Menu::ToolChoice(kind) if kind.writer_calendar()) {
            return content.w(px(width)).bg(rgb(c.card)).overflow_hidden()
                .when(self.menu == menu, |pane| pane.occlude());
        }
        if matches!(menu, Menu::ToolChoice(kind) if kind.writer_format()) {
            return content.w(px(width.min(self.width - 16.))).bg(rgb(c.card))
                .when(self.menu == menu, |pane| pane.occlude())
                .border_1().border_color(rgb(c.edge)).rounded(c.round(10.).min(px(16.)))
                .overflow_hidden().shadow(crate::style::dropdown_shadow());
        }
        let select = menu.writer_select();
        let root = matches!(menu, Menu::Root(_));
        let workspace = menu.archive_dropdown() || matches!(menu, Menu::ArchiveSource | Menu::ToolChoice(_));
        let search = matches!(menu, Menu::Scope | Menu::Target);
        let shadows = if search { c.floating_shadow() }
            else if menu.browse_dropdown() || menu.archive_dropdown() || select { crate::style::dropdown_shadow() }
            else if workspace { c.floating_shadow() } else { crate::style::dialog_shadow() };
        let edge = if root { mix(c.card, c.ink, 0.17) }
            else if menu.archive_dropdown() || select || matches!(menu, Menu::RecentOptions(_)) { c.edge } else { c.line };
        let padding = if menu.archive_dropdown() || select || matches!(menu, Menu::RecentOptions(_)) { 5. }
            else if workspace || search { 6. } else { 8. };
        let width = width.min(self.width - 16.);
        let closing = keyboard::is_passive();
        let shelf = menu.shelf_popup();
        let toolbar = menu.toolbar_dropdown();
        let organizer = menu.organizer_dropdown();
        let scrollbar = shelf || toolbar || organizer || select;
        let library_options = menu == Menu::LibraryDisplay;
        let max_height = if select && let Some(button) = self.keys.anchor() {
            let (above, below) = self.room_around(button);
            let height = match menu {
                Menu::ToolChoice(kind) => self.tool_option_count(kind) as f32 * kind.row_height() + 12.,
                _ => unreachable!(),
            };
            let available = if px(height + 12.) > below { above.max(below) } else { below };
            (available - px(14.)).clamp(px(1.), px(418.))
        } else if toolbar && let Some(button) = self.keys.anchor() {
            // A long list must scroll in place, leaving its trigger and the other controls accessible.
            let (above, below) = self.room_around(button);
            let available = if matches!(menu, Menu::NoteFilter(_)) { above.max(below) } else { below };
            (available - px(menu.dropdown_gap() + 8. + 2.)).max(px(1.))
        } else if organizer {
            self.organizer_menu_position(menu).1 - px(2.)
        } else if shelf || library_options {
            // Keep 8px clear at each window edge, including the 1px frame.
            px((self.height - 18.).max(1.))
        } else { px(self.height - 34.) };
        // The padding scrolls with the items. The thumb runs along the inside of the border.
        let content = if scrollbar || library_options {
            col().w_full().flex_none()
                .when_else(toolbar || organizer || root || select, |n| n.p(px(if root { 7. } else { padding })), |n| n.py(px(4.)))
                .child(content.flex_none())
        } else { content };
        let list = col().id("context-items").w_full().max_h(max_height)
            .when(scrollbar && scroll.max_offset().y > px(0.), |n| n.pr(px(10.)))
            .child(content
                .when(closing, |n| n.relative().top(scroll.offset().y)));
        let mut pane = col().relative().w(px(width)).bg(rgb(c.card)).when(!closing, |n| n.occlude())
            .border_1().border_color(rgb(edge))
            .when_else(menu.browse_dropdown() || workspace, |n| n.rounded(if menu.archive_dropdown() || select || matches!(menu, Menu::NoteFilter(_) | Menu::RecentOptions(_)) {
                    c.round(10.).min(px(16.))
                } else if search { px(10.) }
                else if menu == Menu::ArchiveSource { c.round(8.) }
                else if workspace { c.round(8.).min(px(10.)) } else { c.round(10.) }).when(!toolbar && !organizer && !select, |n| n.p(px(padding))), |n|
                n.rounded(px(if root { 12. } else { 8. })).when(!shelf && !library_options, |n| n.py(px(4.))))
            .shadow(shadows);
        pane = if scrollbar && !closing {
            let index = if menu == self.menu { 77 } else { 87 };
            pane.child(self.scroll_region(list.overflow_y_scroll(), scroll, index, cx).flex().flex_col().flex_initial())
                .on_mouse_move(cx.listener(Self::drag_in_panel))
        } else {
            pane.child(list.when_else(closing, |n| n.overflow_hidden(), |n| n.overflow_y_scroll().smooth_scroll(scroll)))
        };
        if !closing && menu == Menu::Section {
            pane = pane.on_mouse_move(cx.listener(Self::drag_in_panel));
        }
        if !closing && menu.context_parent() {
            let bounds = self.keys.context_bounds.clone();
            // The absolute canvas spans the padding box. Anchors and widths use the outer border.
            pane = pane.child(canvas(move |r, _, _| bounds.set(Some(r.dilate(px(1.)))), |_, _, _, _| {})
                .absolute().size_full().top_0().left_0());
        }
        self.popup_transition.decorate(menu, pane, width)
    }

    fn context_popup(&mut self, content: Div, width: f32, window: &Window, cx: &Context<Self>) -> Div {
        let menu = self.menu;
        self.popup_transition.track(menu, width, &self.keys.scroll);
        let settings = matches!(menu, Menu::LibraryDisplay | Menu::Section);
        let mut dismiss = div().absolute().size_full().occlude();
        for mouse in [MouseButton::Left, MouseButton::Right] {
            dismiss = dismiss.on_mouse_down(mouse, cx.listener(|s, _, w, cx| {
                if matches!(s.menu, Menu::LayoutChoice(_) | Menu::ToolChoice(_)) {
                    s.restore_control(true, w, cx);
                } else {
                    s.menu = Menu::None;
                    s.focus.focus(w, cx);
                }
                s.drag = None;
                cx.stop_propagation();
                cx.notify();
            }));
        }
        let mut area = div().absolute().left_0().top_0().size_full();
        let mut pane = self.context_pane(menu, content, width, &self.keys.scroll, cx);
        if self.keys.pointer_context {
            // Let the same click reach the next shelf item. A flyout and its
            // parent occupy separate panes but count as one menu here.
            pane = pane.on_mouse_down_out(cx.listener(move |s, event: &MouseDownEvent, _, cx| {
                if s.menu != menu || !matches!(event.button, MouseButton::Left | MouseButton::Right)
                    || menu.flyout() && s.keys.context_bounds.get().is_some_and(|r| r.contains(&event.position))
                    // Keep a history row mounted from mouse down through its click.
                    || event.button == MouseButton::Left && s.query_button_at(event.position).is_some() {
                    return;
                }
                s.close_pointer_context();
                cx.notify();
            }));
            area = area.child(div().absolute().size_full().on_mouse_move(cx.listener(Self::leave_flyout)));
        } else if menu.toolbar_dropdown() || menu.archive_dropdown() || matches!(menu, Menu::ToolChoice(_)) || menu.dismiss_on_scroll() {
            let anchor = self.keys.anchor();
            pane = pane.on_mouse_down_out(cx.listener(move |s, event: &MouseDownEvent, w, cx| {
                if s.menu != menu || anchor.is_some_and(|b| b.contains(&event.position)) { return; }
                s.menu = Menu::None;
                s.focus.focus(w, cx);
                s.drag = None;
                cx.notify();
            }));
        } else {
            area = area.child(dismiss.on_mouse_move(cx.listener(Self::leave_flyout)));
        }
        if menu.context_parent() { pane = pane.on_mouse_move(cx.listener(Self::leave_flyout)); }
        let anchor = if let Some(parent) = self.parent_menu() {
            // Measure the parent independently. Reading a scaled width back
            // from the previous frame would shrink the menu on repeated draws.
            let (content, size) = self.controls(keyboard::Area::Parent, |s| s.context_rows(parent.menu, window, cx));
            let size = size.min(self.width - 16.);
            self.popup_transition.track(parent.menu, size, &parent.scroll);
            let host = self.context_pane(parent.menu, content, size, &parent.scroll, cx)
                .on_mouse_move(cx.listener(Self::leave_flyout)).id("context-parent");
            area = area.child(anchored().position(parent.origin).snap_to_window_with_margin(self.popup_margin(8.)).child(host));
            let trigger = parent.trigger;
            let left = if trigger.right() + px(width + 10.) <= px(self.width) {
                trigger.right() + px(2.)
            } else { trigger.left() - px(width + 2.) };
            pane = pane.on_mouse_move(cx.listener(|s, _, _, _| s.keep_flyout()));
            anchored().position(point(left, trigger.top() - px(4.)))
        } else if matches!(menu, Menu::Root(_)) && let Some(button) = self.keys.anchor() {
            // The library button supplies a point, just like a right click.
            // Clamp that point at the window edge without flipping the menu.
            anchored().position(point(button.right(), button.bottom()))
        } else if matches!(menu, Menu::DetailActions(_)) && let Some(button) = self.keys.anchor() {
            let height = (8. * context::row_height()).round() + 28.;
            if px(height + 12.) > self.room_around(button).1 {
                anchored().anchor(Anchor::BottomRight).attach(button, Anchor::TopRight).offset(point(px(0.), px(-4.)))
            } else {
                anchored().anchor(Anchor::TopRight).attach(button, Anchor::BottomRight).offset(point(px(0.), px(4.)))
            }
        } else if menu == Menu::Language {
            let origin = self.keys.anchor().map_or(point(px(self.width - 51.), self.titlebar + px(49.)),
                |r| point(r.right(), r.bottom() + px(menu.dropdown_gap())));
            anchored().position(origin).anchor(Anchor::TopRight)
        } else if settings {
            if let Some(button) = self.keys.anchor() {
                let height = self.display_options_height();
                let (_, below) = self.room_around(button);
                if height + px(12.) > below {
                    anchored().anchor(Anchor::BottomRight).attach(button, Anchor::TopRight).offset(point(px(0.), px(-4.)))
                } else {
                    anchored().anchor(Anchor::TopRight).attach(button, Anchor::BottomRight).offset(point(px(0.), px(4.)))
                }
            } else {
                anchored().anchor(Anchor::TopRight).position(self.popup_origin + point(px(0.), px(15.)))
            }
        } else if menu.organizer_dropdown() && self.keys.organizer_group_menu() && let Some(button) = self.keys.anchor() {
            if self.organizer_menu_position(menu).0 {
                anchored().anchor(Anchor::BottomRight).attach(button, Anchor::TopRight)
            } else {
                anchored().anchor(Anchor::TopRight).attach(button, Anchor::BottomRight)
            }
        } else if let Menu::NoteFilter(kind) = menu && let Some(button) = self.keys.anchor() {
            self.note_filter_anchor(kind, button, cx)
        } else if let Menu::ToolChoice(kind) = menu && let Some(button) = self.keys.anchor() {
            let height = self.tool_option_count(kind) as f32 * kind.row_height() + if menu.writer_select() { 12. } else { 14. };
            let (above, below) = self.room_around(button);
            if kind.writer_format() {
                anchored().attach(button, Anchor::BottomLeft).offset(point(px(0.), px(5.)))
            } else if kind.writer_calendar() {
                // The macOS picker is offset by the title bar. Keep the whole
                // grid reachable above the input in a shorter workspace.
                let gap = if cfg!(target_os = "macos") { 29. } else { 4. };
                if below < px(284. + gap) && above > below {
                    anchored().anchor(Anchor::BottomLeft).attach(button, Anchor::TopLeft).offset(point(px(0.), px(-4.)))
                } else {
                    anchored().attach(button, Anchor::BottomLeft).offset(point(px(0.), px(gap)))
                }
            } else if px(height + 12.) > below && above > below {
                anchored().anchor(Anchor::BottomLeft).attach(button, Anchor::TopLeft).offset(point(px(0.), px(-4.)))
            } else {
                anchored().attach(button, Anchor::BottomLeft).offset(point(px(0.), px(4.)))
            }
        } else if let Some(target) = self.keys.anchor() {
            // GPUI only applies its snap margin once a popup overflows the window.
            // ToolbarDropdown keeps the inset even if a few pixels would still fit.
            let shift = if menu.toolbar_dropdown() {
                let left = target.left().min(px(self.width - width - 8.)).max(px(self.left() + 8.));
                left - target.left()
            } else { px(0.) };
            anchored().attach(target, Anchor::BottomLeft).offset(point(shift, px(menu.dropdown_gap())))
        } else {
            anchored().position(self.popup_origin)
        };
        area.child(anchor.snap_to_window_with_margin(self.popup_margin(8.)).child(pane))
            .children(self.closing_flyout(window, cx))
            .children(self.link_drag_image(window))
    }

    fn options(&self, menu: Menu, window: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let lib = &self.lib;
        let mut body = col().flex_none().w_full().gap(px(2.));
        let sep = || hairline(c.line).my(px(5.));
        match menu {
            Menu::Language=>return self.language_options(cx),
            Menu::Root(_) | Menu::Context(_) | Menu::FolderContext(..) | Menu::RootLists(_) | Menu::AddTo(..)
            | Menu::RootTools(_) | Menu::SendTo(..) | Menu::Collection(_) | Menu::DetailActions(_) => return self.context_rows(menu, window, cx).0,
            Menu::Scan(id,metadata)=>return self.scan_options(id,metadata,cx),
            Menu::LibraryDisplay=>return self.display_options(window, cx),
            Menu::Section => return self.link_options(window, cx),
            Menu::MetaRemove(_)|Menu::MetaReset=>return self.metadata_dialog(menu,cx),
            Menu::OrgFolders|Menu::OrgRules=>return self.organizer_dialog(menu,cx),
            Menu::ArchivePattern|Menu::ArchiveSource|Menu::ArchiveConfirm=>return self.archive_dialog(menu,cx),
            Menu::ToolChoice(kind) => return self.tool_choices(kind, window, cx),
            Menu::TxtConfirm=>return self.cleaner_dialog(menu,cx),
            Menu::ToolReceive|Menu::ArtRemote=>return self.tool_dialog(menu,cx),
            Menu::DropReport=>return self.drop_report(cx),
            Menu::MetadataScope|Menu::WorkReport=>return self.work_dialog(menu,cx),
            Menu::More => return self.more_options(cx),
            Menu::Layouts => return self.layout_menu(cx),
            Menu::RemoveLayout | Menu::ReplaceLayout => return self.preset_prompt(cx),
            Menu::Libraries => {
                if lib.shared.is_some() {
                    body=body.child(item(120_000,"Settings","라이브러리 설정",false,c,cx,Self::library_setup));
                }
                if lib.local && !lib.registered().is_empty() {
                    body = body.child(item(120_001, "FileCheck", "서재 파일 연결 검사", false, c, cx,
                        |s, w, cx| s.pop(Menu::FileCheck, w, cx)));
                }
                if lib.shared.is_some() && profile::root().join("deletions.pending.json").exists() {
                    body = body.child(item(120_002, "Trash2", "삭제 기록 정리", false, c, cx, Self::reconcile_deletions));
                }
                if let Some(snap) = &lib.snapshot {
                    for (ix, format) in ["PDF", "EPUB"].into_iter().enumerate() {
                        body = body.child(item(
                            lib.roots.len() + 10 + ix, "BookOpen",
                            crate::interface::translated!("{}만 보기    {}권", format, number(snap.counts[ix])),
                            b.route == Route::All && b.formats.contains(format), c, cx, move |s, w, cx| {
                                s.go(Route::All, w, cx);
                                s.browser.formats.insert(format.to_owned());
                                s.refresh(w, cx);
                            },
                        ));
                    }
                    body = body.child(sep());
                }
                if !lib.offline.is_empty() {
                    body = body.child(item(lib.roots.len() + 9, "RefreshCw",
                        crate::interface::translated!("연결되지 않은 폴더 {}개 다시 확인", lib.offline.len()), false, c, cx, Self::rescan));
                    for (i, path) in lib.offline.iter().enumerate() {
                        let path = path.clone();
                        body = body.child(item(lib.roots.len() + 20 + i, "FolderX",
                            crate::interface::translated!("연결 해제 · {}", path.display()), false, c, cx,
                            move |s, w, cx| s.detach_path(path.clone(), w, cx)));
                    }
                    body = body.child(sep());
                }
                for (i, &id) in lib.roots.iter().enumerate() {
                    let d = &lib.folders[id];
                    body = body.child(item(
                        i,
                        "Folder",
                        crate::interface::translated!("{}    {}권", d.name, number(d.count)),
                        b.route == Route::Folder(id),
                        c,
                        cx,
                        move |s, w, cx| s.go(Route::Folder(id), w, cx),
                    ));
                }
                body = body
                    .child(sep())
                    .child(item(lib.roots.len(), "LibraryBig", "전체 도서", false, c, cx, |s, w, cx| {
                        s.go(Route::All, w, cx)
                    }))
                    .child(item(
                        lib.roots.len() + 1,
                        "FolderPlus",
                        if lib.snapshot.is_some() { "로컬 서재로 전환 · 폴더 선택" } else { "로컬 서재에 폴더 추가" },
                        false,
                        c,
                        cx,
                        Self::pick,
                    ))
                    .child(item(
                        lib.roots.len() + 2,
                        "RotateCcw",
                        "예제 서재 둘러보기",
                        !lib.local,
                        c,
                        cx,
                        |s, w, cx| {
                            if s.lib.local {
                                s.load(vec![], w, cx);
                            } else {
                                s.go(Route::Dashboard, w, cx);
                            }
                        },
                    ))
                    .child(item(lib.roots.len() + 4, "BookOpen", "책 열기    ⇧ ⌘ O", false, c, cx, Self::pick_book))
                    .when(!self.workspace.folders.is_empty(), |n| n.child(item(
                        lib.roots.len() + 6, "Folders", "저장한 로컬 서재 열기",
                        lib.local && lib.snapshot.is_none(), c, cx,
                        |s, w, cx| s.replace_catalog(s.workspace.folders.clone(), false, w, cx),
                    )))
                    .when(snapshot::current().ok().flatten().is_some(), |n| n.child(item(
                        lib.roots.len() + 3,
                        "LibraryBig",
                        "기존 서재 열기 · 변경 확인",
                        lib.snapshot.is_some(),
                        c,
                        cx,
                        |s, w, cx| s.replace_catalog(vec![], true, w, cx),
                    )))
                    .when(profile::source().is_some(), |n| n.child(item(
                        lib.roots.len() + 5, "Database", "기존 BookManager 서재 다시 가져오기",
                        false, c, cx, Self::import_catalog,
                    )))
                    .when(lib.local && profile::annotation_source().is_some(), |n| n.child(item(
                        lib.roots.len() + 7, "TextQuote", "기존 책갈피와 강조 가져오기",
                        false, c, cx, Self::preview_annotations,
                    )))
                    .child(hint(
                        if lib.annotations_deferred { "가져오지 못한 주석이 있습니다. 뷰어를 닫고 F5를 눌러 주세요." }
                        else if lib.shared.is_some() { "기존 DB에 연결됨 · 읽기 기록, 목록, 도서 정보, 즐겨찾기와 월간 목표를 공유합니다. F5로 최신 내용을 확인하세요." }
                        else { "F5로 서재를 다시 읽습니다. 기존 서재에 연결하면 두 앱에서 변경한 내용을 함께 사용할 수 있습니다." },
                        c,
                    ));
            }
            Menu::Sort => return self.sort_options(cx),
            Menu::Group => return self.group_options(cx),
            Menu::Filter => return self.filter_options(window, cx),
            Menu::Initials => return self.initial_options(window, cx),
            Menu::Target | Menu::Scope => return self.search_choices(menu == Menu::Scope, cx),
            Menu::GoTo => {
                body = body.p(px(6.)).gap(px(6.))
                    .child(row().w_full().gap(px(8.)).child(TextInput::padded(&self.address, row().flex_1().min_w_0().p(px(9.))
                        .bg(rgb(c.soft)).rounded(px(7.)).border_1().border_color(rgb(c.accent))))
                        .child(button(chip("ChevronRight", "이동", c), "submit-path", c, cx, Self::submit_path)))
                    .child(row().w_full().gap(px(5.)).flex_wrap()
                        .child(button(chip("Monitor","바탕화면",c),"goto-desktop",c,cx,|s,w,cx|s.quick_path("Desktop",w,cx)))
                        .child(button(chip("House", "홈", c), "goto-home", c, cx, |s,w,cx| s.quick_path("", w, cx)))
                        .child(button(chip("FileText", "문서", c), "goto-docs", c, cx, |s,w,cx| s.quick_path("Documents", w, cx)))
                        .child(button(chip("ArrowDownToLine", "다운로드", c), "goto-downloads", c, cx, |s,w,cx| s.quick_path("Downloads", w, cx)))
                        .child(grow())
                        .child(button(chip("FolderOpen", "폴더 선택", c), "goto-pick", c, cx, Self::pick)));
                if let Some(err) = &self.form_error {
                    body = body.child(label(err.clone(), 12., 550., c.muted).pl(px(5.)).w_full().whitespace_normal());
                } else if let Some((path, value)) = &self.navigation.outside && &self.address.read(cx).content == value {
                    body = body.child(hint("현재 서재 밖의 폴더입니다. 로컬로 열면 기존 DB는 그대로 두고 이 폴더와 하위 폴더를 탐색합니다.", c))
                        .child(label(path.to_string_lossy().to_string(), 12., 600., c.ink).w_full().whitespace_normal())
                        .child(row().gap(px(8.)).flex_wrap()
                            .child(button(chip("FolderOpen","이 폴더만 탐색",c),"goto-here",c,cx,Self::browse_address))
                            .child(button(chip("Folders", "로컬 서재로 열기", c), "goto-local", c, cx, Self::connect_path)));
                }
                let history = self.path_history();
                body = body.child(sep()).child(row().w_full().pl(px(6.)).child(label("최근 이동 경로", 12., 630., c.muted))
                    .child(grow()).when(!history.is_empty(), |v| v.child(button(chip("X", "기록 지우기", c),
                        "clear-goto", c, cx, |s,_,cx| {
                            s.edit_history(shared::recents::Edit::clear(s.path_history()),cx);
                            s.navigation.cursor = None;
                        }))));
                for (i, path) in history.iter().enumerate() {
                    let chosen = path.clone();
                    body = body.child(button(row().w_full().h(px(30.)).px(px(7.)).gap(px(9.)).rounded(px(7.))
                        .when(self.navigation.cursor == Some(i), |n| n.bg(rgb(c.tint))).child(icon("History", 14., c.muted))
                        .child(line(path.to_string_lossy().to_string(), 12., 520., c.ink)),
                        ("history-path", i), c, cx, move |s,w,cx| s.goto(chosen.clone(), w, cx)));
                }
            }
            _ => return self.extra_options(menu, window, cx),
        }
        body
    }
}

impl Desk {
    fn extra_options(&self, menu: Menu, window: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut body = col().flex_none().w_full().gap(px(3.));
        match menu {
            Menu::AuthorAuto => return self.author_automation(cx),
            Menu::Contributors(id) => return self.contributor_list(id,cx),
            Menu::DeleteFiles => return self.delete_view(cx),
            Menu::EditBook(id) => {
                body = body.p(px(8.)).gap(px(10.))
                    .child(line(self.lib.books[id].name(), 12., 540., c.muted));
                for (index, name) in ["제목", "저자", "장르", "출판사", "평점"].into_iter().enumerate() {
                    let input = self.fields[index].clone();
                    body = body.child(row().w_full().gap(px(10.))
                        .child(label(name, 12.5, 600., c.ink).w(px(53.)).flex_none())
                        .child(row().flex_1().min_w_0().p(px(9.)).bg(rgb(c.soft)).rounded(px(7.))
                            .border_1().border_color(rgb(c.line)).child(input)));
                }
                body = body.child(label(self.form_error.clone().unwrap_or_else(|| if self.lib.shared.is_some() {
                    "두 앱의 서재 DB에 저장합니다. 책 파일은 유지됩니다.".into()
                } else { "이 앱의 서재에 저장합니다. 원본 파일은 유지됩니다.".into() }),
                    12., 520., if self.form_error.is_some() { c.accent } else { c.muted }));
                let mut actions = row().w_full().gap(px(8.));
                if self.lib.original_details.contains_key(&id) {
                    actions = actions.child(button(chip("RotateCcw", "원래 값 불러오기", c), "reset-details", c, cx,
                        move |s, w, cx| s.fill_details(id, true, w, cx)));
                }
                body = body.child(actions.child(grow())
                    .child(button(outline(c).child(label("취소", 12., 560., c.muted)), "cancel-details", c, cx,
                        |s, w, cx| { s.menu = Menu::None; s.focus.focus(w, cx); }))
                    .child(button(chip("Save", "저장", c), "save-details", c, cx,
                        move |s, w, cx| s.save_details(id, w, cx))));
            }
            Menu::ClearDuplicates=>return self.confirm_clear_duplicates(cx),
            Menu::Duplicates => return self.duplicate_options(cx),
            Menu::FileCheck => return self.file_options(cx),
            Menu::ImportNotes => {
                let Some(batch) = &self.annotation_batch else {
                    return body.child(hint("현재 서재와 기존 주석을 대조하고 있습니다.", c));
                };
                let counts = &batch.counts;
                if counts.books == 0 {
                    return body.child(hint("현재 서재의 책과 일치하는 기존 책갈피와 강조를 찾지 못했습니다.", c));
                }
                body = body
                    .child(label(crate::interface::translated!("도서 {}권 · 책갈피 {}개 · 강조 {}개", counts.books, counts.bookmarks,
                        counts.highlights), 16., 720., c.ink).p(px(12.)))
                    .child(hint("현재 서재의 기록에 새 항목만 추가합니다. 원본은 유지됩니다. 쪽 구성이 다른 책은 본문을 찾아 위치를 맞춥니다.", c))
                    .when(counts.skipped > 0, |n| n.child(label(crate::interface::translated!("읽을 수 없는 기록 {}개 제외", counts.skipped),
                        12., 570., c.muted).px(px(9.))))
                    .child(item(0, "TextQuote", "새 주석만 가져오기", false, c, cx, Self::import_annotations));
            }
            Menu::NoteFilter(kind) => return self.note_options(kind, window, cx),
            Menu::DeleteNote(ix) => return self.deletion_confirmation(ix,cx),
            Menu::CopyNote => {
                body = body.child(hint("클립보드에서 확인할 수 없습니다. 아래 문장을 선택해 복사하세요.",c))
                    .child(TextInput::padded(&self.editor, row().h(px(40.)).w_full().px(px(10.))
                        .rounded(px(7.)).border_1().border_color(rgb(c.accent))));
            }
            Menu::NoteExport => {
                for (i,name) in ["Markdown (.md)","스프레드시트 (.csv)","JSON (.json)"].into_iter().enumerate() {
                    body = body.child(item(i,"FileText",name,false,c,cx,move |s,w,cx|s.export_notes(i,w,cx)));
                }
            }
            Menu::Note(ix) => {
                let Some((id, note)) = self.lib.notes.get(ix) else { return body };
                let id = *id;
                body = body
                    .child(div().p(px(17.)).text_size(px(16.)).line_height(px(27.)).child(note.text.clone()))
                    .child(
                        label(
                            format!("{} · {} · {}", self.lib.books[id].title, note.label(), note.date),
                            12.,
                            530.,
                            c.muted,
                        )
                        .px(px(15.)),
                    )
                    .when(self.lib.local, |n| n.child(item(1, "BookOpen", "이 위치에서 읽기", false, c, cx,
                        move |s, w, cx| s.read_note(ix, w, cx))))
                    .child(item(2, "Copy", "문장 복사", false, c, cx, move |s,w,cx| s.copy_note(ix,w,cx)))
                    .when(self.lib.local, |node| node.child(item(3, "Trash2", "주석 삭제", false, c, cx,
                        move |s,w,cx| s.ask_delete_note(ix,w,cx))))
                    .child(item(0, "Info", "책 정보", false, c, cx, move |s, w, cx| {
                        s.pop(Menu::Book(id), w, cx)
                    }));
            }
            Menu::Book(id) => {
                let b = &self.lib.books[id];
                let summary = self.lib.summary(id)
                    .unwrap_or_else(|| format!("{} · {}", self.lib.folders[b.folder].name, b.date()));
                let mut details = col()
                    .flex_1()
                    .gap(px(6.))
                    .child(line(b.title.clone(), 21., 740., c.ink))
                    .child(line(b.credit(), 13., 590., c.muted))
                    .child(line(format!("{}  ·  {}", b.name(), bytes(b.size)), 12., 520., c.muted))
                    .child(
                        div()
                            .max_h(px(61.))
                            .overflow_hidden()
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .child(summary),
                    );
                if b.percent > 0 {
                    let (position, percent) = self.lib.progress_label(id);
                    details = details
                        .child(line(
                            format!("{position}  ·  {percent}%"),
                            12.,
                            630.,
                            c.accent,
                        ))
                        .child(percentage(percent, 220., 4., c.accent, (c.line << 8) | 255));
                }
                body = body
                    .child(
                        row()
                            .w_full()
                            .gap(px(19.))
                            .p(px(13.))
                            .child(click(self.book_cover(id,119.,179.,7.).relative().shadow(shadow(0x102a3d22,4.,9.))
                                .child(self.preview.anchor()),"info-cover",cx,move|s,w,cx|s.preview_cover(id,cover::Source::Book,w,cx)))
                            .child(details),
                    )
                    .child(hairline(c.line));
                let mut actions=row().w_full().p(px(8.)).gap(px(7.));
                if let Some(path)=self.lib.path(id) {
                    if reading::supported(&path) {
                        actions=actions.child(button(chip(if audio::supports(&path) {"Headphones"} else {"BookOpen"},
                            if b.percent>0 && b.percent<100 {"이어 읽기"} else {"열기"},c),"info-read",c,cx,
                            move |s,w,cx| {s.menu=Menu::None; s.read(id,w,cx);}));
                    }
                    if id<self.lib.registered().len() {
                        actions=actions.child(button(chip("Star","평점 편집",c),"info-rate",c,cx,
                            move |s,w,cx|s.rate_book(id,w,cx)))
                            .child(button(chip("Pencil","도서 정보 편집",c),"info-edit",c,cx,
                                move |s,w,cx|s.edit_book(id,w,cx)));
                    }
                }
                return body.child(actions.child(grow())
                    .child(button(chip("EllipsisVertical","더보기",c),"info-context",c,cx,
                        move |s,w,cx|s.pop(Menu::DetailActions(id),w,cx))))
                    .child(self.about_book(id,cx).px(px(10.)));
            }
            Menu::ClearHistory => {
                let option = |text| outline(c).h(px(34.)).min_w(px(76.)).child(label(text, 12., 550., c.ink));
                body = body.child(hint(reading::CONFIRM, c))
                    .child(row().w_full().gap(px(8.)).p(px(8.)).child(grow())
                        .child(button(option("아니오"), "history-no", c, cx, |s, w, cx| {
                            s.menu = Menu::None;
                            s.restore_control(false, w, cx);
                        }))
                        .child(button(option("예"), "history-yes", c, cx, |s, w, cx| {
                            s.menu = Menu::None;
                            s.clear_history(w, cx);
                        })));
            }
            _ => {}
        }
        body
    }
}
