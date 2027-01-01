//! The toolbar shares actions and selection state with the editor shortcuts.
use super::*;
use format::Style;
use crate::shell::BarButton;
use shortcuts::Command::{self, *};

mod choices;
pub(super) mod menus;
pub(crate) use choices::Choice;

pub(super) const INDENT_HINT: &str = "선택한 문단에 적용합니다. 문단 들여쓰기는 2em씩 조절하며, 첫 줄 들여쓰기·내어쓰기는 1em입니다. 내어쓰기는 둘째 줄부터 안쪽으로 맞춥니다.";

impl Command {
    pub(super) fn dropdown(self) -> Option<Choice> {
        match self {
            ParagraphFormat => Some(Choice::Paragraph),
            TextStyles => Some(Choice::Style),
            Highlight => Some(Choice::Marker),
            _ => None,
        }
    }
}

type Item = (Command, &'static str, &'static str, bool);
const GROUPS: &[&[Item]] = &[
    &[
        (Undo, "ToolRotateLeft", "실행 취소", false),
        (Redo, "ToolRotateRight", "다시 실행", false),
    ],
    &[
        (ParagraphFormat, "ToolParagraph", "문단 형식", true),
        (TextStyles, "ToolPalette", "텍스트 스타일", true),
    ],
    &[
        (Bold, "ToolBold", "굵게", false),
        (Italic, "ToolItalic", "기울임", false),
        (Underline, "ToolUnderline", "밑줄", false),
        (Strike, "ToolStrikethrough", "취소선", false),
        (Superscript, "ToolSuperscript", "상첨자", false),
        (Subscript, "ToolSubscript", "하첨자", false),
        (Color, "ToolFont", "글자색", false),
        (TextBackground, "ToolFillDrip", "텍스트 배경색", false),
        (Highlight, "ToolHighlighter", "하이라이트", false),
        (Reset, "ToolEraser", "직접 서식 지우기", false),
    ],
    &[
        (Left, "ToolAlignLeft", "왼쪽", false),
        (Center, "ToolAlignCenter", "가운데", false),
        (Right, "ToolAlignRight", "오른쪽", false),
        (Justify, "ToolAlignJustify", "양쪽", false),
    ],
    &[
        (DecreaseIndent, "ToolOutdent", "문단 들여쓰기 줄이기", false),
        (IncreaseIndent, "ToolIndent", "문단 들여쓰기 늘리기", false),
    ],
    &[
        (BulletList, "ToolListUl", "글머리 목록", false),
        (OrderedList, "ToolListOl", "번호 목록", false),
        (Blockquote, "ToolQuoteLeft", "인용", false),
        (CodeBlock, "ToolCode", "코드", false),
        (RemoveBlankLines, "ToolEraser", "빈 줄 삭제", true),
    ],
    &[
        (Templates, "ToolObjectGroup", "템플릿", true),
        (AddImage, "ToolImage", "이미지 삽입", true),
        (AddTable, "ToolTableCells", "표 삽입", true),
        (Footnote, "ToolSuperscript", "각주", true),
        (AddAudio, "ToolMusic", "오디오 삽입", true),
        (AttachAudio, "ToolMusic", "텍스트에 오디오 연결", false),
        (Media, "ToolVideo", "미디어 삽입", true),
        (SpecialCharacters, "ToolSection", "특수문자", false),
        (Emoji, "ToolFaceSmile", "이모지", false),
        (Link, "ToolLink", "링크", false),
        (HorizontalRule, "ToolMinus", "구분선", true),
        (Columns, "ToolTableColumns", "2단 배치", false),
    ],
    &[
        (ImportText, "ToolFileImport", "TXT 파일 불러오기", true),
        (SplitChapter, "ToolScissors", "커서 위치에서 장 나누기", false),
        (MergeChapters, "ToolLayerGroup", "장 합치기", false),
    ],
    &[
        (Search, "ToolMagnifyingGlass", "찾기·바꾸기", true),
        (Tts, "ToolVolumeHigh", "TTS 교정", true),
        (Shortcuts, "ToolKeyboard", "단축키·명령", false),
    ],
];

impl Session {
    pub(super) fn command_active(&self, cmd: Command, at: usize, marks: &[Mark]) -> bool {
        let node = &self.flow.row(at).node;
        let style = match cmd {
            Bold => "bold", Italic => "italic", Underline => "underline", Strike => "strike",
            Superscript => "superscript", Subscript => "subscript", Highlight => "highlight",
            Tts => "tts", AttachAudio => "audioRange",
            Left => return node.attr("textAlign") == "left",
            Center => return node.attr("textAlign") == "center",
            Right => return node.attr("textAlign") == "right",
            Justify => return node.attr("textAlign") == "justify",
            BulletList | OrderedList => return self.on(Style::Paragraph(Block::List(cmd == OrderedList)), at),
            Blockquote => return self.on(Style::Paragraph(Block::Quote), at),
            CodeBlock => return node.kind == "codeBlock",
            _ => return false,
        };
        marks.iter().any(|m| m.kind == style)
    }

