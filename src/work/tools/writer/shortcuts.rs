//! Dispatch before the manuscript can interpret a modified chord as clipboard,
//! cursor movement or deletion. Text fields and IME keep their own bindings.
use super::*;
use crate::writer::table::Action;
use format::Style;
use map::Command;
use table::Operation;
use typography::Page;

mod map;
mod toolbar;
pub(super) use toolbar::Toolbar;

impl Desk {
    pub(crate) fn writer_capture(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>) {
        if self.work.tab!=Tab::Tools || self.work.tools.current!=Tool::Writer ||
            self.menu!=Menu::None || self.work_busy() || self.saving_catalog || self.find.index.busy() {return;}
        let t=self.studio();
        if t.leaving || t.session.is_none() || t.body.read(cx).composing() || e.prefer_character_input {return;}
        if !e.keystroke.modifiers.modified() && t.toolbar.active(w).is_some() {
            if matches!(e.keystroke.key.as_str(),"escape"|"tab") {self.restore_writer_focus(w,cx);}
            else if !t.toolbar.navigation(e,w,cx) {return;}
            cx.stop_propagation();
            return;
        }
        let Some(cmd)=map::find(&e.keystroke) else {return;};
        let editing=t.body.focus_handle(cx).is_focused(w);
        let proof=t.device.open || t.press.source.is_some();
        let tools=t.toolbar.active(w).is_some();
        if proof && !matches!(cmd,Command::Save|Command::SaveAs|Command::Export|Command::Inspect|
            Command::CommonCss|Command::ChapterCss|Command::Source|Command::Preview|Command::PreviewViewer|Command::Shortcuts) {return;}
        if !editing && !tools && !proof {
            if !matches!(cmd,Command::Toolbar|Command::Shortcuts) {return;}
            if [&t.title,&t.toc,&t.filter].iter().any(|f|f.read(cx).marked_range.is_some()) {return;}
        }
        if !e.is_held {self.author_command(cmd,w,cx);}
        cx.stop_propagation();
        cx.notify();
    }

    fn author_command(&mut self,cmd:Command,w:&mut Window,cx:&mut Context<Self>) {
        use Command::*;
        let style=match cmd {
            Bold=>Style::Mark("bold"),Italic=>Style::Mark("italic"),
            Underline=>Style::Mark("underline"),Strike=>Style::Mark("strike"),
            Superscript=>Style::Mark("superscript"),Subscript=>Style::Mark("subscript"),
            Paragraph=>Style::Heading(0),Heading1=>Style::Heading(1),Heading2=>Style::Heading(2),
            Heading3=>Style::Heading(3),Heading4=>Style::Heading(4),Heading5=>Style::Heading(5),Heading6=>Style::Heading(6),
            BulletList|OrderedList=>Style::Paragraph(Block::List(cmd==OrderedList)),
            Blockquote=>Style::Paragraph(Block::Quote),CodeBlock=>Style::Paragraph(Block::Code),
            Left=>Style::Align("left"),Center=>Style::Align("center"),Right=>Style::Align("right"),
            Justify=>Style::Align("justify"),Reset=>Style::Clean,
            IncreaseIndent|DecreaseIndent=>Style::Paragraph(Block::Indent(if cmd==IncreaseIndent {1} else {-1})),
            FirstLineIndent=>Style::Paragraph(Block::First(Some(1))),
            HangingIndent=>Style::Paragraph(Block::First(Some(-1))),
            NoFirstLineIndent=>Style::Paragraph(Block::First(Some(0))),
            InheritFirstLineIndent=>Style::Paragraph(Block::First(None)),
            other=>{
                match other {
                    Toolbar=>{
                        if self.studio().toolbar.active(w).is_some() {self.restore_writer_focus(w,cx);}
                        else {
                            self.studio_mut().focus=false;
                            self.studio().toolbar.focus(0,w,cx);
                        }
                    }
                    Shortcuts=>self.writer_prompt(Dialog::Shortcuts,w,cx),
                    Save|SaveAs=>self.writer_save(cmd==SaveAs,w,cx),
                    Inspect|Export=>self.check_publication(cmd==Export,w,cx),
                    Preview=>self.writer_device(w,cx),
                    PreviewViewer=>self.proof_reader(w,cx),
                    Source=>self.writer_source(w,cx),
                    CommonCss|ChapterCss=>self.writer_prompt(Dialog::Css(cmd==ChapterCss),w,cx),
                    FocusMode=>{
                        self.studio_mut().focus = !self.studio().focus;
                        self.restore_writer_focus(w,cx);
                    }
                    ImportText=>self.begin_writer_text(None,w,cx),
                    SplitChapter=>self.writer_chapter(chapters::Change::Split,w,cx),
                    MergeChapters=>self.writer_prompt(Dialog::Merge,w,cx),
                    Undo|Redo=>self.writer_history(cmd==Redo,false,w,cx),
                    ParagraphFormat=>self.typeface(Page::Paragraph,w,cx),
                    TextStyles=>self.typeface(Page::Style,w,cx),
                    TextBackground=>self.typeface(Page::Background,w,cx),
                    Highlight=>self.typeface(Page::Marker,w,cx),
                    Color=>self.typeface(Page::Text,w,cx),
                    Media|AddAudio=>self.author_media(cmd==Media,false,w,cx),
                    SpecialCharacters|Emoji=>self.show_symbols(cmd==Emoji,w,cx),
                    DoubleQuotes|SingleQuotes=>{
                        let quote=if cmd==DoubleQuotes {('“','”')} else {('‘','’')};
                        let body=&self.studio().body;
                        body.focus_handle(cx).focus(w,cx);
                        body.update(cx,|m,cx|m.wrap(quote,true,w,cx));
                    }
                    Link=>self.author_link(w,cx),
                    Search=>self.writer_find_open(false,w,cx),
                    HorizontalRule=>self.writer_prompt(Dialog::Divider,w,cx),
                    Columns=>self.editor_columns(2,w,cx),
                    Footnote=>self.author_note(w,cx),
                    AddImage=>self.pick_writer_asset(true,w,cx),
                    Templates|ParagraphFormats=>self.open_presets(if cmd==Templates {presets::Page::Templates}
                        else {presets::Page::Formats},false,w,cx),
                    Tts=>self.writer_voice(w,cx),
                    AddTable|SelectCells=>self.writer_table(cmd==SelectCells,w,cx),
                    ToggleHeaderColumn|ToggleHeaderRow=>self.direct_table(Operation::Header(cmd==ToggleHeaderRow),w,cx),
                    action=>{
                        let action=match action {
                            AddRowBefore|AddRowAfter|AddColumnBefore|AddColumnAfter=>Action::Insert{
                                column:matches!(cmd,AddColumnBefore|AddColumnAfter),after:matches!(cmd,AddColumnAfter|AddRowAfter)},
                            DeleteColumn|DeleteRow=>Action::Delete{column:cmd==DeleteColumn},
                            MergeCells=>Action::Merge,SplitCell=>Action::Split,DeleteTable=>Action::Remove,
                            _=>return,
                        };
                        self.direct_table(Operation::Action(action),w,cx);
                    }
                }
                return;
            }
        };
        self.writer_format(style,w,cx);
    }

