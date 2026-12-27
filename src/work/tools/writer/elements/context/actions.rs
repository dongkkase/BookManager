use super::{Command, Panel};
use Action::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Run(Command),
    Expand(Panel),
    Place(usize),
    Adjacent(bool),
    Remove,
    Unwrap,
    Unlink,
    Indent,
    Rule,
}

#[derive(Clone, Copy)]
pub(super) struct Item(pub Action, pub &'static str, pub &'static str);

pub(super) const TEXT: &[Item] = &[
    Item(Run(Command::Bold), "ToolBold", "굵게"),
    Item(Run(Command::Italic), "ToolItalic", "기울임"),
    Item(Run(Command::Underline), "ToolUnderline", "밑줄"),
    Item(Run(Command::Strike), "ToolStrikethrough", "취소선"),
    Item(Run(Command::Superscript), "ToolSuperscript", "상첨자"),
    Item(Run(Command::Subscript), "ToolSubscript", "하첨자"),
    Item(Run(Command::Color), "ToolFont", "글자색"),
    Item(Run(Command::TextBackground), "ToolFillDrip", "텍스트 배경색"),
    Item(Run(Command::Highlight), "ToolHighlighter", "하이라이트"),
    Item(Run(Command::TextStyles), "ToolPalette", "텍스트 스타일"),
    Item(Rule, "", ""),
    Item(Run(Command::Link), "ToolLink", "링크"),
    Item(Run(Command::Footnote), "ToolSuperscript", "각주"),
    Item(Run(Command::Tts), "ToolVolumeHigh", "TTS 교정"),
    Item(Run(Command::AttachAudio), "ToolMusic", "텍스트에 오디오 연결"),
    Item(Run(Command::Reset), "ToolEraser", "직접 서식 지우기"),
    Item(Rule, "", ""),
    Item(Run(Command::DecreaseIndent), "ToolOutdent", "문단 들여쓰기 줄이기"),
    Item(Run(Command::IncreaseIndent), "ToolIndent", "문단 들여쓰기 늘리기"),
    Item(Indent, "", "첫 줄 들여쓰기·내어쓰기"),
];

pub(super) const BLOCK: &[Item] = &[
    Item(Run(Command::Paragraph), "ToolParagraph", "본문"),
    Item(Run(Command::Heading1), "ToolHeading", "제목 1"),
    Item(Run(Command::Heading2), "ToolHeading", "제목 2"),
    Item(Run(Command::Heading3), "ToolHeading", "제목 3"),
    Item(Run(Command::BulletList), "ToolListUl", "글머리 목록"),
    Item(Run(Command::OrderedList), "ToolListOl", "번호 목록"),
    Item(Run(Command::Blockquote), "ToolQuoteLeft", "인용"),
    Item(Run(Command::Templates), "ToolObjectGroup", "템플릿"),
    Item(Run(Command::AddImage), "ToolImage", "이미지 삽입"),
    Item(Run(Command::AddTable), "ToolTableCells", "표 삽입"),
    Item(Run(Command::AddAudio), "ToolMusic", "오디오 삽입"),
    Item(Run(Command::Media), "ToolVideo", "미디어 삽입"),
    Item(Run(Command::SpecialCharacters), "ToolSection", "특수문자"),
    Item(Run(Command::Emoji), "ToolFaceSmile", "이모지"),
    Item(Run(Command::Footnote), "ToolSuperscript", "각주"),
    Item(Run(Command::HorizontalRule), "ToolMinus", "구분선"),
    Item(Run(Command::Columns), "ToolTableColumns", "2단 배치"),
    Item(Run(Command::SplitChapter), "ToolScissors", "커서 위치에서 장 나누기"),
    Item(Rule, "", ""),
    Item(Run(Command::DecreaseIndent), "ToolOutdent", "문단 들여쓰기 줄이기"),
    Item(Run(Command::IncreaseIndent), "ToolIndent", "문단 들여쓰기 늘리기"),
    Item(Indent, "", "첫 줄 들여쓰기·내어쓰기"),
];