    pub(super) fn command_enabled(&self, cmd: Command, range: &Range<usize>, marks: &[Mark]) -> bool {
        match cmd {
            Undo | Redo => {
                let scope = self.history.selected(&self.current().id, cmd == Redo);
                self.history.available(&scope, cmd == Redo)
            }
            MergeChapters => self.project().chapters.len() > 1,
            IncreaseIndent | DecreaseIndent => self.flow.rows[self.flow.selected_rows(range)].iter().any(|row| {
                let level = row.node.attrs["indentLevel"].as_i64().unwrap_or_default();
                matches!(row.node.kind.as_str(), "paragraph" | "heading")
                    && if cmd == IncreaseIndent { level < 8 } else { level > 0 }
            }),
            Superscript | Subscript | Color | TextBackground | Highlight =>
                self.flow.row(range.start).node.kind != "codeBlock" && !marks.iter().any(|m| m.kind == "code"),
            _ => true,
        }
    }
}

impl Desk {
    pub(super) fn writer_tools(&self, s: &Session, w: &Window, cx: &Context<Self>) -> Div {
        let t = self.studio();
        let c = self.c;
        t.toolbar.start();
        let range = t.body.read(cx).range();
        let at = range.start;
        let marks = s.marks(at);
        let item = |&(cmd, glyph, title, show): &Item| {
            let selected = s.command_active(cmd, at, &marks);
            let enabled = s.command_enabled(cmd, &range, &marks);
            let popup = cmd.dropdown();
            let key = BarButton::ToolAction("writer-command", cmd as usize);
            let amount = if selected { 1. } else if enabled { self.bar_hover.amount(key) } else { 0. };
            let ink = mix(c.ink, c.accent, amount);
            let menu = popup.is_some();
            let height = if show { 28. }
                else if menu { ((interface::size(9.) * 1.44).round() + 14.).max(30.) } else { 30. };
            let mut node = center().flex_none().rounded(px(4.)).gap(px(6.)).h(px(height))
                .when(show, |n| n.px(px(6.)).max_w(px(interface::size(215.))))
                .when(!show, |n| n.w(px(if menu { 39. } else { 28. })))
                .when(menu && show, |n| n.min_w(px(100.)))
                .border_1().border_color(rgb(mix(c.card, c.edge, amount))).bg(rgb(mix(c.card, c.tint, amount)))
                .child(center().size(px(16.)).flex_none().child(icon(glyph, 14., ink)));
            if show {
                let text = if cmd == ParagraphFormat { self.paragraph_name(s, at) } else { interface::tr(title).to_owned() };
                let face = Lettering::workspace(12., 400., ink);
                let text = if menu { face.truncate(&text, px(160.), w) } else { face.shape(&text, w) };
                let line = shaped_height(&text, w);
                node = node.h(px((line + 10.).max(height))).child(shaped_caption(text, line));
            }
            if menu {
                let face = Lettering::workspace(9., 400., ink);
                node = node.child(shaped_caption(face.shape("▾", w), (face.size * 1.44).round()).opacity(0.7).ml_auto());
            }
            if matches!(cmd, Color | TextBackground) {
                let key = if cmd == Color { "color" } else { "backgroundColor" };
                let swatch = typography::attr(&marks, key);
                let base = if s.flow.row(at).node.kind == "heading" { "accent" } else { "color" };
                let value = if cmd == Color && swatch.is_empty() { s.project().style[base].as_str().unwrap_or("") } else { &swatch };
                if let Ok(color) = u32::from_str_radix(value.trim_start_matches('#'), 16) {
                    node = node.relative().child(div().absolute().bottom(px(3.)).left(px(6.)).w(px(16.)).h(px(3.)).bg(rgb(color)));
                }
            }
            if !enabled { return node.opacity(0.38); }
            let control = t.toolbar.button(node, ("write-command", cmd as usize), c, cx, move |d, w, cx| {
                if let Some(pick) = popup { d.pop(Menu::ToolChoice(ToolChoice::Writer(pick)), w, cx); }
                else { d.author_command(cmd, w, cx); }
            });
            div().flex_none().child(explain(self.bar_button(control, key, cx), shortcuts::hint(cmd, editor_label(title)), c))
        };
        let group = || row().flex_none().flex_wrap().max_w_full().gap(px(2.)).pr(px(6.)).mr(px(3.))
            .border_r_1().border_color(rgb(c.line));
        let section = |insert: bool| {
            let mut panel = row().flex_1().min_w_0().flex_wrap().gap(px(3.));
            for i in if insert { 6..9 } else { 0..6 } {
                let mut part = group().children(GROUPS[i].iter().map(item));
                if i == 4 {
                    part = part.child(self.writer_picker(Choice::First, 2, w, cx));
                }
                panel = panel.child(part);
                if i == 1 {
                    let n = typography::attr(&marks, "fontSize").trim_end_matches("px").parse::<u8>().unwrap_or_default();
                    panel = panel.child(group().child(self.writer_picker(Choice::Family, 0, w, cx))
                        .child(self.writer_picker(Choice::Size(n), 1, w, cx)));
                }
            }
            let title = Lettering::workspace(11., 400., c.muted).shape(interface::tr(if insert { "삽입" } else { "서식" }), w);
            let height = shaped_height(&title, w);
            row().w_full().items_start().gap(px(8.)).py(px(2.)).flex_none()
                .when(insert, |n| n.mt(px(2.)).pt(px(5.)).border_t_1().border_color(rgb(c.line)))
                .child(shaped_caption(title, height).min_w(px(30.)).mt(px(5.))).child(panel)
        };
        col().w_full().flex_none().bg(rgb(c.card)).py(px(4.)).px(px(15.))
            .border_b_1().border_color(rgb(c.line)).child(section(false)).child(section(true))
    }
}
