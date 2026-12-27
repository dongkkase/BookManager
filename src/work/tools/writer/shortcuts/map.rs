use super::*;

const CMD:u8=4;
const ALT:u8=2;
const SHIFT:u8=1;

macro_rules! bindings {
    ($($action:ident, $label:literal, $mask:expr, $key:literal;)*)=>{
        #[derive(Clone,Copy,PartialEq,Eq,Debug)]
        pub(in crate::work::tools::writer) enum Command {
            $($action,)*
            AttachAudio, RemoveBlankLines, ParagraphFormatCreate,
            OpenDoubleQuote, CloseDoubleQuote, OpenSingleQuote, CloseSingleQuote, WrapDoubleQuotes, WrapSingleQuotes,
            EditMedia, ImageProperties, AudioProperties, CellProperties, ImageAlt, ImageSize, ImageEdit, OpenMedia,
            EditAudioRange, UnlinkAudioRange,
        }
        pub(super) const LIST:&[(Command,&str,u8,&str)]=&[$((Command::$action,$label,$mask,$key),)*];
    };
}

bindings! {
    Save, "저장", CMD, "s";
    SaveAs, "다른 이름으로 저장", CMD|SHIFT, "s";
    Export, "EPUB 내보내기", CMD|ALT, "e";
    Inspect, "원고 검사", CMD|ALT, "v";
    ImportText, "TXT 불러오기", CMD|ALT, "o";
    SplitChapter, "장 나누기", CMD, "enter";
    MergeChapters, "장 합치기", CMD|ALT|SHIFT, "m";
    Undo, "실행 취소", CMD, "z";
    Redo, "다시 실행", CMD|SHIFT, "z";
    Bold, "굵게", CMD, "b";
    Italic, "기울임", CMD, "i";
    Underline, "밑줄", CMD, "u";
    Strike, "취소선", CMD|SHIFT, "x";
    Paragraph, "본문", CMD|ALT, "0";
    Heading1, "제목 1", CMD|ALT, "1";
    Heading2, "제목 2", CMD|ALT, "2";
    Heading3, "제목 3", CMD|ALT, "3";
    Heading4, "제목 4", CMD|ALT, "4";
    Heading5, "제목 5", CMD|ALT, "5";
    Heading6, "제목 6", CMD|ALT, "6";
    ParagraphFormat, "문단 서식", CMD|ALT|SHIFT, "p";
    TextStyles, "글자 스타일", CMD|ALT|SHIFT, "t";
    TextBackground, "글자 배경색", CMD|ALT|SHIFT, "b";
    Highlight, "하이라이트", CMD|ALT|SHIFT, "f";
    Superscript, "위 첨자", CMD|ALT|SHIFT, "6";
    Subscript, "아래 첨자", CMD|ALT|SHIFT, "5";
    Media, "미디어", CMD|ALT|SHIFT, "y";
    SpecialCharacters, "특수문자", CMD|ALT|SHIFT, "7";
    Emoji, "이모지", CMD|ALT|SHIFT, "8";
    DoubleQuotes, "큰따옴표 쌍", CMD|SHIFT, "'";
    SingleQuotes, "작은따옴표 쌍", CMD, "'";
    BulletList, "글머리 목록", CMD|SHIFT, "8";
    OrderedList, "번호 목록", CMD|SHIFT, "7";
    Blockquote, "인용문", CMD|SHIFT, "b";
    CodeBlock, "코드 블록", CMD|ALT, "c";
    Left, "왼쪽 정렬", CMD|SHIFT, "l";
    Center, "가운데 정렬", CMD|SHIFT, "e";
    Right, "오른쪽 정렬", CMD|SHIFT, "r";
    Justify, "양쪽 맞춤", CMD|SHIFT, "j";
    IncreaseIndent, "들여쓰기", CMD, "]";
    DecreaseIndent, "내어쓰기", CMD, "[";
    FirstLineIndent, "첫 줄 들여쓰기", CMD|ALT|SHIFT, "i";
    HangingIndent, "첫 줄 내어쓰기", CMD|ALT|SHIFT, "o";
    NoFirstLineIndent, "첫 줄 들여쓰기 해제", CMD|ALT|SHIFT, "0";
    InheritFirstLineIndent, "책의 들여쓰기 사용", CMD|ALT|SHIFT, "d";
    Link, "링크", CMD, "k";
    Search, "찾기", CMD, "f";
    Color, "글자색", CMD|ALT|SHIFT, "c";
    Reset, "서식 지우기", CMD|ALT, "x";
    HorizontalRule, "구분선", CMD|ALT, "h";
    Columns, "다단", CMD|ALT, "d";
    AddImage, "이미지 삽입", CMD|ALT, "i";
    AddTable, "표 삽입", CMD|ALT, "t";
    Footnote, "각주", CMD|ALT, "n";
    AddAudio, "오디오", CMD|ALT, "a";
    Templates, "템플릿", CMD|ALT|SHIFT, "l";
    Tts, "TTS 교정", CMD|ALT|SHIFT, "r";
    ParagraphFormats, "문단 형식 관리", CMD|ALT|SHIFT, "g";
    AddRowBefore, "위에 행 추가", CMD|ALT, "up";
    AddRowAfter, "아래에 행 추가", CMD|ALT, "down";
    AddColumnBefore, "왼쪽 열 추가", CMD|ALT, "left";
    AddColumnAfter, "오른쪽 열 추가", CMD|ALT, "right";
    MergeCells, "셀 합치기", CMD|ALT, "m";
    SplitCell, "셀 나누기", CMD|ALT, "p";
    SelectCells, "셀 영역 선택", CMD|ALT, "r";
    DeleteRow, "행 삭제", CMD|ALT, "backspace";
    DeleteColumn, "열 삭제", CMD|ALT, "delete";
    DeleteTable, "표 삭제", CMD|ALT|SHIFT, "delete";
    ToggleHeaderRow, "제목 행 전환", CMD|ALT|SHIFT, "h";
    ToggleHeaderColumn, "제목 열 전환", CMD|ALT|SHIFT, "j";
    CommonCss, "공통 CSS", CMD|ALT, "s";
    ChapterCss, "장 CSS", CMD|ALT|SHIFT, "s";
    Source, "XHTML 소스", CMD|ALT, "u";
    Preview, "현재 장 미리보기", CMD|ALT, "w";
    PreviewViewer, "뷰어로 열기", CMD|ALT|SHIFT, "w";
    Shortcuts, "단축키 안내", ALT, "0";
    Toolbar, "도구 모음", ALT, "f10";
    FocusMode, "집중 모드", CMD|SHIFT, "f";
}

