use super::*;

const STEPS: [(&str, &str); 3] = [
    ("파일 추가와 대상 확인", "상단의 파일 추가·폴더 추가를 사용하거나, 폴더 탭에서 파일을 우클릭해 표지 추가 및 교체를 여세요. 체크박스는 저장할 파일을 정합니다. 행을 클릭하면 미리보기가 바뀌며, 파일별 설정에서는 해당 파일의 표지를 지정할 수 있습니다."),
    ("새 표지 선택", "표지 설정에서 그룹 일괄 적용 또는 파일별 설정을 선택하세요. 이미지 파일·표지 검색·책 내부 이미지 탭에서 표지를 고르고, 기존 표지와 새 표지 미리보기를 비교하세요. 파일별 설정에서는 현재 선택한 행에 표지 선택과 편집 결과를 적용합니다."),
    ("옵션 확인과 저장", "표지 설정·적용 방식·백업·파일명 정리 옵션을 확인하고 표지 저장을 누르세요. 파일별 설정에서는 체크한 파일 중 확인을 마친 모든 파일에 표지를 지정해야 저장할 수 있습니다. 완료 후 파일별 결과를 보여 주며, 결과 보기로 다시 열 수 있습니다. 같은 파일에 다른 표지를 적용하려면 새 작업을 누르세요."),
];

const SOURCES: [(&str, &str, &str); 3] = [
    ("ImageOutline", "이미지 파일", "이미지 파일 한 개를 선택하거나 이 화면 어디에나 끌어 놓으세요. 브라우저의 이미지도 드래그할 수 있으며, 표지 도구에서 Ctrl+V 또는 Cmd+V로 복사한 이미지 또는 이미지 주소를 붙여넣을 수 있습니다. 가져온 이미지는 이미지 파일 탭의 새 표지로 표시됩니다. 검색어 입력란에서는 텍스트를 그대로 붙여넣습니다."),
    ("Search", "표지 검색", "검색 API를 선택하고 검색어를 입력하세요. 기본값은 통합검색이며 마지막 선택을 기억합니다. 설정에 등록한 API 키를 사용하고, 이전·다음으로 결과 페이지를 이동합니다. 선택한 표지만 가져오며 제목·작가 등은 변경하지 않습니다."),
    ("FileArchive", "책 내부 이미지", "작업 목록에서 미리보는 책의 내부 이미지를 표시합니다. 이전·다음으로 썸네일을 확인하고 새 표지로 사용할 이미지를 고르세요. 이미지의 원래 위치는 바뀌지 않습니다."),
];

const FORMATS: [(&str, &str, &str); 7] = [
    ("ZIP · CBZ · 7Z · CB7", "원본 파일 안에 저장", "만화 압축 파일 안의 표지 이미지를 저장합니다."),
    ("EPUB", "원본 파일 안에 저장", "EPUB 안의 표지 이미지와 표지 페이지를 저장합니다."),
    ("RAR · CBR", "새 CBZ 파일로 저장", "RAR/CBR은 원본을 유지하고 같은 폴더에 “파일명_cover.cbz”로 새로 저장합니다. 이름이 겹치면 번호를 붙입니다."),
    ("MP3 · M4A · M4B · FLAC · AAC · AIF · AIFF · OGG · OGA · OPUS · WAV · WAVE", "원본 파일 안에 저장", "오디오 파일의 표지만 교체합니다. 기존 태그와 재생 데이터는 유지합니다."),
    ("TXT", "북매니저에만 저장", "TXT 원문은 변경하지 않고 BookManager 표지를 저장합니다. 같은 내용의 TXT 파일에도 동일한 표지가 적용됩니다."),
    ("PDF", "북매니저에만 저장", "PDF 본문과 페이지는 변경하지 않고 BookManager에서 사용할 별도 표지를 저장합니다."),
    ("3GP · AMR · CAF · WEBM", "북매니저에만 저장", "이 형식은 표지를 직접 쓸 수 없어 원본을 유지하고 BookManager용 별도 표지를 저장합니다."),
];

