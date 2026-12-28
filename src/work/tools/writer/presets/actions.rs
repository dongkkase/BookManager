use super::*;

enum Change<T> {Save(T,Resources),Remove(usize)}

type Updated<T>=(Library<T>,Option<(usize,Resources)>);

fn persist<T:Entry>(mut library:Library<T>,change:Change<T>)->Result<Updated<T>> {
    let saved=match change {
        Change::Save(item,bytes)=>Some((library.save(item,&bytes)?,bytes)),
        Change::Remove(i)=>{library.remove(i)?;None}
    };
    Ok((library,saved))
}

fn limited(value: &str, count: usize) -> String {
    let mut units = 0;
    value.chars().take_while(|ch| { units += ch.len_utf16(); units <= count }).collect()
}

fn copy_name<T: Entry>(name: &str, fallback: &str, source: Option<&Library<T>>) -> String {
    let base = limited(if name.is_empty() { interface::tr(fallback) } else { name }, 60);
    let copy = interface::tr("복사");
    let mut label = format!("{base} ({copy})");
    if let Some(lib) = source {
        let mut n = 2;
        while lib.records.iter().any(|r| r.name().to_lowercase() == label.to_lowercase()) {
            label = format!("{base} ({copy} {n})");
            n += 1;
        }
    }
    label
}

impl Desk {
    pub(in crate::work::tools::writer) fn open_presets(&mut self,page:Page,seed:bool,w:&mut Window,cx:&mut Context<Self>) {
        let Some(s)=self.studio().session.as_ref() else {return;};
        if s.composing {return;}
        self.load_presets(page, seed, false, w, cx);
    }

    fn load_presets(&mut self, page: Page, seed: bool, reload: bool, w: &mut Window, cx: &mut Context<Self>) {
        let store=self.writer_store();
        let lang=interface::LANGUAGES[interface::current()].0;
        self.run_job("보관함 열기",w,cx,move|p|{
            let fmt=Library::<Format>::load(&store);
            let (items,builtins)=if page==Page::Templates {
                (Some(Library::<Template>::load(&store)?),Template::defaults(lang)?)
            } else {(None,vec![])};
            ensure!(p.finish(),"중단");
            Ok((fmt,items,builtins))
        },move|d,(fmt,items,builtins),w,cx|{
            let t=d.studio_mut();
            let Some(s)=&t.session else {return;};
            let manager=&mut t.presets;
            let wanted = if reload {
                if page == Page::Templates { manager.template.id().to_owned() } else { manager.source.id().to_owned() }
            } else {
                let at = t.body.read(cx).range().start;
                s.flow.row(at).node.attrs["paragraphFormat"]["id"].as_str().unwrap_or_default().to_owned()
            };
            if !reload { manager.reset(w, cx); }
            manager.page=page;
            manager.query.update(cx, |f, cx| {
                f.placeholder = if page == Page::Templates { "템플릿 검색".into() } else { "문단 형식 검색".into() };
                cx.notify();
            });
            manager.templates=items;
            manager.builtins=builtins;
            manager.formats=match fmt {
                Ok(data)=>Some(data),
                Err(e) if page==Page::Formats=>{d.message(e.to_string(),cx);return;}
                Err(_)=>None,
            };
            let first = if seed { Action::Capture(false) }
            else if manager.body_mode() {
                let found = manager.templates.as_ref().and_then(|l| l.records.iter().position(|n| n.id() == wanted));
                Action::Show(found.map_or(Choice::BuiltIn(0), Choice::User))
            } else if let Some(list) = manager.formats.as_ref().filter(|l| !l.records.is_empty()) {
                Action::Show(Choice::User(list.records.iter().position(|n| n.id() == wanted).unwrap_or_default()))
            } else { Action::Show(Choice::Fresh) };
            d.writer_prompt(Dialog::Presets(page),w,cx);
            d.choose_preset(first,w,cx);
            if !seed {
                d.studio().presets.query.focus_handle(cx).focus(w, cx);
            }
        });
    }

    pub(in crate::work::tools::writer) fn preset_request(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>) {
        let t = self.studio_mut();
        let m = &mut t.presets;
        if m.confirm.is_some() {
            if action == Action::Close {
                m.confirm = None;
                if let Some(previous) = m.previous.take() { previous.focus(w, cx); }
                cx.notify();
            }
            return;
        }
        if m.composing(cx) {return;}
        if matches!(action,Action::Show(pick) if pick!=Choice::Fresh && m.pick==pick) {return;}
        if action==Action::Delete || m.dirty(cx) && action!=Action::Duplicate {
            m.previous = w.focused(cx);
            m.confirm = Some(action);
            t.dialog_action.focus(w, cx);
            cx.notify();
        } else {self.choose_preset(action,w,cx);}
    }

