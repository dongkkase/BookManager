use super::*;
use Command::*;

const COMMANDS: &[(Command, &str, &str)] = &[
    (Save, "저장", "ToolFloppyDisk"),
    (SaveAs, "다른 이름으로 저장", "ToolCopy"),
    (Export, "EPUB 내보내기", "ToolDownload"),
    (Inspect, "검사", "ToolCircleCheck"),
    (Undo, "실행 취소", "ToolRotateLeft"),
    (Redo, "다시 실행", "ToolRotateRight"),
    (ImportText, "TXT 파일 불러오기", "ToolFileImport"),
    (SplitChapter, "커서 위치에서 장 나누기", "ToolScissors"),
    (MergeChapters, "장 합치기", "ToolLayerGroup"),
    (Bold, "굵게", "ToolBold"),
    (Italic, "기울임", "ToolItalic"),
    (Underline, "밑줄", "ToolUnderline"),
    (Strike, "취소선", "ToolStrikethrough"),
    (Superscript, "상첨자", "ToolSuperscript"),
    (Subscript, "하첨자", "ToolSubscript"),
    (Color, "글자색", "ToolFont"),
    (TextBackground, "텍스트 배경색", "ToolFillDrip"),
    (ParagraphFormat, "문단 형식", "ToolParagraph"),
    (TextStyles, "텍스트 스타일", "ToolPalette"),
    (Highlight, "하이라이트", "ToolHighlighter"),
    (ParagraphFormats, "문단 형식 관리", "ToolSliders"),
    (ParagraphFormatCreate, "현재 문단에서 형식 만들기", "ToolPlus"),
    (SpecialCharacters, "특수문자", "ToolSection"),
    (Emoji, "이모지", "ToolFaceSmile"),
    (OpenDoubleQuote, "여는 큰따옴표", "“"),
    (CloseDoubleQuote, "닫는 큰따옴표", "”"),
    (OpenSingleQuote, "여는 작은따옴표", "‘"),
    (CloseSingleQuote, "닫는 작은따옴표", "’"),
    (WrapDoubleQuotes, "큰따옴표로 감싸기", "“…”"),
    (WrapSingleQuotes, "작은따옴표로 감싸기", "‘…’"),
    (DoubleQuotes, "큰따옴표 쌍 입력 / 닫는 따옴표 건너뛰기", "“…”"),
    (SingleQuotes, "작은따옴표 쌍 입력 / 닫는 따옴표 건너뛰기", "‘…’"),
    (Media, "미디어 삽입", "ToolVideo"),
    (EditMedia, "미디어 수정", "ToolPen"),
    (ImageProperties, "이미지 속성 패널 열기", "ToolSliders"),
    (AudioProperties, "오디오 제목·설정", "ToolSliders"),
    (CellProperties, "셀 속성", "ToolSliders"),
    (ImageAlt, "대체 텍스트 삽입", "ALT"),
    (ImageSize, "이미지 크기 변경", "ToolUpRightAndDownLeftFromCenter"),
    (ImageEdit, "이미지 편집", "ToolImage"),
    (OpenMedia, "브라우저에서 열기", "ToolArrowUpRightFromSquare"),
    (Paragraph, "본문", "ToolParagraph"),
    (Heading1, "제목 1", "ToolHeading"),
    (Heading2, "제목 2", "ToolHeading"),
    (Heading3, "제목 3", "ToolHeading"),
    (Heading4, "제목 4", "ToolHeading"),
    (Heading5, "제목 5", "ToolHeading"),
    (Heading6, "제목 6", "ToolHeading"),
    (Left, "왼쪽", "ToolAlignLeft"),
    (Center, "가운데", "ToolAlignCenter"),
    (Right, "오른쪽", "ToolAlignRight"),
    (Justify, "양쪽", "ToolAlignJustify"),
    (IncreaseIndent, "문단 들여쓰기 늘리기", "ToolIndent"),
    (DecreaseIndent, "문단 들여쓰기 줄이기", "ToolOutdent"),
    (FirstLineIndent, "첫 줄 들여쓰기", "ToolIndent"),
    (HangingIndent, "첫 줄 내어쓰기", "ToolOutdent"),
    (NoFirstLineIndent, "첫 줄 들여쓰기 없음", "ToolAlignLeft"),
    (InheritFirstLineIndent, "첫 줄: 책 스타일 따르기", "ToolRotateLeft"),
    (BulletList, "글머리 목록", "ToolListUl"),
    (OrderedList, "번호 목록", "ToolListOl"),
    (Blockquote, "인용", "ToolQuoteLeft"),
    (CodeBlock, "코드", "ToolCode"),
    (Reset, "직접 서식 지우기", "ToolEraser"),
    (HorizontalRule, "구분선", "ToolMinus"),
    (Columns, "2단 배치", "ToolTableColumns"),
    (AddImage, "이미지 삽입", "ToolImage"),
    (AddAudio, "오디오 삽입", "ToolMusic"),
    (AddTable, "표 삽입", "ToolTableCells"),
    (AttachAudio, "텍스트에 오디오 연결", "ToolMusic"),
    (EditAudioRange, "연결 오디오 설정", "ToolSliders"),
    (UnlinkAudioRange, "오디오 연결 해제", "ToolLinkSlash"),
    (Templates, "템플릿", "ToolObjectGroup"),
    (Tts, "TTS 교정", "ToolVolumeHigh"),
    (RemoveBlankLines, "빈 줄 삭제", "ToolEraser"),
    (Footnote, "각주", "ToolSuperscript"),
    (SelectCells, "셀 범위 선택", "ToolBorderAll"),
    (AddRowBefore, "위에 행 추가", "ToolArrowUp"),
    (AddRowAfter, "아래에 행 추가", "ToolArrowDown"),
    (AddColumnBefore, "왼쪽에 열 추가", "ToolArrowLeft"),
    (AddColumnAfter, "오른쪽에 열 추가", "ToolArrowRight"),
    (DeleteRow, "행 삭제", "ToolTableColumns"),
    (DeleteColumn, "열 삭제", "ToolTableColumns"),
    (MergeCells, "셀 병합", "ToolObjectGroup"),
    (SplitCell, "셀 분할", "ToolObjectUngroup"),
    (ToggleHeaderRow, "머리글 행 전환", "ToolTableColumns"),
    (ToggleHeaderColumn, "머리글 열 전환", "ToolTableColumns"),
    (DeleteTable, "표 삭제", "ToolTrash"),
    (Link, "링크", "ToolLink"),
    (Search, "찾기·바꾸기", "ToolMagnifyingGlass"),
    (CommonCss, "공통 CSS", "ToolPalette"),
    (ChapterCss, "현재 장 CSS", "ToolFileCode"),
    (Source, "소스", "ToolFileCode"),
    (Preview, "미리보기", "ToolEye"),
    (PreviewViewer, "북매니저 뷰어", "ToolBookOpen"),
    (FocusMode, "집중 모드", "ToolExpand"),
    (Toolbar, "도구 모음으로 이동", "ToolSliders"),
];

