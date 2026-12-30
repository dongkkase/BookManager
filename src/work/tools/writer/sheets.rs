use super::*;
use crate::writer::presets::{Style as Sheet,Library};
use ropey::Rope;

mod panel;

#[derive(Clone,Copy,PartialEq,Debug)]
enum Pick {Default(usize),User(usize),New}

#[derive(Clone,Copy,PartialEq)]
enum Action {Select(Pick),Close,Delete,Reload,Replace}

pub(super) struct Sheets {
    library:Option<Library<Sheet>>,
    pane:Entity<Manuscript>,
    query:Entity<TextInput>,
    name:Entity<TextInput>,
    description:Entity<TextInput>,
    selected:Pick,
    original:Option<Sheet>,
    pub(super) filter: usize,
    pub(super) replace: bool,
    expanded: bool,
    current_css: String,
    append_problem: Option<String>,
    notice: &'static str,
    previous: Option<FocusHandle>,
    opener: &'static str,
    warning:String,
    confirm:Option<Action>,
}

impl Sheets {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let pane=cx.new(Manuscript::stylesheet);
        cx.observe(&pane,|_,_,cx|cx.notify()).detach();
        cx.subscribe(&pane, |s, _, signal, cx| {
            if matches!(signal, Signal::Limit) { s.message("CSS는 100,000자까지 사용할 수 있습니다.", cx); }
        }).detach();
        let mut field=|name:&str|{
            let input=cx.new(|cx|TextInput::new(name,cx));
            cx.observe(&input,|_,_,cx|cx.notify()).detach();
            input
        };
        let query = field("프리셋 검색");
        let name = field("");
        let description = field("");
        name.update(cx, |f, _| f.max_length = Some(80));
        description.update(cx, |f, _| f.max_length = Some(240));
        Self { library: None, pane, query, name, description, selected: Pick::New, original: None,
            filter: 0, replace: false, expanded: false, current_css: String::new(), append_problem: None, previous: None, opener: "css-browse", notice: "",
            warning: String::new(), confirm: None }
    }

    pub fn clear(&mut self) {
        self.library=None;
        self.original=None;
        self.expanded = false;
        self.current_css.clear();
        self.append_problem = None;
        self.replace = false;
        self.previous = None;
        self.notice = "";
        self.warning.clear();
        self.confirm=None;
    }

    pub fn open(&self)->bool {self.library.is_some()}
    pub fn composing(&self,cx:&App)->bool {
        self.open() && (self.pane.read(cx).composing() ||
            [&self.query,&self.name,&self.description].iter().any(|f|f.read(cx).marked_range.is_some()))
    }
    fn locked(&self)->bool {matches!(self.selected,Pick::Default(_))}
    fn item(&self,cx:&App)->Option<Sheet> {
        let src=self.original.as_ref()?;
        if self.locked() {return Some(src.clone());}
        Some(Sheet{id:src.id.clone(),name:self.name.read(cx).content.to_string(),description:self.description.read(cx).content.to_string(),
            css:self.pane.read(cx).text().to_string()})
    }
    fn dirty(&self, cx: &App) -> bool {
        !self.locked() && self.original.as_ref().is_some_and(|base| {
            self.name.read(cx).content.as_ref() != base.name || self.description.read(cx).content.as_ref() != base.description
                || self.pane.read(cx).text() != base.css.as_str()
        })
    }
    fn valid(&self, cx: &App) -> bool {
        let pane = self.pane.read(cx);
        pane.css_error().is_none() && pane.text().chars().any(|ch| !ch.is_whitespace())
    }
    fn apply_error(&self) -> Option<&str> {
        if self.replace { None } else { self.append_problem.as_deref() }
    }
    fn can_save(&self, cx: &App) -> bool {
        !self.locked() && !self.name.read(cx).content.trim().is_empty() && self.valid(cx)
            && (self.selected == Pick::New || self.dirty(cx))
    }

    fn set(&mut self,pick:Pick,seed:Option<Sheet>,w:&mut Window,cx:&mut Context<Desk>) {
        let source=match pick {
            Pick::Default(i) => Sheet::defaults().get(i).cloned().map(|mut item| {
                item.name = interface::tr(&item.name).to_owned();
                item.description = interface::tr(&item.description).to_owned();
                item
            }),
            Pick::User(i)=>self.library.as_ref().and_then(|l|l.records.get(i)).cloned(),
            Pick::New=>seed,
        }.unwrap_or_else(||Sheet{id:crate::writer::uid("css"),name:String::new(),description:String::new(),css:String::new()});
        // While this modal is open the target CSS is fixed. A changed draft must be saved before applying.
        self.append_problem = if pick == Pick::New || self.current_css.trim().is_empty() { None }
            else { source.apply(&self.current_css, false).err().map(|e| e.to_string()) };
        self.selected=pick;
        self.confirm=None;
        self.warning.clear();
        self.notice = "";
        let locked=self.locked();
        for (field, text) in [(&self.name, &source.name), (&self.description, &source.description)] {
            field.update(cx, |m, cx| { m.set(text, w, cx); m.set_read_only(locked); });
        }
        self.pane.update(cx,|m,cx|{
            m.read_only(locked);
            m.load(Rope::from_str(&source.css),0..0,w,cx);
        });
        self.original=Some(if pick==Pick::New {
            Sheet{id:source.id,name:String::new(),description:String::new(),css:String::new()}
        } else {source});
        if pick==Pick::New {self.name.focus_handle(cx).focus(w,cx);}
        cx.notify();
    }
}