    pub(in crate::work::tools::writer) fn choose_preset(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let m=&mut t.presets;
        m.confirm = None;
        m.previous = None;
        m.error.clear();
        let Some(s)=t.session.as_ref() else {return;};
        match action {
            Action::Close=>{
                m.reset(w,cx);
                self.dismiss_tool_menu(w,cx);
                self.studio().body.focus_handle(cx).focus(w,cx);
            }
            Action::Delete=>self.write_preset(true,w,cx),
            Action::Reload => { let page = m.page; self.load_presets(page, false, true, w, cx); }
            Action::Show(Choice::Fresh)=>{
                if m.body_mode() {m.set_body(Choice::Fresh,Template::new(),Resources::new(),w,cx);}
                else {m.set_format(Choice::Fresh,Format::new(),w,cx);}
                m.name.focus_handle(cx).focus(w,cx);
            }
            Action::Show(Choice::User(i)) if !m.body_mode()=>{
                if let Some(f)=m.formats.as_ref().and_then(|l|l.records.get(i)).cloned() {
                    m.set_format(Choice::User(i),f,w,cx);
                }
            }
            Action::Show(Choice::BuiltIn(i))=>{
                if let Some(item)=m.builtins.get(i).cloned() {m.set_body(Choice::BuiltIn(i),item,Resources::new(),w,cx);}
            }
            Action::Show(Choice::User(i))=>{
                let Some(lib)=m.templates.clone() else {return;};
                let Some(item)=lib.records.get(i).cloned() else {return;};
                self.run_job("템플릿 자료 불러오기",w,cx,move|p|Ok(lib.resources(&item).and_then(|data|{
                    ensure!(p.finish(),"중단");
                    Ok((item,data))
                })),move|d,result,w,cx|{
                    d.writer_prompt(Dialog::Presets(Page::Templates),w,cx);
                    let m=&mut d.studio_mut().presets;
                    match result {
                        Ok((item,data))=>m.set_body(Choice::User(i),item,data,w,cx),
                        Err(e)=>m.error=e.to_string(),
                    }
                });
            }
            Action::Duplicate=>{
                let (name,description)=m.fields(cx);
                let name = if m.body_mode() {
                    copy_name(&name, "템플릿", m.templates.as_ref())
                } else {
                    copy_name(&name, "문단 형식", m.formats.as_ref())
                };
                if m.body_mode() {
                    let Some(s)=&m.session else {return;};
                    let item=Template{id:crate::writer::uid("tpl"),name,description,content:s.current().content.clone(),assets:s.project().assets.clone()};
                    m.set_body(Choice::Fresh,item,s.work.book.resources.clone(),w,cx);
                } else {
                    let mut item=match m.parsed(cx) {Ok(f)=>f,Err(e)=>{m.error=e.to_string();return;}};
                    item.0["id"]=json!(crate::writer::uid("pf"));
                    item.0["name"]=json!(name);
                    m.set_format(Choice::Fresh,item,w,cx);
                }
                m.unsaved=true;
                m.name.focus_handle(cx).focus(w,cx);
            }
            Action::Capture(selection)=>{
                let r=t.body.read(cx).range();
                if m.body_mode() {
                    let root=&s.current().content;
                    let result=if selection {s.flow.fragment(root,r)} else {Ok(root.clone())};
                    match result.and_then(|root|Template::capture(&s.work.book,s.i,root,None)) {
                        Ok((mut item,data,dropped))=>{
                            item.name = if selection { String::new() } else { limited(&s.current().title, 80) };
                            m.set_body(Choice::Fresh,item,data,w,cx);
                            m.unsaved=true;
                            if dropped > 0 { m.info = "함께 저장되지 않는 장·위치로 이동하는 링크는 일반 텍스트로 바꿨습니다. 외부 링크와 템플릿 안의 위치 링크는 유지됩니다.".into(); }
                        }
                        Err(e)=>{m.error=e.to_string();return;}
                    }
                } else {
                    m.set_format(Choice::Fresh,Format::capture(&s.flow,r.start),w,cx);
                }
                m.name.focus_handle(cx).focus(w,cx);
            }
        }
        cx.notify();
    }