const TAB_RULES: [&str; 5] = [
    "본문·제목: Tab으로 문단 들여쓰기를 늘리고 Shift+Tab으로 줄입니다. 여러 문단을 선택해 함께 적용할 수 있습니다. 편집기 밖으로 이동하려면 Esc 다음 Tab 또는 Shift+Tab을 누르세요. 입력창에서는 다음/이전 입력 요소로 이동합니다.",
    "목록: Tab으로 하위 단계, Shift+Tab으로 상위 단계로 이동합니다. 최상위에서 내어쓰면 일반 문단이 됩니다. 하위 단계로 옮길 수 없으면 포커스를 이동합니다.",
    "표: 다음/이전 셀로 이동합니다. 마지막 셀에서 Tab을 누르면 행이 추가됩니다. 첫 셀의 Shift+Tab은 이전 입력 요소로 이동합니다. 셀 안의 목록·코드는 해당 편집 동작이 우선합니다.",
    "코드 블록: 현재 줄 또는 선택한 줄을 4칸 들여쓰기/내어쓰기합니다. 본문 편집 중 도구 모음으로 이동하려면 Alt+F10을 누르세요.",
    "공통 CSS·현재 장 CSS: Tab으로 들여쓰기, Shift+Tab으로 내어쓰기합니다. Esc 다음 Tab으로 편집기 밖으로 이동합니다. 읽기 전용 소스 보기에서는 다음/이전 입력 요소로 이동합니다.",
];