const OPTIONS: [(&str, &str); 5] = [
    ("기존 표지 교체", "형식별 저장 방식에 따라 기존 표지를 선택한 이미지로 바꿉니다."),
    ("첫 페이지에 표지 추가", "만화 압축 파일과 EPUB의 맨 앞에 새 표지를 추가합니다. 기존 표지와 본문 페이지는 유지합니다."),
    ("파일명 연속 번호", "만화의 페이지 이미지를 압축 파일 최상위로 모으고, 읽는 순서대로 0000, 0001…처럼 최소 4자리 숫자 파일명으로 정리합니다. 이미지 외 파일은 유지하며, 만화 파일 자체의 이름은 바뀌지 않습니다. 파일 목록의 미리보기 버튼으로 파일별 변경 전후 예시를 확인할 수 있습니다."),
    ("원본 백업", "기본으로 켜져 있습니다. 원본을 직접 수정하는 형식은 변경 전 파일을 원본 옆 bak 폴더에 보관합니다. 끄면 백업을 남기지 않습니다. RAR/CBR은 이 옵션과 관계없이 원본을 유지하고 새 CBZ를 만듭니다."),
    ("표지 이미지 저장", "기존 표지 이미지를 별도 이미지 파일로 저장합니다. 책 파일은 변경하지 않습니다."),
];

