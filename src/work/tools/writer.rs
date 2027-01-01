//! EPUB project window. Body input updates the active chapter in memory.
//! Checkpoints and explicit package saves have separate lifetimes.
use super::*;
use crate::{
    manuscript::{Manuscript,Revision,Signal},
    writer::{Book,Chapter,Node,Mark,Flow,Origin,Record,Recovery,Store,Target,Project,history::{History,Point as SavedPoint,Scope}},
};
use anyhow::{Context as _,Result,bail,ensure};
use serde_json::json;
use crate::writer::blocks::Block;
use crate::work::jobs::WriterTask;
use std::ops::Range;

fn editor_label(key: &str) -> &str {
    let [en, ja] = match key {
        "본문에 삽입" => ["Insert in chapter", "本文に挿入"],
        "대소문자 구분" => ["Match case", "大文字と小文字を区別"],
        "정규식" => ["Regular expression", "正規表現"],
        "기본 제공" => ["Built-in", "標準"],
        "첫 줄 들여쓰기" => ["First-line indent", "最初の行を字下げ"],
        "내 프리셋" => ["My preset", "自分のプリセット"],
        "목록 새로고침" => ["Reload presets", "一覧を再読み込み"],
        "복사" => ["copy", "コピー"],
        "이미지 편집" => ["Edit image", "画像を編集"],
        "원문" => ["Original text", "原文"],
        "선택 영역" => ["Selected text", "選択範囲"],
        "자동" => ["Automatic", "自動"],
        "원문대로 읽기" => ["Read original text", "原文どおりに読む"],
        "삭제" => ["Delete", "削除"],
        "행" => ["rows", "行"],
        "열" => ["columns", "列"],
        "실선" => ["Solid line", "実線"],
        "굵은 실선" => ["Heavy line", "太い実線"],
        "이중선" => ["Double line", "二重線"],
        "파선" => ["Dashed line", "破線"],
        "점선" => ["Dotted line", "点線"],
        "짧은 실선" => ["Short line", "短い実線"],
        "짧은 이중선" => ["Short double line", "短い二重線"],
        "세 점" => ["Three dots", "三つの点"],
        "별 장식" => ["Stars", "星飾り"],
        "마름모 장식" => ["Diamonds", "ひし形飾り"],
        "삼각 별표" => ["Asterism", "アステリズム"],
        "잎 장식" => ["Leaf ornament", "葉飾り"],
        "해제" => ["Off", "解除"],
        "브라우저에서 열기" => ["Open in browser", "ブラウザーで開く"],
        "링크" => ["Link", "リンク"],
        "정렬" => ["Alignment", "配置"],
        "저자" => ["Author", "著者"],
        "발행일" => ["Publication date", "発行日"],
        "찾을 내용" => ["Find", "検索する文字列"],
        "바꿀 내용" => ["Replace with", "置換する文字列"],
        "검색 결과가 없습니다." => ["No matches found.", "見つかりませんでした。"],
        "확인" => ["Review", "確認"],
        "문단" => ["paragraphs", "段落"],
        "장 제목" => ["Chapter title", "章のタイトル"],
        "작업 목록" => ["Projects", "プロジェクト一覧"],
        "검사" => ["Check", "検査"],
        "본문" => ["Paragraph", "本文"],
        "자료" => ["Assets", "素材"],
        "개 자료를 등록했습니다." => ["asset(s) added.", "件の素材を追加しました。"],
        "추가하지 못한 파일" => ["Files that could not be added", "追加できなかったファイル"],
        "책 정보" => ["Book details", "書籍情報"],
        "스타일" => ["Styles", "スタイル"],
        _ => return interface::tr(key),
    };
    [key, en, ja][interface::current()]
}

fn dialog_action_height() -> f32 {
    (interface::size(13.) * 1.4 + 14.).max(36.)
}