impl Desk {
    pub(super) fn sheet_library(&mut self,seed:bool,w:&mut Window,cx:&mut Context<Self>) {
        let Some(local) = self.studio().writer_css_tab() else { return; };
        let store=self.writer_store();
        let start=seed.then(||{
            let m=self.studio().css.read(cx);
            let range=m.range();
            let css=if range.is_empty() {m.text().to_string()} else {m.text().byte_slice(range).to_string()};
            Sheet{id:crate::writer::uid("css"),name:String::new(),description:String::new(),css}
        });
        self.run_job("CSS 프리셋 열기",w,cx,move|p|{
            let result=Library::<Sheet>::load(&store);
            Ok(if p.finish() {result} else {Err(anyhow::anyhow!("프리셋 열기를 중단했습니다."))})
        },move|d,result,w,cx|{
            let lib=match result {
                Ok(lib)=>lib,
                Err(e)=>{
                    if d.studio().sheets.open() {d.studio_mut().sheets.warning=e.to_string();}
                    else {d.message(e.to_string(),cx);d.studio().css.focus_handle(cx).focus(w,cx);}
                    return;
                }
            };
            d.studio_mut().dialog = Dialog::Css(local);
            d.pop(Menu::Writer, w, cx);
            let t = d.studio_mut();
            let v = &mut t.sheets;
            let reload = v.open();
            let prior = v.original.as_ref().and_then(|draft| lib.records.iter().position(|r| r.id == draft.id));
            if !reload { v.clear(); }
            v.library=Some(lib);
            if !reload {
                v.opener = if seed { "css-seed" } else { "css-browse" };
                v.filter = 0;
                v.current_css = t.css.read(cx).text().to_string();
                v.query.update(cx, |m, cx| m.set("", w, cx));
            }
            let pick = if seed { Pick::New } else { prior.map_or(Pick::Default(0), Pick::User) };
            v.set(pick, start, w, cx);
            if !seed { v.query.focus_handle(cx).focus(w, cx); }
        });
    }

    fn request_sheet(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        if t.sheets.composing(cx) || t.sheets.confirm.is_some() {return;}
        if matches!(action,Action::Delete|Action::Replace) || t.sheets.dirty(cx) {
            t.sheets.previous = w.focused(cx);
            t.sheets.confirm=Some(action);
            t.dialog_action.focus(w, cx);
            cx.notify();
            return;
        }
        self.sheet_action(action,w,cx);
    }

    pub(super) fn exit_sheet(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let v=&mut self.studio_mut().sheets;
        if v.confirm.take().is_some() {
            if let Some(previous) = v.previous.take() { previous.focus(w, cx); }
            cx.notify();
            return;
        }
        self.request_sheet(Action::Close, w, cx);
    }

    fn sheet_action(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let v=&mut t.sheets;
        v.confirm=None;
        v.previous = None;
        match action {
            Action::Select(pick)=>v.set(pick,None,w,cx),
            Action::Close => {
                let opener = v.opener;
                v.clear();
                self.dismiss_tool_menu(w, cx);
                self.focus_tool_control(opener.into(), w, cx);
            }
            Action::Delete=>self.store_sheet(true,w,cx),
            Action::Reload=>self.sheet_library(false,w,cx),
            Action::Replace=>self.use_sheet(true,w,cx),
        }
    }

    fn clone_sheet(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let v=&mut self.studio_mut().sheets;
        if let Some(mut item)=v.item(cx) {
            item.id=crate::writer::uid("css");
            let base = if item.name.trim().is_empty() { ["CSS 프리셋", "CSS preset", "CSSプリセット"][interface::current()] } else { &item.name };
            let mut units = 0;
            let base: String = base.chars().take_while(|ch| { units += ch.len_utf16(); units <= 65 }).collect();
            let copy = editor_label("복사");
            item.name = format!("{base} ({copy})");
            if let Some(lib) = &v.library {
                let mut index = 2;
                while lib.records.iter().any(|row| row.name.to_lowercase() == item.name.to_lowercase()) {
                    item.name = format!("{base} ({copy} {index})");
                    index += 1;
                }
            }
            v.set(Pick::New,Some(item),w,cx);
        }
    }