impl Desk {
    fn art_help_body(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let size = interface::size(13.);
        let mut index = 0;
        let mut paragraph = |size: f32, key: &'static str| {
            index += 1;
            let block = div().w_full().font(interface::ui_font(400.)).text_color(rgb(c.muted))
                .text_size(px(size)).line_height(px(size * 1.6)).whitespace_normal();
            self.selectable(block, Passage::CoverHelp, index, interface::tr(key), cx)
        };
        let mut detail = |key| paragraph(size, key);
        let note = |text| div().rounded(px(9.)).p(px(11.)).bg(rgb(c.panel)).border_1().border_color(rgb(c.line)).child(text);
        let heading = |name: &'static str| label(name, 14., interface::list_weight(600.), c.ink)
            .line_height(px(interface::size(14.) * 1.6));
        let section = |name| col().w_full().gap(px(10.)).border_t_1().border_color(rgb(c.line))
            .pt(px(16.)).mt(px(4.)).child(heading(name));
        let mut steps = col().w_full().gap(px(12.)).child(heading("사용 순서"));
        for (i, (name, text)) in STEPS.into_iter().enumerate() {
            steps = steps.child(row().items_start().gap(px(6.)).pl(px(5.)).child(label(format!("{}.", i + 1), 13., interface::list_weight(650.), c.accent).line_height(px(size * 1.6)))
                .child(col().flex_1().min_w_0().gap(px(4.)).child(label(name, 13., interface::list_weight(600.), c.ink).line_height(px(size * 1.6))).child(detail(text))));
        }
        let mut body = col().gap(px(16.)).flex_none().child(detail("작업 목록에 책을 추가하고 새 표지를 고른 뒤 저장하세요. 이미지를 선택하는 것만으로는 책 파일이 변경되지 않습니다.")).child(steps.child(note(detail("책 파일·폴더를 화면 위쪽 30%에 놓으면 작업 목록을 교체하고, 나머지 영역에 놓으면 추가합니다. 이미지 한 개를 놓으면 책 목록을 유지한 채 새 표지로 불러옵니다."))));
        let mut sources = section("새 표지 가져오기");
        for (glyph, name, text) in SOURCES {
            sources = sources.child(col().gap(px(5.)).child(row().gap(px(6.)).child(icon(glyph, 15., c.accent))
                .child(label(name, 13., interface::list_weight(600.), c.ink))).child(detail(text)));
        }
        body = body.child(sources.child(note(detail("표지를 불러오는 동안 기존 미리보기를 유지하고 저장만 잠시 제한합니다. 다른 썸네일을 선택하면 마지막 선택을 반영합니다. 이미지 선택 오류는 현재 앱 언어의 토스트로 안내합니다."))));
        let mut table = col().w_full().rounded(px(9.)).overflow_hidden().border_1().border_color(rgb(c.line));
        let headers = ("파일 형식", "저장 위치", "저장 내용");
        for (i, (name, storage, text)) in std::iter::once(headers).chain(FORMATS).enumerate() {
            let color = match storage { "북매니저에만 저장" => c.accent, "새 CBZ 파일로 저장" => c.gold, _ => c.good };
            let badge = label(storage, 11., 600., if i == 0 { c.muted } else { color }).whitespace_normal()
                .when(i > 0, |n| n.rounded(px(4.)).bg(rgb(mix(c.card, color, 0.12))).px(px(6.)).py(px(2.)));
            table = table.child(row().w_full().items_start().px(px(11.)).py(px(9.)).gap(px(7.))
                .when_else(i == 0, |n| n.bg(rgb(c.panel)), |n| n.border_t_1().border_color(rgb(c.line)))
                .child(label(name, 11., 580., c.ink).w(relative(0.24)).whitespace_normal())
                .child(div().w(relative(0.23)).flex_none().child(badge)).child(div().flex_1().min_w_0().child(paragraph(interface::size(11.), text))));
        }
        let mut detail = |key| paragraph(size, key);
        body = body.child(section("형식별 저장 방식").child(table).child(note(detail("북매니저에만 저장하는 표지는 앱 데이터에 별도로 보관됩니다. 책 파일만 다른 기기나 앱으로 복사하면 이 표지는 함께 전달되지 않습니다."))));
        let mut options = section("옵션 안내");
        for (name, text) in OPTIONS {
            options = options.child(col().gap(px(4.)).child(label(name, 12., 600., c.ink)).child(detail(text)));
        }
        body.child(options.child(note(detail("표지 설정·적용 방식·백업·파일명 정리·검색 API의 마지막 선택은 앱을 다시 시작해도 유지됩니다. 파일이 지원하지 않는 기능은 사용할 수 없지만 저장된 선택은 유지합니다."))))
            .child(section("사용할 수 있는 이미지").child(detail("각 표지에는 JPEG, PNG, WebP, GIF, BMP 이미지 한 장을 사용할 수 있습니다. 파일은 16 MiB 이하, 가로 × 세로는 6,400만 픽셀 이하여야 합니다. 이미지는 비율을 유지하여 JPEG 또는 PNG로 변환합니다.")))
            .child(section("여러 파일에 적용할 때").child(detail("그룹 일괄 적용은 체크한 파일에 같은 이미지를 적용하고, 파일별 설정은 행마다 지정한 이미지를 적용합니다. 두 방식의 표지 후보는 따로 유지되어 전환해도 사라지지 않습니다. 파일 추가나 체크 변경은 기존 후보를 유지하며, 파일을 목록에서 제거하면 해당 파일의 후보만 정리합니다. 첫 페이지에 표지 추가를 지원하지 않는 형식이 섞이면 교체만 사용할 수 있습니다. 파일명 정리는 지원하는 만화에만, 백업은 원본을 직접 수정하는 파일에만 적용됩니다.")).child(detail("중단하면 현재 파일의 처리를 마친 뒤 남은 파일의 작업을 중단합니다. 이미 저장한 파일은 되돌리지 않습니다.")))
    }

    fn art_names_body(&self, i: usize) -> (Div, f32) {
        let Some(file) = self.work.queues[SLOT].files.get(i) else { return (div(), 0.); };
        let c = self.c;
        let t = &self.work.tools.covers;
        let prepend = t.policy().prepend;
        let method = if prepend { "첫 페이지에 표지 추가" } else { "기존 표지 교체" };
        let title = row().w_full().gap(px(10.)).child(icon("FileArchive", 22., c.accent))
            .child(col().gap(px(4.)).flex_1().min_w_0().child(line(filename(&file.path), 13., 660., c.ink))
                .child(label(method, 12., 440., c.muted)));
        let note = |text| label(text, 12., 460., c.muted).whitespace_normal().w_full();
        let mut body = col().w_full().flex_none().gap(px(12.)).child(title)
            .child(note("현재 옵션에 따른 미리보기이며, 표지 저장 시 적용됩니다."));
        let mut table = col().w_full().border_1().border_color(rgb(c.line)).rounded(px(10.)).overflow_hidden();
        let row_h = interface::row_height(33.);
        let pair = |before: String, after: String, header: bool, index: usize| {
            let cell = |text: String, id| explain(line(text.clone(), 12., if header { 620. } else { 470. },
                if header { c.muted } else { c.ink }).id(("art-name-item", id)), text, c);
            row().w_full().h(px(row_h)).gap(px(6.)).px(px(12.)).flex_none()
                .when_else(header, |n| n.bg(rgb(c.panel)), |n| n.border_t_1().border_color(rgb(c.line)))
                .child(div().min_w_0().flex_1().child(cell(before, index * 2)))
                .child(center().w(px(15.)).when(!header, |n| n.child(icon("ArrowRight", 15., c.muted))))
                .child(div().min_w_0().flex_1().child(cell(after, index * 2 + 1)))
        };
        table = table.child(pair(interface::tr("기존 파일명").to_owned(), interface::tr("변경 후 파일명").to_owned(), true, 0));
        let suffix = t.selected(file).map(|asset| artwork::extension(asset.format()));
        let total = file.members.len() + usize::from(prepend);
        if prepend {
            table = table.child(pair(interface::tr("새 표지").to_owned(),
                artwork::comic::numbered(0, total, suffix.unwrap_or_default()), false, 1));
        }
        let pages = file.members.len().min(12);
        let current = if prepend { 0 } else { leaf::comic::cover_index(file.members.iter().map(|m| m.name.as_str())) };
        for index in 0..pages {
            let source = if index == 0 { current } else if index <= current { index - 1 } else { index };
            let page = &file.members[source];
            let ext = page.name.rsplit_once('.').map_or("", |(_, ext)| ext);
            let ext = if !prepend && index == 0 { suffix.unwrap_or(ext) } else { ext };
            let next = artwork::comic::numbered(index + usize::from(prepend), total, ext);
            table = table.child(pair(page.name.clone(), next, false, index + 2));
        }
        body = body.child(table);
        let mut height = 2. + (pages + 1 + usize::from(prepend)) as f32 * row_h + interface::row_height(121.);
        if pages < file.members.len() {
            let count = if interface::current() == 1 {
                format!("Showing the first {} of {} existing pages.", number(pages), number(file.members.len()))
            } else {
                interface::translated!("기존 {}페이지 중 처음 {}페이지를 표시합니다.", number(file.members.len()), number(pages))
            };
            body = body.child(label(count, 12., 460., c.muted).whitespace_normal().w_full());
            height += interface::row_height(31.);
        }
        if suffix.is_none() {
            body = body.child(note("새 표지의 확장자는 선택한 이미지에 따라 결정됩니다."));
            height += interface::row_height(31.);
        }
        (body, height)
    }

    pub(crate) fn art_help_window(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.covers;
        let names = self.menu != Menu::ArtHelp;
        let cap = 33. + (interface::size(18.) * 1.4).max(32.);
        let close_h = (interface::size(13.) * 1.4 + 12.).max(36.);
        let footer_h = close_h + 29.;
        let max = self.height - 40.;
        let (name, body, width, height) = if let Menu::ArtNames(i) = self.menu {
            let (table, size) = self.art_names_body(i);
            (filename_preview_label(), table, 620_f32, (size + cap + footer_h + 2.).min(max))
        } else { ("표지 변경 안내", self.art_help_body(cx), 760., max) };
        let ring = |n: Div, i| n.when(t.help_focus == Some(i), |v| v.border_2().border_color(rgb(c.accent)));
        let head = row().h(px(cap)).flex_none().w_full().px(px(22.)).gap(px(9.)).border_b_1().border_color(rgb(c.line))
            .when(!names, |n| n.child(icon("CircleHelp", 19., c.accent))).child(label(name, 18., interface::list_weight(680.), c.ink)).child(grow())
            .child(explain(button(ring(square("X", c).size(px(32.)), 0), "art-help-close", c, cx, Self::dismiss_art_help), "닫기 (Esc)", c));
        let scroller = col().id("art-notes").size_full().overflow_y_scroll().pl(px(22.)).pr(px(if names { 22. } else { 32. })).py(px(18.))
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, _, cx| {
                s.work.tools.covers.help_focus = None;
                cx.notify();
            })).child(body);
        let content = ring(col().min_h_0().w_full().flex_1(), 1).child(self.scroll_region(scroller, &t.help_scroll, 51, cx));
        let close = center().rounded(px(9.)).bg(rgb(c.accent)).h(px(close_h)).px(px(16.))
            .child(label("닫기", 13., interface::list_weight(600.), c.button));
        let footer = row().h(px(footer_h)).flex_none().px(px(22.)).border_t_1().border_color(rgb(c.line)).justify_end()
            .child(click(close.when(t.help_focus == Some(2), |n| n.border_2().border_color(rgb(c.ink))),
                "art-help-ok", cx, Self::dismiss_art_help)
                .hover(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.12)))).active(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.23)))));
        let card = col().w(px(width.min(self.width - 40.))).h(px(height)).bg(rgb(c.card)).occlude()
            .border_1().border_color(rgb(c.line)).rounded(px(16.)).shadow(c.floating_shadow()).overflow_hidden()
            .child(head).child(content).child(footer);
        center().absolute().left_0().top_0().size_full().occlude()
            .child(style::backdrop(c.scrim(), 3.))
            .child(div().absolute().size_full().on_mouse_down(MouseButton::Left,
                cx.listener(|s, _, w, cx| { s.dismiss_art_help(w, cx); cx.stop_propagation(); })))
            .child(card)
    }

    pub(super) fn dismiss_art_help(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let menu = self.menu;
        self.dismiss_tool_menu(w, cx);
        let t = &mut self.work.tools.covers;
        t.help_focus = None;
        if let Menu::ArtNames(i) = menu {
            t.queue_button = t.groups.positions.get(&i).map(|&r| (r, 1));
            t.queue_focus.focus(w, cx);
        } else { self.focus_tool_control("art-help".into(), w, cx); }
    }

    pub(super) fn art_help_key(&mut self, key: &str, shift: bool, held: bool, w: &mut Window, cx: &mut Context<Self>) {
        let t = &mut self.work.tools.covers;
        match key {
            "escape" if !held => self.dismiss_art_help(w, cx),
            "enter" | "space" if !held && matches!(t.help_focus, Some(0 | 2)) => self.dismiss_art_help(w, cx),
            "tab" => t.help_focus = Some(match t.help_focus {
                None if shift => 2, None => 0,
                Some(i) => (i + if shift { 2 } else { 1 }) % 3,
            }),
            "home" | "end" | "up" | "down" | "pageup" | "pagedown" | "space" => {
                let s = &t.help_scroll;
                let dy = match key {
                    "home" => px(0.), "end" => -s.max_offset().y,
                    "up" => s.offset().y + px(36.), "down" => s.offset().y - px(36.),
                    _ => s.offset().y + s.bounds().size.height * if key == "pageup" || shift { 0.9 } else { -0.9 },
                };
                s.set_offset(point(px(0.), dy.clamp(-s.max_offset().y, px(0.))));
            }
            _ => {}
        }
    }
}