pub(super) fn find(stroke:&Keystroke)->Option<Command> {
    let m=stroke.modifiers;
    let mask=(if m.control || m.platform {CMD} else {0}) | (if m.alt {ALT} else {0}) | u8::from(m.shift);
    if mask<ALT {return None;}
    let raw=stroke.key.as_str();
    let key=match raw {
        "quote"|"\""=>"'",
        ")" if m.shift=>"0",
        "%" if m.shift=>"5",
        "^" if m.shift=>"6",
        "&" if m.shift=>"7",
        "*" if m.shift=>"8",
        _=>raw,
    };
    LIST.iter().find(|(_,_,flags,value)|mask==*flags && value.eq_ignore_ascii_case(key)).map(|v|v.0)
}

fn legacy(mask:u8,key:&str)->String {
    let mut command=String::new();
    if mask&CMD!=0 {command.push_str("Mod-");}
    if mask&ALT!=0 {command.push_str("Alt-");}
    if mask&SHIFT!=0 {command.push_str("Shift-");}
    match key {
        "up"|"down"|"left"|"right"=>command.push_str("Arrow"),
        _=>{}
    }
    let mut letters=key.chars();
    if let Some(c)=letters.next() {command.push(c.to_ascii_uppercase());}
    command.extend(letters);
    command
}

pub(super) fn display(mask:u8,key:&str)->String {
    let (cmd,alt)=if cfg!(target_os="macos") {("⌘","⌥")} else {("Ctrl","Alt")};
    legacy(mask,key).replace("Mod",cmd).replace("Alt",alt).replace("Arrow","").replace('-', "+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn every_legacy_command_has_one_binding_and_a_native_label() {
        let js=include_str!(concat!(env!("CARGO_MANIFEST_DIR"),"/backup/legacy2/src/features/fileTools/epubEditor/shortcuts.js"));
        let table=js.split_once("};").unwrap().0;
        let guide=include_str!(concat!(env!("CARGO_MANIFEST_DIR"),"/assets/shortcuts.tsv")).split_once("@global\t").unwrap().1;
        let mut unique=HashSet::new();
        assert_eq!(LIST.len(),table.matches(": ").count());
        for &(command,name,mask,key) in LIST {
            let mut tag=format!("{command:?}");
            tag[..1].make_ascii_lowercase();
            let combo=legacy(mask,key);
            let chord=combo.replace("Arrow","").replace('-',"+");
            let pair=format!("{}\t{}\t",chord.replace("Mod","Ctrl"),chord.replace("Mod","⌘").replace("Alt","⌥"));
            assert!(guide.lines().any(|row|row.starts_with(&pair)),"{tag} {pair}");
            assert!(table.contains(&format!("{tag}: '{combo}'")) || table.contains(&format!("{tag}: \"{combo}\"")),"{tag} {combo}");
            assert!(unique.insert((mask,key)) && !name.is_empty());
            for modifier in ["cmd","ctrl"] {
                let stroke=combo.to_lowercase().replace("mod",modifier).replace("arrow","");
                let k=Keystroke::parse_with_os(&stroke,if modifier=="cmd" {OperatingSystem::Mac} else {OperatingSystem::Windows}).unwrap();
                assert_eq!(find(&k),Some(command),"{stroke}");
            }
        }
        assert_eq!(find(&Keystroke::parse("ctrl-w").unwrap()),None);
        assert_eq!(find(&Keystroke::parse("alt-enter").unwrap()),None);
    }
}