pub(super) const IMAGE: &[Item] = &[
    Item(Place(0), "ToolImageLayout0", "이미지 왼쪽 정렬"),
    Item(Place(1), "ToolImageLayout1", "이미지 가운데 정렬"),
    Item(Place(2), "ToolImageLayout2", "이미지 오른쪽 정렬"),
    Item(Place(3), "ToolImageLayout3", "글 왼쪽 배치"),
    Item(Place(4), "ToolImageLayout4", "글 오른쪽 배치"),
    Item(Rule, "", ""),
    Item(Run(Command::ImageAlt), "ToolAlt", "대체 텍스트 삽입"),
    Item(Run(Command::ImageSize), "ToolUpRightAndDownLeftFromCenter", "이미지 크기 변경"),
    Item(Run(Command::ImageEdit), "ToolImage", "이미지 편집"),
    Item(Run(Command::ImageProperties), "ToolSliders", "이미지 속성 패널 열기"),
    Item(Remove, "ToolTrash", "삭제"),
    Item(Rule, "", ""),
    Item(Adjacent(false), "ToolArrowUp", "앞에 문단 삽입"),
    Item(Adjacent(true), "ToolArrowDown", "뒤에 문단 삽입"),
];

pub(super) const TABLE: &[Item] = &[
    Item(Expand(Panel::Rows), "ToolTableRows", "행 편집"),
    Item(Expand(Panel::Cols), "ToolTableColumns", "열 편집"),
    Item(Run(Command::SelectCells), "ToolBorderAll", "셀 범위 선택"),
    Item(Run(Command::MergeCells), "ToolObjectGroup", "셀 병합"),
    Item(Run(Command::SplitCell), "ToolObjectUngroup", "셀 분할"),
    Item(Run(Command::CellProperties), "ToolSliders", "셀 속성"),
    Item(Run(Command::DeleteTable), "ToolTrash", "표 삭제"),
    Item(Rule, "", ""),
    Item(Adjacent(false), "ToolArrowUp", "앞에 문단 삽입"),
    Item(Adjacent(true), "ToolArrowDown", "뒤에 문단 삽입"),
];

pub(super) const ROWS: &[Item] = &[
    Item(Run(Command::AddRowBefore), "ToolArrowUp", "위에 행 추가"),
    Item(Run(Command::AddRowAfter), "ToolArrowDown", "아래에 행 추가"),
    Item(Run(Command::ToggleHeaderRow), "ToolTableRows", "머리글 행 전환"),
    Item(Run(Command::DeleteRow), "ToolTableRows", "행 삭제"),
];

pub(super) const COLS: &[Item] = &[
    Item(Run(Command::AddColumnBefore), "ToolArrowLeft", "왼쪽에 열 추가"),
    Item(Run(Command::AddColumnAfter), "ToolArrowRight", "오른쪽에 열 추가"),
    Item(Run(Command::ToggleHeaderColumn), "ToolTableColumns", "머리글 열 전환"),
    Item(Run(Command::DeleteColumn), "ToolTableColumns", "열 삭제"),
];

pub(super) const AUDIO: &[Item] = &[
    Item(Run(Command::AudioProperties), "ToolSliders", "오디오 제목·설정"),
    Item(Remove, "ToolTrash", "삭제"),
    Item(Rule, "", ""),
    Item(Adjacent(false), "ToolArrowUp", "앞에 문단 삽입"),
    Item(Adjacent(true), "ToolArrowDown", "뒤에 문단 삽입"),
];

pub(super) const MEDIA: &[Item] = &[
    Item(Run(Command::EditMedia), "ToolPen", "미디어 수정"),
    Item(Run(Command::OpenMedia), "ToolArrowUpRightFromSquare", "브라우저에서 열기"),
    Item(Remove, "ToolTrash", "삭제"),
    Item(Rule, "", ""),
    Item(Adjacent(false), "ToolArrowUp", "앞에 문단 삽입"),
    Item(Adjacent(true), "ToolArrowDown", "뒤에 문단 삽입"),
];

pub(super) const DIVIDER: &[Item] = &[
    Item(Run(Command::HorizontalRule), "ToolMinus", "구분선"),
    Item(Remove, "ToolTrash", "삭제"),
    Item(Rule, "", ""),
    Item(Adjacent(false), "ToolArrowUp", "앞에 문단 삽입"),
    Item(Adjacent(true), "ToolArrowDown", "뒤에 문단 삽입"),
];

pub(super) const FOOTNOTE: &[Item] = &[
    Item(Run(Command::Footnote), "ToolSuperscript", "각주"),
    Item(Remove, "ToolTrash", "삭제"),
];

pub(super) const LINK: &[Item] = &[
    Item(Run(Command::Link), "ToolPen", "링크 수정"),
    Item(Unlink, "ToolLinkSlash", "링크 제거"),
];

pub(super) const RANGE: &[Item] = &[
    Item(Run(Command::EditAudioRange), "ToolSliders", "연결 오디오 설정"),
    Item(Run(Command::UnlinkAudioRange), "ToolLinkSlash", "오디오 연결 해제"),
];
