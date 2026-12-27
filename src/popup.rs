use super::*;

mod browse;
pub(crate) use browse::heading as menu_heading;
mod context;
mod collections;
mod question;
pub(crate) use question::yes_no;
mod transition;
pub(crate) use transition::Transition;
pub(crate) use context::context_item;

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

    pub fn popup(&mut self, window: &mut Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let menu = self.menu;
        if menu==Menu::Preferences{return self.preferences_view(cx);}
        if self.discovery_present() { return self.metadata_results_window(window, cx); }
        if self.result_open(){return self.result_window(cx);}
        if menu == Menu::Writer { return self.writer_window(window, cx); }
        if matches!(menu,Menu::Help|Menu::About){return self.guide_window(cx);}
        let (title, width, modal, estimate): (&str, f32, bool, f32) = match menu {
            Menu::Language=>("언어 변경",172.,false,150.),
            Menu::Registry=>("환경 설정   /   라이브러리",720f32.min(self.width-30.),true,633.),
            Menu::Root(_)=>("라이브러리",interface::size(246.).clamp(246., 330.),false,324.),
            Menu::RootLists(_) | Menu::AddTo(..)=>("추가",interface::size(217.).max(217.),false,135.),
            Menu::RootTools(_) | Menu::SendTo(..)=>("파일 도구",interface::size(254.).max(254.),false,236.),
            Menu::DetailActions(_)=>("도서 작업", if interface::current() == 0 { 161. } else { 248. } * interface::scale().max(1.), false, 252.),
            Menu::Scan(_,metadata)=>(if metadata {"메타데이터 최적화"} else {"라이브러리 갱신"},457.,true,410.),
            Menu::Libraries => ("라이브러리 열기", 428., true, 516.),
            Menu::Palette => return self.appearance_menu(cx),
            Menu::Update => return self.update_view(cx),
            Menu::Commands => {
                let card = self.controls(keyboard::Area::Options, |s| s.command_screen(window, cx));
                return row().absolute().top_0().left_0().size_full().items_start().justify_center()
                    .pt(px((self.height * 0.11).clamp(18., 112.)))
                    .child(div().absolute().top_0().left_0().size_full().occlude()
                        .child(crate::style::backdrop(c.scrim(), 4.))
                        .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                            s.menu = Menu::None;
                            s.focus.focus(w, cx);
                            cx.stop_propagation();
                            cx.notify();
                        })))
                    .child(self.keys.wrap_dialog(card));
            }
            Menu::MetadataScope => ("메타데이터 분석 범위", 458., true, 245.),
            Menu::ArchivePattern => ("파일명 패턴",self.keys.anchor().map_or(299.,|r|f32::from(r.size.width)),false,187.),
            Menu::ArchiveSource => ("원본 파일", interface::size(170.).clamp(170.,222.),false,119.),
            Menu::ArchiveName => return self.archive_name_window(window, cx),
            Menu::ArchiveConfirm=>("내부 파일명 변경",480.,true,370.),
            Menu::MetaPick | Menu::MetaSources | Menu::MetaPictures => return self.metadata_select_window(window,cx),
            Menu::MetaSearch | Menu::MetaCover => return self.metadata_results_window(window, cx),
            Menu::MetaFilters => return self.metadata_filter_window(window, cx),
            Menu::MetaArtwork=>("현재 표지",574f32.min(self.width-28.),true,765.),
            Menu::MetaRemove(_) | Menu::MetaReset => ("경고", 454., true, 184.),
            Menu::OrgFolders => ("일괄 폴더명",interface::size(150.),false,117.),
            Menu::OrgRules => ("일괄 파일명",interface::size(if interface::current() == 0 { 184. } else { 256. }),false,292.),
            Menu::TxtConfirm=>("저장하지 않은 변경",470.,true,240.),
            Menu::TxtFind | Menu::TxtSymbols(_) => return self.cleaner_window(window, cx),
            Menu::ToolChoice(kind) => ("", self.tool_dropdown_width(kind, self.keys.anchor().map_or(220., |r| f32::from(r.size.width))), false, 244.),
            Menu::ToolReceive=>("작업 목록에 추가",514.,true,268.),
            Menu::ArtHelp | Menu::ArtNames(_) => return self.art_help_window(cx),
            Menu::ArtRemote=>("웹 이미지 가져오기",468.,true,275.),
            Menu::DropReport => ("열 수 없는 항목", 528., true, 474.),
            Menu::WorkReport => ("분석에서 제외한 항목", 528., true, 550.),
            Menu::ClearWork => ("작업 목록을 비울까요?", 420., true, 212.),
            Menu::Sort => ("정렬 기준", 183., false, 328.),
            Menu::Group => ("그룹화", 172., false, 348.),
            Menu::GroupList => ("그룹 이동", 432., true, 506.),
            Menu::Genres => ("태그 검색", 756f32.min(self.width - 24.), true, 663.),
            Menu::Filter => ("필터", 278., false, 313.),
            Menu::Scope => ("검색 위치", 169., false, 82.),
            Menu::Target => ("검색 범위", 169., false, 116.),
            Menu::Index => ("내용 검색 인덱스", 568., true, 640.),
            Menu::RecentOptions(field) => (field.title(self.browser.route), field.width(), false, 342.),
            Menu::Initials => ("초성 필터", 222., false, 119.),
            Menu::More => ("더보기", 172., false, 249.),
            Menu::Layouts => ("레이아웃 관리", if self.table.saved.named.is_empty() { 172. } else { 240. }, false, 117.),
            Menu::SaveLayout => (if self.keys.opened_by_layout_editor() { "레이아웃 추가" } else { "현 레이아웃 저장" }, 420., true, 214.),
            Menu::ReplaceLayout => ("현 레이아웃 저장", 420., true, 214.),
            Menu::RemoveLayout => ("레이아웃 삭제", 420., true, 214.),
            Menu::MissingVolumes => ("누락 권수 확인", 552., true, 482.),
            Menu::Columns | Menu::LayoutChoice(_) => {
                let picker = matches!(menu, Menu::LayoutChoice(_));
                let card = self.controls(if picker { keyboard::Area::Parent } else { keyboard::Area::Options },
                    |s| s.layout_options(cx));
                let mut area = center().absolute().left_0().top_0().size_full()
                    .child(div().absolute().size_full().occlude().child(crate::style::backdrop(c.scrim(), 4.))
                        .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                            s.menu = Menu::None;
                            s.focus.focus(w, cx);
                            cx.stop_propagation();
                            cx.notify();
                        })))
                    .child(self.keys.wrap_dialog(card));
                if let Menu::LayoutChoice(field) = menu {
                    let content = self.controls(keyboard::Area::Options, |s| s.layout_choices(field, cx));
                    let width = self.keys.anchor().map_or(218., |r| f32::from(r.size.width).max(184.));
                    area = area.child(self.context_popup(content, width, cx));
                }
                return area;
            }
            Menu::Search => ("최근 검색어", 358., false, 357.),
            Menu::Book(_) => ("도서 정보", 536., true, 678.),
            Menu::AuthorEdit(id) => {
                return self.controls(keyboard::Area::Options, |s| s.author_dialog(id, window, cx));
            }
            Menu::AuthorAuto => ("저자 자동 조회",458.,true,344.),
            Menu::Contributors(_) => ("저자 선택", 388., true, 448.),
            Menu::Rating(_) => ("평점 편집", 424., true, 508.),
            Menu::EditBook(_) => ("도서 정보 편집", 486., true, 464.),
            Menu::Collection(_) => ("컬렉션 관리", interface::size(148.).max(148.), false, 96.),
            Menu::PickCollection | Menu::NewCollection | Menu::RenameCollection(_) | Menu::RemoveCollection(_) => {
                let card = self.controls(keyboard::Area::Options, |s| s.collection_window(cx));
                return center().absolute().left_0().top_0().size_full()
                    .child(div().absolute().size_full().occlude().bg(rgba(0x00000080)))
                    .child(self.keys.wrap_dialog(card));
            }
            Menu::Note(_) => ("내가 남긴 문장", 506., true, 488.),
            Menu::NoteBooks => ("주석을 남긴 도서",394.,true,600.),
            Menu::DeleteNote(_) => ("이 주석을 삭제할까요?",425.,true,399.),
            Menu::NoteExport => ("주석 내보내기",340.,true,253.),
            Menu::CopyNote => ("문장 직접 복사",484.,true,233.),
            Menu::ImportNotes => ("기존 책갈피와 강조 가져오기", 458., true, 326.),
            Menu::ClearDuplicates=>("저장한 중복 검사 결과를 비울까요?",431.,true,212.),
            Menu::Duplicates => ("파일명 중복 검사", 614., true, 545.),
            Menu::FileCheck => ("서재 파일 연결 검사", 628., true, 548.),
            Menu::Context(_) | Menu::FolderContext(..) => ("도서 작업", interface::size(234.).max(234.), false, 620.),
            Menu::Folders => ("폴더 탐색", 302., false, 536.),
            Menu::Rename => self.rename_size(),
            Menu::MoveFiles => (self.move_title(),820f32.min(self.width-48.),true,698.),
            Menu::DeleteFiles => (self.delete_title(),552.,true,564.),
            Menu::GoTo => ("경로 이동", 555., true, 473.),
            Menu::LibraryDisplay=>("라이브러리 표시",interface::size(183.).max(183.),false,340.),
            Menu::Section => ("모아보기", 240., false, 410.),
            Menu::ReadingStatus => ("읽기 상태 변경", 384., true, 330.),
            Menu::ForgetReading => ("선택한 기록 제거", 404., true, 260.),
            Menu::ClearHistory => ("전체 읽기 기록 비우기", 424., true, 296.),
            _ => ("BookManager · GPUI", 390., true, 245.),
        };
        let max_height = estimate.min(self.height - 55.);
        let left =
            if menu == Menu::Search { self.width - width - 117. } else { f32::from(self.popup_origin.x) - 10. };
        let top = if menu == Menu::Search {
            109. + self.search_extra()
        } else {
            (f32::from(self.popup_origin.y) + 15.).clamp(12., self.height - max_height - 10.)
        };
        let close = || button(square("X", c), "close", c, cx, |s, w, cx| {
            if s.find.index.busy() || s.saving_catalog { return; }
            if matches!(s.menu, Menu::MetaRemove(_) | Menu::MetaReset) { s.cancel_metadata_question(w,cx); return; }
            if s.close_discovery(w,cx) || s.close_writer_window(w,cx) {return;}
            s.menu = Menu::None;
            s.focus.focus(w, cx);
        });
        let (close,clear,content)=if menu.common_dialog() {
            self.controls(keyboard::Area::Options,|s|(close(),None,s.options(menu,cx)))
        } else if menu.dropdown() || menu==Menu::Search {
            let (clear,content)=self.controls(keyboard::Area::Options,|s| {
                let clear=(menu==Menu::Search && !s.lib.searches.is_empty()).then(||
                    button(chip("X","기록 지우기",c),"clear-searches",c,cx,|s,w,cx| {
                        s.edit_history(shared::recents::Edit::forget(s.lib.searches.clone()),cx);
                        s.query_field().focus_handle(cx).focus(w,cx);
                        cx.notify();
                    }));
                (clear,s.options(menu,cx))
            });
            (close(),clear,content)
        } else {(close(),None,self.options(menu,cx))};
        if menu.browse_dropdown() {
            let localized = if interface::current() == 0 { width } else { width.max(222.) };
            return self.context_popup(content, localized * interface::scale().max(1.), cx);
        }
        if menu.surface() {
            return self.context_popup(content, width, cx);
        }
        let heading = row()
            .h(px(41.))
            .flex_none()
            .w_full()
            .pl(px(9.))
            .child(label(title, 14., 690., c.ink))
            .when(menu==Menu::Search,|n|n.child(label(format!("{}/20",self.lib.searches.len()),11.,560.,c.muted).ml(px(6.))))
            .child(grow())
            .children(clear)
            .when(!self.find.index.busy() && !self.saving_catalog, |n| n.child(close));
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
                    .when(menu.dropdown() || menu.common_dialog() || menu==Menu::Search,|n|n.track_scroll(&self.keys.scroll))
                    .w_full()
                    .max_h(px(max_height - 64.))
                    .overflow_y_scroll()
                    .child(content),
            );
        let mut area = center().absolute().left_0().top_0().size_full();
        if menu == Menu::Search {
            area = area.child(div().absolute().left_0().right_0().top(px(107. + self.search_extra())).bottom_0().occlude().on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| {
                    s.menu = Menu::None;
                    s.focus.focus(w, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            ));
        } else {
            area = area.child(
                div().absolute().size_full().occlude().when(modal, |n| n.child(crate::style::backdrop(c.scrim(), 4.))).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, _, w, cx| {
                        if s.find.index.busy() || s.saving_catalog { cx.stop_propagation(); return; }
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
                .offset(point(px(0.),px(5.))).snap_to_window_with_margin(px(9.)).child(popup))
        } else {
            area.child(popup.absolute().left(px(left.clamp(10., self.width - width - 10.))).top(px(top)))
        }
    }

    fn context_pane(&self, menu: Menu, content: Div, width: f32, scroll: &ScrollHandle) -> Div {
        let c = self.c;
        let root = matches!(menu, Menu::Root(_) | Menu::DetailActions(_));
        let mut shadows = shadow(0x08152c26, 16., 60.);
        shadows.extend(shadow(0x08152c12, 3., 12.));
        let workspace = menu.archive_dropdown() || matches!(menu, Menu::ArchiveSource | Menu::ToolChoice(_));
        if workspace || menu.browse_dropdown() { shadows = c.floating_shadow(); }
        let padding = if workspace || matches!(menu, Menu::Scope | Menu::Target | Menu::RecentOptions(_)) { 6. } else { 8. };
        let width = width.min(self.width - 16.);
        let closing = self.menu == Menu::None;
        let mut pane = col().relative().w(px(width)).bg(rgb(c.card)).when(!closing, |n| n.occlude())
            .border_1().border_color(rgb(if root { mix(c.card, c.ink, 0.17) } else { c.line }))
            .when_else(menu.browse_dropdown() || workspace, |n| n.rounded(if workspace { c.round(8.).min(px(10.)) } else { c.round(10.) }).p(px(padding)), |n|
                n.rounded(px(8.)).when_else(root, |n| n.p(px(7.)), |n| n.py(px(4.))))
            .shadow(shadows).child(col().id("context-items").w_full().max_h(px(self.height - 34.))
                .when_else(closing, |n| n.overflow_hidden(), |n| n.overflow_y_scroll().track_scroll(scroll))
                .child(content.when(closing, |n| n.relative().top(scroll.offset().y))));
        if !closing && menu.context_parent() {
            let bounds = self.keys.context_bounds.clone();
            pane = pane.child(canvas(move |r, _, _| bounds.set(Some(r)), |_, _, _, _| {})
                .absolute().size_full().top_0().left_0());
        }
        self.popup_transition.decorate(menu, pane, width)
    }

    fn context_popup(&mut self, content: Div, width: f32, cx: &Context<Self>) -> Div {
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
        let mut pane = self.context_pane(menu, content, width, &self.keys.scroll);
        if menu.toolbar_dropdown() || menu.archive_dropdown() || matches!(menu, Menu::ToolChoice(_)) || settings {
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
        let anchor = if let Some(parent) = self.parent_menu() {
            let content = self.controls(keyboard::Area::Parent, |s| s.options(parent.menu, cx));
            let size = self.keys.context_bounds.get().map_or(width, |r| f32::from(r.size.width));
            let host = self.context_pane(parent.menu, content, size, &parent.scroll)
                .on_mouse_move(cx.listener(Self::leave_flyout)).id("context-parent");
            area = area.child(anchored().position(parent.origin).snap_to_window_with_margin(px(8.)).child(host));
            let trigger = parent.trigger;
            let left = if trigger.right() + px(width + 10.) <= px(self.width) {
                trigger.right() + px(2.)
            } else { trigger.left() - px(width + 2.) };
            pane = pane.on_mouse_move(cx.listener(|s, _, _, _| s.keep_flyout()));
            anchored().position(point(left, trigger.top() - px(4.)))
        } else if menu == Menu::Language {
            let origin = self.keys.anchor().map_or(point(px(self.width - 51.), px(49.)),
                |r| point(r.right(), r.bottom() + px(menu.dropdown_gap())));
            anchored().position(origin).anchor(Anchor::TopRight)
        } else if settings {
            if let Some(button) = self.keys.anchor() {
                let height = if menu == Menu::LibraryDisplay { self.display_options_height() }
                    else { px(interface::row_height(32.) * 10. + interface::size(11.) * 1.44 + 28.) };
                let below = px(self.height) - button.bottom();
                if height + px(12.) > below && button.top() > below {
                    anchored().anchor(Anchor::BottomRight).attach(button, Anchor::TopRight).offset(point(px(0.), px(-4.)))
                } else {
                    anchored().anchor(Anchor::TopRight).attach(button, Anchor::BottomRight).offset(point(px(0.), px(4.)))
                }
            } else {
                anchored().anchor(Anchor::TopRight).position(self.popup_origin + point(px(0.), px(15.)))
            }
        } else if menu.organizer_dropdown() && self.keys.organizer_group_menu() && let Some(button) = self.keys.anchor() {
            anchored().anchor(Anchor::TopRight).attach(button, Anchor::BottomRight)
        } else if let Menu::ToolChoice(kind) = menu && let Some(button) = self.keys.anchor() {
            let height = self.tool_option_count(kind) as f32 * interface::row_height(30.) + 14.;
            if f32::from(button.bottom()) + height + 12. > self.height && button.top() > px(self.height) - button.bottom() {
                anchored().anchor(Anchor::BottomLeft).attach(button, Anchor::TopLeft).offset(point(px(0.), px(-4.)))
            } else {
                anchored().attach(button, Anchor::BottomLeft).offset(point(px(0.), px(4.)))
            }
        } else if let Some(target) = self.keys.anchor() {
            anchored().attach(target, Anchor::BottomLeft).offset(point(px(0.), px(menu.dropdown_gap())))
        } else {
            anchored().position(self.popup_origin)
        };
        area.child(anchor.snap_to_window_with_margin(px(8.)).child(pane))
    }

    fn options(&self, menu: Menu, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let lib = &self.lib;
        let mut body = col().flex_none().w_full().gap(px(2.));
        let sep = || hairline(c.line).my(px(5.));
        match menu {
            Menu::Registry=>return self.registry_screen(cx),
            Menu::Language=>return self.language_options(cx),
            Menu::Root(id)=>return self.root_options(id,cx),
            Menu::RootLists(id)=>return self.add_options(Entry::Folder(id),true,cx),
            Menu::AddTo(target, single)=>return self.add_options(target, single, cx),
            Menu::RootTools(id)=>return self.root_tool_options(id,cx),
            Menu::DetailActions(id)=>return self.detail_actions(id,cx),
            Menu::Scan(id,metadata)=>return self.scan_options(id,metadata,cx),
            Menu::LibraryDisplay=>return self.display_options(cx),
            Menu::Section => return self.link_options(cx),
            Menu::MetaArtwork|Menu::MetaRemove(_)|Menu::MetaReset=>return self.metadata_dialog(menu,cx),
            Menu::OrgFolders|Menu::OrgRules=>return self.organizer_dialog(menu,cx),
            Menu::ArchivePattern|Menu::ArchiveSource|Menu::ArchiveConfirm=>return self.archive_dialog(menu,cx),
            Menu::ToolChoice(kind) => return self.tool_choices(kind, cx),
            Menu::TxtConfirm=>return self.cleaner_dialog(menu,cx),
            Menu::ToolReceive|Menu::ArtRemote=>return self.tool_dialog(menu,cx),
            Menu::DropReport=>return self.drop_report(cx),
            Menu::MetadataScope|Menu::WorkReport|Menu::ClearWork=>return self.work_dialog(menu,cx),
            Menu::More => return self.more_options(cx),
            Menu::Layouts => return self.layout_menu(cx),
            Menu::SaveLayout | Menu::RemoveLayout | Menu::ReplaceLayout => return self.preset_prompt(cx),
            Menu::MissingVolumes => return self.missing_dialog(cx),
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
            Menu::SendTo(target, single) => return self.folder_tools(col().w_full().flex_none(), target, single, cx),
            Menu::FolderContext(id, single) => return self.shelf_context(Entry::Folder(id), single, cx),
            Menu::Context(id) => return self.shelf_context(Entry::Book(id), false, cx),
            Menu::Folders => {
                body = body.child(item(100_001, "FolderOpen", "경로 이동    ⌘ L", false, c, cx, Self::edit_path));
                let folders = if let Route::Folder(id) = b.route { &lib.folders[id].children } else { &lib.roots };
                for (i, &child) in folders.iter().enumerate() {
                    body = body.child(item(i, "Folder", lib.folders[child].name.clone(), false, c, cx,
                        move |s, w, cx| s.go(Route::Folder(child), w, cx)));
                }
            }
            Menu::Sort => return self.sort_options(cx),
            Menu::GroupList => return self.group_list(cx),
            Menu::Group => return self.group_options(cx),
            Menu::Filter => return self.filter_options(cx),
            Menu::Initials => return self.initial_options(cx),
            Menu::RecentOptions(field) => return self.recent_options(field, cx),
            Menu::Genres => return self.tag_options(cx),
            Menu::Index => return self.index_options(cx),
            Menu::Target | Menu::Scope => return self.search_choices(menu == Menu::Scope, cx),
            Menu::GoTo => {
                body = body.p(px(6.)).gap(px(6.))
                    .child(row().w_full().gap(px(8.)).child(row().flex_1().min_w_0().p(px(9.))
                        .bg(rgb(c.soft)).rounded(px(7.)).border_1().border_color(rgb(c.accent))
                        .child(self.address.clone()))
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
            Menu::Search => {
                if lib.searches.is_empty() {
                    body = body.child(hint("검색어를 입력한 뒤 Enter를 누르세요.", c));
                }
                for (i, q) in lib.searches.iter().enumerate() {
                    let query = q.clone();
                    let removed = q.clone();
                    body = body.child(row().w_full().child(div().flex_1().min_w_0().child(item(i, "History", q.clone(), false, c, cx, move |s, w, cx| {
                        s.apply_search(query.clone(), w, cx)
                    }))).child(button(square("X", c), ("remove-search", i), c, cx, move |s,w,cx| {
                        s.edit_history(shared::recents::Edit::forget(vec![removed.clone()]),cx);
                        s.query_field().focus_handle(cx).focus(w, cx);
                    })));
                }
            }
            _ => return self.extra_options(menu, cx),
        }
        body
    }
}

impl Desk {
    fn extra_options(&self, menu: Menu, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut body = col().flex_none().w_full().gap(px(3.));
        match menu {
            Menu::AuthorAuto => return self.author_automation(cx),
            Menu::Contributors(id) => return self.contributor_list(id,cx),
            Menu::Rename => return self.rename_view(cx),
            Menu::MoveFiles => return self.move_view(cx),
            Menu::DeleteFiles => return self.delete_view(cx),
            Menu::Rating(id) => return self.rating_dialog(id,cx),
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
            Menu::Collection(i) => return self.collection_actions(i, cx),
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
            Menu::NoteBooks => return self.annotated_books(cx),
            Menu::DeleteNote(ix) => return self.deletion_confirmation(ix,cx),
            Menu::CopyNote => {
                body = body.child(hint("클립보드에서 확인할 수 없습니다. 아래 문장을 선택해 복사하세요.",c))
                    .child(row().h(px(40.)).w_full().px(px(10.)).rounded(px(7.)).border_1().border_color(rgb(c.accent))
                        .child(self.editor.clone()));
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
            Menu::ReadingStatus => {
                body = body.child(label(crate::interface::translated!("선택한 도서 {}권 · 하위 폴더 포함",
                    number(self.progress_targets.len())), 13., 650., c.ink).p(px(10.)))
                    .child(hint("두 앱의 읽기 위치에 적용합니다. 책 파일과 책갈피, 강조, 누적 독서 시간은 남습니다.", c))
                    .child(hairline(c.line));
                for (i, (icon, title, action)) in [
                    ("Check", "읽음으로 표시", shared::Update::Read),
                    ("RotateCcw", "진행률 초기화", shared::Update::Reset),
                ].into_iter().enumerate() {
                    body = body.child(item(i, icon, title, false, c, cx, move |s,w,cx| s.change_progress(action, w, cx)));
                }
                body = body.child(item(2, "History", "최근 읽음에서 기록 제거…", false, c, cx, |s,w,cx| {
                    s.pop(Menu::ForgetReading, w, cx);
                })).child(item(3, "X", "취소", false, c, cx, |_, _, _| {}));
            }
            Menu::ForgetReading | Menu::ClearHistory => {
                let all = menu == Menu::ClearHistory;
                let count = self.history_reset.as_ref().map_or(self.progress_targets.len(), shared::History::count);
                body = body.child(label(crate::interface::translated!("{} {}건", interface::tr(if all { "전체 기록" } else { "선택한 도서" }), number(count)),
                    14., 680., c.ink).p(px(10.)))
                    .when(all, |v| v.child(hint("화면에 보이는 최근 50건 외에도 기존 DB의 모든 책과 오디오북 기록에 적용합니다.", c)))
                    .child(hint("두 앱의 최근 읽음과 이어 읽기 위치가 사라집니다. 실제 파일, 책갈피, 강조, 누적 독서 시간과 월별 완독 통계는 남습니다.", c))
                    .child(hairline(c.line))
                    .child(item(0, "X", "취소", false, c, cx, |_,_,_| {}))
                    .child(item(1, "Trash2", if all { "전체 읽기 기록 비우기" } else { "선택한 기록만 제거" },
                        false, c, cx, move |s,w,cx| {
                            if all { s.clear_history(w, cx); }
                            else { s.change_progress(shared::Update::Forget, w, cx); }
                        }));
            }
            _ => {}
        }
        body
    }
}