impl Desk {
    pub(crate) fn writer_help_open(&self) -> bool {
        self.menu == Menu::Writer && self.studio().dialog == Dialog::Shortcuts
    }

    fn help_matches(&self, cx: &App) -> Vec<usize> {
        let query = self.studio().toolbar.query.read(cx).content.to_lowercase();
        COMMANDS.iter().enumerate().filter_map(|(i, (_, title, _))| {
            (query.is_empty() || editor_label(title).to_lowercase().contains(&query)).then_some(i)
        }).collect()
    }

    pub(in crate::work::tools::writer) fn writer_help_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let input = &self.studio().toolbar.query;
        let focused = input.focus_handle(cx).is_focused(w);
        let k = &e.keystroke;
        if e.prefer_character_input || input.read(cx).marked_range.is_some() || k.modifiers.modified() { return true; }
        let key = k.key.as_str();
        if key == "escape" {
            if focused && !input.read(cx).content.is_empty() {
                input.update(cx, |f, cx| f.set("", w, cx));
            } else { self.close_writer_prompt(w, cx); }
        } else {
            if focused { return true; }
            let list = &self.keys.inner;
            let y = list.offset().y;
            let end = -list.max_offset().y;
            let page = list.bounds().size.height;
            let dy = match key {
                "home" => px(0.), "end" => end,
                "down" => y - px(46.), "up" => y + px(46.),
                "pagedown" => y - page, "pageup" => y + page,
                _ => return true,
            };
            list.set_offset(point(px(0.), dy.clamp(end, px(0.))));
        }
        cx.stop_propagation();
        cx.notify();
        true
    }

    fn run_writer_command(&mut self, command: Command, w: &mut Window, cx: &mut Context<Self>) {
        self.close_writer_prompt(w, cx);
        cx.on_next_frame(w, move |s, w, cx| {
            if s.menu != Menu::None || !s.in_studio() || s.work_busy() || s.studio().session.is_none() { return; }
            if !matches!(command, Save | SaveAs | Inspect | Export | Source | Preview | PreviewViewer | CommonCss | ChapterCss
                | FocusMode | ImportText | Toolbar | Undo | Redo) {
                s.writer_mode(header::View::Edit, w, cx);
                if s.studio().mode() != header::View::Edit { return; }
            }
            s.author_command(command, w, cx);
            cx.notify();
        });
    }

    fn command_item(&self, index: usize, height: f32, cx: &Context<Self>) -> impl IntoElement {
        let c = self.c;
        let (command, name, glyph) = COMMANDS[index];
        let symbol = center().min_w(px(16.)).flex_none();
        let symbol = if glyph.starts_with("Tool") { symbol.child(icon(glyph, 13., c.ink)) }
            else { symbol.child(label(glyph, 11., 570., c.ink)) };
        let mut node = row().w_full().h(px(height)).flex_none().gap(px(10.)).px(px(5.))
            .border_b_1().border_color(rgb(c.line)).child(symbol).child(line(editor_label(name), 13., 470., c.ink).flex_1());
        if let Some(keys) = shortcut(command) {
            node = node.child(center().flex_none().px(px(7.)).py(px(3.)).rounded(px(4.)).bg(rgb(c.soft))
                .border_1().border_b_2().border_color(rgb(c.line)).child(label(keys, 11., 460., c.ink)));
        }
        click(node, ("author-command", index), cx, move |d, w, cx| d.run_writer_command(command, w, cx))
            .hover(move |n| n.bg(rgb(c.tint))).active(move |n| n.bg(rgb(c.hover)))
    }

    pub(in crate::work::tools::writer) fn author_help(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let toolbar = &self.studio().toolbar;
        let (padding, _, input_height) = self.writer_insets();
        let hint = |text: &'static str| label(text, 11., 470., c.muted).w_full().flex_none().whitespace_normal()
            .line_height(px(interface::size(18.7)));
        let search = row().w_full().h(px(interface::row_height(input_height))).flex_none().px(px(11.)).rounded(px(7.))
            .border_1().border_color(rgb(c.line)).bg(rgb(c.card)).child(toolbar.query.clone())
            .when(!toolbar.query.read(cx).content.is_empty(), |row| row.child(
                center().size(px(interface::size(16.))).flex_none().cursor_pointer().child(icon("X", 13., c.accent))
                    .id("author-clear-command").hover(|n| n.bg(rgb(c.tint)))
                    .on_mouse_down(MouseButton::Left, cx.listener(|d, _, w, cx| {
                        cx.stop_propagation();
                        let query = &d.studio().toolbar.query;
                        query.update(cx, |f, cx| f.set("", w, cx));
                        query.focus_handle(cx).focus(w, cx);
                    }))))
            .id("author-find-command")
            .when(toolbar.query.focus_handle(cx).is_focused(w), |n| n.border_color(rgb(c.accent))
                .shadow(crate::style::choice_ring(c, false, true)));
        let mut form = col().w_full().p(px(padding)).gap(px(12.)).child(hint("본문 편집에서 사용하는 단축키입니다. 목록의 기능을 눌러 실행할 수도 있습니다. 표 명령은 표 안에서 사용하세요.")).child(search);
        let matches = self.help_matches(cx);
        let item_height = |i: usize| interface::row_height(if shortcut(COMMANDS[i].0).is_some() { 46. } else { 40. });
        let height = matches.iter().map(|&i| item_height(i)).sum::<f32>().min(390.);
        if !matches.is_empty() {
            let items = col().w_full().pr(px(if height >= 390. { 10. } else { 0. }))
                .children(matches.into_iter().map(|i| self.command_item(i, item_height(i), cx)))
                .id("writer-command-list").size_full().overflow_y_scroll();
            let area = self.scroll_region(items, &self.keys.inner, 57, cx);
            form = form.child(col().w_full().h(px(height)).flex_none().child(area));
        }
        let expanded = toolbar.tab_help;
        let summary = row().gap(px(5.)).w_full().child(label(if expanded { "▼" } else { "▶" }, 10., 400., c.ink))
            .child(line("Tab · Shift+Tab — 커서 위치별 동작", 12., 560., c.ink).flex_1());
        let mut details = col().w_full().flex_none().gap(px(6.)).rounded(px(6.)).p(px(12.)).border_1().border_color(rgb(c.line))
            .child(button(summary, "writer-tab-rules", c, cx, move |d, _, cx| {
                d.studio_mut().toolbar.tab_help = !expanded;
                cx.notify();
            }));
        if expanded {
            for rule in TAB_RULES {
                details = details.child(row().w_full().items_start().gap(px(6.)).px(px(2.))
                    .child(label("•", 12., 630., c.ink))
                    .child(label(rule, 12., 450., c.ink).flex_1().min_w_0().whitespace_normal().line_height(px(interface::size(19.2)))));
            }
        }
        form.child(details)
            .child(hint("Alt+F10: 선택 도구 모음 · ←/→: 도구 이동 · Esc: 메뉴 닫기·본문으로 · Alt+0: 도움말"))
            .child(hint("⌘(Mac) 또는 Ctrl 키를 누르고 위로 스크롤하면 확대, 아래로 스크롤하면 축소합니다. 편집: 50~200%, 미리보기: 5~200% 및 창에 맞춤."))
            .child(hint("문단 시작에서 # + 공백: 제목, > + 공백: 인용, - + 공백: 목록. 본문과 CSS의 실행 취소는 각각 유지됩니다."))
    }
}

#[cfg(test)]
mod tests {
    use super::{COMMANDS, Command, map};

    #[test]
    fn exposes_the_keyboard_commands_and_context_actions_once() {
        assert_eq!(COMMANDS.len(), 96);
        for (i, &(cmd, name, glyph)) in COMMANDS.iter().enumerate() {
            assert!(!name.is_empty() && !glyph.is_empty());
            assert!(COMMANDS[..i].iter().all(|v| v.0 != cmd));
        }
        for &(cmd, _, _, _) in map::LIST {
            assert_eq!(COMMANDS.iter().any(|v| v.0 == cmd), cmd != Command::Shortcuts);
        }
    }
}