mod session;
mod actions;
mod persistence;
mod layout;
mod rack;
pub(super) use rack::Choice;
mod header;
mod panels;
mod format;
mod typography;
mod table;
mod elements;
mod presets;
mod inspector;
mod illustration;
mod media;
mod tts;
mod sheets;
mod zoom;
mod shortcuts;
mod press;
mod device;
mod assets;
mod plain;
mod changes;
mod find;
mod home;
mod chapters;
mod merge;
mod select;
mod outline;
mod dialogs;
mod keys;
#[cfg(feature="visual-checks")]
mod probe;

#[derive(Default,Clone,Copy,PartialEq,Debug)]
enum Dialog {
    #[default] Leave,
    Remove(usize),
    Delete,
    Merge,
    Shortcuts,
    Typography(typography::Page),
    Table(bool),
    Presets(presets::Page),
    Pronunciation,
    OverwriteEpub,
    Media,
    Asset,
    Divider,
    Link,
    Footnote,
    ImageAlt,
    ImageSize,
    Overwrite,
    Css(bool),
    Plain,
    Blank,
    Imported,
}

const IMAGE_SIZE_SLIDER: usize = 10;

enum Exit {Transfer(Launch),Home,Quit}
#[derive(Clone,Copy,Debug,PartialEq)]
enum Panel {Chapters,Elements,Assets,Properties,Styles,Book}

struct Session {
    work:Recovery,
    i:usize,
    flow:Arc<Flow>,
    painted:Option<u64>,
    history:History,
    selections:HashMap<String,Range<usize>>,
    select:Range<usize>,
    styles:Option<Vec<Mark>>,
    composing:bool,
    reload:bool,
    last_type:Option<(usize,Instant)>,
}

fn chapter_height() -> f32 {
    let name = (interface::size(12.) * 1.44).round();
    let count = (interface::size(9.) * 1.44).round();
    (28. + name + count).max(58.) + 4.
}

fn editor_icon_height() -> f32 {
    ((interface::size(13.) * 1.44).round() + 8.).max(29.)
}

pub(super) struct Editor {
    records:Vec<Record>,
    cover: home::artwork::Cover,
    missing:usize,
    loaded:bool,
    active_record:usize,
    project_origin: FocusHandle,
    notice_origin: FocusHandle,
    recent_heading: FocusHandle,
    dialog_action: FocusHandle,
    expanded_warnings: std::collections::BTreeSet<crate::writer::incoming::Notice>,
    import_pick: FocusHandle,
    session:Option<Session>,
    body:Entity<Manuscript>,
    displayed:Option<String>,
    positions:HashMap<String,crate::manuscript::ChapterPosition>,
    toolbar:shortcuts::Toolbar,
    css:Entity<Manuscript>,
    filter:Entity<TextInput>,
    title:Entity<TextInput>,
    paper_title:Entity<TextInput>,
    toc:Entity<TextInput>,
    input:Entity<TextInput>,
    visible:Vec<usize>,
    chapter_focus: FocusHandle,
    chapter_actions: [FocusHandle; 6],
    chapter_cursor: std::cell::Cell<usize>,
    scroll:UniformListScrollHandle,
    dialog:Dialog,
    import:plain::Import,
    report:Option<crate::writer::incoming::Report>,
    find:find::Find,
    typography:typography::Form,
    matrix:table::Matrix,
    presets:presets::Manager,
    inspector:inspector::Inspector,
    resources:assets::Library,
    illustration:illustration::Form,
    press:press::Press,
    device:device::Device,
    sheets:sheets::Sheets,
    voice:tts::Voice,
    media:media::Form,
    inline:elements::Inlines,
    quick:Option<crate::manuscript::Quick>,
    blank:Option<crate::writer::blank::Plan>,
    target:Option<Target>,
    merge: merge::Merge,
    selects: select::Selects,
    panels: panels::Panels,
    compact: bool,
    last_left: Panel,
    last_right: Panel,
    left:Option<Panel>,
    right:Option<Panel>,
    focus:bool,
    exit:Option<Exit>,
    leaving:bool,
    writing:bool,
    timer:bool,
    due:Option<Instant>,
    error:String,
    error_hidden: bool,
    status:String,
}