    pub(super) fn store_sheet(&mut self,delete:bool,w:&mut Window,cx:&mut Context<Self>) {
        let v=&self.studio().sheets;
        if v.confirm.is_some() || v.locked() || v.composing(cx) || !delete && !v.can_save(cx) {return;}
        let Some(mut library)=v.library.clone() else {return;};
        let Some(mut item)=v.item(cx) else {return;};
        item.name=item.name.trim().to_string();
        item.description=item.description.trim().to_string();
        let selection=v.selected;
        self.run_job("CSS 프리셋 저장",w,cx,move|p|Ok((||{
            ensure!(p.finish(),"중단");
            let pick=if delete {
                let Pick::User(i)=selection else {bail!("삭제할 사용자 항목을 선택하세요.");};
                library.remove(i)?;
                if library.records.is_empty() { Pick::Default(0) } else { Pick::User(0) }
            } else {
                Pick::User(library.save(item,&Default::default())?)
            };
            Ok::<_,anyhow::Error>((library,pick))
        })()),move |d,result,w,cx|{
            d.pop(Menu::Writer,w,cx);
            let v=&mut d.studio_mut().sheets;
            match result {
                Ok((lib,pick)) => {
                    v.library = Some(lib);
                    v.set(pick, None, w, cx);
                    v.notice = if delete { "프리셋을 삭제했습니다." } else { "프리셋을 저장했습니다." };
                    v.query.focus_handle(cx).focus(w, cx);
                }
                Err(e)=>{v.warning=e.to_string();cx.notify();}
            }
        });
    }

    pub(super) fn apply_sheet(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.studio();
        if !t.sheets.valid(cx) || t.sheets.apply_error().is_some() || t.sheets.dirty(cx) || t.sheets.confirm.is_some() { return; }
        if t.sheets.replace && t.css.read(cx).text().chars().any(|ch| !ch.is_whitespace()) {
            self.request_sheet(Action::Replace, w, cx);
        } else {
            self.use_sheet(t.sheets.replace, w, cx);
        }
    }

    fn use_sheet(&mut self,replace:bool,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let v=&mut t.sheets;
        if v.confirm.is_some() || v.composing(cx) || v.dirty(cx) {return;}
        let Some(item)=v.item(cx) else {return;};
        match item.apply(&t.css.read(cx).text().to_string(),replace) {
            Ok(css)=>{
                t.css.update(cx, |m, cx| {
                    m.replace_all(Rope::from_str(&css), w, cx);
                    m.show(css.len()..css.len(), true, w, cx);
                });
                v.clear();
                t.preset_applied();
                self.dismiss_tool_menu(w, cx);
                self.restore_writer_focus(w, cx);
            }
            Err(e)=>v.warning=e.to_string(),
        }
        cx.notify();
    }
}

#[cfg(feature="visual-checks")]
impl Desk {
    pub(super) fn sheet_report(&self,cx:&App)->serde_json::Value {
        let t=self.studio();
        let v=&t.sheets;
        let doc=t.css.read(cx);
        let state=v.library.as_ref().map(|l|l.records.len());
        json!({"saved":state,"confirm":v.confirm.is_some(),"error":!v.warning.is_empty(),"invalid":doc.css_error().is_some(),
            "local":t.session.as_ref().map(|s|s.current().css.len()),"length":doc.text().len_bytes(),
            "filter":v.filter,"replace":v.replace,"dirty":v.dirty(cx),"name":v.name.read(cx).content.as_ref(),
            "locked":v.locked(),"selected":format!("{:?}", v.selected),"canSave":v.can_save(cx),
            "notice":v.notice,"blocked":v.apply_error().is_some()})
    }

    pub(super) fn exercise_sheet(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        match op {
            "sheet-common" => self.source_tab(Some(false), w, cx),
            "sheet-local" => self.source_tab(Some(true), w, cx),
            "sheet-color" => self.studio().css.update(cx, |m, cx| m.insert("h1 {color: #b42216;}\np {color:#265524;}", w, cx)),
            "sheet-seed"=>{
                self.studio().css.update(cx,|m,cx|m.show(0..m.text().len_bytes(),false,w,cx));
                self.sheet_library(true,w,cx);
            }
            "sheet-save"=>{
                let v=&self.studio().sheets;
                v.name.update(cx,|f,cx|f.set("넉넉한 본문",w,cx));
                v.description.update(cx,|f,cx|f.set("줄 높이 조정",w,cx));
                self.store_sheet(false,w,cx);
            }
            "sheet-browse"=>self.sheet_library(false,w,cx),
            "sheet-replace" => {
                self.studio_mut().sheets.replace = true;
                self.apply_sheet(w, cx);
            }
            "sheet-reset"=>self.sheet_action(Action::Replace,w,cx),
            "sheet-undo"=>self.studio().css.update(cx,|m,cx|m.history(false,w,cx)),
            "sheet-redo"=>self.studio().css.update(cx,|m,cx|m.history(true,w,cx)),
            "sheet-invalid"=>{
                self.source_tab(Some(true), w, cx);
                self.studio().css.update(cx,|m,cx|m.insert("h2 { color: #112233; }\np { background:u\\72l('outside'); }",w,cx));
            }
            "sheet-reopen"=>self.source_tab(Some(true), w, cx),
            "sheet-export"=>self.writer_target(folder.join("Css.bmepub"),true,w,cx),
            _=>panic!("unknown CSS test"),
        }
    }
}
