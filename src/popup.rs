use super::*;
use std::collections::BTreeSet;

fn reveal_title()->&'static str {
    if cfg!(target_os="macos") {"Finder에서 보기"}else if cfg!(windows) {"탐색기에서 보기"}else{"파일 위치 보기"}
}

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

    fn open_containing_directory(&mut self,path:PathBuf,cx:&mut Context<Self>) {
        let simulate=self.automated;
        let task=cx.background_spawn(async move {
            let (actual,info)=leaf::book_file::locate(&path)?;
            anyhow::ensure!(info.is_file());
            launch::folder(actual.parent().ok_or_else(||anyhow::anyhow!("상위 폴더 없음"))?,simulate)
        });
        cx.spawn(async move|s,cx|{
            if task.await.is_err(){
                let _=s.update(cx,|s,cx|s.notice(notice::Tone::Error,"파일 위치를 확인할 수 없습니다. 저장소 연결과 파일명을 확인하세요.",cx));
            }
        }).detach();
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

    pub fn popup(&mut self, _: &mut Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let menu = self.menu;
        if menu==Menu::Preferences{return self.preferences_view(cx);}
        if self.result_open(){return self.result_window(cx);}
        if matches!(menu,Menu::Help|Menu::About){return self.guide_window(cx);}
        let (title, width, modal, estimate): (&str, f32, bool, f32) = match menu {
            Menu::Language=>("언어",216.,false,196.),
            Menu::Registry=>("환경 설정   /   라이브러리",720f32.min(self.width-30.),true,633.),
            Menu::Root(_)=>("라이브러리",289.,false,534.),
            Menu::RootLists(_)=>("목록에 추가·제외",273.,false,205.),
            Menu::RootTools(_)=>("파일 도구",273.,false,236.),
            Menu::DetailActions(_)=>("도서 작업",273.,false,365.),
            Menu::Scan(_,metadata)=>(if metadata {"메타데이터 최적화"} else {"라이브러리 갱신"},457.,true,410.),
            Menu::Libraries => ("라이브러리 열기", 428., true, 516.),
            Menu::Palette => return self.appearance_menu(cx),
            Menu::Update => ("업데이트 확인", 458., true, 260.),
            Menu::Commands => ("전체 메뉴", 548., true, 618.),
            Menu::MetadataScope => ("메타데이터 분석 범위", 458., true, 245.),
            Menu::ArchivePattern=>("이름 패턴",248.,false,255.),
            Menu::ArchiveSettings=>("압축 설정",500.,true,468.),
            Menu::ArchiveSource=>("원본 파일",240.,false,178.),
            Menu::ArchiveName=>("압축 파일 이름 변경",506.,true,220.),
            Menu::ArchiveConfirm=>("내부 파일명 변경",480.,true,370.),
            Menu::MetaPick=>("항목 선택",396.,true,540.),
            Menu::MetaSearch=>("메타데이터 검색",1180f32.min(self.width-40.),true,(self.height*0.90).max(780.)),
            Menu::MetaSources=>("검색원 선택",320.,true,580.),
            Menu::MetaFilters=>("메타데이터 검색 설정",632f32.min(self.width-30.),true,678.),
            Menu::MetaPictures=>("내부 이미지 선택",914f32.min(self.width-28.),true,694.),
            Menu::MetaArtwork=>("현재 표지",574f32.min(self.width-28.),true,765.),
            Menu::MetaCover=>("표지 미리보기",528f32.min(self.width-30.),true,790.),
            Menu::MetaRemove(_)=>("그룹 제외",430.,true,216.),
            Menu::MetaReset=>("시리즈 초기화",466.,true,225.),
            Menu::MetaSave(_)=>("메타데이터 저장",500.,true,330.),
            Menu::OrgRules=>("작업 규칙",236.,false,445.),
            Menu::OrgPath=>("저장 경로 수정",580.,true,235.),
            Menu::OrgConfirm=>("압축 평탄화 실행",538.,true,392.),
            Menu::Writer=>self.writer_modal(),
            Menu::TxtConfirm=>("저장하지 않은 변경",470.,true,240.),
            Menu::TxtFind=>("찾기 및 바꾸기",760f32.min(self.width-32.),true,484.),
            Menu::TxtSymbols(emoji)=>(if emoji {"이모지 삽입"} else {"특수문자 삽입"},742f32.min(self.width-32.),true,625.),
            Menu::TxtPresets=>("설정 묶음",524.,true,540.),
            Menu::EpubSize(_)=>("이미지별 설정",440.,true,310.),
            Menu::EpubChoices(i)=>(["자료 종류","처리 대상","자료 정렬","책 표시","작업 목록 정렬"][i],183.,false,274.),
            Menu::EpubReview=>("EPUB 분석 확인사항",620.,true,480.),
            Menu::CbzLog(errors)=>(if errors {"검사에서 제외된 경로"} else {"장르·태그 작업 결과"},690.,true,560.),
            Menu::CbzRecovery=>("중단된 작업 확인",690.,true,552.),
            Menu::CbzResolve(_)=>("중단된 파일 확인 및 복구",552.,true,342.),
            Menu::ToolLeave=>("파일 도구 닫기",480.,true,235.),
            Menu::OptimizeEdit(_)=>("파일명 직접 수정",547.,true,272.),
            Menu::OptimizeConfirm(undo)=>(if undo {"최근 파일명 변경 취소"} else {"파일명 변경 확인"},533.,true,312.),
            Menu::OptimizeClear=>("검사 목록 비우기",440.,true,250.),
            Menu::ToolReceive=>("작업 목록에 추가",514.,true,268.),
            Menu::ArtGroup(_)=>("그룹 제외",468.,true,230.),
            Menu::ArtImage(_)=>("표지 미리보기",570f32.min(self.width-34.),true,790.),
            Menu::ArtGallery=>("내부 이미지 선택",912f32.min(self.width-32.),true,718.),
            Menu::ArtRemote=>("웹 이미지 가져오기",468.,true,275.),
            Menu::ArtSources=>("표지 검색원",456.,true,568.),
            Menu::ArtSave=>("표지 저장",558.,true,378.),
            Menu::DropReport => ("열 수 없는 항목", 528., true, 474.),
            Menu::WorkReport => ("분석에서 제외한 항목", 528., true, 550.),
            Menu::ClearWork => ("작업 목록을 비울까요?", 420., true, 212.),
            Menu::Settings => ("화면 설정", 319., false, 506.),
            Menu::Sort => ("정렬", 225., false, 378.),
            Menu::Group => ("그룹화", 206., false, 212.),
            Menu::GroupList => ("그룹 이동", 432., true, 506.),
            Menu::Genres => ("태그 검색", 756f32.min(self.width - 24.), true, 663.),
            Menu::Filter => ("도서 필터", 248., false, 452.),
            Menu::Scope => ("검색 범위", 232., false, 214.),
            Menu::Target => ("검색 대상", 230., false, 245.),
            Menu::Index => ("내용 검색 인덱스", 568., true, 640.),
            Menu::Format => ("파일 형식", 220., false, 422.),
            Menu::More => ("보기 설정", 270., false, 580.),
            Menu::Columns => ("컬럼과 레이아웃", 602., true, 682.),
            Menu::Search => ("최근 검색어", 358., false, 357.),
            Menu::Book(_) => ("도서 정보", 536., true, 678.),
            Menu::AuthorEdit(_) => ("저자 정보 편집", 734f32.min(self.width - 24.), true, 748.),
            Menu::AuthorAuto => ("저자 자동 조회",458.,true,344.),
            Menu::Contributors(_) => ("저자 선택", 388., true, 448.),
            Menu::Rating(_) => ("평점 편집", 424., true, 508.),
            Menu::EditBook(_) => ("도서 정보 편집", 486., true, 464.),
            Menu::PickCollection => ("컬렉션에 담기", 391., true, 473.),
            Menu::Collection(_) => ("컬렉션 관리", 362., true, 281.),
            Menu::NewCollection => ("새 컬렉션", 381., true, 224.),
            Menu::RenameCollection(_) => ("컬렉션 이름 변경", 381., true, 224.),
            Menu::RemoveCollection(_) => ("컬렉션 변경 확인", 398., true, 254.),
            Menu::Note(_) => ("내가 남긴 문장", 506., true, 488.),
            Menu::NoteBooks => ("주석을 남긴 도서",394.,true,600.),
            Menu::DeleteNote(_) => ("이 주석을 삭제할까요?",425.,true,399.),
            Menu::NoteExport => ("주석 내보내기",340.,true,253.),
            Menu::CopyNote => ("문장 직접 복사",484.,true,233.),
            Menu::ImportNotes => ("기존 책갈피와 강조 가져오기", 458., true, 326.),
            Menu::ClearDuplicates=>("저장한 중복 검사 결과를 비울까요?",431.,true,212.),
            Menu::Duplicates => ("파일명 중복 검사", 614., true, 545.),
            Menu::FileCheck => ("서재 파일 연결 검사", 628., true, 548.),
            Menu::Context(_) => ("도서 작업", 267., false, 569.),
            Menu::SendTo(_)=>("선택 항목 보내기",280.,false,448.),
            Menu::Folders => ("폴더 탐색", 302., false, 536.),
            Menu::Rename => self.rename_size(),
            Menu::MoveFiles => (self.move_title(),820f32.min(self.width-48.),true,698.),
            Menu::DeleteFiles => (self.delete_title(),552.,true,564.),
            Menu::GoTo => ("경로 이동", 555., true, 473.),
            Menu::LibraryDisplay=>("라이브러리 표시",256.,false,390.),
            Menu::Section => ("모아보기", 268., false, 446.),
            Menu::Goal => ("월간 목표", 376., true, 270.),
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
                div().absolute().size_full().occlude().when(modal, |n| n.bg(rgba(0x0a162844))).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, _, w, cx| {
                        if s.find.index.busy() || s.saving_catalog { cx.stop_propagation(); return; }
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
            Menu::RootLists(id)=>return self.single_lists(Entry::Folder(id),cx),
            Menu::RootTools(id)=>return self.root_tool_options(id,cx),
            Menu::DetailActions(id)=>return self.detail_actions(id,cx),
            Menu::Scan(id,metadata)=>return self.scan_options(id,metadata,cx),
            Menu::LibraryDisplay=>return self.display_options(cx),
            Menu::Section => return self.link_options(cx),
            Menu::Commands=>return self.command_screen(cx),
            Menu::MetaPick|Menu::MetaPictures|Menu::MetaArtwork|Menu::MetaSearch|Menu::MetaFilters|Menu::MetaSources|Menu::MetaCover|Menu::MetaSave(_)|Menu::MetaRemove(_)|Menu::MetaReset=>return self.metadata_dialog(menu,cx),
            Menu::OrgPath|Menu::OrgRules|Menu::OrgConfirm=>return self.organizer_dialog(menu,cx),
            Menu::ArchivePattern|Menu::ArchiveSettings|Menu::ArchiveSource|Menu::ArchiveName|
            Menu::ArchiveConfirm=>return self.archive_dialog(menu,cx),
            Menu::OptimizeEdit(_)|Menu::OptimizeConfirm(_)|Menu::OptimizeClear=>return self.optimizer_dialog(menu,cx),
            Menu::Writer=>return self.writer_dialog(cx),
            Menu::TxtConfirm|Menu::TxtFind|Menu::TxtSymbols(_)|Menu::TxtPresets=>return self.cleaner_dialog(menu,cx),
            Menu::EpubSize(_)|Menu::EpubReview|Menu::EpubChoices(_)=>return self.epub_dialog(menu,cx),
            Menu::CbzLog(_)|Menu::CbzRecovery|Menu::CbzResolve(_)=>return self.cbz_dialog(menu,cx),
            Menu::ToolLeave|Menu::ToolReceive|Menu::ArtGroup(_)|Menu::ArtImage(_)|Menu::ArtGallery|Menu::ArtSources|Menu::ArtRemote|Menu::ArtSave=>return self.tool_dialog(menu,cx),
            Menu::DropReport=>return self.drop_report(cx),
            Menu::MetadataScope|Menu::WorkReport|Menu::ClearWork=>return self.work_dialog(menu,cx),
            Menu::Columns => return self.layout_options(cx),
            Menu::More | Menu::Settings => {
                if menu == Menu::Settings {
                    body = body
                        .child(item(0, "Moon", "다크 모드", c.dark, c, cx, |s, w, cx| {
                            s.toggle_appearance(w, cx)
                        }))
                        .child(item(1, "Palette", "테마 색상", false, c, cx, |s, w, cx| {
                            s.pop(Menu::Palette, w, cx)
                        }))
                        .child(item(
                            2,
                            "PanelLeftOpen",
                            "사이드바 표시",
                            self.sidebar_open,
                            c,
                            cx,
                            |s, _, _| s.sidebar_open = !s.sidebar_open,
                        ))
                        .child(item(3, "Play", "추천 도서 자동 넘김", self.autoplay, c, cx, |s, _, _| {
                            s.autoplay = !s.autoplay
                        }))
                        .child(sep());
                    for (index, (title, mode)) in [
                        ("화면 효과 · 사용", settings::Motion::Full),
                        ("화면 효과 · 시스템 설정", settings::Motion::System),
                        ("화면 효과 · 동작 줄이기", settings::Motion::Reduced),
                    ].into_iter().enumerate() {
                        body = body.child(item(4 + index, "Layers", title, self.menu_motion(cx) == mode,
                            c, cx, move |s, w, cx| s.set_motion(mode, w, cx)));
                    }
                    body = body.child(sep()).child(item(17,"Search","메타데이터 검색 설정…",false,c,cx,Self::metadata_preferences))
                        .child(item(18,"Headphones","음성 읽기…",false,c,cx,|s,_,cx|{
                            narration::manage::open(s.lib.shared.clone(),s.c,s.automated,cx);
                        }));
                } else {
                    body = body.child(item(20, "Columns3", "컬럼과 레이아웃…", false, c, cx,
                        |s,w,cx| s.edit_layout(None, w, cx)))
                        .child(item(21, "Download", "CSV 내보내기…", false, c, cx, Self::export_table))
                        .child(item(22, "SquareCheck", "전체 선택    ⌘ A", false, c, cx,
                            |s,_,_| s.browser.all(&s.lib)))
                        .child(item(23, "ArrowLeftRight", "선택 반전    ⌘ I", false, c, cx,
                            |s,_,_| s.browser.invert(&s.lib))).child(sep());
                    for (i, (name, title, view)) in [
                        ("List", "목록 보기     1", View::Table),
                        ("Rows3", "타일 보기     2", View::Tile),
                        ("Grid2X2", "표지 보기     3", View::Grid),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        body = body.child(item(i, name, title, view == b.view, c, cx, move |s, w, cx| {
                            s.set_view(view, w, cx)
                        }));
                    }
                    body = body.child(sep());
                }
                body = body
                    .child(item(10, "PanelBottom", "상세 정보 표시", self.detail, c, cx, |s, _, _| {
                        s.detail = !s.detail
                    }))
                    .child(item(
                        11,
                        "PanelRight",
                        "오른쪽에 상세 정보",
                        self.right_detail,
                        c,
                        cx,
                        |s, _, _| s.toggle_right(),
                    ))
                    .child(item(12, "FileText", "표지에 페이지 수", self.show_pages, c, cx, |s, _, _| {
                        s.show_pages = !s.show_pages
                    }))
                    .child(item(13, "BookOpen", "독서 진행률", self.show_progress, c, cx, |s, _, _| {
                        s.show_progress = !s.show_progress
                    }))
                    .child(item(14, "RotateCcw", "화면 배치 초기화", false, c, cx, |s, _, _| {
                        s.right_detail = false;
                        s.detail = true;
                        s.detail_size = 184.;
                        s.manual_detail_height = false;
                        s.detail_sizes = [184., 355.];
                        s.scales = [75.; 3];
                        s.thumb_size = 110.;
                        s.sidebar = 224.;
                        s.sidebar_open = true;
                        s.sections = [true; 3];
                    }));
            }
            Menu::Libraries => {
                if lib.shared.is_some() {
                    body=body.child(item(120_000,"Settings","라이브러리 설정",false,c,cx,Self::library_setup));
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
            Menu::SendTo(target)=>return self.work_destinations(body,target,cx),
            Menu::Folders => {
                body = body.child(item(100_001, "FolderOpen", "경로 이동    ⌘ L", false, c, cx, Self::edit_path));
                let folder = if let Some(Entry::Folder(i)) = b.selection.active.map(|ix| b.entries[ix]) {
                    Some(i)
                } else if let Route::Folder(i) = b.route {
                    Some(i)
                } else {
                    None
                };
                if let Some(id) = folder {
                    let dir = &lib.folders[id];
                    if lib.local {body=body.child(item(100_003,"FolderInput","선택 항목 보내기  ›",false,c,cx,move |s,w,cx|s.pop(Menu::SendTo(Entry::Folder(id)),w,cx)));}
                    if lib.shared.is_some() && !dir.transient {
                        body=body.child(item(101_014,"Send","리디브로 전송",false,c,cx,move |s,w,cx|s.deliver_target(Entry::Folder(id),w,cx)));
                        if lib.roots.contains(&id) {
                            body=body.child(item(101_007,"LibraryBig","라이브러리 관리 및 갱신",false,c,cx,
                                move|s,w,cx|s.root_actions(id,w,cx)));
                        }
                        if !lib.roots.contains(&id) {
                            body=body.child(item(101_004,"FolderInput","라이브러리로 이동",false,c,cx,
                                move|s,w,cx|s.move_target(Entry::Folder(id),false,w,cx)));
                            body=body.child(item(101_003,"Trash2","폴더를 휴지통으로 이동",false,c,cx,
                                move|s,w,cx|s.delete_target(Some(Entry::Folder(id)),w,cx)));
                        }
                        body=body.child(item(101_001,"Pencil","폴더 이름 변경    ⇧ R",false,c,cx,
                            move|s,w,cx|s.rename_target(Entry::Folder(id),false,w,cx)));
                    }
                    if b.route == Route::Favorites && !b.selection.indices.is_empty() {
                        body = body.child(item(100_002,"Star","선택한 즐겨찾기 제거",false,c,cx,
                            |s,_,cx|s.remove_favorites(cx)));
                    }
                    body = body
                        .child(item(0, "FolderOpen", dir.name.clone(), false, c, cx, move |s, w, cx| {
                            s.enter_folder(id, w, cx)
                        }))
                        .child(item(
                            1,
                            "Star",
                            "즐겨찾기",
                            lib.favorites.contains(&id),
                            c,
                            cx,
                            move |s, _, cx| s.toggle_favorite(id, cx),
                        ));
                    if lib.local {
                        body =
                            body.child(item(2, "Monitor", reveal_title(), false, c, cx, move |s, _, cx| {
                                cx.reveal_path(&s.lib.folders[id].path)
                            }))
                            .child(item(usize::MAX, "Layers", "컬렉션에 추가·제외", false, c, cx,
                                move |s, w, cx| s.pick_collection(Entry::Folder(id), w, cx)));
                        body = self.wish_options(body, Entry::Folder(id), cx);
                        if lib.shared.is_some() {
                            body = body.child(item(usize::MAX - 3, "BookMarked", "읽기 상태 변경", false, c, cx,
                                move |s, w, cx| s.progress_dialog(Entry::Folder(id), w, cx)));
                        }
                        if lib.snapshot.is_none() && lib.roots.contains(&id) {
                            body = body.child(item(7, "FolderX", "서재에서만 폴더 제거", false, c, cx,
                                move |s, w, cx| s.detach_folder(id, w, cx)));
                        }
                    }
                    body = body.child(item(101_020,"RefreshCw","목록 새로고침",false,c,cx,Self::refresh_listing)).child(sep());
                    for (idx, &child) in dir.children.iter().enumerate() {
                        body = body.child(item(
                            idx + 8,
                            "Folder",
                            lib.folders[child].name.clone(),
                            false,
                            c,
                            cx,
                            move |s, w, cx| s.go(Route::Folder(child), w, cx),
                        ));
                    }
                }
                body = body
                    .child(item(3, "ListTree", "하위 도서 한 번에 보기", b.recursive, c, cx, |s, w, cx| {
                        s.browser.recursive = !s.browser.recursive;
                        s.refresh(w, cx);
                    }))
                    .child(item(4, "ChevronsUpDown", "폴더 트리 모두 접기", false, c, cx, |s, _, _| {
                        s.browser.expanded.clear()
                    }))
                    .child(item(5, "Library", "서재로 이동", false, c, cx, |s, w, cx| {
                        s.go(Route::Libraries, w, cx)
                    }))
                    .child(item(6, "FolderPlus", "폴더 열기", false, c, cx, Self::pick));
            }
            Menu::Sort => {
                if b.route.activity_sort() {
                    body = body.child(item(26,if b.sort == Sort::Activity && b.descending { "ArrowDown" } else { "ArrowUp" },
                        b.route.activity_label(),b.sort == Sort::Activity,c,cx,|s,w,cx|s.set_sort(Sort::Activity,w,cx)));
                }
                for (i, sort) in
                    [Sort::Date, Sort::Column(8), Sort::Title, Sort::Column(6), Sort::Author, Sort::Size,
                        Sort::Format, Sort::Rating, Sort::Progress, Sort::Column(7), Sort::Column(10), Sort::Column(11),
                        Sort::Column(16), Sort::Column(20), Sort::Column(22), Sort::Column(17)]
                        .into_iter()
                        .enumerate()
                {
                    body = body.child(item(
                        i,
                        if sort == b.sort && b.descending { "ArrowDown" } else { "ArrowUp" },
                        sort.text(),
                        sort == b.sort,
                        c,
                        cx,
                        move |s, w, cx| s.set_sort(sort, w, cx),
                    ));
                }
                body = body.child(sep()).child(item(
                    24,
                    "ArrowLeftRight",
                    "정렬 방향 반전",
                    false,
                    c,
                    cx,
                    |s, w, cx| s.set_sort(s.browser.sort, w, cx),
                ));
            }
            Menu::GroupList => return self.group_list(cx),
            Menu::Group => {
                for (i, (g, _)) in Group::OPTIONS.into_iter().enumerate() {
                    body = body.child(item(
                        i,
                        "Layers",
                        if g == Group::Off { "그룹 해제" } else { g.label() },
                        g == b.group,
                        c,
                        cx,
                        move |s, w, cx| {
                            s.browser.group = g;
                            s.browser.folded.clear();
                            s.refresh(w, cx);
                        },
                    ));
                }
            }
            Menu::Filter => {
                for (i, f) in [
                    Filter::Off,
                    Filter::Unread,
                    Filter::Reading,
                    Filter::Done,
                    Filter::Wish,
                    Filter::Rated,
                    Filter::Incomplete,
                ]
                .into_iter()
                .enumerate()
                {
                    body = body.child(item(
                        i,
                        "SlidersHorizontal",
                        if f == Filter::Off { "모든 도서" } else { f.label() },
                        f == b.filter,
                        c,
                        cx,
                        move |s, w, cx| {
                            s.browser.filter = f;
                            s.refresh(w, cx);
                        },
                    ));
                }
                body = body
                    .child(sep())
                    .child(item(7, "Files", "파일 형식", !b.formats.is_empty(), c, cx, |s, w, cx| {
                        s.pop(Menu::Format, w, cx)
                    }))
                    .child(item(8, "Tags", "태그 검색", b.tags.active(), c, cx, Self::open_tags))
                    .when(matches!(b.route, Route::Folder(_)), |n| n.child(item(9, "ListTree", "하위 폴더 포함", b.recursive, c, cx, |s, w, cx| {
                        s.browser.recursive = !s.browser.recursive;
                        s.refresh(w, cx);
                    })))
                    .child(item(10, "File", "파일만 보기", b.files_only, c, cx, |s, w, cx| {
                        s.browser.files_only = !s.browser.files_only;
                        s.refresh(w, cx);
                    }))
                    .child(item(11, "RotateCcw", "필터 초기화", false, c, cx, |s,w,cx| {
                        s.reset_list(w,cx);
                    }));
            }
            Menu::Genres => return self.tag_options(cx),
            Menu::Format => {
                let values = lib.registered().iter().map(|b| &*b.format).filter(|v| !v.is_empty()).collect::<BTreeSet<_>>();
                body = body.child(item(0, "RotateCcw", "모두 표시", false, c, cx, |s, w, cx| {
                    s.browser.formats.clear();
                    s.refresh(w, cx);
                }));
                if values.is_empty() { body = body.child(hint("표시할 정보가 없습니다.", c)); }
                for (i,v) in values.into_iter().enumerate() {
                    let value = v.to_owned();
                    body = body.child(item(i+1,"File",value.clone(),b.formats.contains(v),c,cx,
                        move |s,w,cx| s.filter_format(&value,w,cx)));
                }
            }
            Menu::Index => return self.index_options(cx),
            Menu::Target => {
                use find::Target;
                for (i, (kind, icon)) in [(Target::Metadata,"File"),(Target::Content,"BookOpen"),(Target::All,"LibraryBig")].into_iter().enumerate() {
                    body = body.child(item(i,icon,kind.label(),b.target==kind,c,cx,move |s,w,cx| {
                        s.browser.target = kind;
                        s.find.invalidate(&mut s.browser);
                        s.refresh(w,cx);
                    }));
                }
                body = body.child(sep()).child(item(3,"Database","내용 검색 인덱스",false,c,cx,Self::open_index))
                    .child(hint("전체는 파일 정보와 본문 결과를 합칩니다.",c));
            }
            Menu::Scope => {
                for (i, all) in [true, false].into_iter().enumerate() {
                    body = body.child(item(
                        i,
                        if all { "LibraryBig" } else { "Folder" },
                        if all { "전체 서재" } else { "현재 위치" },
                        all == b.global_search,
                        c,
                        cx,
                        move |s, w, cx| {
                            s.browser.global_search = all;
                            s.refresh(w, cx);
                        },
                    ));
                }
                body = body.child(hint("제목, 작가, 파일 형식, 출판사, 장르와 한글 초성을 검색합니다.", c));
            }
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
    // Sidebar roots and a book's details are independent of the list selection.
    fn single_lists(&self,target:Entry,cx:&Context<Self>)->Div {
        let c=self.c;
        let wanted=match target {
            Entry::Folder(id)=>self.lib.folder_wishes.contains(&id),
            Entry::Book(id)=>self.lib.books[id].want,
            _=>return col(),
        };
        col().w_full().gap(px(2.)).flex_none()
            .child(line(target.title(&self.lib).to_owned(),13.,650.,c.ink).mx(px(9.)).my(px(5.)))
            .child(item(0,if wanted {"BookmarkFill"} else {"Bookmark"},
                if wanted {"읽고 싶은 책에서 제외"} else {"읽고 싶은 책에 추가"},false,c,cx,
                move|s,w,cx|s.save_wish_entries(vec![target],!wanted,w,cx)))
            .child(item(1,"Layers","컬렉션에 추가·제외",false,c,cx,move |s,w,cx| {
                if !s.lib.local || s.pending || s.saving_catalog {return;}
                s.picker=catalog::Picker::from_entries(vec![target],&s.lib);
                s.pop(Menu::PickCollection,w,cx);
            }))
    }

    fn detail_actions(&self,id:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut body=self.single_lists(Entry::Book(id),cx);
        let Some(path)=self.lib.path(id) else {return body;};
        if self.lib.shared.is_some() && reading::supported(&path) {
            body=body.child(hairline(c.line).my(px(4.)))
                .child(item(2,"BookMarked","읽기 상태 변경",false,c,cx,move|s,w,cx| {
                    if s.pending || s.saving_catalog {return;}
                    s.progress_targets=vec![id];
                    s.pop(Menu::ReadingStatus,w,cx);
                }));
        }
        if id>=self.lib.registered().len() {return body;}
        body=body.child(hairline(c.line).my(px(4.)))
            .child(item(3,"Star","평점 편집",false,c,cx,move|s,w,cx|s.rate_book(id,w,cx)))
            .child(item(4,"Tags","메타데이터 관리에 추가",false,c,cx,move|s,w,cx|
                s.receive_work(work::Tab::Metadata,vec![path.clone()],false,w,cx)));
        self.detail_cover_action(body,id,cx)
    }

    fn wish_options(&self, mut body: Div, target: Entry, cx: &Context<Self>) -> Div {
        let c = self.c;
        let (existing, total) = self.wish_count(target);
        if existing < total {
            body = body.child(item(usize::MAX - 1, "Bookmark", "읽고 싶은 책에 추가", false, c, cx,
                move |s, w, cx| s.save_wishes(target, true, w, cx)));
        }
        if existing > 0 {
            body = body.child(item(usize::MAX - 2, "BookmarkFill", "읽고 싶은 책에서 제외", true, c, cx,
                move |s, w, cx| s.save_wishes(target, false, w, cx)));
        }
        body
    }

    fn extra_options(&self, menu: Menu, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut body = col().flex_none().w_full().gap(px(3.));
        match menu {
            Menu::AuthorEdit(id) => return self.author_dialog(id,cx),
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
            Menu::PickCollection => {
                let count = self.picker.entries.len();
                body = body
                    .child(label(interface::translated!("선택한 항목 {}개",number(count)), 13., 650., c.ink).p(px(9.)))
                    .child(item(0, "Plus", "새 컬렉션에 추가", false, c, cx,
                        |s, w, cx| s.edit_collection(None, w, cx)))
                    .child(hairline(c.line).my(px(4.)));
                for (i, (list, &matched)) in self.lib.collections.iter().zip(&self.picker.matches).enumerate() {
                    let (symbol, action) = if matched == count {
                        ("Minus", "제외".to_owned())
                    } else if matched > 0 {
                        ("Plus", crate::interface::translated!("{}개 추가", number(count - matched)))
                    } else {
                        ("Plus", "추가".to_owned())
                    };
                    body = body.child(button(
                        row().w_full().flex_none().h(px(36.)).gap(px(9.)).px(px(9.)).rounded(px(7.))
                            .child(icon("Layers", 15., c.muted))
                            .child(line(list.name.clone(), 13., 560., c.ink).flex_1())
                            .child(icon(symbol, 14., c.accent))
                            .child(label(action, 12., 620., c.accent)),
                        ("pick-list", i), c, cx, move |s, w, cx| s.toggle_members(i, w, cx),
                    ));
                }
                body = body.child(hint(if self.lib.shared.is_some() { "두 앱에서 같은 컬렉션을 사용합니다. 책 파일은 이동하지 않습니다." }
                    else { "원본 파일과 기존 앱의 컬렉션은 그대로 유지됩니다." }, c));
            }
            Menu::NewCollection | Menu::RenameCollection(_) => {
                let create = menu == Menu::NewCollection;
                body = body.p(px(8.)).gap(px(10.))
                    .child(row().w_full().p(px(10.)).bg(rgb(c.soft)).rounded(px(8.))
                        .border_1().border_color(rgb(c.accent)).child(self.editor.clone()));
                if let Some(error) = &self.form_error {
                    body = body.child(label(error.clone(), 12., 580., c.accent));
                } else if create && !self.picker.entries.is_empty() {
                    body = body.child(label(crate::interface::translated!("선택한 항목 {}개도 함께 추가합니다.",
                        number(self.picker.entries.len())), 12., 530., c.muted));
                }
                body = body.child(row().w_full().gap(px(8.)).child(grow())
                    .child(button(outline(c).child(label("취소", 12., 560., c.muted)), "list-cancel", c, cx,
                        |s, w, cx| { s.menu = Menu::None; s.focus.focus(w, cx); }))
                    .child(button(chip("Check", if create { "만들기" } else { "저장" }, c),
                        "list-save", c, cx, Self::save_collection_name)));
            }
            Menu::Collection(i) | Menu::RemoveCollection(i) => {
                let list = &self.lib.collections[i];
                let imported = list.imported() && self.lib.shared.is_none();
                let (symbol, action) = if imported { ("RotateCcw", "가져온 상태로 복원") } else { ("Trash2", "컬렉션 삭제") };
                body = body.child(line(list.name.clone(), 16., 680., c.ink).p(px(9.)));
                if menu == Menu::Collection(i) {
                    body = body.child(item(0, "Layers", "컬렉션 열기", false, c, cx, move |s, w, cx| {
                        s.go(Route::Collection(i), w, cx)
                    })).child(item(1, "Pencil", "이름 변경", false, c, cx, move |s, w, cx| {
                        s.edit_collection(Some(i), w, cx)
                    }));
                    if !imported || list.original.is_some() {
                        body = body.child(item(2, symbol, action, false, c, cx, move |s, w, cx| {
                            s.pop(Menu::RemoveCollection(i), w, cx)
                        }));
                    }
                    if imported { body = body.child(hint("복구 사본에서 불러온 컬렉션입니다. 변경 사항은 Rust 앱에만 저장합니다.", c)); }
                    if self.lib.shared.is_some() { body = body.child(hint("이 목록의 변경 사항은 기존 BookManager에서도 보입니다.", c)); }
                } else {
                    body = body.child(hint(if imported {
                        "이 컬렉션에서 변경한 이름과 구성만 지우고 최근에 가져온 상태로 복원합니다."
                    } else if self.lib.shared.is_some() {
                        "두 앱에서 컬렉션을 삭제합니다. 책과 폴더, 독서 기록은 모두 남습니다."
                    } else {
                        "이 컬렉션만 삭제합니다. 안에 있는 책과 폴더, 독서 기록은 모두 남습니다."
                    }, c))
                    .child(item(0, symbol, action, false, c, cx, move |s, w, cx| s.clear_collection(i, w, cx)))
                    .child(item(1, "X", "취소", false, c, cx, |_, _, _| {}));
                }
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
            Menu::Context(id) | Menu::Book(id) => {
                let b = &self.lib.books[id];
                if menu == Menu::Book(id) {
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
                    if b.pages > 0 {
                        details = details
                            .child(line(
                                format!("{}  ·  {}%", self.lib.position(id), b.percent),
                                12.,
                                630.,
                                c.accent,
                            ))
                            .child(percentage(b.percent, 220., 4., c.accent, (c.line << 8) | 255));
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
                        .child(self.about_book(id,true,cx).px(px(10.)));
                } else {
                    if self.lib.local && self.lib.path(id).is_some() {
                        body=body.child(item(100_003,"FolderInput","선택 항목 보내기  ›",false,c,cx,move |s,w,cx|s.pop(Menu::SendTo(Entry::Book(id)),w,cx)));
                        if self.lib.shared.is_some(){
                            body=body.child(item(101_014,"Send","리디브로 전송",false,c,cx,move |s,w,cx|s.deliver_target(Entry::Book(id),w,cx)));
                        }
                    }
                    body = body.child(item(0, "Info", "책 정보", false, c, cx, move |s, w, cx| {
                        s.pop(Menu::Book(id), w, cx)
                    }));
                }
                if let Some(path)=self.lib.path(id){
                    body=body.child(item(101_015,"FolderOpen","소속 폴더 열기",false,c,cx,move |s,_,cx|s.open_containing_directory(path.clone(),cx)));
                }
                if let Some(path) = self.lib.path(id).filter(|p| reading::supported(p)) {
                    if self.external_viewer(&path).is_some(){
                        body=body.child(item(101_016,"ExternalLink","외부 뷰어로 읽기",false,c,cx,move|s,w,cx|s.read(id,w,cx)));
                    }
                    let (icon, action) = if audio::supports(&path) { ("Headphones", "오디오북 열기") } else { ("BookOpen", "내장 뷰어로 읽기") };
                    body = body.child(item(5, icon, action, false, c, cx, move |s, w, cx| {
                        s.read_internal(id, w, cx)
                    }));
                }
                if self.lib.shared.is_some() {
                    body = body.child(item(10, "BookMarked", "읽기 상태 변경", false, c, cx,
                        move |s, w, cx| s.progress_dialog(Entry::Book(id), w, cx)));
                    if self.browser.route == Route::Recent {
                        body = body.child(item(11,"History","최근 기록에서 제거",false,c,cx,move |s,w,cx| {
                            s.progress_targets = vec![id];
                            s.pop(Menu::ForgetReading,w,cx);
                        }));
                    }
                }
                if id >= self.lib.registered().len() {
                    if self.lib.folders[b.folder].direct.contains(&id) {
                        if let Some(file)=self.lib.path(id) {
                            body=body.child(item(1,"Monitor",reveal_title(),false,c,cx,
                                move|s,w,cx|s.reveal_book(file.clone(),w,cx)));
                        }
                        return body.child(hint("등록하지 않은 폴더입니다. 전체 서재 목록에는 포함하지 않습니다.",c));
                    }
                    if let Some(file) = self.lib.path(id) {
                        body = body.child(item(1,"Monitor",reveal_title(),false,c,cx,move|s,w,cx|
                            s.reveal_book(file.clone(),w,cx)));
                    }
                    if b.want {
                        body = body.child(item(12,"Bookmark","읽고 싶은 책에서 제외",false,c,cx,
                            move |s,w,cx|s.save_wishes(Entry::Book(id),false,w,cx)));
                    }
                    if matches!(self.browser.route,Route::Collection(_)) {
                        body = body.child(item(13,"Layers","컬렉션에 추가·제외",false,c,cx,
                            move |s,w,cx|s.pick_collection(Entry::Book(id),w,cx)));
                    }
                    return body.child(hint("현재 등록된 서재에서 찾을 수 없는 항목입니다.",c));
                }
                let selected_folders=self.browser.selection.indices.iter()
                    .any(|&i|matches!(self.browser.entries.get(i),Some(Entry::Folder(_))));
                if self.lib.shared.is_some() && !self.browser.route.reading_list() && !selected_folders {
                    body=body.child(item(101_006,"RefreshCw","선택한 파일 강제 업데이트",false,c,cx,
                        move|s,w,cx|s.refresh_selected(id,w,cx)))
                        .child(item(101_001,"Pencil","이름 바꾸기    ⇧ R",false,c,cx,
                        move|s,w,cx|s.rename_target(Entry::Book(id),true,w,cx)))
                        .child(item(101_002,"RotateCcw","최근 변경 취소    ⌘ Z",false,c,cx,Self::undo_files))
                        .child(item(101_004,"FolderInput","라이브러리로 이동",false,c,cx,
                            move|s,w,cx|s.move_target(Entry::Book(id),false,w,cx)))
                        .child(item(101_005,"Folders","책 제목으로 시리즈 분류",false,c,cx,
                            move|s,w,cx|s.move_target(Entry::Book(id),true,w,cx)))
                        .child(item(101_003,"Trash2","파일을 휴지통으로 이동",false,c,cx,
                            move|s,w,cx|s.delete_target(Some(Entry::Book(id)),w,cx)));
                }
                if let Some(candidate) = self.lib.checked.as_ref().and_then(|r| r.candidate(id)) {
                    body = body.child(item(9, "FolderSearch", "다른 서재의 일치 후보 보기", false, c, cx,
                        move |s, w, cx| s.show_book_folder(candidate, w, cx)));
                }
                if let Some(file) = self.lib.path(id) {
                    body = body.child(item(14, "Star", "평점 편집", false, c, cx,
                        move |s, w, cx| s.rate_book(id,w,cx)))
                    .child(item(7, "Pencil", "도서 정보 편집", false, c, cx,
                        move |s, w, cx| s.edit_book(id, w, cx)))
                    .child(item(6, "Layers", "컬렉션에 추가·제외", false, c, cx,
                        move |s, w, cx| s.pick_collection(Entry::Book(id), w, cx)))
                    .child(item(8, "FolderSearch", "선택 도서 중복 검사", false, c, cx,
                        move |s, w, cx| s.duplicate_dialog(Some(id), w, cx)))
                    .child(item(1, "Monitor", reveal_title(), false, c, cx, move |s, w, cx| {
                        s.reveal_book(file.clone(), w, cx)
                    }));
                }
                body = body
                    .child(item(2, "FolderOpen", "포함된 폴더로 이동", false, c, cx, move |s, w, cx| {
                        s.show_book_folder(id, w, cx);
                    }));
                body = if self.lib.local {
                    self.wish_options(body, Entry::Book(id), cx)
                } else {
                    body.child(item(3, "Bookmark", if b.want { "읽고 싶은 책에서 제외" } else { "읽고 싶은 책에 추가" },
                        b.want, c, cx, move |s, w, cx| s.toggle_want(id, w, cx)))
                };
                body = body
                    .child(item(4, "Copy", "제목 복사", false, c, cx, move |s, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(s.lib.books[id].title.clone()));
                        s.notice(notice::Tone::Success,"제목을 복사했습니다.", cx);
                    }));
                if self.browser.route!=Route::Dashboard {
                    body=body.child(hairline(c.line).my(px(4.)))
                        .child(item(101_018,"SquareCheck","전체 선택    ⌘ A",false,c,cx,|s,_,_|s.browser.all(&s.lib)))
                        .child(item(101_019,"ArrowLeftRight","선택 반전    ⌘ I",false,c,cx,|s,_,_|s.browser.invert(&s.lib)))
                        .child(item(101_020,"RefreshCw","목록 새로고침",false,c,cx,Self::refresh_listing));
                }
            }
            Menu::Update => body=body.child(self.update_view(cx)),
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
            Menu::Goal => {
                body = body.p(px(8.)).gap(px(9.));
                for (i, title) in ["완독 도서 수 (권)", "독서 시간 (시간)"].into_iter().enumerate() {
                    body = body.child(row().w_full().gap(px(10.))
                        .child(label(title, 12.5, 600., c.ink).w(px(132.)).flex_none())
                        .child(row().flex_1().min_w_0().p(px(9.)).bg(rgb(c.soft)).rounded(px(7.))
                            .border_1().border_color(rgb(c.line)).child(self.goal_inputs[i].clone())));
                }
                body = body.child(label(self.form_error.clone().unwrap_or_else(||
                    "0은 목표 해제 · 1.5시간은 1시간 30분입니다.".into()),
                    12., 520., if self.form_error.is_some() { c.accent } else { c.muted }));
                body = body.child(row().w_full().gap(px(8.)).child(grow())
                    .child(button(outline(c).child(label("취소", 12., 560., c.muted)), "goal-cancel", c, cx,
                        |s, w, cx| { s.menu = Menu::None; s.focus.focus(w, cx); }))
                    .child(button(chip("Save", "저장", c), "goal-save", c, cx, Self::save_goal)));
            }
            _ => {}
        }
        body
    }
}