    pub(super) fn scroll_author_help(&self,key:&str,cx:&mut Context<Self>)->bool {
        let scroll=&self.studio().toolbar.scroll;
        let y=scroll.offset().y;
        let min= -scroll.max_offset().y;
        let dest=match key {
            "home"=>px(0.),"end"=>min,"down"=>y-px(32.),"up"=>y+px(32.),
            "pagedown"|"space"=>y-px(245.),"pageup"=>y+px(245.),
            _=>return false,
        };
        scroll.set_offset(point(px(0.),dest.clamp(min,px(0.))));
        cx.stop_propagation();
        cx.notify();
        true
    }

    pub(super) fn author_help(&self,outer:Div)->Div {
        let mut form=col().w_full().flex_none().gap(px(10.)).pr(px(12.));
        let c=self.c;
        let modifier=if cfg!(target_os="macos") {"⌘"} else {"Ctrl"};
        form=form.child(label(crate::interface::translated!("{} + 스크롤   편집 50~200% · 미리보기 5~200%", modifier),12.5,610.,c.good))
            .child(muted("도구 모음에서 방향키로 이동 · Enter 또는 Space로 실행 · Esc로 본문 복귀",c));
        for &(command,label_text,flags,key) in map::LIST {
            let category=match command {
                Command::Save=>"프로젝트와 장",Command::Bold=>"서식과 블록",Command::Link=>"삽입과 찾기",
                Command::AddRowBefore=>"표에서",Command::CommonCss=>"보기와 작업 공간",_=>"",
            };
            if !category.is_empty() {form=form.child(label(category,13.,690.,c.good).mt(px(6.)));}
            form=form.child(row().w_full().child(label(label_text,13.,560.,c.ink))
                .child(grow()).child(muted(map::display(flags,key),c)));
        }
        for (title,keys) in [("프로젝트 열기","Mod + O"),("찾기와 바꾸기","Mod + H"),
            ("이전 · 다음 결과","Shift + Enter · Enter"),("이전 장 · 다음 장","Alt + ↑ · ↓"),
            ("CSS 적용","Mod + Enter"),("창 닫기","Esc")] {
            form=form.child(row().w_full().child(label(title,13.,560.,c.ink)).child(grow()).child(muted(keys.replace("Mod",modifier),c)));
        }
        outer.child(col().w_full().h(px(335.)).flex_none().id("author-help")
            .track_scroll(&self.studio().toolbar.scroll).overflow_y_scroll().child(form))
    }
}