impl Editor {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        let body=cx.new(Manuscript::chapter);
        let css=cx.new(Manuscript::stylesheet);
        cx.observe(&css,|_,_,cx|cx.notify()).detach();
        cx.subscribe(&css, |s, _, event, cx| s.css_signal(event, cx)).detach();
        cx.subscribe(&body,|s,_,event,cx|s.writer_signal(event,cx)).detach();
        cx.observe(&body,|s,_,cx|{if s.work.tools.current==Tool::Writer {cx.notify();}}).detach();
        let filter = cx.new(|cx| TextInput::clipped_search("장 제목 검색", cx));
        cx.observe(&filter, |_, _, cx| cx.notify()).detach();
        let mut field=|name:&str|{
            let input=cx.new(|cx|TextInput::new(name,cx));
            cx.observe(&input,|_,_,cx|cx.notify()).detach();
            input
        };
        let title=field(editor_label("장 제목"));
        let paper_title=field(editor_label("장 제목"));
        let toc=field("목차 표시 이름");
        let input=field("제목");
        for field in [&input, &title, &paper_title, &toc] {
            field.update(cx, |input, _| input.max_length = Some(2000));
        }
        paper_title.update(cx, |input, _| input.inherit_line_height = true);
        cx.observe(&filter,|s,_,cx|s.studio_mut().filter(cx)).detach();
        for (is_title,field) in [(true,&title),(true,&paper_title),(false,&toc)] {
            cx.observe(field,move|s,f,cx|{
                if s.work.tools.current!=Tool::Writer || f.read(cx).marked_range.is_some() {return;}
                s.writer_title(is_title,f.read(cx).content.to_string(),cx);
            }).detach();
        }
        Self{cover: Default::default(),records:vec![],missing:0,loaded:false,active_record:0,project_origin:cx.focus_handle().tab_stop(false),
            notice_origin: cx.focus_handle().tab_stop(false), recent_heading:cx.focus_handle(),
            chapter_focus: cx.focus_handle().tab_stop(true),
            chapter_actions: std::array::from_fn(|_| cx.focus_handle()),
            chapter_cursor: std::cell::Cell::new(0),
            dialog_action: cx.focus_handle().tab_stop(true),
            expanded_warnings: Default::default(),
            import_pick: cx.focus_handle().tab_stop(true),
            session:None,displayed:None,toolbar:shortcuts::Toolbar::new(cx),positions:HashMap::new(),body,css,filter,title,paper_title,toc,input,visible:vec![],scroll:UniformListScrollHandle::new(),
            typography:typography::Form::new(cx),matrix:table::Matrix::new(cx),quick:None,
            inline:elements::Inlines::new(cx),presets:presets::Manager::new(cx),inspector:inspector::Inspector::new(cx),
            resources:assets::Library::new(cx),
            illustration:illustration::Form::new(cx),media:media::Form::new(cx),voice:tts::Voice::new(cx),sheets:sheets::Sheets::new(cx),press:press::Press::new(cx),device:device::Device::new(cx),
            dialog:Dialog::Leave,import:plain::Import::default(),report:None,find:find::Find::new(cx),blank:None,target:None,merge:merge::Merge::default(),selects:select::Selects::new(cx),
            panels: panels::Panels::new(cx), compact: false, last_left: Panel::Chapters, last_right: Panel::Properties, left:Some(Panel::Chapters),right:Some(Panel::Properties),focus:false,
            exit:None,leaving:false,writing:false,timer:false,due:None,error:String::new(),error_hidden:false,status:String::new()}
    }
    pub(super) fn active(&self)->bool {self.session.is_some()}
    pub(super) fn draft_for_guide(&self)->bool {
        self.session.as_ref().is_some_and(|s|s.work.dirty() || s.composing || !self.error.is_empty())
    }
    pub(super) fn closing_for_quit(&self,menu:Menu)->bool {
        matches!(self.exit,Some(Exit::Quit)) && (self.leaving || menu==Menu::Writer && self.dialog==Dialog::Leave)
    }
    pub(super) fn waiting(&self)->bool {
        // Composition deliberately defers autosave until the next IME input.
        let saving=self.due.is_some() && !self.session.as_ref().is_some_and(|s|s.composing);
        self.device.waiting() || self.press.proof.waiting() || self.voice.busy() || self.inspector.waiting() || self.writing || self.leaving
            || self.press.refresh.is_some() || self.find.pending || saving || self.session.as_ref().is_some_and(|v|v.reload)
    }
    pub(super) fn remap(&mut self,map:&crate::files::engine::Remap) {
        if let Some(s)=&mut self.session && let Some(path)=&mut s.work.saved_path {map.update(path);}
        for record in &mut self.records {if let Some(path)=&mut record.saved_path {map.update(path);}}
    }

    pub(super) fn clear(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.session=None;
        self.cover.clear(w, cx);
        self.presets.reset(w,cx);
        self.inspector.reset(w,cx);
        self.resources.clear(w,cx);
        self.illustration.clear();
        self.media.clear();
        self.voice.reset();
        self.sheets.clear();
        self.press.reset(w,cx);
        self.css.update(cx, |m, cx| m.load(Default::default(), 0..0, w, cx));
        self.device.reset(w,cx);
        self.panels.reset();
        self.displayed=None;
        self.positions.clear();
        self.body.update(cx,|v,cx|{v.reset_chapter();v.clear_paper(w,cx);v.load(Default::default(),0..0,w,cx);});
        self.filter.update(cx,|v,cx|v.set("",w,cx));
        self.visible.clear();
        self.loaded=false;
        self.exit=None;
        self.target=None;
        self.import=plain::Import::default();
        self.report=None;
        self.blank=None;
        self.quick=None;
        self.find.clear(w, cx);
        self.leaving=false;
        self.error.clear();
        self.error_hidden = false;
        self.status.clear();
        self.due=None;
    }
    fn filter(&mut self,cx:&App) {
        let Some(s)=&self.session else {return;};
        let term=self.filter.read(cx).content.trim().to_lowercase();
        self.visible=s.project().chapters.iter().enumerate()
            .filter_map(|(i,c)|(term.is_empty() || c.name().to_lowercase().contains(&term)).then_some(i)).collect();
        if !term.is_empty() && let Some(n) = self.visible.iter().position(|&i| i == s.i) {
            self.scroll.scroll_to_item(n, ScrollStrategy::Nearest);
        }
    }

    fn changed(&mut self) {
        self.error.clear();
        self.error_hidden = false;
        self.status.clear();
        self.due=Some(Instant::now()+Duration::from_millis(640));
    }
}

impl Desk {
    pub(crate) fn in_studio(&self) -> bool {
        self.work.tab == Tab::Tools && self.work.tools.current == Tool::Writer && self.studio().session.is_some()
    }

    fn studio(&self)->&Editor {&self.work.tools.writer}
    fn studio_mut(&mut self)->&mut Editor {&mut self.work.tools.writer}
    fn writer_store(&self)->Store {Store::new(self.lib.local && !self.automated)}
}

fn muted(value:impl crate::interface::Caption,c:Colors)->Div {
    div().text_size(px(12.)).line_height(px(18.)).text_color(rgb(c.muted)).child(value.caption())
}

fn toggle(on:bool,title:impl crate::interface::Caption,c:Colors)->Div {
    outline(c).px(px(8.)).h(px(27.)).rounded(px(6.))
        .when(on,|d|d.bg(rgb(mix(c.good,c.card,0.89))).border_color(rgb(mix(c.good,c.card,0.56))))
        .child(label(title,12.,600.,if on {c.good} else {c.ink}))
}
