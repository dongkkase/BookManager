use super::*;
use crate::writer::presets::{Style as Sheet,Library};
use ropey::Rope;

mod panel;

#[derive(Clone,Copy,PartialEq,Debug)]
enum Pick {Default(usize),User(usize),New}

#[derive(Clone,Copy,PartialEq)]
enum Action {Select(Pick),Close,Delete,Reload,Replace,End}

pub(super) struct Sheets {
    library:Option<Library<Sheet>>,
    pane:Entity<Manuscript>,
    query:Entity<TextInput>,
    name:Entity<TextInput>,
    description:Entity<TextInput>,
    selected:Pick,
    original:Option<Sheet>,
    filter:usize,
    warning:String,
    confirm:Option<Action>,
}

impl Sheets {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let pane=cx.new(Manuscript::stylesheet);
        cx.observe(&pane,|_,_,cx|cx.notify()).detach();
        let mut field=|name:&str|{
            let input=cx.new(|cx|TextInput::new(name,cx));
            cx.observe(&input,|_,_,cx|cx.notify()).detach();
            input
        };
        Self{library:None,pane,query:field("이름 또는 설명 검색"),name:field("프리셋 이름"),description:field("설명"),
            selected:Pick::New,original:None,filter:0,warning:String::new(),confirm:None}
    }

    pub fn clear(&mut self) {
        self.library=None;
        self.original=None;
        self.warning.clear();
        self.confirm=None;
    }

    pub fn prompt(&self)->bool {self.confirm.is_some()}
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
    fn dirty(&self,cx:&App)->bool {self.original!=self.item(cx)}

    fn set(&mut self,pick:Pick,seed:Option<Sheet>,w:&mut Window,cx:&mut Context<Desk>) {
        let source=match pick {
            Pick::Default(i)=>Sheet::defaults().get(i).cloned(),
            Pick::User(i)=>self.library.as_ref().and_then(|l|l.records.get(i)).cloned(),
            Pick::New=>seed,
        }.unwrap_or_else(||Sheet{id:crate::writer::uid("css"),name:String::new(),description:String::new(),css:String::new()});
        self.selected=pick;
        self.confirm=None;
        self.warning.clear();
        self.name.update(cx,|m,cx|m.set(&source.name,w,cx));
        self.description.update(cx,|m,cx|m.set(&source.description,w,cx));
        let locked=self.locked();
        self.pane.update(cx,|m,cx|{
            m.read_only(locked);
            m.load(Rope::from_str(&source.css),0..0,w,cx);
        });
        self.original=Some(if pick==Pick::New {
            Sheet{id:source.id,name:String::new(),description:String::new(),css:String::new()}
        } else {source});
        if pick==Pick::New {self.name.focus_handle(cx).focus(w,cx);}
        else {self.pane.focus_handle(cx).focus(w,cx);}
        cx.notify();
    }
}

impl Desk {
    fn sheet_library(&mut self,seed:bool,w:&mut Window,cx:&mut Context<Self>) {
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
            d.pop(Menu::Writer,w,cx);
            let lib=match result {
                Ok(lib)=>lib,
                Err(e)=>{
                    if d.studio().sheets.open() {d.studio_mut().sheets.warning=e.to_string();}
                    else {d.message(e.to_string(),cx);d.studio().css.focus_handle(cx).focus(w,cx);}
                    return;
                }
            };
            let v=&mut d.studio_mut().sheets;
            v.clear();
            v.library=Some(lib);
            v.filter=0;
            v.query.update(cx,|m,cx|m.set("",w,cx));
            v.set(if seed {Pick::New} else {Pick::Default(0)},start,w,cx);
        });
    }

    fn request_sheet(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        if t.sheets.composing(cx) {return;}
        if matches!(action,Action::Delete|Action::Replace) || t.sheets.dirty(cx)
            || action==Action::End && t.css.read(cx).dirty() {
            t.sheets.confirm=Some(action);
            cx.notify();
            return;
        }
        self.sheet_action(action,w,cx);
    }

    pub(super) fn exit_sheet(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let v=&mut self.studio_mut().sheets;
        if v.confirm.take().is_some() {cx.notify();return;}
        let action=if v.open() {Action::Close} else {Action::End};
        self.request_sheet(action,w,cx);
    }

    fn sheet_action(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let v=&mut t.sheets;
        v.confirm=None;
        match action {
            Action::Select(pick)=>v.set(pick,None,w,cx),
            Action::Close=>{
                v.clear();
                t.css.focus_handle(cx).focus(w,cx);
                cx.notify();
            }
            Action::End=>{
                v.clear();
                self.dismiss_tool_menu(w,cx);
                self.studio().body.focus_handle(cx).focus(w,cx);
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
            item.name=format!("{} 복사본",item.name);
            v.set(Pick::New,Some(item),w,cx);
        }
    }

    pub(super) fn store_sheet(&mut self,delete:bool,w:&mut Window,cx:&mut Context<Self>) {
        let v=&self.studio().sheets;
        if v.confirm.is_some() || v.locked() || v.composing(cx) {return;}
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
                Pick::Default(0)
            } else {
                Pick::User(library.save(item,&Default::default())?)
            };
            Ok::<_,anyhow::Error>((library,pick))
        })()),|d,result,w,cx|{
            d.pop(Menu::Writer,w,cx);
            let v=&mut d.studio_mut().sheets;
            match result {
                Ok((lib,pick))=>{v.library=Some(lib);v.set(pick,None,w,cx);}
                Err(e)=>{v.warning=e.to_string();cx.notify();}
            }
        });
    }

    pub(super) fn use_sheet(&mut self,replace:bool,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let v=&mut t.sheets;
        if v.confirm.is_some() || v.composing(cx) {return;}
        let Some(item)=v.item(cx) else {return;};
        match item.apply(&t.css.read(cx).text().to_string(),replace) {
            Ok(css)=>{
                t.css.update(cx,|m,cx|m.replace_all(Rope::from_str(&css),w,cx));
                if v.dirty(cx) {
                    v.warning="코드에 적용했습니다. 프리셋을 보관하려면 저장하세요.".into();
                } else {v.clear();t.css.focus_handle(cx).focus(w,cx);}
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
        json!({"saved":state,"confirm":v.prompt(),"error":!v.warning.is_empty(),"invalid":doc.css_error().is_some(),
            "local":t.session.as_ref().map(|s|s.current().css.len()),"length":doc.text().len_bytes()})
    }

    pub(super) fn exercise_sheet(&mut self,op:&str,folder:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        match op {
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
            "sheet-replace"=>self.request_sheet(Action::Replace,w,cx),
            "sheet-reset"=>self.sheet_action(Action::Replace,w,cx),
            "sheet-undo"=>self.studio().css.update(cx,|m,cx|m.history(false,w,cx)),
            "sheet-redo"=>self.studio().css.update(cx,|m,cx|m.history(true,w,cx)),
            "sheet-invalid"=>{
                self.writer_prompt(Dialog::Css(true),w,cx);
                self.studio().css.update(cx,|m,cx|m.insert("h2 { color: #112233; }\np { background:u\\72l('outside'); }",w,cx));
            }
            "sheet-reopen"=>self.writer_prompt(Dialog::Css(true),w,cx),
            "sheet-export"=>self.writer_target(folder.join("Css.bmepub"),true,w,cx),
            _=>panic!("unknown CSS test"),
        }
    }
}
