//! Dispatch before the manuscript can interpret a modified chord as clipboard,
//! cursor movement or deletion. Text fields and IME keep their own bindings.
use super::*;
use crate::writer::table::Action;
use format::Style;
pub(super) use map::Command;
use table::Operation;
use typography::Page;

mod map;
mod toolbar;
mod help;
pub(super) use toolbar::Toolbar;

pub(super) fn shortcut(command: Command) -> Option<String> {
    map::LIST.iter().find(|(key, _, _, _)| *key == command).map(|(_, _, mask, key)| map::display(*mask, key))
}

pub(super) fn hint(command: Command, title: &str) -> String {
    let name = interface::tr(title);
    shortcut(command).map_or_else(|| name.to_owned(), |keys| format!("{name} ({keys})"))
}

impl Desk {
    pub(crate) fn writer_capture(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>) {
        if self.work.tab != Tab::Tools || self.work.tools.current != Tool::Writer || self.work_busy() { return; }
        if matches!(self.drag, Some(Drag::Chapter { .. })) && e.keystroke.key == "escape" {
            self.drag = None;
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.link_navigation(e, w, cx) { return; }
        if self.menu == Menu::Writer && matches!(self.studio().dialog,
            Dialog::Merge | Dialog::Plain | Dialog::Blank | Dialog::Css(_) | Dialog::Presets(_) | Dialog::Media)
            && self.writer_select_key(e, w, cx) {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.menu == Menu::Writer && self.studio().dialog == Dialog::Media {
            self.media_key(e, w, cx);
            return;
        }
        if self.menu != Menu::None || self.saving_catalog || self.find.index.busy() { return; }
        let t=self.studio();
        if t.leaving || t.session.is_none() || t.body.read(cx).composing() || t.css.read(cx).composing() || e.prefer_character_input {return;}
        if self.writer_issue_key(e, w, cx) || self.chapter_tools_key(e, w, cx) { return; }
        let t = self.studio();
        let toolbar = t.toolbar.active(w).is_some();
        let focused = if toolbar { self.keys.page_focus(w) } else { None };
        let picker = matches!(&focused, Some(ElementId::NamedInteger(name, _)) if name == "write-picker");
        if !e.keystroke.modifiers.modified() && toolbar {
            let key = e.keystroke.key.as_str();
            if key == "escape" {
                if t.find.open { self.writer_find_close(w, cx); }
                else { self.restore_writer_focus(w, cx); }
            } else if key == "down" && let Some(ElementId::NamedInteger(name, id)) = &focused
                && name == "write-command" && let Some(&(command, ..)) = map::LIST.get(*id as usize)
                && command.dropdown().is_some() {
                if !e.is_held { self.author_command(command, w, cx); }
            } else if matches!(key, "pageup" | "pagedown")
                || picker && matches!(key, "home" | "end")
                || !picker && matches!(key, "up" | "down") {
                if !Self::scroll_area_key(&t.toolbar.rack, key, w, cx) { return; }
            } else if picker || !t.toolbar.navigation(e,w,cx) {return;}
            cx.stop_propagation();
            return;
        }
        let Some(cmd)=map::find(&e.keystroke) else {return;};
        let editing=t.body.focus_handle(cx).is_focused(w);
        let proof=t.device.open || t.press.source.is_some();
        let tools = (toolbar && !picker) || (t.inline.tools.active(w).is_some() && !self.keys.chapter_indent_focused(w));
        if t.press.source.is_some() && cmd == Command::Search { return; }
        if proof || (!editing && !tools) {
            if !matches!(cmd, Command::Toolbar | Command::Shortcuts | Command::Save | Command::SaveAs
                | Command::ImportText | Command::MergeChapters | Command::PreviewViewer | Command::FocusMode | Command::Search) { return; }
            if [&t.title,&t.paper_title,&t.toc,&t.filter,&t.resources.query].iter().any(|f|f.read(cx).marked_range.is_some()) {return;}
        }
        if !e.is_held {self.author_command(cmd,w,cx);}
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn author_command(&mut self,cmd:Command,w:&mut Window,cx:&mut Context<Self>) {
        use Command::*;
        if let Some(pick) = cmd.dropdown() {
            self.open_toolbar_menu(("write-command", cmd as usize), Menu::ToolChoice(ToolChoice::Writer(pick)),
                &self.writer_toolbar_scroll(), w, cx);
            return;
        }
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
                        if self.studio().inline.tools.focus_first(w, cx) { return; }
                        if self.studio().toolbar.active(w).is_some() {self.restore_writer_focus(w,cx);}
                        else {
                            self.studio().toolbar.focus(0,w,cx);
                        }
                    }
                    Shortcuts=>self.writer_prompt(Dialog::Shortcuts,w,cx),
                    Save|SaveAs=>self.writer_save(cmd==SaveAs,w,cx),
                    Inspect|Export=>self.check_publication(cmd==Export,w,cx),
                    Preview=>self.writer_device(w,cx),
                    PreviewViewer=>self.proof_reader(w,cx),
                    Source=>self.source_tab(None, w, cx),
                    CommonCss|ChapterCss=>self.source_tab(Some(cmd == ChapterCss), w, cx),
                    FocusMode => self.studio_mut().focus = !self.studio().focus,
                    ParagraphFormatCreate => self.open_presets(presets::Page::Formats, true, w, cx),
                    OpenDoubleQuote | CloseDoubleQuote | OpenSingleQuote | CloseSingleQuote | WrapDoubleQuotes | WrapSingleQuotes => {
                        let pair = if matches!(cmd, OpenDoubleQuote | CloseDoubleQuote | WrapDoubleQuotes) { ('“', '”') } else { ('‘', '’') };
                        let body = &self.studio().body;
                        body.focus_handle(cx).focus(w, cx);
                        if matches!(cmd, WrapDoubleQuotes | WrapSingleQuotes)
                            || matches!(cmd, OpenDoubleQuote | OpenSingleQuote) && !body.read(cx).range().is_empty() {
                            self.writer_insert_pair(pair, w, cx);
                        } else {
                            let ch = if matches!(cmd, CloseDoubleQuote | CloseSingleQuote) { pair.1 } else { pair.0 };
                            self.writer_insert_symbol(&ch.to_string(), w, cx);
                        }
                    }
                    EditMedia => self.author_video(w, cx),
                    ImageProperties | AudioProperties | CellProperties | ImageSize | ImageAlt => {
                        self.show_writer_panel(Panel::Properties, w, cx);
                        self.writer_panel_scroll(55).set_offset(Point::default());
                        if matches!(cmd, ImageSize | ImageAlt) {
                            cx.on_next_frame(w, move |d, w, cx| {
                                let t = d.studio();
                                if d.menu != Menu::None || t.mode() != header::View::Edit { return; }
                                let Some(s) = &t.session else { return; };
                                let n = &s.flow.row(t.body.read(cx).range().start).node;
                                if n.kind != "image" || cmd == ImageAlt && n.attrs["decorative"] == true { return; }
                                let field = &t.illustration.fields[if cmd == ImageAlt { 1 } else { 2 }];
                                if t.right == Some(Panel::Properties) && let Some(bounds) = field.read(cx).rendered_bounds() {
                                    field.focus_handle(cx).focus(w, cx);
                                    keyboard::reveal(&d.writer_panel_scroll(55), bounds);
                                }
                            });
                        }
                    }
                    ImageEdit => self.edit_illustration(w, cx),
                    OpenMedia => {
                        let at = self.studio().body.read(cx).range().start;
                        self.quick_format(crate::manuscript::Quick::Video { at, open: true }, w, cx);
                    }
                    AttachAudio | EditAudioRange => self.attach_writer_audio(false, w, cx),
                    UnlinkAudioRange => {
                        let t = self.studio();
                        if t.session.as_ref().is_some_and(|s| s.flow.marked(t.body.read(cx).range().start, "audioRange").is_some()) {
                            self.attach_writer_audio(false, w, cx);
                            if self.menu == Menu::Writer { self.save_media(true, w, cx); }
                        }
                    }
                    RemoveBlankLines=>self.inspect_blank(false,w,cx),
                    ImportText=>self.begin_writer_text(None,w,cx),
                    SplitChapter=>self.writer_chapter(chapters::Change::Split,w,cx),
                    MergeChapters=>self.writer_prompt(Dialog::Merge,w,cx),
                    Undo|Redo=>self.writer_history(cmd==Redo,false,w,cx),
                    TextBackground=>self.typeface(Page::Background,w,cx),
                    Color=>self.typeface(Page::Text,w,cx),
                    Media => self.author_video(w, cx),
                    AddAudio => self.insert_writer_audio(w, cx),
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
                    AddImage=>self.pick_writer_asset(assets::AssetUse::Image,w,cx),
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
}