    pub(in crate::work::tools::writer) fn write_preset(&mut self,delete:bool,w:&mut Window,cx:&mut Context<Self>) {
        let m=&mut self.studio_mut().presets;
        if m.locked() || m.composing(cx) || m.confirm.is_some() || !delete && !m.can_save(cx) {return;}
        let remove=if delete {
            let Choice::User(i)=m.pick else {return;};
            Some(i)
        } else {None};
        let (name,description)=m.fields(cx);
        if m.body_mode() {
            let Some(lib)=m.templates.clone() else {return;};
            let Some(s)=&m.session else {return;};
            let book=s.work.book.clone();
            let original=m.template.clone();
            self.run_job("본문 템플릿 저장",w,cx,move|p|Ok((||{
                let (change,removed)=if let Some(i)=remove {(Change::Remove(i),0)} else {
                    let (mut item,data,n)=Template::capture(&book,0,book.project.chapters[0].content.clone(),Some(&original))?;
                    item.name=name;
                    item.description=description;
                    (Change::Save(item,data),n)
                };
                ensure!(p.finish(),"중단");
                Ok::<_,anyhow::Error>((persist(lib,change)?,removed))
            })()),move|d,result,w,cx|{
                d.writer_prompt(Dialog::Presets(Page::Templates),w,cx);
                let m=&mut d.studio_mut().presets;
                match result {
                    Ok(((lib,saved),removed))=>{
                        if let Some((i,data))=saved {
                            m.set_body(Choice::User(i),lib.records[i].clone(),data,w,cx);
                            m.info=if removed==0 {"템플릿을 저장했습니다.".into()} else {crate::interface::translated!("링크 {}개를 일반 글자로 바꿔 저장했습니다.", removed)};
                        } else {
                            m.set_body(Choice::BuiltIn(0),m.builtins[0].clone(),Resources::new(),w,cx);
                            m.info="템플릿을 삭제했습니다.".into();
                        }
                        m.templates=Some(lib);
                        m.query.focus_handle(cx).focus(w, cx);
                    }
                    Err(e)=>m.error=e.to_string(),
                }
            });
        } else {
            let Some(lib)=m.formats.clone() else {return;};
            let change=if let Some(i)=remove {Change::Remove(i)} else {
                match m.parsed(cx) {Ok(f)=>Change::Save(f,Resources::new()),Err(e)=>{m.error=e.to_string();return;}}
            };
            self.run_job("문단 형식 저장",w,cx,move|p|Ok(if p.finish() {persist(lib,change)} else {Err(anyhow::anyhow!("중단"))}),
                move|d,result,w,cx|{
                    d.writer_prompt(Dialog::Presets(Page::Formats),w,cx);
                    let m=&mut d.studio_mut().presets;
                    match result {
                        Ok((lib,saved))=>{
                            if let Some((i,_))=saved {
                                m.set_format(Choice::User(i),lib.records[i].clone(),w,cx);
                                m.info="문단 형식을 저장했습니다.".into();
                            } else {
                                m.set_format(Choice::Fresh,Format::new(),w,cx);
                                m.info="문단 형식을 삭제했습니다.".into();
                            }
                            m.formats=Some(lib);
                            m.query.focus_handle(cx).focus(w, cx);
                        }
                        Err(e)=>m.error=e.to_string(),
                    }
                });
        }
    }

    pub(in crate::work::tools::writer) fn apply_paragraph(&mut self,style:Format,w:&mut Window,cx:&mut Context<Self>) {
        self.writer_edit(w,cx,move|s,r|s.apply_definition(style,r));
    }

    pub(in crate::work::tools::writer) fn apply_preset(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio();
        let m=&t.presets;
        if m.confirm.is_some() || m.composing(cx) {return;}
        if m.pick==Choice::Fresh || m.dirty(cx) {
            self.studio_mut().presets.error="먼저 저장한 뒤 적용하세요.".into();
            cx.notify();
            return;
        }
        if m.body_mode() {
            let (Some(lib),Some(s))=(m.templates.clone(),m.session.as_ref()) else {return;};
            let item=m.template.clone();
            let bytes=s.work.book.resources.clone();
            self.run_job("템플릿 삽입",w,cx,move|p|Ok(lib.current().and_then(|_|{
                ensure!(p.finish(),"중단");
                Ok((item,bytes))
            })),|d,result,w,cx|{
                d.writer_prompt(Dialog::Presets(Page::Templates),w,cx);
                d.writer_edit(w,cx,move|s,r|{
                    let (template,files)=result?;
                    let (next,files)=template.for_chapter(&files,s.project(),s.i)?;
                    let mut root=s.current().content.clone();
                    let sel=s.flow.replace_fragment(&mut root,r,&next.content,false)?;
                    s.edited(root,sel)?;
                    s.work.book.project.assets.extend(next.assets);
                    s.work.book.resources.extend(files);
                    Ok(())
                });
                if d.menu!=Menu::Writer {d.studio_mut().presets.reset(w,cx);}
            });
        } else {self.apply_paragraph(m.source.clone(),w,cx);}
    }
}
