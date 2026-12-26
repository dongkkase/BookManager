use super::*;

impl Desk {
    pub(in crate::work::tools) fn writer_report(&self,cx:&App)->serde_json::Value {
        let t=self.studio();
        let doc=t.session.as_ref();
        let cells=doc.and_then(|s|s.flow.table(&s.current().content,&t.body.read(cx).range()).ok())
            .map(|g|[g.grid.rows,g.grid.columns,g.grid.cells.len(),g.area.top,g.area.left]);
        let mut report=json!({"recent":t.records.len(),"menu":format!("{:?}",self.menu),
            "composing":t.body.read(cx).composing(),"finding":t.find.open,
            "dialog":format!("{:?}",t.dialog),"open":doc.is_some(),"index":doc.map(|s|s.i),
            "chapters":doc.map(|s|s.project().chapters.len()),"assets":doc.map(|s|s.project().assets.len()),
            "dirty":doc.is_some_and(|s|s.work.dirty()),"saved":doc.is_some_and(|s|s.work.saved_hash.is_some()),
            "plain":t.import.file.as_ref().and_then(|i|i.preview.as_ref().ok()).map(|v|v.count()),
            "issues":t.report.as_ref().map(|r|r.issues.len()),"pending":doc.is_some_and(|s|s.work.pending()),"error":!t.error.is_empty(),
            "found":t.find.live().map(|r|r.total),"blanks":t.blank.as_ref().map(|p|p.removed),
            "selected":t.find.live().is_some_and(|r|r.at(&t.body.read(cx).range()).is_some()),
            "zoom":t.body.read(cx).chapter_zoom(),"sample":t.body.read(cx).zoom_sample(),"top":t.body.read(cx).top_position(),
            "edge":[t.body.read(cx).chapter_edge(false),t.body.read(cx).chapter_edge(true)],
            "head":t.body.read(cx).head(),"rev":doc.map(|s|s.project().revision),
            "block":doc.and_then(|s|s.current().content.content.first().map(|n|n.kind.as_str())),
            "hitTest":t.body.read(cx).position_check(),
            "presets":t.presets.probe(cx),
            "book":self.book_report(),
            "picture":self.figure_report(),
            "media":self.media_report(),
            "device":t.device.report(),"toolbar":t.toolbar.state,"help":f32::from(t.toolbar.scroll.offset().y),
            "rack":[f32::from(t.toolbar.rack.bounds().size.height),f32::from(-t.toolbar.rack.offset().y),f32::from(t.toolbar.rack.max_offset().y)],
            "strike":doc.is_some_and(|s|s.on(format::Style::Mark("strike"),t.body.read(cx).range().start)),
            "press":self.press_report(cx),
            "voice":self.voice_report(cx),"sheets":self.sheet_report(cx),
            "cells":cells,
            "css":doc.map(|s|s.project().common_css.len()),"chars":t.body.read(cx).text().len_chars()});
        report["resources"]=self.resource_report(cx);
        report
    }
    pub(in crate::work::tools) fn exercise_writer(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        let file=folder.join("Draft.bmepub");
        match op.trim_start_matches("organize-tool-writer-") {
            next if next.starts_with("preset-")=>self.preset_probe(next,w,cx),
            "stamped"=>self.writer_target(folder.join("Stamped.bmepub"),true,w,cx),
            next if next.starts_with("book-")=>self.book_probe(next,folder,w,cx),
            next if next.starts_with("pic-")=>self.figure_probe(next,folder,w,cx),
            next if next.starts_with("device-")=>self.device_probe(next,w,cx),
            next if next.starts_with("press-")=>self.exercise_press(next,folder,w,cx),
            next if next.starts_with("sheet-")=>self.exercise_sheet(next,folder,w,cx),
            next if next.starts_with("voice-")=>self.exercise_voice(next,folder,w,cx),
            next if next.starts_with("asset-")=>self.exercise_assets(next,folder,w,cx),
            next if next.starts_with("clip-")=>self.exercise_media(next,folder,w,cx),
            "middle"=>self.studio().body.update(cx,|m,cx|m.scroll_to(0.5,cx)),
            "key-start"=>{
                self.studio().body.focus_handle(cx).focus(w,cx);
                self.studio().body.update(cx,|m,cx|m.show(0.."하늘".len(),false,w,cx));
            }
            "zoom-in"=>self.studio().body.update(cx,|m,cx|m.scroll_test(-200.,true,cx)),
            "zoom-reset"=>self.writer_zoom(100.,w,cx),
            "zoom-wide"=>self.writer_zoom(200.,w,cx),
            "edge-next"=>self.studio().body.update(cx,|m,cx|m.scroll_test(72.,false,cx)),
            "edge-prev"=>self.studio().body.update(cx,|m,cx|m.scroll_test(-72.,false,cx)),
            "edge-start"=>self.studio().body.update(cx,|m,cx|m.enter_chapter(true,w,cx)),
            "edge-end"=>self.studio().body.update(cx,|m,cx|m.enter_chapter(false,w,cx)),
            "long-body"=>self.studio().body.update(cx,|m,cx|m.insert(&"해가 저물자 서쪽 창이 물들었다.\n".repeat(190),w,cx)),
            "shortcut"=>self.launch_writer_shortcut(w,cx),
            "compose"=>self.studio().body.update(cx,|m,cx|m.replace_and_mark_text_in_range(None,"ㅎ",None,w,cx)),
            "uncompose"=>self.studio().body.update(cx,|m,cx|m.replace_text_in_range(None,"",w,cx)),
            "home"=>self.open_tool(Tool::Writer,vec![],w,cx),
            "epub"=>self.open_tool(Tool::Writer,vec![folder.join("Incoming.epub")],w,cx),
            "plain"=>self.open_tool(Tool::Writer,vec![folder.join("Manuscript.txt")],w,cx),
            "utf"=>self.writer_text_read(None,1,w,cx),
            "bad"=>{assert!(self.drop_writer_text(&[folder.join("Fourth.epub")],w,cx));}
            "short"=>{assert!(self.drop_writer_text(&[folder.join("First 3.txt")],w,cx));}
            "cursor"=>self.studio_mut().import.cursor=true,
            "sym"=>self.show_symbols(false,w,cx),
            "find"=>{
                self.writer_find_open(true,w,cx);
                let f=&mut self.studio_mut().find;
                f.regex=true;
                f.whole=true;
                f.term.update(cx,|v,cx|v.set("오늘도 (작은)",w,cx));
                f.fill.update(cx,|v,cx|v.set("내일도 $1",w,cx));
            }
            "prev"=>self.writer_find_move(false,w,cx),
            "one"=>self.writer_replace(false,w,cx),
            "all"=>self.writer_replace(true,w,cx),
            "sundo"=>self.writer_history(false,true,w,cx),
            "blanks"=>self.inspect_blank(true,w,cx),
            "dismiss"=>self.close_writer_prompt(w,cx),
            "new"=>self.writer_new("blank",w,cx),
            "open"=>self.active_tool_files(vec![file],true,w,cx),
            "resume"=>self.writer_resume(0,w,cx),
            "type"=>self.studio().body.update(cx,|m,cx|{
                m.replace_and_mark_text_in_range(None,"ㅎ",None,w,cx);
                m.replace_and_mark_text_in_range(None,"하",None,w,cx);
                m.replace_text_in_range(None,"하",w,cx);
                m.insert("늘을 걷는 밤\n창을 열면 새벽이 보였다. 바다 건너에서 희미한 불빛이 떠올랐다.\n아침이 왔다.",w,cx);
            }),
            "bold"=>{
                self.studio().body.update(cx,|m,cx|m.show(0.."하늘".len(),false,w,cx));
                self.writer_format(format::Style::Mark("bold"),w,cx);
            }
            "heading"=>self.writer_format(format::Style::Heading(2),w,cx),
            "paragraph"=>self.typeface(typography::Page::Paragraph,w,cx),
            "list"=>self.writer_format(format::Style::Paragraph(Block::List(true)),w,cx),
            "large"=>{
                self.typeface(typography::Page::Font,w,cx);
                self.studio().typography.field.update(cx,|v,cx|v.set("32",w,cx));
            }
            "colors"=>self.typeface(typography::Page::Text,w,cx),
            "custom"=>{
                self.studio().typography.field.update(cx,|v,cx|v.set("#126",w,cx));
                self.save_swatch(false,cx);
            }
            "indented"=>self.writer_format(format::Style::Paragraph(Block::First(Some(-1))),w,cx),
            "link"=>{
                self.studio().body.update(cx,|m,cx|m.show(0.."하늘".len(),false,w,cx));
                self.author_link(w,cx);
                self.select_link_chapter(Some(0),cx);
                self.studio_mut().inline.path=vec![0];
            }
            "follow"=>self.follow_link(w,cx),
            "note"=>{
                let at=self.studio().session.as_ref().unwrap().flow.rows[0].end;
                self.studio().body.update(cx,|m,cx|m.show(at..at,false,w,cx));
                self.author_note(w,cx);
                self.studio().inline.note.update(cx,|v,cx|v.set("장 안의 첫 각주입니다.",w,cx));
            }
            "twocol"=>{
                let rows=&self.studio().session.as_ref().unwrap().flow.rows;
                let r=rows[1].start..rows.last().unwrap().end;
                self.studio().body.update(cx,|m,cx|m.show(r,false,w,cx));
                self.editor_columns(2,w,cx);
            }
            "separator"=>{
                let at=self.studio().session.as_ref().unwrap().flow.rows[0].end;
                self.studio().body.update(cx,|m,cx|m.show(at..at,false,w,cx));
                self.writer_prompt(Dialog::Divider,w,cx);
            }
            "stars"=>self.element_action(crate::writer::elements::Change::Separator(8),w,cx),
            "down"=>self.element_action(crate::writer::elements::Change::Move(true),w,cx),
            "split"=>{
                let at="하늘을 걷는 밤\n".len();
                self.studio().body.update(cx,|m,cx|m.show(at..at,false,w,cx));
                self.writer_chapter(chapters::Change::Split,w,cx);
            }
            "add"=>self.writer_chapter(chapters::Change::Add,w,cx),
            "first"=>self.writer_choose(0,w,cx),
            "last"=>self.writer_choose(self.studio().session.as_ref().unwrap().project().chapters.len()-1,w,cx),
            "merge"=>self.writer_prompt(Dialog::Merge,w,cx),
            "back"=>self.writer_leave(Exit::Home,w,cx),
            "yes"=>self.apply_writer_prompt(w,cx),
            "css"=>{
                self.writer_prompt(Dialog::Css(false),w,cx);
                self.studio().css.update(cx,|m,cx|m.insert("p { line-height: 1.9; }",w,cx));
            }
            "assets"=>self.register_writer_assets(vec![folder.join("sample.png"),folder.join("First 3.txt"),folder.join("sample.png")],None,w,cx),
            "place"=>self.writer_edit(w,cx,|s,_|s.insert_assets(s.flow.text.len_bytes(),&[s.project().assets[0].id.clone()])),
            "table"=>self.writer_table(false,w,cx),
            "cells"=>self.writer_table(true,w,cx),
            "combine"=>{
                for field in &self.studio().matrix.fields[2..4] {field.update(cx,|f,cx|f.set("2",w,cx));}
                self.edit_table(table::Operation::Action(crate::writer::table::Action::Merge),w,cx);
            }
            "divide"=>{
                self.writer_table(true,w,cx);
                self.edit_table(table::Operation::Action(crate::writer::table::Action::Split),w,cx);
            }
            "tint"=>{
                self.writer_table(true,w,cx);
                self.studio().matrix.fields[4].update(cx,|f,cx|f.set("#f7d",w,cx));
                self.edit_table(table::Operation::Style,w,cx);
            }
            "width"=>self.writer_edit(w,cx,|s,r|s.resize_column(r.start,0,165)),
            "table-end"=>{
                let t=self.studio();
                let s=t.session.as_ref().unwrap();
                let at=s.flow.rows.iter().rev().find(|r|r.path.len()>=4).unwrap().start;
                t.body.update(cx,|m,cx|m.show(at..at,false,w,cx));
                t.body.focus_handle(cx).focus(w,cx);
            }
            "undo"=>self.writer_history(false,false,w,cx),
            "redo"=>self.writer_history(true,false,w,cx),
            "save"=>self.writer_target(file,true,w,cx),
            "copy"=>self.manage_writer(0,true,w,cx),
            "remove"=>self.writer_prompt(Dialog::Remove(0),w,cx),
            "close"=>self.tool_back(w,cx),
            _=>panic!("unknown author command"),
        }
    }
}
